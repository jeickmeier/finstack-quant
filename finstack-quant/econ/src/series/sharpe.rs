//! Paired Sharpe ratio inference using the delta method and Bartlett HAC.
//!
//! Adapted from [Ledoit and Wolf (2008), §3.1](https://doi.org/10.1016/j.jempfin.2008.03.002).
//! Use sample standard deviations for reporting and the same unadjusted
//! long-run covariance convention as the Econ correlogram.

use super::correlogram::bartlett_hac;
use finstack_quant_core::{Error, Result, math::special_functions::norm_cdf};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Reporting frequency and paired inference settings for two excess return series.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SharpeSpec {
    /// Positive finite observations per year. Use one to report per-period ratios.
    pub periods_per_year: f64,
    /// Largest included Bartlett HAC lag, from zero through N − 1.
    /// Zero accounts only for contemporaneous dependence within a pair.
    pub bandwidth: usize,
    /// Two-sided confidence level strictly between zero and one, e.g. 0.95.
    pub level: f64,
}

/// Paired test of equal Sharpe ratios with a normal interval for their difference.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SharpeTest {
    /// Number of aligned periods used for both ratios and paired inference.
    pub n_obs: usize,
    /// Observations per year used for square-root annualization.
    pub periods_per_year: f64,
    /// Maximum included Bartlett lag in observation periods.
    pub bandwidth: usize,
    /// Two-sided confidence level for the difference.
    pub level: f64,
    /// A's mean excess return divided by sample standard deviation, scaled by the square root of periods per year.
    pub sharpe_a: f64,
    /// B's ratio on the same annualization scale and matched observations.
    pub sharpe_b: f64,
    /// Annualized Sharpe of A minus that of B.
    pub difference: f64,
    /// Paired HAC standard error in annualized Sharpe units.
    pub std_error: f64,
    /// Signed difference divided by its standard error.
    pub statistic: f64,
    /// Two-sided asymptotic normal probability under equal population Sharpe ratios.
    pub p_value: f64,
    /// Lower confidence bound for the annualized difference.
    pub lower: f64,
    /// Upper confidence bound for the annualized difference.
    pub upper: f64,
}

