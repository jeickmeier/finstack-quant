//! Increment scaling and the decay of a fitted autoregressive shock.
//!
//! The [variance method](https://doi.org/10.3934/DSFE.2026004) uses
//! dispersion across horizons. The [AR(1) half-life](https://doi.org/10.1111/caje.12672)
//! measures decay of the absolute impulse response.

use crate::regression::linear::negligible_residual;
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        scaled::ScaledFloat,
        stable_positive_log_ratio,
        stats::{
            exact::{exact_pair, rational_to_f64},
            population_std,
        },
        summation::{neumaier_sum, scaled_rms},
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
/// The variance method regresses its
/// logarithm on log(h) with an intercept and equal weight per lag.
/// Under fractional Brownian scaling, a slope below 0.5 suggests antipersistent
/// increments and a slope above 0.5 suggests persistent increments. Estimates
/// depend on the lag range and can fall outside (0, 1). Use [`crate::adf()`]
/// to test a unit root separately.
///
/// # Arguments
///
/// * `y` - At least four finite levels on an equally spaced grid, oldest first, such
///   as a spread or log price. Each fitted lag must give nonconstant increments.
///   Resolve gaps before fitting.
/// * `max_lag` - Largest separation in sampling periods, from two through the number
///   of levels minus two. All lags from one through this bound receive equal
///   regression weight, including long lags with fewer pairs.
///
/// # Returns
///
/// A [`crate::HurstFit`] with the unrestricted scaling slope and lag dispersions
/// in level units, beginning at lag one. Compare estimates over the same
/// sampling interval and lag range.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::hurst;
///
/// let fit = hurst(&[2., 4., 3., 5., 8., 7., 4., 3., 6.], 3)?;
/// assert_eq!(fit.lag_std_dev.len(), 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid lags, nonfinite levels, constant increments at any fitted
/// lag, unrepresentable differences or moments, excessive workspace and
/// workloads above one billion observation-lag visits.
///
/// # References
///
/// - Di Sciorio, Molero González and Trinidad-Segovia (2026),
///   [Identifying market dynamics through the Hurst exponent](https://doi.org/10.3934/DSFE.2026004).
///   See the variance method for scaling across horizons.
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
    let log_lags: Vec<_> = (1..=max_lag).map(|h| elementary::log(h as f64)).collect();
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

pub(crate) fn ar1_log_decay(phi: f64) -> f64 {
    let v = phi.abs();
    if v > 0.5 {
        elementary::log1p(v - 1.0)
    } else {
        elementary::log(v)
    }
}

pub(crate) fn ar1_half_life(phi: f64) -> Option<f64> {
    (phi.abs() < 1.0).then(|| {
        if phi == 0.0 {
            0.0
        } else {
            -std::f64::consts::LN_2 / ar1_log_decay(phi)
        }
    })
}

impl Ar1Series {
    /// Scaled MLE innovation root-mean-square across transitions (`n_obs`).
    pub(crate) fn innovation_std_scaled(&self) -> Result<f64> {
        if negligible_residual(&self.residuals, &self.shifted[1..], true) {
            return Err(Error::Validation(
                "AR(1) innovations have negligible variation".into(),
            ));
        }
        let sd = scaled_rms(&self.residuals)?;
        if !sd.is_finite() || sd <= 0.0 {
            return Err(Error::Computation(
                "Unresolved stationary spread dispersion".into(),
            ));
        }
        Ok(sd)
    }

    /// Stationary level standard deviation in original units (`|phi| < 1`).
    pub(crate) fn stationary_std(&self) -> Result<f64> {
        let abs_phi = self.fit.phi.abs();
        if abs_phi >= 1.0 {
            return Err(Error::Validation(
                "Stationary dispersion requires |phi| < 1".into(),
            ));
        }
        let innov_sd = self.innovation_std_scaled()?;
        let denom = ((1.0 - abs_phi) * (1.0 + abs_phi)).sqrt();
        let sd = ScaledFloat::new(innov_sd)
            .div_scaled(ScaledFloat::new(denom))
            .mul_scaled(ScaledFloat::new(self.scale))
            .to_f64()?;
        if !sd.is_finite() || sd <= 0.0 {
            return Err(Error::Computation(
                "Unresolved stationary spread dispersion".into(),
            ));
        }
        Ok(sd)
    }
}

