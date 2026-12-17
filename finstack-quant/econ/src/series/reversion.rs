//! Increment scaling and the decay of a fitted autoregressive shock.
//!
//! The [variance method](https://doi.org/10.3934/DSFE.2026004) uses
//! dispersion across horizons. The [AR(1) half-life](https://doi.org/10.1111/caje.12672)
//! measures decay of the absolute impulse response.

use crate::regression::linear::negligible_residual;
use finstack_quant_core::{
    Error, Result,
    math::{
        stable_positive_log_ratio,
        stats::{
            covariance,
            exact::{exact_pair, rational_to_f64},
            population_std, variance,
        },
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// Covariance can resolve cancellation with two exact binary-rational
// vectors. Reserve room for both operands and the regression buffers.
const SLOPE_WORKSPACE_PER_PAIR: usize = 64;

/// Scaling of the dispersion of overlapping increments across lag lengths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HurstFit {
    /// Number of levels in the input series.
    pub n_obs: usize,
    /// Largest lag in observation periods, included in the fit.
    pub max_lag: usize,
    /// Slope of log standard deviation on log lag, without clipping.
    pub exponent: f64,
    /// Population standard deviations in level units for lags one through
    /// `max_lag`. Lag h uses all n_obs − h overlapping differences.
    pub lag_std_dev: Vec<f64>,
}

/// Estimate the Hurst exponent from the variance scaling of a level series.
///
/// For each lag h, compute the population standard deviation of `y[t] − y[t−h]`.
/// Regress its logarithm on log(h) with an intercept and equal weight per lag.
/// Under fractional Brownian scaling, a slope below 0.5 suggests antipersistent
/// increments and a slope above 0.5 suggests persistent increments. Estimates
/// depend on the lag range and can fall outside (0, 1). Use [`crate::adf()`]
/// to test a unit root separately.
///
/// # Arguments
///
/// * `y` - At least four finite, equally spaced levels in chronological order,
///   such as a spread or log price. Resolve missing periods before fitting.
/// * `max_lag` - Largest lag in periods, from two through the number of levels
///   minus two. Every integer lag starting at one enters the regression.
///
/// # Errors
///
/// Rejects invalid lags, nonfinite levels, constant increments at any fitted
/// lag, unrepresentable differences or moments, excessive workspace and
/// workloads above one billion observation-lag visits.
pub fn hurst(y: &[f64], max_lag: usize) -> Result<HurstFit> {
    let n = y.len();
    if max_lag < 2 || max_lag > n.saturating_sub(2) {
        return Err(Error::Validation(
            "Hurst estimation requires 2 <= max_lag <= sample size - 2".into(),
        ));
    }
    crate::check_work(n.saturating_mul(max_lag), "Hurst lag")?;
    crate::check_workspace(n + SLOPE_WORKSPACE_PER_PAIR * max_lag)?;
    if y.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "Hurst estimation needs finite levels".into(),
        ));
    }
    let mut increments = Vec::with_capacity(n - 1);
    let mut lag_std_dev = Vec::with_capacity(max_lag);
    for lag in 1..=max_lag {
        increments.clear();
        increments.extend(y[lag..].iter().zip(y).map(|(end, start)| end - start));
        let sd = population_std(&increments)?.unwrap_or_default();
        if sd == 0.0 {
            return Err(Error::Validation(format!(
                "Hurst estimation requires variation in increments at lag {lag}"
            )));
        }
        lag_std_dev.push(sd);
    }
    let log_lags: Vec<_> = (1..=max_lag).map(|h| (h as f64).ln()).collect();
    // A common shift of the logged dispersions leaves the slope unchanged
    // and retains small differences when the level units are very large.
    let log_sd = lag_std_dev
        .iter()
        .map(|&sd| stable_positive_log_ratio(sd, lag_std_dev[0]))
        .collect::<Result<Vec<_>>>()?;
    Ok(HurstFit {
        n_obs: n,
        max_lag,
        exponent: slope(&log_lags, &log_sd)?,
        lag_std_dev,
    })
}

/// Ordinary least squares fit of `y[t] = intercept + phi × y[t−1] + innovation`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeanReversion {
    /// Number of adjacent transitions, one fewer than the number of levels.
    pub n_obs: usize,
    /// Dimensionless one-period persistence. Negative values imply oscillation.
    pub phi: f64,
    /// Fitted constant in the original level units.
    pub intercept: f64,
    /// Long-run mean in level units, absent unless |phi| < 1.
    pub equilibrium: Option<f64>,
    /// Periods for a shock's magnitude to halve, absent unless |phi| < 1.
    /// Zero denotes no persistence beyond the current observation.
    pub half_life: Option<f64>,
}

