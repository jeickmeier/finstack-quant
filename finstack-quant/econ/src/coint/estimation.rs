//! Phillips–Hansen FMOLS, Park CCR and Stock–Watson DOLS.
//!
//! The levels relation and its short-run correction have separate coefficient vectors.
//! Retained row indices identify the original response periods after removing rows without
//! the required changes.

use super::common::*;
use crate::{AdfRegression, HacKernel};
use finstack_quant_core::{
    Result,
    math::{linalg::rows_of, summation::neumaier_sum},
};
use nalgebra::DVector;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Long-run slope estimator for integrated regressors.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CointEstimator {
    /// Fully modified least squares with an explicit one-sided bias correction.
    Fmols,
    /// Canonical transformation of both the response and level regressors.
    Ccr,
    /// Dynamic least squares with the current, lagged and leading regressor changes.
    Dols,
}

/// Time-series levels regression with an explicit treatment of endogeneity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CointegratingSpec {
    /// Consecutive response and regressor levels in original units. Start at the first common
    /// date and exclude deterministic columns.
    pub data: CointData,
    /// Correction or augmented design used in the final regression.
    pub method: CointEstimator,
    /// Deterministic part of the levels equation. Choose no extra columns, an intercept, or an
    /// intercept plus a trend starting at one on the first supplied date.
    pub regression: AdfRegression,
    /// Number of lagged regressor differences in DOLS. Zero otherwise.
    pub lags: usize,
    /// Number of future regressor differences in DOLS. Each lead removes one row from the end
    /// of the estimation sample. Set to zero for other methods.
    pub leads: usize,
    /// Lag window in periods, strictly below the retained sample size.
    pub bandwidth: usize,
    /// Long-run covariance kernel. Bandwidth zero uses lag zero alone.
    pub kernel: HacKernel,
}

/// Long-run relation and the actual observations used to estimate it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CointegratingFit {
    /// Estimator applied after aligning the sample.
    pub method: CointEstimator,
    /// Number of original response levels used in the final fit, after trimming for differences
    /// and any DOLS lags or leads.
    pub n_obs: usize,
    /// Original zero-based time indices retained for the final regression.
    pub rows: Vec<usize>,
    /// Intercept and one-based time slope when present.
    pub deterministic: Vec<f64>,
    /// Coefficients on original level regressors in input order.
    pub slopes: Vec<f64>,
    /// DOLS difference coefficients from furthest lag through current change to furthest lead,
    /// in regressor order within each block. Empty for FMOLS and CCR.
    pub dynamics: Vec<f64>,
    /// Response less deterministic and levels components in original units.
    pub residuals: Vec<f64>,
    /// Asymptotic covariance matrix of slopes, indexed by original regressor.
    pub covariance: Vec<Vec<f64>>,
    /// Long-run variance conditional on regressor innovations or of DOLS residuals.
    pub variance: f64,
    /// Symmetric long-run covariance on pilot error then regressor innovations, or DOLS error alone.
    pub long_run: Vec<Vec<f64>>,
    /// One-sided covariance including lag zero, current by past innovation. Empty for DOLS.
    pub one_sided: Vec<Vec<f64>>,
    /// Per-observation FMOLS score correction in regressor order. Empty otherwise.
    pub correction: Vec<f64>,
}

