//! Static principal components from the thin SVD of a complete training matrix.

use crate::{check_names, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{mean, std_dev},
        summation::neumaier_sum,
    },
};
use nalgebra::{DMatrix, linalg::SVD};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Training transforms and rank selection for static principal components.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PcaSpec {
    /// Unique nonblank series labels in input column order.
    pub names: Vec<String>,
    /// After centring, divide by training sample standard deviations (n − 1 divisor).
    pub standardize: bool,
    /// Positive retained rank. Supply exactly one of `components` and `threshold`.
    pub components: Option<usize>,
    /// Smallest cumulative variance fraction to retain, in (0, 1].
    pub threshold: Option<f64>,
}

/// Estimated principal axes, frozen training transforms and in-sample decomposition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PcaFit {
    /// Original series labels in input column order.
    pub names: Vec<String>,
    /// Whether training series were divided by sample standard deviations.
    pub standardize: bool,
    /// Training observation count.
    pub n_obs: usize,
    /// Numerical rank of the transformed training matrix before truncation.
    pub rank: usize,
    /// Number of retained axes, in decreasing order of variance.
    pub components: usize,
    /// Training arithmetic means in original series units.
    pub means: Vec<f64>,
    /// Training sample standard deviations, or ones for centring alone.
    pub scales: Vec<f64>,
    /// Orthonormal directions indexed by series, then retained component.
    pub loadings: Vec<Vec<f64>>,
    /// Transformed training observations projected onto the axes, row by component.
    pub scores: Vec<Vec<f64>>,
    /// Original minus reconstructed training data in original units, row by series.
    pub residuals: Vec<Vec<f64>>,
    /// Singular values of the transformed data for the retained axes.
    pub singular_values: Vec<f64>,
    /// Sample variances of the retained scores, using an n − 1 divisor.
    pub eigenvalues: Vec<f64>,
    /// Fraction of total transformed variance explained by each retained axis.
    pub explained_variance: Vec<f64>,
}

fn rows(values: &[f64], width: usize) -> Result<usize> {
    if width == 0
        || values.is_empty()
        || !values.len().is_multiple_of(width)
        || values.iter().any(|x| !x.is_finite())
    {
        return Err(Error::Validation(
            "PCA requires complete finite rows of the specified width".into(),
        ));
    }
    Ok(values.len() / width)
}

fn finite(value: f64) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Internal(
            "PCA arithmetic exceeded finite range".into(),
        ))
    }
}

fn normalize(matrix: &mut DMatrix<f64>, standardize: bool) -> Result<(Vec<f64>, Vec<f64>)> {
    let mut means = Vec::with_capacity(matrix.ncols());
    let mut scales = Vec::with_capacity(matrix.ncols());
    for (j, mut column) in matrix.column_iter_mut().enumerate() {
        let values = column.as_mut_slice();
        if values.is_empty() {
            return Err(Error::Validation("Empty PCA column".into()));
        }
        let (shifted, center, unit) = crate::scale::center_scaled(values)?;
        let scale = if standardize {
            let s = std_dev(&shifted)?.filter(|&s| s > 0.0).ok_or_else(|| {
                Error::Validation(format!("PCA cannot standardize constant column {j}"))
            })?;
            for (dst, &src) in values.iter_mut().zip(&shifted) {
                *dst = finite(src / s)?;
            }
            finite(s * unit)?
        } else {
            for (dst, &src) in values.iter_mut().zip(&shifted) {
                *dst = finite(src * unit)?;
            }
            1.0
        };
        // A large common level can round the stored mean all the way to an
        // endpoint. The second moment would then overstate the variance.
        let amplitude = crate::max_abs(values);
        if mean(values)?.is_some_and(|m| m.abs() > f64::EPSILON.sqrt() * amplitude) {
            return Err(Error::Internal(format!(
                "PCA cannot resolve centring of column {j} at this precision"
            )));
        }
        means.push(center);
        scales.push(scale);
    }
    Ok((means, scales))
}

