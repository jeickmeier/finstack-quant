//! PCA decomposition of yield curve changes.
//!
//! Extracts orthogonal principal components from historical yield changes,
//! typically interpreted as level, slope, and curvature shocks. Enables
//! scenario generation, P&L attribution, and risk decomposition along
//! independent curve dimensions.
//!
//! # Model
//!
//! Given a T x N matrix of yield changes Delta_y, PCA finds orthogonal
//! directions (loadings) such that:
//! ```text
//! Delta_y(t) ~ sum_{k=1}^{K} score_k(t) * loading_k
//! ```
//!
//! where loadings are eigenvectors of the covariance matrix of Delta_y,
//! ordered by eigenvalue (variance explained, descending).
//!
//! # References
//!
//! - Litterman, R., & Scheinkman, J. (1991). "Common Factors Affecting
//!   Bond Returns." *Journal of Fixed Income*, 1(1), 54-61. `docs/REFERENCES.md#litterman-scheinkman-1991`
//! - Rebonato, R. (2018). *Bond Pricing and Yield Curve Modeling:
//!   A Structural Approach*. Cambridge UP. Ch. 4. `docs/REFERENCES.md#rebonato-2004-volatility-correlation`

use finstack_quant_core::{
    Error,
    math::{
        linalg::{BoundedSvd, SvdOptions},
        scaled::ScaledFloat,
        stats::{
            CenterScale,
            pca::{TwoPartCenter, centered_contrasts, orient_loadings, unreflect_left_vector},
        },
        summation::neumaier_sum,
    },
};
use nalgebra::{DMatrix, DVector};
use serde::{Deserialize, Serialize};

use super::types::{YieldPanel, rows_to_dmatrix, validate_tenors};

/// A component's variance is its centered score energy per residual degree
/// of freedom. The scores and loadings are the sole fitted decomposition.
#[derive(Debug, Clone)]
struct Spectrum {
    resolved: usize,
    eigenvalues: Vec<f64>,
    shares: Vec<f64>,
    cumulative: Vec<f64>,
    total: f64,
}

impl Spectrum {
    fn from_axes(
        loadings: &DMatrix<f64>,
        scores: &DMatrix<f64>,
        full_total: Option<f64>,
    ) -> finstack_quant_core::Result<Self> {
        let (n, k) = loadings.shape();
        let m = scores.nrows();
        let invalid = || {
            Error::Validation("PCA requires orthonormal loadings, centered uncorrelated scores and a positive descending spectrum".into())
        };
        if n < 2
            || k == 0
            || k > n
            || m < 2
            || scores.ncols() != k
            || loadings.iter().chain(scores.iter()).any(|x| !x.is_finite())
        {
            return Err(invalid());
        }
        let tolerance = 64.0 * f64::EPSILON * n.max(m) as f64;
        let rank_bound = n.min(m - 1);
        if tolerance >= 1.0 {
            return Err(invalid());
        }
        let mut eigenvalues = Vec::with_capacity(k);
        let mut norms = Vec::<f64>::with_capacity(k);
        for j in 0..k {
            let axis = loadings.column(j);
            let col = scores.column(j);
            let norm = col.iter().fold(0.0_f64, |s, &v| s.hypot(v));
            if (axis.norm_squared() - 1.0).abs() > tolerance
                || axis[axis.iamax()] < 0.0
                || !norm.is_finite()
                || (norm > 0.0
                    && (j >= rank_bound
                        || neumaier_sum(col.iter().map(|x| x / norm))?.abs()
                            > tolerance * (m as f64).sqrt()))
            {
                return Err(invalid());
            }
            // Orthogonality concerns directions. A small covariance can
            // conceal two perfectly correlated low-variance components.
            for (i, &other) in norms.iter().enumerate() {
                if axis.dot(&loadings.column(i)).abs() > tolerance
                    || (norm > 0.0
                        && other > 0.0
                        && neumaier_sum(
                            col.iter()
                                .zip(scores.column(i).iter())
                                .map(|(x, y)| (x / norm) * (y / other)),
                        )?
                        .abs()
                            > tolerance)
                {
                    return Err(invalid());
                }
            }
            let variance = (norm / ((m - 1) as f64).sqrt()).powi(2);
            if !variance.is_finite()
                || (norm > 0.0 && variance == 0.0)
                || eigenvalues.last().is_some_and(|&prev| prev < variance)
            {
                return Err(invalid());
            }
            norms.push(norm);
            eigenvalues.push(variance);
        }
        let cutoff = f64::EPSILON * n.max(m) as f64 * norms[0];
        let resolved = norms.iter().take_while(|&&norm| norm > cutoff).count();
        let prefix_mass = neumaier_sum(eigenvalues.iter().copied())?;
        let total = full_total.unwrap_or(prefix_mass);
        if !total.is_finite()
            || prefix_mass <= 0.0
            || total < prefix_mass
            || (k >= rank_bound && total > prefix_mass)
            || (total - prefix_mass) / total
                > rank_bound.saturating_sub(k) as f64 * (eigenvalues[k - 1] / total) + tolerance
        {
            return Err(invalid());
        }
        let shares: Vec<_> = eigenvalues.iter().map(|ev| ev / total).collect();
        if eigenvalues
            .iter()
            .zip(&shares)
            .any(|(&ev, &share)| ev > 0.0 && share == 0.0)
        {
            return Err(invalid());
        }
        let mut prefix = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        let mut cumulative = Vec::with_capacity(k);
        for &ev in &eigenvalues {
            prefix.add(ev)?;
            cumulative.push(prefix.get_total()? / total);
        }
        Ok(Self {
            resolved,
            eigenvalues,
            shares,
            cumulative,
            total,
        })
    }
}

