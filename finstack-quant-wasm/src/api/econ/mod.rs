//! Typed econometric fits. Keep numerical and sample rules in the Econ crate.

pub mod credit;
pub mod dynamics;
mod evaluation;
pub mod fundamentals;
mod input;
pub mod macro_models;
pub mod markets;
mod regression;
pub mod research;
pub mod risk;
pub mod spreads;
pub mod validation;

pub use evaluation::{evaluate_events, evaluate_forecasts, explain_forecast, forecast, sample};
pub use regression::{
    anderson_rubin, chow_test, coefficient_table, cusum_test, did, fixed_effects, gmm, iv, linear,
    logit, panel_dependence, panel_iv, predict, predict_logit, predict_quantile, predict_robust,
    quantile, rd, robust, rolling_linear, wald_test,
};