fn select(spec: &PcaSpec, shares: &[f64], rank: usize) -> Result<usize> {
    match (spec.components, spec.threshold) {
        (Some(k), None) if k > 0 && k <= rank => Ok(k),
        (None, Some(threshold)) if threshold > 0.0 && threshold <= 1.0 => {
            if threshold == 1.0 {
                return Ok(rank);
            }
            let mut cumulative = 0.0;
            for (i, &share) in shares[..rank].iter().enumerate() {
                cumulative += share;
                if cumulative >= threshold {
                    return Ok(i + 1);
                }
            }
            Ok(rank)
        }
        _ => Err(Error::Validation(format!(
            "PCA needs exactly one of components in 1..={rank} or threshold in (0, 1]"
        ))),
    }
}

// Use the first maximum in input order when roundoff obscures a tie.
fn pivot(magnitudes: &[f64]) -> usize {
    let mut best = 0;
    for (i, &value) in magnitudes.iter().enumerate().skip(1) {
        if value > magnitudes[best] * (1.0 + 64.0 * f64::EPSILON) {
            best = i;
        }
    }
    best
}

// Choose a basis for a fully retained tied eigenspace using projected input
// axes. Compute only the diagonal and one column at a time of the projector,
// avoiding a series-by-series matrix when there are many more columns than rows.
fn orient_tied(axes: &mut DMatrix<f64>, start: usize, end: usize) -> Result<()> {
    let block = axes.columns(start, end - start).into_owned();
    let mut diagonal: Vec<_> = block.row_iter().map(|row| row.norm_squared()).collect();
    for j in start..end {
        let anchor = pivot(&diagonal);
        let mut vector = &block * block.row(anchor).transpose();
        for _ in 0..2 {
            for prior in axes.columns(start, j - start).column_iter() {
                vector.axpy(-prior.dot(&vector), &prior, 1.0);
            }
        }
        let norm = finite(vector.norm())?;
        if norm <= f64::EPSILON {
            return Err(Error::Internal(
                "PCA could not orient a tied eigenspace".into(),
            ));
        }
        vector.unscale_mut(norm);
        for (d, v) in diagonal.iter_mut().zip(vector.iter()) {
            *d -= v * v;
        }
        axes.set_column(j, &vector);
    }
    Ok(())
}

fn orient(axes: &mut DMatrix<f64>, spectrum: &[f64], tolerance: f64) -> Result<()> {
    let mut first = 0;
    while first < axes.ncols() {
        let mut end = first + 1;
        while end < axes.ncols() && spectrum[end - 1] - spectrum[end] <= tolerance {
            end += 1;
        }
        if end - first > 1 {
            orient_tied(axes, first, end)?;
        }
        for mut column in axes.columns_mut(first, end - first).column_iter_mut() {
            let magnitudes: Vec<_> = column.iter().map(|v| v.abs()).collect();
            if column[pivot(&magnitudes)] < 0.0 {
                column.scale_mut(-1.0);
            }
        }
        first = end;
    }
    Ok(())
}