/// Fit a cointegrating relationship among ordered I(1) series.
///
/// FMOLS and CCR estimate the pilot relationship on all levels, then
/// estimate the joint covariance of its residuals and regressor changes
/// from period two. DOLS includes every difference from lag to lead.
/// The reported level residual omits the short-run DOLS terms.
///
/// # Arguments
///
/// * `spec` - [`crate::CointegratingSpec`] pairs one integrated response with a rectangular
///   matrix of integrated regressors, oldest row first. Choose the deterministic terms
///   separately. For DOLS, allow for the first difference and both ends lost to lags and
///   leads. Set both orders to zero for FMOLS and CCR. The kernel and bandwidth in
///   observation periods control the long-run covariance estimate.
///
/// # Returns
///
/// Long-run slopes and covariance in input-column order, deterministic coefficients and
/// level residuals aligned to `rows`. The difference coefficients and correction matrices
/// depend on the chosen estimator. DOLS leads require future changes and therefore trim the
/// end of the sample.
///
/// # Errors
///
/// Rejects rank loss, nonpositive conditional variance, nonfinite values,
/// incompatible settings and short or excessive designs.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{
///     AdfRegression, CointData, CointEstimator, CointegratingSpec, HacKernel, cointegrating_regression,
/// };
///
/// let fit = cointegrating_regression(&CointegratingSpec {
///     data: CointData {
///         y: vec![20., 21., 19., 23., 24., 22., 27., 29., 26., 30., 33., 32.],
///         x: [10., 11., 9., 12., 13., 11., 14., 15., 13., 16., 18., 17.]
///             .into_iter().map(|v| vec![v]).collect(),
///     },
///     method: CointEstimator::Dols, regression: AdfRegression::Constant,
///     lags: 1, leads: 1, bandwidth: 1, kernel: HacKernel::Bartlett,
/// })?;
/// assert_eq!(fit.rows, (2..11).collect::<Vec<_>>());
/// assert_eq!(fit.dynamics.len(), 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Phillips and Hansen (1990). [Statistical Inference in Instrumental Variables Regression
///   with I(1) Processes](https://doi.org/10.2307/2297545). Fully modified estimation.
/// * Park (1992). [Canonical Cointegrating Regressions](https://doi.org/10.2307/2951679).
///   Canonical transformation.
/// * Stock and Watson (1993). [A Simple Estimator of Cointegrating Vectors in Higher Order
///   Integrated Systems](https://doi.org/10.2307/2951763). Lead and lag augmentation.
pub fn cointegrating_regression(spec: &CointegratingSpec) -> Result<CointegratingFit> {
    let (n, k) = spec.data.validate()?;
    let width = estimation_width(
        k,
        spec.method,
        spec.lags,
        spec.leads,
        powers(spec.regression),
    )?;
    budget(n, width, spec.bandwidth, spec.kernel, 1, None, 1)?;
    estimate(
        &spec.data,
        spec.method,
        powers(spec.regression),
        spec.lags,
        spec.leads,
        spec.bandwidth,
        spec.kernel,
    )
}

pub(super) fn estimation_width(
    k: usize,
    method: CointEstimator,
    lags: usize,
    leads: usize,
    d: usize,
) -> Result<usize> {
    if method != CointEstimator::Dols && (lags > 0 || leads > 0) {
        return Err(invalid("leads and lags only apply to DOLS"));
    }
    let blocks = if method == CointEstimator::Dols {
        2usize.saturating_add(lags).saturating_add(leads)
    } else {
        1
    };
    Ok(d.saturating_add(k.saturating_mul(blocks)).max(k + 1))
}

pub(super) struct Corrected {
    pub design: Mat,
    pub response: DVector<f64>,
    pub adjustment: DVector<f64>,
    pub coefficients: DVector<f64>,
    pub gram: Mat,
    pub variance: f64,
    omega: Mat,
    lambda: Mat,
}

/// Return the symmetric long-run, contemporaneous and one-sided covariance
/// matrices in that order. The last includes lag zero and places current
/// innovations on rows and past innovations on columns.
pub(super) fn long_run_terms(eta: &Mat, bw: usize, kernel: HacKernel) -> Result<(Mat, Mat, Mat)> {
    let n = eta.nrows();
    let omega = hac(eta, bw, kernel)?;
    let sigma = eta.transpose() * eta / n as f64;
    let mut lambda = sigma.clone();
    for h in 1..=kernel.support(bw, n) {
        let weight = kernel.weight(h as f64 / (bw + 1) as f64);
        lambda += eta.rows(h, n - h).transpose() * eta.rows(0, n - h) * (weight / n as f64);
    }
    crate::check_finite(lambda.iter())?;
    Ok((omega, sigma, lambda))
}

/// Project the first innovation onto the remaining innovations and require
/// positive residual variance before studentizing the fitted relation.
pub(super) fn conditional(omega: &Mat) -> Result<(DVector<f64>, f64)> {
    let k = omega.nrows() - 1;
    let weights = inverse(&omega.view((1, 1), (k, k)).into_owned())? * omega.column(0).rows(1, k);
    let variance = positive(omega[(0, 0)] - weights.dot(&omega.column(0).rows(1, k)))?;
    Ok((weights, variance))
}

