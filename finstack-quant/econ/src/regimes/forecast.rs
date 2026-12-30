//! Recursive forecasts share fixed predictor scenarios and a deterministic
//! zero-innovation path. A self-exciting trigger follows each simulated
//! history. Center residuals within the pools supplied by each estimator.

use crate::{
    check_finite, check_level, check_work, check_workspace, regression::bootstrap::default_level,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        random::Pcg64Rng,
        stats::{mean, quantile_sorted},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Recursive residual bootstrap conditional on the fitted autoregression.
///
/// Coefficients, transition rules and supplied predictor and driver paths stay
/// fixed. Threshold fits draw centered residuals from the active regime.
/// Smooth fits draw from one centered pool across the estimation sample.
/// With a self-exciting trigger, simulated outcomes can change later regimes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegimeForecastSpec {
    /// Positive number of future periods to simulate.
    pub horizon: usize,
    /// Number of stochastic paths for means and quantiles, at least two.
    /// The zero-innovation path is evaluated separately.
    pub draws: usize,
    /// PCG seed from zero through 2^53 - 1.
    pub seed: u64,
    /// Central equal-tail coverage in (0, 1) at each future date, default 0.95.
    #[serde(default = "default_level")]
    pub level: f64,
    /// One finite trigger per forecast period, in the same units as the training
    /// driver. Required for external drivers and absent for self-exciting fits.
    pub future_driver: Option<Vec<f64>>,
    /// Finite predictors by forecast period and then model column order,
    /// excluding intercept and outcome lags. Exactly horizon times the number
    /// of exogenous columns. Omit or supply an empty array without predictors.
    #[serde(default)]
    pub future_x: Vec<f64>,
}

/// Recursive forecasts in outcome units at horizons one through the requested horizon.
///
/// The pointwise bands describe innovation uncertainty conditional on the
/// chosen model and future inputs. They exclude uncertainty about estimated
/// parameters and supplied scenarios. The path at zero shocks can differ
/// from the mean when future transitions depend on simulated outcomes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RegimeForecast {
    /// Conditional path with future innovations fixed at zero.
    pub path: Vec<f64>,
    /// Monte Carlo conditional means, accounting for regime changes.
    pub mean: Vec<f64>,
    /// Lower equal-tail empirical quantiles of simulated levels.
    pub lower: Vec<f64>,
    /// Upper equal-tail empirical quantiles of simulated levels.
    pub upper: Vec<f64>,
}

pub(super) fn forecast(
    spec: &RegimeForecastSpec,
    y: &[f64],
    delay: Option<usize>,
    exogenous: usize,
    coefficients: &[Vec<f64>; 2],
    mut residuals: Vec<Vec<f64>>,
    transition: impl Fn(f64) -> Result<f64>,
) -> Result<RegimeForecast> {
    check_level(spec.level)?;
    if spec.seed >= 1_u64 << 53 || spec.horizon == 0 || spec.draws < 2 {
        return Err(Error::Validation(
            "Forecast requires a positive horizon, two or more draws and a JS-safe seed".into(),
        ));
    }
    if spec.future_driver.is_some() != delay.is_none()
        || spec
            .future_driver
            .as_ref()
            .is_some_and(|v| v.len() != spec.horizon)
    {
        return Err(Error::Validation(
            "Supply one future_driver value per period for an external driver and omit it for a self-exciting model".into(),
        ));
    }
    if spec.horizon.checked_mul(exogenous) != Some(spec.future_x.len()) {
        return Err(Error::Validation(
            "future_x must contain one complete row of exogenous predictors per forecast period"
                .into(),
        ));
    }
    check_finite(
        spec.future_x
            .iter()
            .chain(spec.future_driver.iter().flatten()),
    )?;
    let delay = delay.unwrap_or_default();
    let p = coefficients[0].len() - 1 - exogenous;
    let size = spec.draws.saturating_mul(spec.horizon);
    check_workspace(size.saturating_mul(10).saturating_add(y.len()))?;
    check_work(
        size.saturating_mul(p + exogenous + spec.draws.ilog2() as usize + 1)
            .saturating_add(spec.draws.saturating_mul(delay.max(p))),
        "Nonlinear forecast",
    )?;
    let empty = || Error::Computation("Empty forecast sample".into());
    for pool in &mut residuals {
        let center = mean(pool)?.ok_or_else(empty)?;
        for e in pool {
            *e -= center;
        }
    }
    let mut rng = Pcg64Rng::new(spec.seed, 1);
    let mut samples = vec![0.; size];
    let initial = &y[y.len() - delay.max(p)..];
    let mut history = Vec::with_capacity(initial.len() + spec.horizon);
    let mut path = Vec::with_capacity(spec.horizon);
    for i in 0..=spec.draws {
        history.clear();
        history.extend_from_slice(initial);
        for (h, sample) in samples.chunks_exact_mut(spec.draws).enumerate() {
            let driver = match &spec.future_driver {
                Some(path) => path[h],
                None => history[history.len() - delay],
            };
            let weight = transition(driver)?;
            // The estimation design orders exogenous values before the
            // outcome lags. Exogenous paths are fixed across bootstrap draws.
            let x = &spec.future_x[h * exogenous..(h + 1) * exogenous];
            let predict = |b: &[f64]| {
                b[0] + b[1..]
                    .iter()
                    .zip(x.iter().chain(history.iter().rev()))
                    .map(|(b, y)| b * y)
                    .sum::<f64>()
            };
            let mut value =
                (1. - weight) * predict(&coefficients[0]) + weight * predict(&coefficients[1]);
            if i == spec.draws {
                path.push(value);
            } else {
                let pool = &residuals[usize::from(residuals.len() == 2 && weight > 0.5)];
                value += pool[rng.index(pool.len())];
                sample[i] = value;
            }
            if !value.is_finite() {
                return Err(Error::Computation("Nonlinear forecast overflowed".into()));
            }
            history.push(value);
        }
    }
    let mut fit = RegimeForecast {
        path,
        mean: Vec::new(),
        lower: Vec::new(),
        upper: Vec::new(),
    };
    let alpha = (1. - spec.level) / 2.;
    for sample in samples.chunks_exact_mut(spec.draws) {
        sample.sort_unstable_by(f64::total_cmp);
        fit.mean.push(mean(sample)?.ok_or_else(empty)?);
        fit.lower
            .push(quantile_sorted(sample, alpha)?.ok_or_else(empty)?);
        fit.upper
            .push(quantile_sorted(sample, 1. - alpha)?.ok_or_else(empty)?);
    }
    Ok(fit)
}