/// Estimate principal components from training rows by centred thin SVD.
///
/// Each retained axis has a positive largest absolute loading, with ties
/// resolved in input order. A fully retained repeated singular subspace is
/// oriented by projecting successive coordinate axes of largest remaining norm.
///
/// # Arguments
///
/// * `x` - At least two finite observations in row-major order with one value
///   per series. Provide only rows available at the training cutoff.
/// * `spec` - Column order, optional sample scaling and either a retained
///   component count or a threshold fraction of the full variance.
///
/// # Errors
///
/// Rejects invalid shapes, names, selection rules, zero rank, scaling of
/// constant series and truncation inside a tied subspace. Reports failure
/// if column means cannot resolve the variation, the SVD does not converge
/// or results exceed numeric or workspace limits.
pub fn pca(x: &[f64], spec: &PcaSpec) -> Result<PcaFit> {
    let p = spec.names.len();
    let n = rows(x, p)?;
    if n < 2 {
        return Err(Error::Validation(
            "PCA requires at least two observations".into(),
        ));
    }
    // The right singular vectors have min(n,p) rows. All large buffers, including
    // the score and residual matrices and nested row headers, are O(n*p).
    check_workspace(x.len().saturating_mul(20))?;
    check_names(&spec.names, false)?;
    let mut matrix = DMatrix::from_row_slice(n, p, x);
    let (means, scales) = normalize(&mut matrix, spec.standardize)?;
    // Keep the long dimension on the rows. In a wide panel the left
    // singular vectors of the transpose are the desired series directions.
    let wide = p > n;
    let data = if wide { matrix.transpose() } else { matrix };
    // Deflate a numerically zero diagonal before the final two-by-two
    // rotation. A unit-roundoff cutoff alone can divide by roundoff on
    // proportional columns, corrupting even the leading singular value.
    let precision = 8.0 * f64::EPSILON * n.max(p) as f64;
    let svd = SVD::try_new(data, wide, !wide, precision, 1000).ok_or_else(|| {
        Error::Internal("PCA singular value decomposition did not converge".into())
    })?;
    let spectrum = svd.singular_values.as_slice();
    let largest = finite(spectrum[0])?;
    let tolerance = precision * largest;
    let rank = spectrum.iter().take_while(|&&s| s > tolerance).count();
    if rank == 0 {
        return Err(Error::Validation(
            "PCA needs variation in at least one series".into(),
        ));
    }
    if rank >= n {
        return Err(Error::Internal(
            "PCA cannot resolve column centring at this precision".into(),
        ));
    }
    let mut shares: Vec<_> = spectrum.iter().map(|s| (s / largest).powi(2)).collect();
    let total = neumaier_sum(shares.iter().copied())?;
    for share in &mut shares {
        *share /= total;
    }
    let k = select(spec, &shares, rank)?;
    if k < rank && spectrum[k - 1] - spectrum[k] <= tolerance {
        return Err(Error::Validation(
            "PCA selection splits a tied eigenspace".into(),
        ));
    }
    shares.truncate(k);
    let eigenvalues = spectrum[..k]
        .iter()
        .map(|s| {
            let variance = finite((s / ((n - 1) as f64).sqrt()).powi(2))?;
            if variance == 0.0 {
                return Err(Error::Internal("PCA score variance underflowed".into()));
            }
            Ok(variance)
        })
        .collect::<Result<_>>()?;
    let mut axes = if wide {
        svd.u.map(|u| u.columns(0, k).into_owned())
    } else {
        svd.v_t.map(|v_t| v_t.rows(0, k).transpose())
    }
    .ok_or_else(|| Error::Internal("PCA SVD omitted loading vectors".into()))?;
    orient(&mut axes, spectrum, tolerance)?;
    let mut fit = PcaFit {
        names: spec.names.clone(),
        standardize: spec.standardize,
        n_obs: n,
        rank,
        components: k,
        means,
        scales,
        loadings: axes
            .row_iter()
            .map(|row| row.iter().copied().collect())
            .collect(),
        scores: Vec::with_capacity(n),
        residuals: Vec::with_capacity(n),
        singular_values: spectrum[..k].to_vec(),
        eigenvalues,
        explained_variance: shares,
    };
    for row in x.chunks_exact(p) {
        let score = fit.project(row)?;
        let mut residual = fit.reconstruct(&score)?;
        for (v, value) in residual.iter_mut().zip(row) {
            *v = finite(value - *v)?;
        }
        fit.scores.push(score);
        fit.residuals.push(residual);
    }
    // Verify the spectrum against the actual exported scores. In particular,
    // a numerically degenerate SVD must not publish misleading factor variances.
    for (j, &sigma) in fit.singular_values.iter().enumerate() {
        let norm = neumaier_sum(fit.scores.iter().map(|row| (row[j] / largest).powi(2)))?.sqrt();
        if (norm - sigma / largest).abs() > 32.0 * precision {
            return Err(Error::Internal(
                "PCA score norm disagrees with the fitted singular value".into(),
            ));
        }
    }
    Ok(fit)
}