fn centered_ar1_residuals(y: &[f64], phi: f64) -> Result<(Vec<f64>, f64)> {
    let mut residuals: Vec<_> = y.windows(2).map(|w| (-phi).mul_add(w[0], w[1])).collect();
    let offset = neumaier_sum(residuals.iter().copied())? / residuals.len() as f64;
    for e in &mut residuals {
        *e -= offset;
    }
    Ok((residuals, offset))
}

pub(crate) fn ar1_residuals(y: &[f64], phi: f64) -> Result<Vec<f64>> {
    let (residuals, _) = centered_ar1_residuals(y, phi)?;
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
    let (scaled, scale) = crate::scale::scaled_levels(y)?;
    // A distant first level can make distinct responses identical after
    // translation. Fit the original pair so Core centers each axis separately.
    // Only shift innovations, using zero whenever the levels span it.
    let mut phi = slope(&y[..n_obs], &y[1..])?;
    let (origin, _) = crate::scale::origin_span(&scaled)?;
    let shifted: Vec<_> = scaled.into_iter().map(|v| v - origin).collect();
    if (phi.abs() - 1.0).abs() <= 16.0 * f64::EPSILON {
        // Rounding covariance and variance independently can put an exact
        // unit root just inside the stable region and invent a half-life.
        let pair = exact_pair(&y[..n_obs], &y[1..])?;
        phi = rational_to_f64(&(pair.sxy / pair.sxx))?;
    }

    // Center residuals in origin-shifted coordinates so separate rounded means
    // cannot erase small fluctuations around a large common level.
    let (residuals, offset) = centered_ar1_residuals(&shifted, phi)?;
    let unscaled_intercept = (1.0 - phi).mul_add(origin, offset);
    let intercept = unscaled_intercept * scale;
    if !intercept.is_finite() || (intercept == 0.0 && unscaled_intercept != 0.0) {
        return Err(Error::Computation(
            "AR(1) intercept outside floating-point range".into(),
        ));
    }
    let (equilibrium, half_life) = if phi.abs() < 1.0 {
        let unscaled_center = offset / (1.0 - phi) + origin;
        let center = unscaled_center * scale;
        if !center.is_finite() || (center == 0.0 && unscaled_center != 0.0) {
            return Err(Error::Computation(
                "AR(1) equilibrium outside floating-point range".into(),
            ));
        }
        (Some(center), ar1_half_life(phi))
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
/// continuous interpolation, including when the sign alternates. Half-life
/// alone does not establish stationarity. Near a unit root both the mean
/// and the half-life are sensitive to small changes in the sample.
///
/// # Arguments
///
/// * `y` - At least three finite, equally spaced levels, oldest first, without
///   missing periods. The lagged levels must vary to identify the slope. The spacing
///   sets the half-life unit, so daily levels give a half-life in daily
///   observations.
///
/// # Returns
///
/// A [`crate::MeanReversion`] on adjacent transitions. A nonstationary estimate
/// still reports the intercept and slope but leaves equilibrium and half-life
/// absent. A zero slope instead has a half-life of zero.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::mean_reversion;
///
/// let fit = mean_reversion(&[1., 2., 4., 8., 16.])?;
/// assert_eq!(fit.n_obs, 4);
/// assert!(fit.half_life.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects short or nonfinite samples, constant lagged levels, excessive
/// workspace and results outside the finite floating-point range.
///
/// # References
///
/// - Lee, Park and Zachariadis (2023),
///   [Non-linearities in international prices](https://doi.org/10.1111/caje.12672).
///   See the linear AR(1) half-life benchmark. Negative coefficients here
///   describe decay of the magnitude of an alternating response.
pub fn mean_reversion(y: &[f64]) -> Result<MeanReversion> {
    Ok(ar1_fit(y)?.fit)
}

// Both regressions have an intercept and can have just two observations.
// Only the slope is needed, so no residual degrees of freedom are required.
fn slope(x: &[f64], y: &[f64]) -> Result<f64> {
    finstack_quant_core::math::stats::simple_slope(x, y)?
        .ok_or_else(|| Error::Validation("Regression requires variation in the predictor".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distant_first_level_preserves_a_small_ar_response() -> Result<()> {
        // Two exact points (1, 0) and (0, -2^-60) give slope 2^-60,
        // intercept -2^-60 and a shock half-life of 1/60 period.
        let fit = mean_reversion(&[1.0, 0.0, -8.673617379884035e-19])?;
        assert_eq!(fit.phi, 8.673617379884035e-19);
        assert_eq!(fit.intercept, -8.673617379884035e-19);
        assert_eq!(fit.equilibrium, Some(-8.673617379884035e-19));
        assert!((fit.half_life.unwrap() - 0.016666666666666666).abs() < 4e-18);
        Ok(())
    }

    #[test]
    fn ar1_fit_covers_zero_negative_unit_translation_and_tiny_residuals() -> Result<()> {
        // Negative stationary phi (oscillatory decay): [1, -1, 1, -1] has phi = -1 -> unit boundary (no equilibrium).
        let alternating = ar1_fit(&[1.0, -1.0, 1.0, -1.0])?;
        assert_eq!(alternating.fit.phi, -1.0);
        assert!(alternating.fit.equilibrium.is_none());
        assert!(alternating.stationary_std().is_err());

        // Exact unit root: [1, 2, 3, 4] has phi = 1 -> no equilibrium.
        let trend = ar1_fit(&[1.0, 2.0, 3.0, 4.0])?;
        assert_eq!(trend.fit.phi, 1.0);
        assert!(trend.fit.equilibrium.is_none());

        // Oscillatory stationary series with negative phi: x_t = -0.5 x_{t-1}.
        let neg_stationary = ar1_fit(&[8.0, -4.0, 2.0, -1.0, 0.5])?;
        assert!((neg_stationary.fit.phi + 0.5).abs() < 1e-14);
        assert!(neg_stationary.fit.half_life.unwrap() > 0.0);

        // Zero phi: [-1, 1, 1, -1, -1] has x=[-1, 1, 1, -1] orthogonal to y=[1, 1, -1, -1].
        let zero_phi = ar1_fit(&[-1.0, 1.0, 1.0, -1.0, -1.0])?;
        assert_eq!(zero_phi.fit.phi, 0.0);
        assert_eq!(zero_phi.fit.half_life, Some(0.0));

        // Near-unity phi half-life stays accurate via ln_1p.
        let near_unit = ar1_fit(&[0.0, 0.999999, 0.000001, 0.999998, 0.000002])?;
        assert!(near_unit.fit.phi.abs() < 1.0);

        // Exact binary64 translation by +1e12 preserves phi and stationary_std.
        let base = [1.0, 3.0, 0.0, 2.0, 1.0, 2.0];
        let shifted_lvl: Vec<f64> = base.iter().map(|v| 1.0e12 + v).collect();
        let a = ar1_fit(&base)?;
        let b = ar1_fit(&shifted_lvl)?;
        assert!((a.fit.phi - b.fit.phi).abs() < 1e-13);
        assert!((a.stationary_std()? - b.stationary_std()?).abs() < 1e-12);

        // Tiny scale (1e-200) keeps finite innovation RMS and stationary dispersion without underflow.
        let tiny: Vec<f64> = base.iter().map(|v| v * 1.0e-200).collect();
        let t = ar1_fit(&tiny)?;
        let tsd = t.stationary_std()?;
        assert!(tsd.is_finite() && tsd > 0.0);

        // Constant predictor fails cleanly.
        assert!(ar1_fit(&[5.0, 5.0, 5.0, 6.0]).is_err());
        Ok(())
    }
}
