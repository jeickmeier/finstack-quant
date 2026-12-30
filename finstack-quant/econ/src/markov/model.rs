//! Switching model axes and bounded input validation.
//!
//! State-dependent equations, transition rows and probability paths must
//! agree on label order. Validate history growth and prediction storage
//! before allocating the filter or fitting free parameters.

use crate::{
    SimulationSpec, check_finite, check_level, check_names, check_work, check_workspace,
    optimize::MAX_PARAMETERS,
};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Gaussian regression equations and transition law in supplied state order.
///
/// The switching flags determine the row counts for AR terms and variances.
/// Each transition row is a distribution over the same `K` next states.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwitchingParameters {
    /// K regression rows in original units, constant then predictors.
    pub coefficients: Vec<Vec<f64>>,
    /// Empty without lags. Otherwise one shared row or K current-state rows,
    /// each of length p and ordered from lag one to lag p.
    pub ar: Vec<Vec<f64>>,
    /// Positive innovation variances in squared outcome units, one shared or K.
    pub variances: Vec<f64>,
    /// K by K transition probabilities, previous state by next state.
    /// Each row must be nonnegative and sum to one.
    pub transition: Vec<Vec<f64>>,
}

/// Conditional predictive distribution request after the last observation.
///
/// Supply `horizon × names.len()` predictor values. Each simulation uses
/// the same future inputs and draws a terminal state history followed by
/// future regimes and outcomes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwitchingForecast {
    /// Positive number of periods to simulate.
    pub horizon: usize,
    /// One finite predictor row per forecast period, flattened in training
    /// column order and units. Use an empty vector for intercept-only means.
    pub x: Vec<f64>,
    /// Equal-tail central interval coverage strictly between zero and one.
    pub level: f64,
    /// At least two paths, an unsigned seed and optional path retention.
    /// Keeping draws adds one outcome per path and forecast period.
    pub simulation: SimulationSpec,
}

/// Gaussian switching regression, optionally with autoregressive departures from the state means.
///
/// The training prefix must extend beyond the conditioning lags. Estimation
/// requires more post-lag training rows than free parameters, at most 32 free
/// parameters and stationary initialization. Filtering supplied parameters
/// also permits an explicit prior for the very first row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwitchingSpec {
    /// Finite outcomes in chronological order, including the p conditioning observations.
    pub y: Vec<f64>,
    /// Unique exogenous variable labels excluding the automatic intercept.
    pub names: Vec<String>,
    /// Complete chronological predictor rows, flattened with predictor varying fastest.
    pub x: Vec<f64>,
    /// Optional consecutive period ordinals, defaulting to zero-based row positions.
    pub periods: Option<Vec<i32>>,
    /// Number K of hidden states, at least two.
    pub regimes: usize,
    /// Lag count p. Each lagged deviation uses that date's own state.
    pub lags: usize,
    /// Separate innovation variances by current state when true.
    pub switching_variance: bool,
    /// Separate AR parameters by current state when true. Requires positive lags.
    pub switching_ar: bool,
    /// Supply known equations to evaluate, otherwise estimate from the training rows.
    pub parameters: Option<SwitchingParameters>,
    /// One prior probability per state summing to one for the first input row,
    /// only with fixed parameters.
    /// The default is the unique stationary distribution.
    pub initial: Option<Vec<f64>>,
    /// Training row count including conditioning observations. Defaults to all rows.
    pub train_rows: Option<usize>,
    /// Optional prediction from the end of all observed rows.
    pub forecast: Option<SwitchingForecast>,
}

