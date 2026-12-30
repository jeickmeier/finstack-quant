//! Rolling and expanding one-period lower-tail forecasts on a dense calendar.
//!
//! Schedule each target before matching submissions or estimating a model.
//! The attempt ledger keeps every date, while inference receives successful
//! rows tagged with the original ordinals.

use super::backtest::{Observation, RiskBacktest, RiskSpec, check_forecast, score};
use crate::{GarchSpec, check_workspace, garch};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        special_functions::{
            norm_pdf, standard_normal_inv_cdf, student_t_inv_cdf, student_t_log_pdf,
        },
        stats::quantile_and_tail_mean_sorted,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// Lower than MAX_WORK because each replay origin runs a full BFGS GARCH fit.
const MAX_GARCH_REPLAY_WORK: usize = 10_000_000;

/// One archived forecast issued before the target observation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskForecast {
    /// Period ordinal of the realized return or P&L.
    pub period: i32,
    /// Period when forecasts were frozen, strictly before `period`.
    pub issued: i32,
    /// Signed lower quantile in the same units as the observations.
    pub var: f64,
    /// Signed lower-tail expectation at or below VaR. Supply for all
    /// forecasts or omit throughout to evaluate VaR alone.
    pub es: Option<f64>,
}

/// Estimator or frozen forecasts for a replay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum RiskModel {
    /// Historical R-7 quantile and mean of the exact fractional tail mass.
    Historical,
    /// One-period conditional quantile and tail mean from a fresh fit at each origin.
    /// The supplied [`crate::GarchSpec`] chooses the mean, variance and shock law.
    Garch(GarchSpec),
    /// Already issued forecasts keyed by target period. Include ES for every
    /// submission or for none. Missing target dates count as failures.
    External(Vec<RiskForecast>),
}

/// One-period forecast schedule and original information windows.
///
/// The first target is `periods[window]`. The window counts observations,
/// including when it only skips a warm-up before external scoring. At least
/// one scheduled observation must remain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskReplaySpec {
    /// Consecutive period ordinals, oldest first, one per realization.
    pub periods: Vec<i32>,
    /// Common confidence in (0.5, 1) for all forecasts.
    pub confidence: f64,
    /// Maximum Bartlett lag for the joint VaR and ES test. Must be below
    /// `periods.len() - window`. Defaults to zero. Too few successful matches
    /// can still leave joint calibration unavailable.
    #[serde(default)]
    pub bandwidth: usize,
    /// Initial training size. At least one observation for historical estimates,
    /// twelve for GARCH and zero or more for an external evaluation warm-up.
    pub window: usize,
    /// Grow the initial training set after each observation. False (default)
    /// rolls a fixed window. External forecasts require false.
    #[serde(default)]
    pub expanding: bool,
    /// Method used for all scheduled forecasts.
    pub model: RiskModel,
}

/// A scheduled risk forecast together with the subsequently realized outcome.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskAttempt {
    /// Target period ordinal paired with the subsequent realized outcome.
    pub period: i32,
    /// Last training date or external issue period, absent for a missing submission.
    pub issued: Option<i32>,
    /// Earliest inclusive training period for replayed fits, absent for external forecasts.
    pub training_start: Option<i32>,
    /// Signed decimal return or P&L over the target period.
    pub actual: f64,
    /// Signed lower quantile in outcome units, absent for unsuccessful attempts.
    pub var: Option<f64>,
    /// Signed forecast tail mean if supplied or successfully estimated.
    pub es: Option<f64>,
    /// True when the realized outcome falls strictly below VaR. Ties are
    /// false and failed or missing forecasts have no classification.
    pub breached: Option<bool>,
    /// Reason for a missing forecast. A failed date is never bridged for transitions.
    pub failure: Option<String>,
}

/// Complete risk forecast schedule and inference on the successfully matched sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskReplay {
    /// One chronological record per scheduled target after warm-up, including failures.
    pub forecasts: Vec<RiskAttempt>,
    /// Number of missing or failed forecasts.
    pub failed: usize,
    /// Backtest on successful forecasts, absent if none succeeded.
    pub backtest: Option<RiskBacktest>,
}

