//! Evaluation of frozen forecasts and binary-event review policies.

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