pub(crate) struct Ar1Series {
    pub(crate) fit: MeanReversion,
    pub(crate) scale: f64,
    pub(crate) shifted: Vec<f64>,
    pub(crate) residuals: Vec<f64>,
}

pub(crate) fn ar1_residuals(y: &[f64], phi: f64) -> Result<Vec<f64>> {
    let mut residuals: Vec<_> = y.windows(2).map(|w| (-phi).mul_add(w[0], w[1])).collect();
    let shift = neumaier_sum(residuals.iter().copied())? / residuals.len() as f64;
    for e in &mut residuals {
        *e -= shift;
    }
    if negligible_residual(&residuals, &y[1..], true) {
        return Err(Error::Validation(
            "AR(1) innovations have negligible variation".into(),
        ));
    }
    Ok(residuals)
}

pub(crate) fn ar1_fit(y: &[f64]) -> Result<Ar1Series> {
    if y.len() < 3 || y.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "Mean reversion requires at least three finite levels".into(),
        ));
    }
    crate::check_workspace(y.len().saturating_mul(SLOPE_WORKSPACE_PER_PAIR))?;
    let n_obs = y.len() - 1;
    let (scaled, scale) = crate::scaled_levels(y)?;
    let origin = scaled[0];
    let shifted: Vec<_> = scaled.into_iter().map(|v| v - origin).collect();
    let mut phi = slope(&shifted[..n_obs], &shifted[1..])?;
    if (phi.abs() - 1.0).abs() <= 16.0 * f64::EPSILON {
        // Rounding covariance and variance independently can put an exact
        // unit root just inside the stable region and invent a half-life.
        let pair = exact_pair(&y[..n_obs], &y[1..])?;
        phi = rational_to_f64(&(pair.sxy / pair.sxx))?;
    }

    // Center residuals in origin-shifted coordinates so separate rounded means
    // cannot erase small fluctuations around a large common level.
    let mut residuals: Vec<_> = shifted
        .windows(2)
        .map(|w| (-phi).mul_add(w[0], w[1]))
        .collect();
    let offset = neumaier_sum(residuals.iter().copied())? / residuals.len() as f64;
    for e in &mut residuals {
        *e -= offset;
    }
    let unscaled_intercept = (1.0 - phi).mul_add(origin, offset);
    let intercept = unscaled_intercept * scale;
    if !intercept.is_finite() || (intercept == 0.0 && unscaled_intercept != 0.0) {
        return Err(Error::Internal(
            "AR(1) intercept outside floating-point range".into(),
        ));
    }
    let (equilibrium, half_life) = if phi.abs() < 1.0 {
        let unscaled_center = offset / (1.0 - phi) + origin;
        let center = unscaled_center * scale;
        if !center.is_finite() || (center == 0.0 && unscaled_center != 0.0) {
            return Err(Error::Internal(
                "AR(1) equilibrium outside floating-point range".into(),
            ));
        }
        let periods = if phi == 0.0 {
            0.0
        } else {
            -std::f64::consts::LN_2 / phi.abs().ln()
        };
        (Some(center), Some(periods))
    } else {
        (None, None)
    };
    Ok(Ar1Series {
        fit: MeanReversion {
            n_obs,
            phi,
            intercept,
            equilibrium,
            half_life,
        },
        scale,
        shifted,
        residuals,
    })
}

/// Fit an AR(1) with an intercept and estimate the half-life of a shock.
///
/// With |phi| < 1 the equilibrium is intercept / (1 − phi) and the fitted
/// shock magnitude decays as |phi|^h after h periods. The half-life uses
/// continuous interpolation, including when the sign alternates. The fit
/// alone does not establish stationarity. Near a unit root both the mean
/// and the half-life are sensitive to small changes in the sample.
///
/// # Arguments
///
/// * `y` - At least three finite, equally spaced levels, oldest first, with
///   no missing periods. Daily inputs give a half-life in daily observations.
///
/// # Errors
///
/// Rejects short or nonfinite samples, constant lagged levels, excessive
/// workspace and results outside the finite floating-point range.
pub fn mean_reversion(y: &[f64]) -> Result<MeanReversion> {
    Ok(ar1_fit(y)?.fit)
}

// Both regressions have an intercept and can have just two observations.
// Only the slope is needed, so no residual degrees of freedom are required.
fn slope(x: &[f64], y: &[f64]) -> Result<f64> {
    let variance = variance(x)?.unwrap_or_default();
    if variance == 0.0 {
        return Err(Error::Validation(
            "Regression requires variation in the predictor".into(),
        ));
    }
    let cross = covariance(x, y)?.unwrap_or_default();
    let coefficient = cross / variance;
    if !coefficient.is_finite() || (coefficient == 0.0 && cross != 0.0) {
        return Err(Error::Internal(
            "Regression slope outside floating-point range".into(),
        ));
    }
    Ok(coefficient)
}