/// Serializable view of the leading components of a [`YieldPca`] fit.
///
/// Produced by [`YieldPca::truncated`]; this is the wire form the language
/// bindings hand out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawYieldPcaView")]
#[schemars(!try_from)]
pub struct YieldPcaView {
    /// Row-major loadings `loadings[tenor][k]` for the leading components.
    pub loadings: Vec<Vec<f64>>,
    /// Row-major scores `scores[t][k]` (one row per yield-change observation).
    pub scores: Vec<Vec<f64>>,
    /// Leading eigenvalues in descending order.
    pub eigenvalues: Vec<f64>,
    /// Variance of the complete decomposition, including omitted components.
    pub total_variance: f64,
    /// Fraction of total variance explained by each leading component.
    pub explained_variance_ratio: Vec<f64>,
    /// Cumulative explained-variance fraction through each leading component.
    pub cumulative_variance: Vec<f64>,
    /// Column means subtracted from the yield changes before PCA (one per tenor).
    pub mean_change: Vec<f64>,
    /// Shifted centering origins in decimal yield units (one per tenor).
    pub mean_origin: Vec<f64>,
    /// Centered offsets relative to `mean_origin` in decimal yield units (one per tenor).
    pub mean_offset: Vec<f64>,
    /// Tenor grid in years, in loading-row order.
    pub tenors: Vec<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawYieldPcaView {
    loadings: Vec<Vec<f64>>,
    scores: Vec<Vec<f64>>,
    eigenvalues: Vec<f64>,
    total_variance: f64,
    explained_variance_ratio: Vec<f64>,
    cumulative_variance: Vec<f64>,
    mean_change: Vec<f64>,
    mean_origin: Vec<f64>,
    mean_offset: Vec<f64>,
    tenors: Vec<f64>,
}

impl TryFrom<RawYieldPcaView> for YieldPcaView {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawYieldPcaView) -> finstack_quant_core::Result<Self> {
        validate_tenors(&raw.tenors)?;
        let (n, k) = (raw.tenors.len(), raw.eigenvalues.len());
        if n < 2
            || k > n
            || raw.loadings.len() != n
            || raw.mean_change.len() != n
            || raw.mean_origin.len() != n
            || raw.mean_offset.len() != n
            || raw.scores.len() < 2
            || raw
                .loadings
                .iter()
                .chain(raw.scores.iter())
                .any(|row| row.len() != k || row.iter().any(|v| !v.is_finite()))
            || raw
                .mean_change
                .iter()
                .chain(&raw.mean_origin)
                .chain(&raw.mean_offset)
                .any(|v| !v.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(
                "YieldPcaView loadings, scores, means, tenors, and components must have aligned finite dimensions".into(),
            ));
        }
        for (j, (&m, (&orig, &off))) in raw
            .mean_change
            .iter()
            .zip(raw.mean_origin.iter().zip(&raw.mean_offset))
            .enumerate()
        {
            let combined = TwoPartCenter {
                origin: orig,
                offset: off,
            }
            .mean()
            .map_err(|_| {
                finstack_quant_core::Error::Validation(format!(
                    "YieldPcaView two-part mean at tenor {j} overflows binary64"
                ))
            })?;
            if (m - combined).abs() > 4.0 * f64::EPSILON * combined.abs().max(1.0) {
                return Err(finstack_quant_core::Error::Validation(
                    "YieldPcaView mean_change does not match mean_origin + mean_offset".into(),
                ));
            }
        }
        let spectrum = Spectrum::from_axes(
            &rows_to_dmatrix(&raw.loadings, "PCA loadings")?,
            &rows_to_dmatrix(&raw.scores, "PCA scores")?,
            Some(raw.total_variance),
        )?;
        if raw.eigenvalues != spectrum.eigenvalues
            || raw.explained_variance_ratio != spectrum.shares
            || raw.cumulative_variance != spectrum.cumulative
        {
            return Err(finstack_quant_core::Error::Validation(
                "PCA view diagnostics do not match its scores and full variance".into(),
            ));
        }
        Ok(Self {
            loadings: raw.loadings,
            scores: raw.scores,
            total_variance: spectrum.total,
            eigenvalues: spectrum.eigenvalues,
            explained_variance_ratio: spectrum.shares,
            cumulative_variance: spectrum.cumulative,
            mean_change: raw.mean_change,
            mean_origin: raw.mean_origin,
            mean_offset: raw.mean_offset,
            tenors: raw.tenors,
        })
    }
}

fn pca_loadings_table(
    tenors: &[f64],
    n_components: usize,
    value: impl Fn(usize, usize) -> f64,
) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    let mut columns = Vec::with_capacity(n_components + 1);
    columns.push(TableColumn::new(
        "tenor",
        TableColumnData::Float64(tenors.to_vec()),
    ));
    for k in 0..n_components {
        let col: Vec<f64> = (0..tenors.len()).map(|i| value(i, k)).collect();
        columns.push(TableColumn::new(
            format!("PC{}", k + 1),
            TableColumnData::Float64(col),
        ));
    }
    TableEnvelope::new(columns, Default::default())
}