/// Fixed-parameter simulated outcome distribution by forecast horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwitchingPrediction {
    /// Consecutive forecast periods following the sample.
    pub periods: Vec<i32>,
    /// Central interval coverage as a fraction.
    pub level: f64,
    /// Simulation configuration including seed and replication count.
    pub simulation: SimulationSpec,
    /// Exact state probabilities by horizon then state, before simulated observations.
    pub probabilities: Vec<Vec<f64>>,
    /// Monte Carlo mean path in outcome units.
    pub mean: Vec<f64>,
    /// Sample standard deviations in outcome units.
    pub standard_deviation: Vec<f64>,
    /// Lower equal-tail quantile of simulated outcomes at each horizon in outcome units.
    pub lower: Vec<f64>,
    /// Pointwise median of the simulated outcomes in horizon order.
    pub median: Vec<f64>,
    /// Upper equal-tail quantile of simulated outcomes at each horizon in outcome units.
    pub upper: Vec<f64>,
    /// Unsorted outcome paths by replication then horizon, absent unless `retain_draws` is true.
    pub draws: Option<Vec<Vec<f64>>>,
}

/// Conditional likelihood, probability paths and optional predictive distribution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwitchingFit {
    /// Dates after conditioning on the first p rows.
    pub periods: Vec<i32>,
    /// First modeled zero-based row, equal to p.
    pub first: usize,
    /// Number of training rows including the conditioning observations.
    pub train_rows: usize,
    /// Intercept followed by exogenous labels in coefficient order.
    pub terms: Vec<String>,
    /// Estimated states ordered by fitted mean at training-average predictors,
    /// or the original supplied state order for known equations.
    pub parameters: SwitchingParameters,
    /// Effective initial probabilities on the first input date.
    pub initial: Vec<f64>,
    /// Number of possible current and lagged state sequences at a modeled date.
    pub histories: usize,
    /// Predicted probabilities before observing each modeled outcome, by date then state.
    pub predicted: Vec<Vec<f64>>,
    /// Updated probabilities using only outcomes observed by that date at fixed parameters.
    pub filtered: Vec<Vec<f64>>,
    /// Retrospective probabilities conditional on all rows, including any holdout.
    pub smoothed: Vec<Vec<f64>>,
    /// One-period-ahead state probabilities after the last observed outcome.
    pub next: Vec<f64>,
    /// Expected duration of each state in periods. Absorbing states have no finite duration.
    pub durations: Vec<Option<f64>>,
    /// Conditional log density of each modeled observation, including the holdout.
    pub contributions: Vec<f64>,
    /// Sum of conditional training log densities after lag conditioning.
    pub log_likelihood: f64,
    /// EM initialization steps on the selected regression start. Zero for fixed parameters.
    pub em_iterations: usize,
    /// BFGS refinement steps on the selected start. Zero for fixed parameters.
    pub iterations: usize,
    /// Largest absolute derivative of mean negative log likelihood in standardized
    /// unconstrained coordinates at the optimum. Absent for fixed parameters.
    pub score_norm: Option<f64>,
    /// Predictive summaries conditional on the final observed history, absent without a forecast request.
    pub forecast: Option<SwitchingPrediction>,
}

pub(super) fn invalid(s: &str) -> Error {
    Error::Validation(s.into())
}
pub(super) fn failed(s: &str) -> Error {
    Error::Computation(s.into())
}

pub(super) fn probabilities(row: &[f64], k: usize) -> Result<()> {
    if row.len() != k
        || row.iter().any(|p| !(0.0..=1.).contains(p))
        || (row.iter().sum::<f64>() - 1.).abs() > 64. * f64::EPSILON * k as f64
    {
        return Err(invalid(
            "expected a probability vector with K entries summing to one",
        ));
    }
    Ok(())
}