/// Test equality of two Sharpe ratios on the same consecutive periods.
///
/// Each ratio uses the arithmetic mean and sample standard deviation (N − 1).
/// The square-root frequency factor scales both estimates and the standard
/// error. It does not correct the reported ratios for serial correlation.
/// Bartlett HAC operates on the paired difference of the influence scores
/// with divisor N and no prewhitening or degrees-of-freedom adjustment.
/// Inference assumes a jointly stationary, weakly dependent pair with finite
/// fourth moments and can overreject in small samples. The delta-method
/// calculation follows Ledoit and Wolf (2008), §3.1.
///
/// # Arguments
///
/// * `a` - At least three consecutive finite decimal excess returns, oldest first,
///   with nonzero sample volatility. Subtract the matching cash return each period
///   before calling.
/// * `b` - Second strategy’s finite decimal excess returns on exactly the same dates
///   as `a`, also with nonzero sample volatility. Paired inference uses the first
///   strategy minus this one.
/// * `spec` - Choose a positive reporting frequency in [`crate::SharpeSpec`], using
///   one for per-period results or observations per year for annualized results. The
///   Bartlett bandwidth runs from zero through N − 1 lags. Supply an interval
///   coverage fraction strictly between zero and one.
///
/// # Returns
///
/// A [`crate::SharpeTest`] reporting both ratios and a signed A-minus-B
/// difference. The standard error and interval use the same reporting scale
/// as that difference. The p-value tests equality in either direction.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{SharpeSpec, sharpe_test};
///
/// let a = [0.01, -0.02, 0.03, 0.02, -0.01, 0.01];
/// let b = [0.02, 0.01, 0.01, -0.03, 0.02, 0.01];
/// let test = sharpe_test(&a, &b, &SharpeSpec {
///     periods_per_year: 12., bandwidth: 0, level: 0.95,
/// })?;
/// assert_eq!(test.n_obs, 6);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid samples or settings, constant returns, unresolved paired
/// variation, excessive lag work or workspace and unrepresentable results.
///
/// # References
///
/// - Ledoit and Wolf (2008),
///   [Robust performance hypothesis testing with the Sharpe ratio](https://doi.org/10.1016/j.jempfin.2008.03.002).
///   Section 3.1 describes the delta method. This implementation uses Bartlett HAC.
pub fn sharpe_test(a: &[f64], b: &[f64], spec: &SharpeSpec) -> Result<SharpeTest> {
    let n = a.len();
    if n < 3 || n != b.len() || a.iter().chain(b).any(|x| !x.is_finite()) {
        return Err(Error::Validation(
            "Sharpe test requires at least three matched finite excess returns".into(),
        ));
    }
    if !spec.periods_per_year.is_finite() || spec.periods_per_year <= 0.0 || spec.bandwidth >= n {
        return Err(Error::Validation(
            "Require positive finite periods_per_year and bandwidth below the sample size".into(),
        ));
    }
    let critical = crate::normal_critical(spec.level)?;
    let horizon = spec.bandwidth + 1;
    crate::check_work(n.saturating_mul(horizon), "Sharpe lag")?;
    // Scores, consecutive dates, HAC permutation and standardized data, lag products.
    crate::check_workspace(
        n.saturating_mul(5)
            .saturating_add(horizon.saturating_mul(5)),
    )?;
    let (ratio_a, mut scores) = influence(a)?;
    let (ratio_b, other) = influence(b)?;
    let mut scale = 1.0_f64;
    for (left, right) in scores.iter_mut().zip(other) {
        scale = scale.max(left.abs()).max(right.abs());
        *left -= right;
    }
    // Proportional returns can differ by a few ulps after standardization.
    if scores
        .iter()
        .all(|s| s.abs() <= 64.0 * f64::EPSILON * scale)
    {
        return Err(Error::Validation(
            "Paired Sharpe difference has no resolvable variation".into(),
        ));
    }
    let dates: Vec<_> = (0..n as i64).collect();
    let variance = bartlett_hac(&dates, horizon, &scores, None, true)?[0][0];
    let factor = spec.periods_per_year.sqrt() * ((n - 1) as f64 / n as f64).sqrt();
    let sharpe_a = factor * ratio_a;
    let sharpe_b = factor * ratio_b;
    let difference = factor * (ratio_a - ratio_b);
    let std_error = factor * (variance / n as f64).sqrt();
    let statistic = difference / std_error;
    let lower = difference - critical * std_error;
    let upper = difference + critical * std_error;
    if !sharpe_a.is_finite()
        || !sharpe_b.is_finite()
        || !statistic.is_finite()
        || !lower.is_finite()
        || !upper.is_finite()
        || std_error <= 0.0
    {
        return Err(Error::Computation(
            "Sharpe inference cannot be represented".into(),
        ));
    }
    Ok(SharpeTest {
        n_obs: n,
        periods_per_year: spec.periods_per_year,
        bandwidth: spec.bandwidth,
        level: spec.level,
        sharpe_a,
        sharpe_b,
        difference,
        std_error,
        statistic,
        p_value: 2.0 * norm_cdf(-statistic.abs())?,
        lower,
        upper,
    })
}

// Work in population-moment units. The reporting factor converts both the
// ratio and its influence to sample-SD units after differencing the scores.
fn influence(returns: &[f64]) -> Result<(f64, Vec<f64>)> {
    let (ratio, mut scores) = standardized_returns(returns)?;
    for value in &mut scores {
        *value = influence_score(*value, ratio);
    }
    Ok((ratio, scores))
}

pub(crate) fn influence_score(z: f64, ratio: f64) -> f64 {
    z - 0.5 * ratio * (z * z - 1.0)
}

// The paired and deflated tests use different ratios in the influence
// function, but both standardize each observation with population moments.
pub(crate) fn standardized_returns(returns: &[f64]) -> Result<(f64, Vec<f64>)> {
    if returns.is_empty() {
        return Err(Error::Validation("Empty return series".into()));
    }
    let cs = finstack_quant_core::math::stats::CenterScale::fit(returns)?;
    if cs.is_constant() {
        return Err(Error::Validation(
            "Sharpe test requires nonconstant returns".into(),
        ));
    }
    let ratio = cs
        .standardized_diff_from_reference(0.0, false)?
        .ok_or_else(|| Error::Validation("Sharpe test requires positive volatility".into()))?;
    let residuals = returns
        .iter()
        .map(|&r| {
            cs.standardize_population(r)?
                .ok_or_else(|| Error::Validation("Sharpe test requires positive volatility".into()))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((ratio, residuals))
}