fn submissions(spec: &RiskReplaySpec) -> Result<BTreeMap<i32, RiskForecast>> {
    let mut indexed = BTreeMap::new();
    if let RiskModel::External(forecasts) = &spec.model {
        if spec.expanding || forecasts.len() > spec.periods.len() - spec.window {
            return Err(Error::Validation(
                "External forecasts need a fixed schedule and at most one entry per target".into(),
            ));
        }
        let targets = &spec.periods[spec.window..];
        for forecast in forecasts {
            check_forecast(forecast.var, forecast.es)?;
            if forecast.issued >= forecast.period
                || targets.binary_search(&forecast.period).is_err()
                || forecast.es.is_some() != forecasts[0].es.is_some()
                || indexed.insert(forecast.period, *forecast).is_some()
            {
                return Err(Error::Validation(
                    "External forecasts need unique scheduled targets, earlier issues and consistent ES availability".into(),
                ));
            }
        }
    }
    Ok(indexed)
}

fn historical(history: &[f64], alpha: f64) -> Result<(f64, f64)> {
    let mut sorted = history.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    quantile_and_tail_mean_sorted(&sorted, alpha)
        .map_err(|err| crate::map_core_numeric("Historical VaR/ES cannot be represented", err))
}

// Lower quantile and tail conditional mean for zero-mean unit-variance shocks.
// The t quantile and density use the ordinary Student scale before conversion.
fn tail(alpha: f64, nu: Option<f64>) -> Result<(f64, f64)> {
    if let Some(df) = nu {
        let t = student_t_inv_cdf(alpha, df)
            .map_err(|err| crate::map_core_numeric("Student-t tail quantile failed", err))?;
        let log_density = student_t_log_pdf(t, df)
            .map_err(|err| crate::map_core_numeric("Student-t tail log-density failed", err))?;
        let scale = ((df - 2.) / df).sqrt();
        Ok((
            scale * t,
            -scale * (df + t * t) / (df - 1.) * (elementary::exp(log_density) / alpha),
        ))
    } else {
        let z = standard_normal_inv_cdf(alpha)
            .map_err(|err| crate::map_core_numeric("Normal tail quantile failed", err))?;
        Ok((z, -norm_pdf(z)? / alpha))
    }
}

fn conditional(history: &[f64], alpha: f64, spec: &GarchSpec) -> Result<(f64, f64)> {
    let fit = garch(history, spec)?;
    let (q, e) = tail(alpha, fit.nu)?;
    let sigma = fit.next_variance.sqrt();
    Ok((sigma.mul_add(q, fit.mean), sigma.mul_add(e, fit.mean)))
}

