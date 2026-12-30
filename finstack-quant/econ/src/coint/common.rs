//! Shared alignment, long-run correction and circular null resampling.
//!
//! A level observation and its regressor row share one time index. Innovation blocks keep
//! contemporaneous columns together to preserve cross-series dependence under the chosen
//! null.

use crate::{AdfRegression, HacKernel, series::correlogram::long_run};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{
            CholeskyError, cholesky_decomposition, cholesky_solve_many, covariance_to_correlation,
        },
        random::Pcg64Rng,
        stats::{LeastSquares, mean},
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) type Mat = DMatrix<f64>;
pub(super) fn invalid(msg: &str) -> Error {
    Error::Validation(msg.into())
}

/// A complete panel of integrated levels for one unit on a regular time grid.
/// Supply at least one regressor and more than `k + 2` dates for `k` regressors.
/// Lag, lead and trend terms may require additional rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CointData {
    /// Integrated response in level units, oldest observation first.
    pub y: Vec<f64>,
    /// One finite row per response level, with integrated regressors in a fixed column order.
    /// Deterministic terms are added by the estimator.
    pub x: Vec<Vec<f64>>,
}

/// Circular moving-block bootstrap of innovations under the null.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CointBootstrap {
    /// Seed used with PCG64 stream zero to reproduce circular block starting indices.
    pub seed: u32,
    /// Positive count of null replications. No failed draws are replaced.
    pub replications: usize,
    /// Positive number of consecutive innovations per circular block, less than the number of
    /// level differences. Blocks wrap around the end of the sample.
    pub block_length: usize,
}

impl CointData {
    pub(super) fn validate(&self) -> Result<(usize, usize)> {
        let n = self.y.len();
        let k = self.x.first().map_or(0, Vec::len);
        if k == 0
            || n <= k.saturating_add(2)
            || self.x.len() != n
            || self.x.iter().any(|row| row.len() != k)
        {
            return Err(invalid(
                "cointegration needs aligned complete levels, rectangular regressor rows and residual degrees of freedom",
            ));
        }
        crate::check_finite(self.y.iter().chain(self.x.iter().flatten()))?;
        Ok((n, k))
    }
    pub(super) fn levels(&self) -> Mat {
        Mat::from_fn(self.y.len(), 1 + self.x[0].len(), |i, j| {
            if j == 0 { self.y[i] } else { self.x[i][j - 1] }
        })
    }
    pub(super) fn difference(&self) -> Mat {
        let z = self.levels();
        z.rows(1, z.nrows() - 1) - z.rows(0, z.nrows() - 1)
    }
    // Preserve drift in expectation and anchor the reintegrated
    // differences at the original first observation.
    pub(super) fn resample(&self, index: &[usize]) -> Result<Self> {
        let mut y = vec![self.y[0]];
        let mut x = vec![self.x[0].clone()];
        for &s in index {
            let t = y.len() - 1;
            y.push(y[t] + (self.y[s + 1] - self.y[s]));
            x.push(
                x[t].iter()
                    .enumerate()
                    .map(|(j, v)| v + (self.x[s + 1][j] - self.x[s][j]))
                    .collect(),
            );
        }
        crate::check_finite(y.iter().chain(x.iter().flatten()))?;
        Ok(Self { y, x })
    }
}

pub(super) fn budget(
    n: usize,
    width: usize,
    bw: usize,
    kernel: HacKernel,
    series: usize,
    draws: Option<CointBootstrap>,
    search: usize,
) -> Result<()> {
    if width >= n || bw >= n - 1 {
        return Err(invalid(
            "insufficient cointegration sample for design or bandwidth",
        ));
    }
    if let Some(b) = draws
        && (b.replications == 0 || b.block_length == 0 || b.block_length >= n - 1)
    {
        return Err(invalid(
            "bootstrap needs positive replications and a block shorter than the changes series",
        ));
    }
    let rows = series.saturating_mul(n);
    crate::check_workspace(rows.saturating_mul(width).saturating_mul(32))?;
    crate::check_work(
        rows.saturating_mul(width)
            .saturating_mul(width)
            .saturating_mul(width.saturating_add(kernel.support(bw, n)))
            .saturating_mul(search)
            .saturating_mul(draws.map_or(1, |d| d.replications.saturating_add(1))),
        "cointegration",
    )
}

pub(super) fn draw(n: usize, boot: CointBootstrap, rng: &mut Pcg64Rng) -> Vec<usize> {
    let sampler = Pcg64Rng::index_sampler(n);
    let mut ix = Vec::with_capacity(n);
    while ix.len() < n {
        let start = sampler.sample(rng);
        ix.extend((0..boot.block_length.min(n - ix.len())).map(|j| (start + j) % n));
    }
    ix
}

pub(super) fn powers(r: AdfRegression) -> usize {
    match r {
        AdfRegression::None => 0,
        AdfRegression::Constant => 1,
        AdfRegression::Trend => 2,
    }
}