impl YieldPcaView {
    /// Export truncated PCA loadings as a table indexed by `tenor` with columns `PC1..PCk`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        let n_components = self.loadings.first().map_or(0, Vec::len);
        pca_loadings_table(&self.tenors, n_components, |i, k| self.loadings[i][k])
    }

    /// Export truncated PCA factor scores as a table with columns `PC1..PCk`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_scores_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let n_components = self.eigenvalues.len();
        let mut columns = Vec::with_capacity(n_components);
        for k in 0..n_components {
            let col: Vec<f64> = self.scores.iter().map(|row| row[k]).collect();
            columns.push(TableColumn::new(
                format!("PC{}", k + 1),
                TableColumnData::Float64(col),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }
}

/// PCA decomposition of yield curve changes.
///
/// See module-level documentation for details.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawYieldPca")]
#[schemars(!try_from)]
pub struct YieldPca {
    /// Derived at fit and restoration from the complete score matrix.
    #[serde(skip)]
    #[schemars(skip)]
    spectrum: Spectrum,
    /// Loadings matrix: N tenors x K components (columns are eigenvectors).
    #[schemars(with = "(Vec<f64>, usize, usize)")]
    loadings: DMatrix<f64>,
    /// Scores matrix: (T-1) dates x K components.
    #[schemars(with = "(Vec<f64>, usize, usize)")]
    scores: DMatrix<f64>,
    /// Tenor grid (length N).
    tenors: Vec<f64>,
    /// Derived diagnostic mean vector (`mean_origin + mean_offset`).
    #[serde(skip)]
    #[schemars(skip)]
    mean_change: DVector<f64>,
    /// Shifted centering origins in decimal yield units (length N).
    #[schemars(with = "(Vec<f64>, usize, ())")]
    mean_origin: DVector<f64>,
    /// Centered offsets relative to `mean_origin` in decimal yield units (length N).
    #[schemars(with = "(Vec<f64>, usize, ())")]
    mean_offset: DVector<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawYieldPca {
    loadings: DMatrix<f64>,
    scores: DMatrix<f64>,
    tenors: Vec<f64>,
    mean_origin: DVector<f64>,
    mean_offset: DVector<f64>,
}

impl TryFrom<RawYieldPca> for YieldPca {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawYieldPca) -> finstack_quant_core::Result<Self> {
        validate_tenors(&raw.tenors)?;
        let n = raw.tenors.len();
        if raw.loadings.shape() != (n, n)
            || raw.mean_origin.len() != n
            || raw.mean_offset.len() != n
            || raw
                .mean_origin
                .iter()
                .chain(raw.mean_offset.iter())
                .any(|v| !v.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(
                "YieldPca means, tenors, and components must have aligned finite dimensions".into(),
            ));
        }
        let mut mean_change = DVector::zeros(n);
        for j in 0..n {
            mean_change[j] = TwoPartCenter {
                origin: raw.mean_origin[j],
                offset: raw.mean_offset[j],
            }
            .mean()?;
        }
        let spectrum = Spectrum::from_axes(&raw.loadings, &raw.scores, None)?;
        Ok(Self {
            spectrum,
            loadings: raw.loadings,
            scores: raw.scores,
            tenors: raw.tenors,
            mean_change,
            mean_origin: raw.mean_origin,
            mean_offset: raw.mean_offset,
        })
    }
}