impl SwitchingSpec {
    pub(super) fn training(&self) -> usize {
        self.train_rows.unwrap_or(self.y.len())
    }
    pub(super) fn ar_count(&self) -> usize {
        if self.lags == 0 {
            0
        } else if self.switching_ar {
            self.regimes
        } else {
            1
        }
    }
    pub(super) fn var_count(&self) -> usize {
        if self.switching_variance {
            self.regimes
        } else {
            1
        }
    }
    pub(super) fn validate(&self) -> Result<usize> {
        let k = self.regimes;
        let p = self.lags;
        let n = self.y.len();
        let d = self.names.len();
        let t = self.training();
        if k < 2
            || t > n
            || t <= p
            || (p == 0 && self.switching_ar)
            || n.checked_mul(d) != Some(self.x.len())
            || self.periods.as_ref().is_some_and(|dates| {
                dates.len() != n || dates.windows(2).any(|w| w[0].checked_add(1) != Some(w[1]))
            })
        {
            return Err(invalid(
                "switching models need at least two states, complete consecutive rows and training observations after lag conditioning",
            ));
        }
        let h = k
            .checked_pow(u32::try_from(p + 1).map_err(|_| invalid("excessive lag count"))?)
            .ok_or_else(|| invalid("switching state history count overflows"))?;
        let cells = h.saturating_mul(n - p);
        let mut space = cells
            .saturating_mul(36)
            .saturating_add(k.saturating_mul(d).saturating_mul(6))
            .saturating_add(k.saturating_pow(2).saturating_mul(12))
            .saturating_add(self.x.len().saturating_mul(12));
        let mut work =
            cells.saturating_mul(k.saturating_add(p).saturating_add(d).saturating_add(2));
        if self.initial.is_none() {
            work = work.saturating_add(k.saturating_pow(3));
        }
        if let Some(f) = &self.forecast {
            if f.horizon == 0
                || f.horizon.checked_mul(d) != Some(f.x.len())
                || i32::try_from(f.horizon)
                    .ok()
                    .and_then(|v| {
                        self.periods
                            .as_ref()
                            .map_or((n - 1) as i32, |r| r[n - 1])
                            .checked_add(v)
                    })
                    .is_none()
            {
                return Err(invalid(
                    "provide complete future rows and a positive horizon within the period range",
                ));
            }
            check_finite(&f.x)?;
            check_level(f.level)?;
            f.simulation.validate()?;
            let draws = f.simulation.replications.saturating_mul(f.horizon);
            space = space
                .saturating_add(draws.saturating_mul(if f.simulation.retain_draws {
                    12
                } else {
                    2
                }))
                .saturating_add(
                    f.horizon
                        .saturating_mul(k.saturating_add(d).saturating_add(10))
                        .saturating_mul(3),
                )
                .saturating_add(f.simulation.replications.saturating_mul(12));
            work = work
                .saturating_add(
                    draws.saturating_mul(k.saturating_add(p).saturating_add(d).saturating_add(24)),
                )
                .saturating_add(
                    f.simulation
                        .replications
                        .saturating_mul(h.saturating_add(p.saturating_mul(d))),
                )
                .saturating_add(f.horizon.saturating_mul(k.saturating_pow(2)));
        }
        check_workspace(space)?;
        check_work(work, "switching probabilities and prediction")?;
        check_finite(self.y.iter().chain(&self.x))?;
        check_names(&self.names, true)?;
        if let Some(model) = &self.parameters {
            if model.transition.len() != k
                || model.coefficients.len() != k
                || model.coefficients.iter().any(|row| row.len() != d + 1)
                || model.variances.len() != self.var_count()
                || model.variances.iter().any(|v| *v <= 0.)
                || model.ar.len() != self.ar_count()
                || model.ar.iter().any(|r| r.len() != p)
            {
                return Err(invalid(
                    "switching parameter dimensions or variances disagree with the specification",
                ));
            }
            check_finite(
                model
                    .coefficients
                    .iter()
                    .chain(&model.ar)
                    .flatten()
                    .chain(&model.variances),
            )?;
            for row in &model.transition {
                probabilities(row, k)?;
            }
            if let Some(prior) = &self.initial {
                probabilities(prior, k)?;
            }
        } else {
            let count = k * (d + k) + self.var_count() + p * self.ar_count();
            if self.initial.is_some() || count > MAX_PARAMETERS || t - p <= count {
                return Err(invalid(
                    "estimation needs stationary initialization, at most 32 parameters and more modeled training rows than parameters",
                ));
            }
            check_work(
                h.saturating_mul(t - p)
                    .saturating_mul(k + p + d + 2)
                    .saturating_mul(count)
                    .saturating_mul(100),
                "switching likelihood refinement",
            )?;
        }
        Ok(h)
    }
}