/// Replay signed, one-period risk forecasts with no access to the target outcome.
///
/// A generated forecast for t sees data only through t−1. Historical estimates
/// use the R-7 quantile and the exact empirical tail mass. GARCH forecasts
/// condition on each estimated variance and use the fitted innovation law.
/// External forecasts are frozen inputs. They must have an earlier issue
/// period and at most one submission for each target after the warm-up.
///
/// Keep all attempts. Failed fits and missing submissions do not contribute to
/// coverage counts, transitions or joint calibration. Lags retain their
/// original distances. Assess selection bias if failures are systematic.
///
/// # Arguments
///
/// * `actual` - Finite signed decimal returns or P&L in one currency, one per
///   consecutive nonoverlapping period in chronological order. Include
///   any initial training or warm-up observations before the first target.
/// * `spec` - [`crate::RiskReplaySpec`] supplies matching consecutive ordinals,
///   a confidence in (0.5, 1) and a forecast source. Reserve at least one
///   target after `window`. Historical and GARCH fits use the preceding
///   window or the growing history when `expanding` is true. External
///   forecasts use a fixed schedule and must precede their targets.
///   Set the calibration lag below the number of scheduled targets.
///
/// # Returns
///
/// A complete schedule of attempts, the failure count and a backtest on
/// matched dates only. If all attempts fail, the schedule remains available
/// and `backtest` is absent. Check failures before comparing coverage.
///
/// # Errors
///
/// Rejects misaligned or gapped histories, invalid schedules or settings,
/// late or incompatible external forecasts, excessive work or workspace
/// and unresolved backtest arithmetic. Per-date fit errors are recorded.
///
/// # Examples
///
/// Check the information window for a rolling historical forecast.
///
/// ```
/// use finstack_quant_econ::{RiskModel, RiskReplaySpec, risk_replay};
///
/// let replay = risk_replay(&[-0.01, 0.02, -0.03, 0.01, 0.005], &RiskReplaySpec {
///     periods: vec![10, 11, 12, 13, 14],
///     confidence: 0.95,
///     bandwidth: 0,
///     window: 3,
///     expanding: false,
///     model: RiskModel::Historical,
/// })?;
/// assert_eq!(replay.forecasts[0].issued, Some(12));
/// assert_eq!(replay.forecasts[0].period, 13);
/// assert_eq!(replay.forecasts[1].training_start, Some(11));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Christoffersen (1998), [Evaluating Interval Forecasts](https://doi.org/10.2307/2527341).
///   The replay preserves calendar gaps when counting transitions.
/// * Bollerslev (1986), [Generalized autoregressive conditional heteroskedasticity](https://doi.org/10.1016/0304-4076(86)90063-1).
pub fn risk_replay(actual: &[f64], spec: &RiskReplaySpec) -> Result<RiskReplay> {
    let n = actual.len();
    if n != spec.periods.len()
        || spec.window >= n
        || actual.iter().any(|x| !x.is_finite())
        || spec
            .periods
            .windows(2)
            .any(|w| w[0].checked_add(1) != Some(w[1]))
    {
        return Err(Error::Validation(
            "Risk replay needs aligned consecutive periods, finite values and a held-out outcome"
                .into(),
        ));
    }
    let scheduled = n - spec.window;
    let settings = RiskSpec {
        confidence: spec.confidence,
        bandwidth: spec.bandwidth,
    };
    settings.validate(scheduled)?;
    let largest = if spec.expanding { n - 1 } else { spec.window };
    let visits = scheduled.saturating_mul(largest);
    match spec.model {
        RiskModel::Historical if spec.window == 0 || visits > crate::MAX_WORK => {
            return Err(Error::Validation(
                "Historical risk needs a positive window within the work limit".into(),
            ));
        }
        RiskModel::Garch(_) if spec.window < 12 || visits > MAX_GARCH_REPLAY_WORK => {
            return Err(Error::Validation(
                "GARCH replay needs a window of at least 12 within the work limit".into(),
            ));
        }
        _ => {}
    }
    check_workspace(n.saturating_mul(48))?;
    let indexed = submissions(spec)?;
    let mut forecasts = Vec::with_capacity(scheduled);
    let mut rows = Vec::with_capacity(scheduled);
    let alpha = 1. - spec.confidence;
    for i in spec.window..n {
        let period = spec.periods[i];
        let mut attempt = RiskAttempt {
            period,
            actual: actual[i],
            issued: None,
            training_start: None,
            var: None,
            es: None,
            breached: None,
            failure: None,
        };
        if let RiskModel::External(_) = spec.model {
            if let Some(record) = indexed.get(&period) {
                attempt.issued = Some(record.issued);
                attempt.var = Some(record.var);
                attempt.es = record.es;
            } else {
                attempt.failure = Some("Missing external forecast".into());
            }
        } else {
            let start = if spec.expanding { 0 } else { i - spec.window };
            attempt.issued = Some(spec.periods[i - 1]);
            attempt.training_start = Some(spec.periods[start]);
            let history = &actual[start..i];
            let estimate = if let RiskModel::Garch(model) = &spec.model {
                conditional(history, alpha, model)
            } else {
                historical(history, alpha)
            };
            match estimate.and_then(|(q, e)| check_forecast(q, Some(e)).map(|()| (q, e))) {
                Ok((q, e)) => {
                    attempt.var = Some(q);
                    attempt.es = Some(e);
                }
                Err(error @ (Error::Validation(_) | Error::Computation(_))) => {
                    attempt.failure = Some(error.to_string());
                }
                Err(error) => return Err(error),
            }
        }
        if let Some(var) = attempt.var {
            let observation = Observation {
                period: i64::from(period),
                actual: attempt.actual,
                var,
                es: attempt.es,
            };
            attempt.breached = Some(observation.breached());
            rows.push(observation);
        }
        forecasts.push(attempt);
    }
    let backtest = (!rows.is_empty())
        .then(|| score(&rows, settings))
        .transpose()?;
    Ok(RiskReplay {
        forecasts,
        failed: scheduled - rows.len(),
        backtest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standardized_innovation_tails_agree_with_r() {
        // R 4.6.1. qnorm, dnorm and qt, dt with the unit variance adjustment.
        for (nu, q, es) in [
            (None, -1.6448536269514729, -2.0627128075074253),
            (Some(6.), -1.586600055166924, -2.213308767237338),
        ] {
            let (var, shortfall) = tail(0.05, nu).unwrap();
            assert!((var - q).abs() < 1e-12);
            assert!((shortfall - es).abs() < 1e-12);
        }
    }
}