pub(super) fn corrected(
    data: &CointData,
    terms: usize,
    bw: usize,
    kernel: HacKernel,
    canonical: bool,
) -> Result<Corrected> {
    let z = levels(data, terms);
    let pilot = fit(&z, &data.y)?;
    check_spread(pilot.residuals(), &data.y, terms > 0)?;
    let n = data.y.len() - 1;
    let k = data.x[0].len();
    let mut eta = data.difference();
    if terms > 0 {
        centered(&mut eta)?
    }
    eta.column_mut(0).copy_from_slice(&pilot.residuals()[1..]);
    let (omega, sigma, lambda) = long_run_terms(&eta, bw, kernel)?;
    let (weights, variance) = conditional(&omega)?;
    let mut design = z.rows(1, n).into_owned();
    let mut response = DVector::from_column_slice(&data.y[1..]) - eta.columns(1, k) * &weights;
    let mut adjustment = DVector::zeros(terms + k);
    if canonical {
        let shift = eta * inverse(&sigma)? * lambda.columns(1, k);
        response -= &shift * DVector::from_column_slice(&pilot.coefficients()[terms..]);
        design
            .columns_mut(terms, k)
            .copy_from(&(z.view((1, terms), (n, k)) - shift));
    } else {
        for j in 1..=k {
            adjustment[terms + j - 1] = lambda[(0, j)] - weights.dot(&lambda.column(j).rows(1, k));
        }
    }
    let final_fit = fit(&design, response.as_slice())?;
    let gram = gram_inverse(&final_fit)?;
    let coefficients =
        DVector::from_column_slice(final_fit.coefficients()) - &gram * &adjustment * n as f64;
    crate::check_finite(coefficients.iter())?;
    Ok(Corrected {
        design,
        response,
        adjustment,
        coefficients,
        gram,
        variance,
        omega,
        lambda,
    })
}

pub(super) fn estimate(
    data: &CointData,
    method: CointEstimator,
    terms: usize,
    lags: usize,
    leads: usize,
    bw: usize,
    kernel: HacKernel,
) -> Result<CointegratingFit> {
    let n = data.y.len();
    let k = data.x[0].len();
    if lags.saturating_add(leads).saturating_add(1) >= n {
        return Err(invalid("insufficient rows for the change window"));
    }
    let rows: Vec<_> = (1 + lags..n - leads).collect();
    let (b, gram, variance, omega, one_sided, correction) = if method == CointEstimator::Dols {
        let z = levels(data, terms);
        let p = terms + k;
        let width = p + k * (lags + leads + 1);
        let augmented = Mat::from_fn(rows.len(), width, |i, j| {
            let t = rows[i];
            if j < p {
                return z[(t, j)];
            }
            let time = t - lags + (j - p) / k;
            let col = (j - p) % k;
            data.x[time][col] - data.x[time - 1][col]
        });
        let outcome = &data.y[1 + lags..n - leads];
        let ls = fit(&augmented, outcome)?;
        check_spread(ls.residuals(), outcome, terms > 0)?;
        let v = variance(ls.residuals(), bw, kernel)?;
        (
            ls.coefficients().to_vec(),
            gram_inverse(&ls)?,
            v,
            vec![vec![v]],
            vec![],
            vec![],
        )
    } else {
        let fit = corrected(data, terms, bw, kernel, method == CointEstimator::Ccr)?;
        let correction = if method == CointEstimator::Fmols {
            fit.adjustment.as_slice()[terms..].to_vec()
        } else {
            vec![]
        };
        (
            fit.coefficients.as_slice().to_vec(),
            fit.gram,
            fit.variance,
            rows_of(&fit.omega),
            rows_of(&fit.lambda),
            correction,
        )
    };
    let cov = gram.view((terms, terms), (k, k)) * variance;
    crate::check_finite(cov.iter())?;
    let residuals = rows
        .iter()
        .map(|&t| {
            neumaier_sum(
                std::iter::once(data.y[t]).chain(
                    deterministic(t, terms)
                        .chain(data.x[t].iter().copied())
                        .zip(&b)
                        .map(|(x, b)| -x * b),
                ),
            )
        })
        .collect::<Result<_>>()?;
    Ok(CointegratingFit {
        method,
        n_obs: rows.len(),
        rows,
        deterministic: b[..terms].to_vec(),
        slopes: b[terms..terms + k].to_vec(),
        dynamics: b[terms + k..].to_vec(),
        residuals,
        covariance: rows_of(&cov),
        variance,
        long_run: omega,
        one_sided,
        correction,
    })
}