/// Construct powers of one-based time at the original zero-based row. A
/// trimmed regression retains the full sample's trend origin.
pub(super) fn deterministic(t: usize, count: usize) -> impl Iterator<Item = f64> {
    (0..count).scan(1., move |v, _| {
        let out = *v;
        *v *= (t + 1) as f64;
        Some(out)
    })
}

pub(super) fn levels(data: &CointData, terms: usize) -> Mat {
    let mut z = Mat::zeros(data.y.len(), terms + data.x[0].len());
    for (i, row) in data.x.iter().enumerate() {
        for (j, v) in deterministic(i, terms)
            .chain(row.iter().copied())
            .enumerate()
        {
            z[(i, j)] = v;
        }
    }
    z
}

pub(super) fn fit(x: &Mat, y: &[f64]) -> Result<LeastSquares> {
    if x.ncols() >= y.len() {
        return Err(invalid(
            "cointegration fit needs positive residual degrees of freedom",
        ));
    }
    LeastSquares::fit(x.transpose().as_slice(), x.ncols(), y, false, None)
        .map_err(|e| crate::map_core_numeric("cointegration regression", e))
}

pub(super) fn partial(x: &Mat, y: &[f64]) -> Result<Vec<f64>> {
    if x.ncols() == 0 {
        Ok(y.to_vec())
    } else {
        Ok(fit(x, y)?.residuals().to_vec())
    }
}

pub(super) fn gram_inverse(fit: &LeastSquares) -> Result<Mat> {
    let weights = Mat::from_row_slice(
        fit.coefficients().len(),
        fit.residuals().len(),
        &fit.coefficient_weights()?,
    );
    let inv = &weights * weights.transpose();
    crate::check_finite(inv.iter())?;
    Ok(inv)
}

pub(super) fn inverse(m: &Mat) -> Result<Mat> {
    let k = m.nrows();
    let scales = m.diagonal().map(f64::sqrt);
    if scales.iter().any(|s| !s.is_finite() || *s <= 0.) {
        return Err(invalid("nonpositive cointegration covariance"));
    }
    // A symmetric matrix has the same row-major and column-major storage.
    // Standardize each pair once so opposite division orders cannot split it.
    let scaled = covariance_to_correlation(m.as_slice(), k)?
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| invalid("nonpositive cointegration covariance"))?;
    let l = cholesky_decomposition(&scaled, k).map_err(|err| match err {
        CholeskyError::NotPositiveDefinite { .. } => invalid("singular cointegration covariance"),
        _ => err.into(),
    })?;
    let inv = cholesky_solve_many(&l, k, Mat::identity(k, k).as_slice())?;
    // The precision matrix is itself a covariance input for pooled estimates.
    // Recover each unique pair from one solved column in the original units.
    let mut result = Mat::zeros(k, k);
    for i in 0..k {
        for j in 0..=i {
            let value = inv[i * k + j] / scales[i] / scales[j];
            result[(i, j)] = value;
            result[(j, i)] = value;
        }
    }
    crate::check_finite(result.iter())?;
    Ok(result)
}

pub(super) fn hac(m: &Mat, bw: usize, kernel: HacKernel) -> Result<Mat> {
    if bw >= m.nrows() {
        return Err(invalid(
            "bandwidth must be shorter than retained innovations",
        ));
    }
    let dates: Vec<_> = (0..m.nrows() as i64).collect();
    let cols = m.as_slice().chunks_exact(m.nrows()).collect::<Vec<_>>();
    let cov = long_run(&dates, &cols, bw, kernel, false)?;
    Ok(Mat::from_fn(cov.len(), cov.len(), |i, j| cov[i][j]))
}

pub(super) fn variance(u: &[f64], bw: usize, kernel: HacKernel) -> Result<f64> {
    positive(hac(&Mat::from_column_slice(u.len(), 1, u), bw, kernel)?[(0, 0)])
}

pub(super) fn positive(v: f64) -> Result<f64> {
    if v > 0. && v.is_finite() {
        Ok(v)
    } else {
        Err(invalid("nonpositive or unresolved cointegration variance"))
    }
}

pub(super) fn check_spread(errors: &[f64], y: &[f64], intercept: bool) -> Result<()> {
    if crate::regression::linear::negligible_residual(errors, y, intercept) {
        return Err(invalid(
            "cointegration requires a spread with resolvable variation",
        ));
    }
    Ok(())
}

pub(super) fn differences(x: &[f64]) -> Vec<f64> {
    x.windows(2).map(|v| v[1] - v[0]).collect()
}

pub(super) fn centered(x: &mut Mat) -> Result<()> {
    for mut col in x.column_iter_mut() {
        let center = mean(col.as_slice())?.ok_or_else(|| invalid("empty cointegration sample"))?;
        col.add_scalar_mut(-center);
    }
    Ok(())
}
