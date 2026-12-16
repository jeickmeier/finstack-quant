//! Typed econometric fits. Keep numerical and sample rules in the Econ crate.

pub mod credit;
pub mod dynamics;
mod evaluation;
pub mod fundamentals;
mod input;
mod macro_models;
mod markets;
mod regression;
mod research;
mod risk;
mod spreads;
mod validation;

pub use evaluation::{
    ardl, combine_forecasts, conditional_var, evaluate_events, evaluate_forecasts,
    explain_forecast, nowcast, predict_ardl, sample, simulate_ardl,
};
pub use macro_models::{
    arima, balance, bellman, correlogram, decompose, equilibrium, inverse_transform, kalman,
    leontief, pca, project_pca, reconstruct_pca, select_lags, transform, var,
};
pub use regression::{
    anderson_rubin, chow_test, coefficient_table, cusum_test, did, fixed_effects, gmm, iv, linear,
    logit, panel_dependence, predict, predict_logit, predict_quantile, predict_robust, quantile,
    rd, robust, rolling_linear, wald_test,
};
pub use research::{
    adjust_p_values, deflated_sharpe, fama_macbeth, forward_returns, joint_metric_test,
    reality_check, signal_study, spa_test,
};
pub use risk::{
    arch_lm, distribution_fit, garch, markov_switching, risk_backtest, risk_replay,
    volatility_forecast,
};
pub use spreads::{
    engle_granger, half_life_interval, johansen, kpss, ou_fit, reversion_report, spread_study,
    variance_ratio,
};
