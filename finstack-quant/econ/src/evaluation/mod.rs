//! Evaluation of frozen forecasts and binary-event review policies.
//!
//! Schedule alignment establishes which decisions could be scored at the
//! cutoff. Point losses use a common model sample. Distribution diagnostics
//! additionally require each reported quantile. Event queues allocate
//! capacity on decision dates before filtering for known outcomes.

pub(crate) mod cohorts;
pub(crate) mod events;
pub(crate) mod forecast;
pub(crate) mod scoring;
pub(crate) mod types;

#[cfg(test)]
mod tests;

pub use forecast::evaluate_forecasts;
pub use types::{
    ForecastActual, ForecastAdjustment, ForecastBootstrap, ForecastCalibration, ForecastComparison,
    ForecastCounts, ForecastEvaluation, ForecastEvaluationSpec, ForecastExclusion,
    ForecastIntervalScore, ForecastLoss, ForecastMatch, ForecastPoint, ForecastQuantileScore,
    ForecastSchedule, ForecastScore, ForecastSummary, ReleasePolicy,
};
