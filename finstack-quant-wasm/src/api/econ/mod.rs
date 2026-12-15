//! Typed econometric fits. Keep numerical and sample rules in the Econ crate.

mod evaluation;
mod input;
pub mod macro_models;
mod regression;

pub use evaluation::{evaluate_events, evaluate_forecasts, explain_forecast, forecast, sample};
pub use regression::{
    anderson_rubin, coefficient_table, did, fixed_effects, gmm, iv, linear, logit,
    panel_dependence, panel_iv, predict, predict_logit, predict_quantile, predict_robust, quantile,
    rd, robust,
};
