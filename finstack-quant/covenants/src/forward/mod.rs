//! Generic covenant forecasting driven by [`ModelTimeSeries`].
//!
//! Statement-model adapters live in `finstack-quant-statements-analytics` so
//! this crate has no statements dependency.

pub(crate) mod forecast;
pub(crate) mod sim;
pub(crate) mod types;

pub(crate) use forecast::forecast_covenant_generic;
pub use forecast::{
    ModelTimeSeries, forecast_breaches_generic, forecast_breaches_selected_generic,
};
pub use types::{
    BatchCovenantForecast, BreachInclusionReason, CovenantForecast, CovenantForecastConfig,
    ForecastCoverageEntry, ForecastMode, FutureBreach, MonteCarloSamplingMeta,
    SamplingEndpointFlag,
};