impl YieldPca {
    /// Export full PCA loadings as a table indexed by `tenor` with columns `PC1..PCk`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        pca_loadings_table(&self.tenors, self.loadings.ncols(), |i, k| {
            self.loadings[(i, k)]
        })
    }

    /// Fit PCA to a yield panel.
    ///
    /// Computes first differences of the yield panel and decomposes the
    /// centered changes by SVD. Each loading's largest absolute coordinate
    /// is positive, using the earliest tenor to break exact ties.
    ///
    /// # Errors
    /// - Fewer than 3 observations (need at least 2 yield changes)
    /// - Fewer than 2 tenors
    /// - Covariance matrix is degenerate (all-zero yield changes)
    ///
    /// # Arguments
    ///
    /// * `panel` - Aligned feature panel whose observations are transformed.
    pub fn fit(panel: &YieldPanel) -> finstack_quant_core::Result<Self> {
        Self::fit_changes(panel.yield_changes(), panel.tenors.clone())
    }

    /// Fit PCA directly from row-major yield changes on a declared tenor grid.
    ///
    /// The changes are decomposed as supplied; no level panel is rebuilt.
    ///
    /// # Errors
    /// - Yield-change rows are empty or ragged, or hold a non-finite value
    /// - Fewer than two yield-change rows or fewer than two tenors are supplied
    /// - `tenors` does not match column count or fails strictly-ascending positive validation
    /// - The covariance matrix is degenerate
    ///
    /// # Arguments
    ///
    /// * `yield_changes` - `yield_changes[date_idx][tenor_idx]` first
    ///   differences of decimal yields, one row per observation interval and
    ///   one column per tenor.
    /// * `tenors` - Strictly ascending positive maturities in years aligned
    ///   with each column of `yield_changes`.
    pub fn fit_yield_changes(
        yield_changes: Vec<Vec<f64>>,
        tenors: Vec<f64>,
    ) -> finstack_quant_core::Result<Self> {
        let changes = rows_to_dmatrix(&yield_changes, "yield_changes")?;
        for (i, row) in yield_changes.iter().enumerate() {
            if let Some(j) = row.iter().position(|change| !change.is_finite()) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Non-finite yield change at row {i}, col {j}: {}",
                    row[j]
                )));
            }
        }
        Self::fit_changes(changes, tenors)
    }

    /// Sample covariance PCA of the first differences in observation order.
    fn fit_changes(changes: DMatrix<f64>, tenors: Vec<f64>) -> finstack_quant_core::Result<Self> {
        let n = changes.ncols();
        let m = changes.nrows();

        if n < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Need at least 2 tenors for PCA, got {n}"
            )));
        }
        if m < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Need at least 3 observations for PCA (to get 2 yield changes), got {}",
                m + 1
            )));
        }

        validate_tenors(&tenors)?;
        if tenors.len() != n || changes.iter().any(|x| !x.is_finite()) {
            return Err(finstack_quant_core::Error::Validation(
                "PCA changes must be finite and aligned with tenors".into(),
            ));
        }
        let mut centered = changes;
        let mut mean_origin = DVector::zeros(n);
        let mut mean_offset = DVector::zeros(n);
        for (j, mut column) in centered.column_iter_mut().enumerate() {
            let cs = CenterScale::fit(column.as_slice())?;
            let center = TwoPartCenter::from_center_scale(&cs)?;
            let _ = center.mean()?;
            mean_origin[j] = center.origin;
            mean_offset[j] = center.offset;
            for v in column.iter_mut() {
                *v = cs.centered(*v)?;
            }
        }
        let scale = centered.amax();
        if !scale.is_finite() || scale == 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "Covariance matrix is degenerate (constant yield changes)".into(),
            ));
        }
        let contrasts = centered_contrasts(&centered, n);
        // Require machine-precision convergence before deciding which axes
        // are resolved. Early bidiagonal deflation can corrupt reconstruction
        // when several singular values sit near roundoff in a low-rank panel.
        let svd = BoundedSvd::compute(
            contrasts,
            SvdOptions {
                compute_u: true,
                compute_v_t: true,
                eps: f64::EPSILON,
                max_iters: 1000,
                common_scale: true,
            },
        )?;
        let (Some(u), Some(v_t)) = (svd.u(), svd.v_t()) else {
            return Err(Error::Internal(
                "PCA SVD omitted its singular vectors".into(),
            ));
        };
        let mut loadings = v_t.transpose();
        let signs = orient_loadings(&mut loadings, 0.0);
        let mut scores = DMatrix::zeros(m, n);
        for j in 0..n {
            if j >= m - 1 {
                continue;
            }
            let u_col = unreflect_left_vector(u.column(j).as_slice(), m)?;
            let amplitude = svd.singular_values()[j] * signs[j];
            for i in 0..m {
                scores[(i, j)] = u_col[i] * amplitude;
            }
        }
        let mut centered_scaled = centered;
        for v in centered_scaled.iter_mut() {
            *v = ScaledFloat::normalize(*v, -svd.exponent()).to_f64()?;
        }
        let residual = (&scores * loadings.transpose() - &centered_scaled).norm();
        let tolerance = 64.0 * f64::EPSILON * m.max(n) as f64;
        if !residual.is_finite() || residual > tolerance * centered_scaled.norm() {
            return Err(Error::Internal(
                "PCA reconstruction error exceeds tolerance".into(),
            ));
        }
        for v in scores.iter_mut() {
            *v = ScaledFloat::normalize(*v, svd.exponent()).to_f64()?;
        }
        // Sort by the represented score energy, including null-space columns.
        // The same diagnostic is recomputed when restoring the axes.
        let norms: Vec<_> = scores
            .column_iter()
            .map(|col| col.iter().fold(0.0_f64, |norm, &x| norm.hypot(x)))
            .collect();
        let mut order: Vec<_> = (0..n).collect();
        order.sort_by(|&i, &j| norms[j].total_cmp(&norms[i]));
        RawYieldPca {
            loadings: loadings.select_columns(&order),
            scores: scores.select_columns(&order),
            tenors,
            mean_origin,
            mean_offset,
        }
        .try_into()
    }

    /// The leading `n_components` components as plain nested vectors.
    ///
    /// Row-major `loadings[tenor][k]` and `scores[t][k]` are truncated to
    /// `n_components`; `eigenvalues`, `explained_variance_ratio` and
    /// `cumulative_variance` are the leading `n_components` entries.
    ///
    /// # Arguments
    ///
    /// * `n_components` - Number of leading components to keep, in
    ///   `1..=num_components()`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `n_components`
    /// is zero or exceeds [`Self::num_components`].
    pub fn truncated(&self, n_components: usize) -> finstack_quant_core::Result<YieldPcaView> {
        if n_components == 0 || n_components > self.num_components() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "n_components must be in [1, {}], got {n_components}",
                self.num_components()
            )));
        }
        let take_cols = |m: &DMatrix<f64>| -> Vec<Vec<f64>> {
            (0..m.nrows())
                .map(|row| (0..n_components).map(|k| m[(row, k)]).collect())
                .collect()
        };
        Ok(YieldPcaView {
            loadings: take_cols(self.loadings()),
            scores: take_cols(self.scores()),
            eigenvalues: self.eigenvalues()[..n_components].to_vec(),
            total_variance: self.spectrum.total,
            explained_variance_ratio: self.variance_explained()[..n_components].to_vec(),
            cumulative_variance: self.cumulative_variance()[..n_components].to_vec(),
            mean_change: self.mean_change().iter().copied().collect(),
            mean_origin: self.mean_origin().iter().copied().collect(),
            mean_offset: self.mean_offset().iter().copied().collect(),
            tenors: self.tenors().to_vec(),
        })
    }

    /// Number of tenor axes, including the null space.
    #[must_use]
    pub fn num_components(&self) -> usize {
        self.spectrum.eigenvalues.len()
    }

    /// Eigenvalues in descending order.
    #[must_use]
    pub fn eigenvalues(&self) -> &[f64] {
        &self.spectrum.eigenvalues
    }

    /// Loading vectors: N x K matrix. Column k is the k-th loading vector.
    #[must_use]
    pub fn loadings(&self) -> &DMatrix<f64> {
        &self.loadings
    }

    /// Loading vector for component k (0-indexed). Length N.
    ///
    /// # Errors
    /// - k >= num_components
    pub fn loading(&self, k: usize) -> finstack_quant_core::Result<DVector<f64>> {
        if k >= self.num_components() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Component index {k} out of range (have {} components)",
                self.num_components()
            )));
        }
        Ok(self.loadings.column(k).into_owned())
    }

    /// Score time series: (T-1) x K matrix. Column k is the k-th score series.
    #[must_use]
    pub fn scores(&self) -> &DMatrix<f64> {
        &self.scores
    }

    /// Fraction of variance explained by each component.
    #[must_use]
    pub fn variance_explained(&self) -> &[f64] {
        &self.spectrum.shares
    }

    /// Cumulative fraction of variance explained.
    #[must_use]
    pub fn cumulative_variance(&self) -> &[f64] {
        &self.spectrum.cumulative
    }

    /// Smallest prefix explaining the selected share of total variance.
    /// Compare the represented eigenvalues before rounding displayed shares.
    ///
    /// # Arguments
    ///
    /// * `threshold` - Finite variance fraction in [0, 1]. Zero selects no
    ///   components and one requires all positive variance, including a tiny tail.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite, out-of-range or unreachable thresholds. Variance
    /// from unresolved directions still counts in the full denominator.
    pub fn components_for_threshold(&self, threshold: f64) -> finstack_quant_core::Result<usize> {
        use finstack_quant_core::math::stats::exact::{rational, sum};
        if !(0.0..=1.0).contains(&threshold) {
            return Err(finstack_quant_core::Error::Validation(
                "PCA threshold must be a finite fraction in [0, 1]".into(),
            ));
        }
        if threshold == 0.0 {
            return Ok(0);
        }
        let target = rational(threshold)? * sum(self.eigenvalues())?;
        let mut prefix = rational(0.0)?;
        for (i, &mass) in self.eigenvalues()[..self.spectrum.resolved]
            .iter()
            .enumerate()
        {
            prefix += rational(mass)?;
            if prefix >= target {
                return Ok(i + 1);
            }
        }
        Err(Error::Validation(
            "PCA threshold exceeds the mass of resolved components".into(),
        ))
    }

    /// Generate a yield change scenario by shocking principal components.
    ///
    /// Reconstructs a yield change vector as:
    ///   Delta_y = sum_k shocks\[k\] * sqrt(eigenvalue_k) * loading_k
    ///
    /// where shocks are in units of standard deviations. A direction is
    /// resolved when its score norm exceeds `EPSILON * max(rows, tenors)`
    /// times the leading score norm.
    ///
    /// # Arguments
    ///
    /// * `shocks` - Finite multiples of the leading components' standard deviations.
    ///
    /// # Errors
    ///
    /// Rejects excess or nonfinite shocks, nonzero shocks on unresolved
    /// components, and unrepresentable tenor changes.
    pub fn scenario(&self, shocks: &[f64]) -> finstack_quant_core::Result<Vec<f64>> {
        self.project_shocks(None, shocks)
    }

    fn project_shocks(
        &self,
        base: Option<&[f64]>,
        shocks: &[f64],
    ) -> finstack_quant_core::Result<Vec<f64>> {
        use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
        if shocks.len() > self.num_components() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Shocks length {} exceeds number of components {}",
                shocks.len(),
                self.num_components()
            )));
        }
        if shocks.iter().any(|s| !s.is_finite()) {
            return Err(finstack_quant_core::Error::Validation(
                "PCA scenario shocks must be finite".into(),
            ));
        }
        if shocks
            .iter()
            .skip(self.spectrum.resolved)
            .any(|&s| s != 0.0)
        {
            return Err(Error::Validation(
                "PCA scenario requires numerically resolved components".into(),
            ));
        }

        let mut result = vec![0.0; self.tenors.len()];
        for (k, &shock) in shocks.iter().enumerate() {
            let sigma = self.eigenvalues()[k].sqrt();
            let size = shock * sigma;
            for (i, value) in result.iter_mut().enumerate() {
                *value += size * self.loadings[(i, k)];
            }
        }
        for (i, value) in result.iter_mut().enumerate() {
            let initial = base.map_or(0.0, |yields| yields[i]);
            if !value.is_finite() || !(*value + initial).is_finite() {
                // A large component can still have a finite loading-weighted
                // contribution. Round the complete tenor once on this path.
                let mut exact = rational(initial)?;
                for (k, &shock) in shocks.iter().enumerate() {
                    exact += rational(shock)?
                        * rational(self.eigenvalues()[k].sqrt())?
                        * rational(self.loadings[(i, k)])?;
                }
                *value = rational_to_f64(&exact).map_err(|_| {
                    finstack_quant_core::Error::Internal(
                        "PCA scenario outside numerical range".into(),
                    )
                })?;
            } else {
                *value += initial;
            }
        }
        Ok(result)
    }

    /// Reconstruct yield changes from a truncated set of K components.
    ///
    /// # Errors
    /// - num_components == 0 or exceeds available components
    pub fn reconstruct(&self, num_components: usize) -> finstack_quant_core::Result<DMatrix<f64>> {
        if num_components == 0 || num_components > self.num_components() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "num_components must be in [1, {}], got {num_components}",
                self.num_components()
            )));
        }

        let m = self.scores.nrows();
        let n = self.tenors.len();

        let mut result = DMatrix::zeros(m, n);
        for i in 0..m {
            for j in 0..n {
                let centered_val = neumaier_sum(
                    (0..num_components).map(|k| self.scores[(i, k)] * self.loadings[(j, k)]),
                )?;
                result[(i, j)] = TwoPartCenter {
                    origin: self.mean_origin[j],
                    offset: self.mean_offset[j],
                }
                .reconstruct_value(centered_val)?;
            }
        }

        Ok(result)
    }

    /// Apply a scenario shock to a base yield curve, producing shifted yields.
    ///
    /// # Arguments
    ///
    /// * `base_yields` - Finite decimal yields in tenor order, one per fitted tenor.
    /// * `shocks` - Finite multiples of the leading components' standard deviations.
    ///
    /// # Errors
    ///
    /// Rejects invalid dimensions, nonfinite inputs, nonzero shocks on
    /// unresolved components or unrepresentable shifted yields.
    pub fn apply_scenario(
        &self,
        base_yields: &[f64],
        shocks: &[f64],
    ) -> finstack_quant_core::Result<Vec<f64>> {
        let n = self.tenors.len();
        if base_yields.len() != n {
            return Err(finstack_quant_core::Error::Validation(format!(
                "base_yields length {} does not match number of tenors {n}",
                base_yields.len()
            )));
        }
        if base_yields.iter().any(|y| !y.is_finite()) {
            return Err(finstack_quant_core::Error::Validation(
                "base_yields must be finite".into(),
            ));
        }

        self.project_shocks(Some(base_yields), shocks)
    }

    /// Tenor grid.
    #[must_use]
    pub fn tenors(&self) -> &[f64] {
        &self.tenors
    }

    /// Mean yield change vector (length N).
    #[must_use]
    pub fn mean_change(&self) -> &DVector<f64> {
        &self.mean_change
    }

    /// Shifted centering origin vector (length N).
    #[must_use]
    pub fn mean_origin(&self) -> &DVector<f64> {
        &self.mean_origin
    }

    /// Centered offset vector relative to `mean_origin` (length N).
    #[must_use]
    pub fn mean_offset(&self) -> &DVector<f64> {
        &self.mean_offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nalgebra::DMatrix;

    use super::super::{fixture_rows, panel_inputs};

    // A fixed ten-tenor panel with level, slope and curvature shocks.
    // Controls use NumPy SVD of centered first differences with sample
    // variance. Orient each axis by its largest absolute loading.
    fn three_factor_panel(count: usize) -> YieldPanel {
        let mut rows = panel_inputs(include_str!("fixtures/three_factor.csv"));
        assert_eq!(rows.len(), 100);
        rows.truncate(count);
        YieldPanel::from_rows(standard_tenors(), rows, None).unwrap()
    }

    fn standard_tenors() -> Vec<f64> {
        vec![0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0]
    }

    #[test]
    fn pca_fit_basic() {
        let tenors = standard_tenors();
        let panel = three_factor_panel(52);
        let pca = YieldPca::fit(&panel).unwrap();

        assert_eq!(pca.num_components(), tenors.len());
        assert_eq!(pca.tenors().len(), tenors.len());
        assert_eq!(pca.eigenvalues().len(), tenors.len());

        for i in 1..pca.eigenvalues().len() {
            assert!(
                pca.eigenvalues()[i] <= pca.eigenvalues()[i - 1] + 1e-15,
                "Eigenvalues not descending at index {i}"
            );
        }

        let eigenvalues = [
            0.005_189_901_999_247_883,
            0.001_179_505_541_297_491_2,
            0.001_043_411_999_111_857_4,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ];
        let shares = [
            0.700_125_231_901_688,
            0.159_116_991_178_235_47,
            0.140_757_776_920_076_6,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ];
        for (actual, expected) in pca.eigenvalues().iter().zip(eigenvalues) {
            assert!((actual - expected).abs() < 1e-14);
        }
        for (actual, expected) in pca.variance_explained().iter().zip(shares) {
            assert!((actual - expected).abs() < 1e-12);
        }
        assert!((pca.cumulative_variance()[9] - 1.0).abs() < 1e-12);

        for i in 1..pca.cumulative_variance().len() {
            assert!(pca.cumulative_variance()[i] >= pca.cumulative_variance()[i - 1] - 1e-15);
        }

        let rows = finstack_quant_core::math::linalg::rows_of(&panel.yield_changes());
        let from_changes = YieldPca::fit_yield_changes(rows, tenors).unwrap();
        assert_eq!(pca.eigenvalues().len(), from_changes.eigenvalues().len());
        for (a, b) in pca.eigenvalues().iter().zip(from_changes.eigenvalues()) {
            assert!(
                (a - b).abs() < 1e-14,
                "eigenvalue from panel {a} differs from change fit {b}"
            );
        }
    }

    fn pinned_changes() -> Vec<Vec<f64>> {
        fixture_rows::<4>(include_str!("fixtures/pca_changes.csv"))
            .into_iter()
            .map(Vec::from)
            .collect()
    }

    fn assert_close(actual: f64, expected: f64) {
        let scale = expected.abs().max(1e-300);
        assert!(
            ((actual - expected) / scale).abs() < 1e-12,
            "{actual:e} vs pinned {expected:e}"
        );
    }

    /// Compare all four axes with an independent NumPy decomposition.
    /// Relative tolerance covers the different binary64 SVD algorithms.
    #[test]
    fn fit_yield_changes_reproduces_the_level_round_trip_results() {
        let pca = YieldPca::fit_yield_changes(pinned_changes(), vec![1.0, 2.0, 3.0, 4.0]).unwrap();
        let eigenvalues = [
            1.0559819246069184e-06,
            8.442745805936776e-07,
            6.267413491204976e-07,
            4.689810988750561e-07,
        ];
        let variance_explained = [
            0.352_466_402_836_502_93,
            0.281_802_573_977_695_8,
            0.209_194_176_231_405_65,
            0.156_536_846_954_395_63,
        ];
        let mean_change = [
            6.849969446589403e-06,
            -0.000_148_226_559_576_793_86,
            -0.000_191_818_316_356_509_52,
            -0.000_345_537_008_260_742_06,
        ];
        let loadings = [
            vec![
                0.920_613_083_966_184_1,
                -0.017_510_200_302_497_197,
                -0.180_631_507_600_684_25,
                -0.345_741_523_363_251,
            ],
            vec![
                0.272_410_533_144_398_2,
                0.622_975_960_504_847_3,
                -0.069_277_238_521_564_23,
                0.729_995_971_418_934_8,
            ],
            vec![
                -0.279_653_700_974_485_7,
                0.563_934_820_718_808_6,
                -0.641_936_598_366_570_2,
                -0.437_822_714_337_293_1,
            ],
            vec![
                0.007_606_483_650_721_672,
                0.541_822_723_313_885_4,
                0.741_950_353_030_637_2,
                -0.394_816_351_668_607_07,
            ],
        ];
        let scores = [
            vec![
                0.001_005_625_724_220_891_8,
                0.001_722_541_131_161_228_5,
                -0.000_601_759_115_545_179_4,
                -4.041843253673914e-05,
            ],
            vec![
                0.001_611_474_605_838_695,
                -0.000_751_987_435_289_682_2,
                -0.000_301_887_626_864_927_73,
                0.000_714_670_684_583_499_7,
            ],
            vec![
                0.000_860_064_349_712_994_9,
                -0.000_503_842_595_025_054_6,
                0.000_521_938_811_450_272_1,
                -0.001_125_588_568_479_333_1,
            ],
            vec![
                2.749809459514426e-05,
                -0.000_732_162_110_987_847_8,
                -0.000_968_801_364_778_791_5,
                -0.000_708_405_603_501_021_8,
            ],
            vec![
                2.783941041584072e-05,
                0.000_459_089_568_799_232,
                0.001_692_421_176_779_543_6,
                0.000_177_014_470_043_635_39,
            ],
            vec![
                -0.000_856_632_214_834_319_5,
                0.000_188_523_712_641_432_26,
                -0.000_577_623_213_914_910_5,
                0.000_881_902_762_078_443_7,
            ],
            vec![
                -0.001_584_718_734_495_706_2,
                0.000_659_300_942_806_889_5,
                -0.000_214_717_924_845_016_17,
                -0.000_626_988_228_865_901_8,
            ],
            vec![
                -0.000_904_756_841_123_926_4,
                -0.001_298_015_309_211_864_7,
                0.000_179_392_412_342_255_13,
                0.000_321_384_904_970_992_7,
            ],
            vec![
                -0.000_186_394_394_329_614_36,
                0.000_256_552_095_105_666_8,
                0.000_271_036_845_376_754_87,
                0.000_406_428_011_706_424_6,
            ],
        ];
        assert_eq!(pca.tenors(), [1.0, 2.0, 3.0, 4.0]);
        for (actual, expected) in pca.eigenvalues().iter().zip(eigenvalues) {
            assert_close(*actual, expected);
        }
        for (actual, expected) in pca.variance_explained().iter().zip(variance_explained) {
            assert_close(*actual, expected);
        }
        for (actual, expected) in pca.mean_change().iter().zip(mean_change) {
            assert_close(*actual, expected);
        }
        for (actual_row, expected_row) in finstack_quant_core::math::linalg::rows_of(pca.loadings())
            .iter()
            .zip(&loadings)
        {
            for (actual, expected) in actual_row.iter().zip(expected_row) {
                assert_close(*actual, *expected);
            }
        }
        for (actual_row, expected_row) in finstack_quant_core::math::linalg::rows_of(pca.scores())
            .iter()
            .zip(&scores)
        {
            for (actual, expected) in actual_row.iter().zip(expected_row) {
                assert_close(*actual, *expected);
            }
        }
    }

    #[test]
    fn fit_yield_changes_rejects_non_finite_and_too_short_input() {
        let mut changes = pinned_changes();
        changes[2][1] = f64::NAN;
        let err = YieldPca::fit_yield_changes(changes, vec![1.0, 2.0, 3.0, 4.0])
            .expect_err("NaN change must be rejected");
        assert!(err.to_string().contains("row 2, col 1"), "{err}");
        assert!(YieldPca::fit_yield_changes(vec![vec![0.001, 0.002]], vec![1.0, 2.0]).is_err());
        assert!(YieldPca::fit_yield_changes(vec![vec![0.001], vec![0.002]], vec![1.0]).is_err());
        assert!(YieldPca::fit_yield_changes(Vec::new(), vec![1.0, 2.0]).is_err());
        assert!(
            YieldPca::fit_yield_changes(
                vec![vec![0.001, 0.002], vec![0.002, 0.001]],
                vec![2.0, 1.0],
            )
            .is_err()
        );
    }

    #[test]
    fn pca_three_factor_explains_most_variance() {
        // Scalar and vectorized accumulation of the same ten-tenor panel.
        // Their inputs differ by up to 1.6e-16. NumPy SVD of the 99 centered
        // first differences gives the same three non-null components within
        // roundoff. Check raw changes at the start, middle and end too.
        let vectorized = panel_inputs(include_str!("fixtures/three_factor_vectorized.csv"));
        assert_eq!(vectorized.len(), 100);
        for panel in [
            three_factor_panel(100),
            YieldPanel::from_rows(standard_tenors(), vectorized, None).unwrap(),
        ] {
            let pca = YieldPca::fit(&panel).unwrap();
            let eigenvalues = [
                0.0051036557718580405,
                0.0011630084282525945,
                0.0010293984239600137,
            ];
            let shares = [0.6995082189975212, 0.15940219926507762, 0.14108958173740122];
            for (actual, expected) in pca.eigenvalues().iter().zip(eigenvalues) {
                assert!((actual - expected).abs() < 1e-14);
            }
            for (actual, expected) in pca.variance_explained().iter().zip(shares) {
                assert!((actual - expected).abs() < 1e-12);
            }
            assert!((pca.cumulative_variance()[2] - 1.0).abs() < 1e-12);
            assert_eq!(pca.components_for_threshold(0.99).unwrap(), 3);
            let reconstructed = pca.reconstruct(3).unwrap();
            for (row, column, expected) in [
                (0, 0, 0.01799202998335446),
                (49, 4, -0.02483466996363283),
                (98, 9, -0.01717009883192005),
            ] {
                assert!((reconstructed[(row, column)] - expected).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn threshold_uses_unrounded_component_mass_and_validates_the_fraction() {
        let pca = YieldPca::fit_yield_changes(
            vec![
                vec![-1.0, 0.0],
                vec![1.0, 0.0],
                vec![0.0, -1e-9],
                vec![0.0, 1e-9],
            ],
            vec![1.0, 5.0],
        )
        .unwrap();
        for q in [-1.0, 1.0_f64.next_up(), f64::NAN, f64::INFINITY] {
            assert!(pca.components_for_threshold(q).is_err());
        }
        assert_eq!(pca.components_for_threshold(0.0).unwrap(), 0);
        assert_eq!(pca.components_for_threshold(0.99).unwrap(), 1);
        assert_eq!(pca.cumulative_variance()[0], 1.0);
        assert_eq!(pca.components_for_threshold(1.0).unwrap(), 2);
    }

    #[test]
    fn pca_reconstruction_fidelity() {
        let panel = three_factor_panel(50);
        let pca = YieldPca::fit(&panel).unwrap();

        let changes = panel.yield_changes();
        let expected = fixture_rows::<10>(include_str!("fixtures/three_factor_changes.csv"));
        assert_eq!(expected.len(), 49);
        let reconstructed = pca.reconstruct(pca.num_components()).unwrap();

        let m = changes.nrows();
        let n = changes.ncols();
        for i in 0..m {
            for j in 0..n {
                assert!((changes[(i, j)] - expected[i][j]).abs() < 1e-14);
                assert!(
                    (expected[i][j] - reconstructed[(i, j)]).abs() < 1e-12,
                    "Reconstruction error at ({i}, {j}): original={}, reconstructed={}",
                    changes[(i, j)],
                    reconstructed[(i, j)]
                );
            }
        }
    }

    #[test]
    fn pca_scenario_round_trip() {
        let tenors = standard_tenors();
        let panel = three_factor_panel(50);
        let pca = YieldPca::fit(&panel).unwrap();

        // Exactly three resolved directions. Compare the full tenor vectors
        // so an incorrect sign or rotation cannot hide in a norm.
        let expected = [
            [
                0.025_087_531_863_661_253,
                0.023_506_253_015_576_965,
                0.022_319_618_561_632_67,
                0.021_527_628_501_828_405,
                0.021_130_282_836_164_166,
                0.021_127_581_564_639_94,
                0.021_519_524_687_255_73,
                0.022_306_112_204_011_533,
                0.023_487_344_114_907_358,
                0.025_063_220_419_943_21,
            ],
            [
                0.016_837_707_956_980_8,
                0.005_018_627_408_589_994,
                -0.003_828_255_295_160_275,
                -0.009_702_940_154_270_007,
                -0.012_605_427_168_739_226,
                -0.012_535_716_338_567_909,
                -0.009_493_807_663_756_073,
                -0.003_479_701_144_303_705_7,
                0.005_506_603_219_789_191,
                0.017_465_105_428_522_63,
            ],
            [
                0.016_319_665_338_553_67,
                0.012_551_170_541_042_293,
                0.008_834_605_207_414_055,
                0.005_169_969_337_668_945,
                0.001_557_262_931_806_981_2,
                -0.002_003_514_010_171_849_5,
                -0.005_512_361_488_267_54,
                -0.008_969_279_502_480_087,
                -0.012_374_268_052_809_504,
                -0.015_727_327_139_255_794,
            ],
        ];
        assert_eq!(pca.num_components(), 10);
        for (component, values) in expected.into_iter().enumerate() {
            let mut shocks = vec![0.0; 10];
            shocks[component] = 1.0;
            let delta = pca.scenario(&shocks).unwrap();
            assert_eq!(delta.len(), values.len());
            for (actual, target) in delta.iter().zip(values) {
                assert!(
                    (actual - target).abs() < 1e-12,
                    "component {component}, {actual} vs {target}"
                );
            }
        }
        for component in 3..10 {
            let mut shocks = vec![0.0; 10];
            shocks[component] = 1.0;
            assert!(pca.scenario(&shocks).is_err());
        }

        assert!(pca.loading(tenors.len()).is_err());
        for left in 0..pca.num_components() {
            let left_loading = pca.loading(left).unwrap();
            assert_eq!(left_loading.len(), tenors.len());
            for right in 0..pca.num_components() {
                let right_loading = pca.loading(right).unwrap();
                let expected = if left == right { 1.0 } else { 0.0 };
                let dot = left_loading.dot(&right_loading);
                assert!(
                    (dot - expected).abs() <= 1e-10,
                    "loading dot product ({left}, {right}) was {dot}, expected {expected}"
                );
            }
        }
    }

    #[test]
    fn pca_apply_scenario() {
        let panel = three_factor_panel(50);
        let pca = YieldPca::fit(&panel).unwrap();

        let base = [
            0.030_5, 0.031, 0.032, 0.034, 0.036, 0.04, 0.044, 0.05, 0.07, 0.09,
        ];
        let shocked = pca.apply_scenario(&base, &[2.0, -1.0]).unwrap();
        let expected = [
            0.063_837_355_770_341_7,
            0.072_993_878_622_563_93,
            0.080_467_492_418_425_62,
            0.086_758_197_157_926_82,
            0.090_865_992_841_067_56,
            0.094_790_879_467_847_78,
            0.096_532_857_038_267_53,
            0.098_091_925_552_326_76,
            0.111_468_085_010_025_53,
            0.122_661_335_411_363_79,
        ];
        assert_eq!(shocked.len(), expected.len());
        for (value, target) in shocked.iter().zip(expected) {
            assert!((value - target).abs() < 1e-12);
        }
    }

    #[test]
    fn pca_too_few_observations() {
        let data = DMatrix::from_row_slice(2, 3, &[0.01, 0.02, 0.03, 0.02, 0.03, 0.04]);
        let panel = YieldPanel::new(data, vec![1.0, 2.0, 3.0], None).unwrap();
        assert!(YieldPca::fit(&panel).is_err());
    }

    #[test]
    fn pca_too_few_tenors() {
        let data = DMatrix::from_row_slice(5, 1, &[0.01, 0.02, 0.03, 0.04, 0.05]);
        let panel = YieldPanel::new(data, vec![1.0], None).expect("one-tenor panel");
        assert!(YieldPca::fit(&panel).is_err());
    }

    #[test]
    fn pca_scenario_too_many_shocks() {
        let tenors = vec![1.0, 2.0, 5.0];
        let panel = YieldPanel::from_rows(
            tenors,
            vec![
                vec![0.03, 0.032, 0.034],
                vec![
                    0.031_644_217_687_237_686,
                    0.033_985_449_729_988_46,
                    0.035_863_209_366_648_87,
                ],
                vec![
                    0.032_985_449_729_988_46,
                    0.034_334_988_150_155_905,
                    0.035_128_424_227_586_41,
                ],
                vec![
                    0.033_863_209_366_648_876,
                    0.034_128_424_227_586_41,
                    0.037_016_813_900_484_35,
                ],
                vec![
                    0.034_334_988_150_155_905,
                    0.035_368_733_362_127_674,
                    0.038_854_598_908_088_29,
                ],
                vec![
                    0.034_649_216_772_310_38,
                    0.037_656_986_598_718_786,
                    0.038_120_304_240_028_33,
                ],
                vec![
                    0.035_128_424_227_586_41,
                    0.038_854_598_908_088_28,
                    0.040_033_623_047_221_134,
                ],
                vec![
                    0.036_017_547_387_375_67,
                    0.038_633_520_870_748_07,
                    0.041_845_746_831_142_93,
                ],
                vec![
                    0.037_368_733_362_127_676,
                    0.039_020_822_270_848_68,
                    0.041_112_432_966_418_5,
                ],
                vec![
                    0.039_016_813_900_484_35,
                    0.041_033_623_047_221_135,
                    0.043_050_422_687_806_81,
                ],
            ],
            None,
        )
        .unwrap();
        let pca = YieldPca::fit(&panel).unwrap();

        // More shocks than components should error
        assert!(pca.scenario(&[1.0, 2.0, 3.0, 4.0]).is_err());
        assert!(pca.reconstruct(0).is_err());
        assert!(pca.reconstruct(pca.num_components() + 1).is_err());
    }
}