impl PcaFit {
    fn validate(&self) -> Result<()> {
        let k = self.components;
        let p = self.names.len();
        check_workspace(self.n_obs.saturating_mul(p).saturating_mul(20))?;
        check_names(&self.names, false)?;
        let matrix_ok = |a: &[Vec<f64>], n: usize, width: usize| {
            a.len() == n
                && a.iter()
                    .all(|r| r.len() == width && r.iter().all(|x| x.is_finite()))
        };
        if k == 0
            || k > self.rank
            || self.rank > p
            || self.rank >= self.n_obs
            || self.means.len() != p
            || self.means.iter().any(|x| !x.is_finite())
            || self.scales.len() != p
            || self
                .scales
                .iter()
                .any(|&x| !x.is_finite() || x <= 0.0 || (!self.standardize && x != 1.0))
            || !matrix_ok(&self.loadings, p, k)
            || !matrix_ok(&self.scores, self.n_obs, k)
            || !matrix_ok(&self.residuals, self.n_obs, p)
            || [
                &self.singular_values,
                &self.eigenvalues,
                &self.explained_variance,
            ]
            .iter()
            .any(|v| {
                v.len() != k
                    || v.iter().any(|&x| !x.is_finite() || x <= 0.0)
                    || v.windows(2).any(|w| w[0] < w[1])
            })
            || neumaier_sum(self.explained_variance.iter().copied())? > 1.0 + 64.0 * f64::EPSILON
        {
            return Err(Error::Validation(
                "Inconsistent PCA fit dimensions, scales or spectrum".into(),
            ));
        }
        for i in 0..k {
            for j in 0..=i {
                let product = neumaier_sum(self.loadings.iter().map(|row| row[i] * row[j]))?;
                if (product - f64::from(i == j)).abs() > 64.0 * f64::EPSILON * p as f64 {
                    return Err(Error::Validation("PCA loadings must be orthonormal".into()));
                }
            }
        }
        Ok(())
    }

    fn project(&self, row: &[f64]) -> Result<Vec<f64>> {
        (0..self.components)
            .map(|j| {
                neumaier_sum(
                    self.loadings
                        .iter()
                        .enumerate()
                        .map(|(i, axis)| ((row[i] - self.means[i]) / self.scales[i]) * axis[j]),
                )
            })
            .collect()
    }

    fn reconstruct(&self, scores: &[f64]) -> Result<Vec<f64>> {
        self.loadings
            .iter()
            .enumerate()
            .map(|(i, axis)| {
                let value = neumaier_sum(axis.iter().zip(scores).map(|(v, s)| v * s))?;
                finite(value.mul_add(self.scales[i], self.means[i]))
            })
            .collect()
    }
}

/// Project new observations using the fitted training means, scales and axes.
///
/// # Arguments
///
/// * `fit` - Complete PCA fit defining the frozen training transformation.
/// * `x` - Finite row-major observations in original series units, one column
///   per label. Each output row contains one score per retained component.
/// * `names` - Series labels matching the original training order exactly.
///
/// # Errors
///
/// Rejects inconsistent stored fits, changed labels, nonfinite or incomplete
/// rows, oversized projection buffers and non-representable scores.
pub fn project_pca(fit: &PcaFit, x: &[f64], names: &[String]) -> Result<Vec<Vec<f64>>> {
    fit.validate()?;
    if names != fit.names {
        return Err(Error::Validation(
            "PCA names must match training order".into(),
        ));
    }
    let n = rows(x, names.len())?;
    check_workspace(n.saturating_mul(fit.components.saturating_add(3)))?;
    x.chunks_exact(names.len())
        .map(|row| fit.project(row))
        .collect()
}

/// Reconstruct original-unit series from retained component scores.
///
/// # Arguments
///
/// * `fit` - Complete PCA fit supplying the original column order, axes and scales.
/// * `scores` - Finite row-major scores, one column per retained component in
///   fitted order. Each returned row follows the original series order.
///
/// # Errors
///
/// Rejects inconsistent stored fits, incomplete or nonfinite score rows,
/// oversized reconstruction buffers and non-representable results.
pub fn reconstruct_pca(fit: &PcaFit, scores: &[f64]) -> Result<Vec<Vec<f64>>> {
    fit.validate()?;
    let n = rows(scores, fit.components)?;
    check_workspace(n.saturating_mul(fit.names.len().saturating_add(3)))?;
    scores
        .chunks_exact(fit.components)
        .map(|row| fit.reconstruct(row))
        .collect()
}
