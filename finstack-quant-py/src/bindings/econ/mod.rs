//! Host conversions and registration for the econometric estimators.

mod diagnostics;
mod estimators;
mod evaluation;
mod input;
mod models;
mod research;
mod risk;
mod schema;
mod spreads;

use input::{check_mask, matrix, vector};
use pyo3::prelude::*;
use pyo3::types::PyList;

/// Register the econometric estimators and their schema registry.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "econ")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.econ", "__module__"),
    )?;
    m.add_function(wrap_pyfunction!(diagnostics::adf, &m)?)?;
    m.add_function(wrap_pyfunction!(research::adjust_p_values, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::anderson_rubin, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::arch_lm, &m)?)?;
    m.add_function(wrap_pyfunction!(models::arima, &m)?)?;
    m.add_function(wrap_pyfunction!(models::balance, &m)?)?;
    m.add_function(wrap_pyfunction!(models::bellman, &m)?)?;
    m.add_function(wrap_pyfunction!(research::chow_test, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::coefficient_table, &m)?)?;
    m.add_function(wrap_pyfunction!(models::correlogram, &m)?)?;
    m.add_function(wrap_pyfunction!(research::cusum_test, &m)?)?;
    m.add_function(wrap_pyfunction!(models::decompose, &m)?)?;
    m.add_function(wrap_pyfunction!(research::deflated_sharpe, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::did, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::distribution_fit, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::engle_granger, &m)?)?;
    m.add_function(wrap_pyfunction!(models::equilibrium, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::evaluate_events, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::evaluate_forecasts, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::explain_forecast, &m)?)?;
    m.add_function(wrap_pyfunction!(research::fama_macbeth, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::fixed_effects, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::forecast, &m)?)?;
    m.add_function(wrap_pyfunction!(research::forward_returns, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::garch, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::gmm, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::half_life_interval, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::hurst, &m)?)?;
    m.add_function(wrap_pyfunction!(models::inverse_transform, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::iv, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::johansen, &m)?)?;
    m.add_function(wrap_pyfunction!(research::joint_metric_test, &m)?)?;
    m.add_function(wrap_pyfunction!(models::kalman, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::kpss, &m)?)?;
    m.add_function(wrap_pyfunction!(models::leontief, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::linear, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::logit, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::markov_switching, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::mean_reversion, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::metric_test, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::ou_fit, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::panel_dependence, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::panel_iv, &m)?)?;
    m.add_function(wrap_pyfunction!(models::pca, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::predict, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::predict_logit, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::predict_quantile, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::predict_robust, &m)?)?;
    m.add_function(wrap_pyfunction!(models::project_pca, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::quantile, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::rd, &m)?)?;
    m.add_function(wrap_pyfunction!(research::reality_check, &m)?)?;
    m.add_function(wrap_pyfunction!(models::reconstruct_pca, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::reversion_report, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::risk_backtest, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::risk_replay, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::robust, &m)?)?;
    m.add_function(wrap_pyfunction!(research::rolling_linear, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::sample, &m)?)?;
    m.add_function(wrap_pyfunction!(models::select_lags, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::sharpe_test, &m)?)?;
    m.add_function(wrap_pyfunction!(research::signal_study, &m)?)?;
    m.add_function(wrap_pyfunction!(research::spa_test, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::spread_study, &m)?)?;
    m.add_function(wrap_pyfunction!(models::transform, &m)?)?;
    m.add_function(wrap_pyfunction!(models::var, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::variance_ratio, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::volatility_forecast, &m)?)?;
    m.add_function(wrap_pyfunction!(research::wald_test, &m)?)?;
    schema::register(py, &m)?;
    let all = PyList::new(
        py,
        [
            "adf",
            "adjust_p_values",
            "anderson_rubin",
            "arch_lm",
            "arima",
            "balance",
            "bellman",
            "chow_test",
            "coefficient_table",
            "correlogram",
            "cusum_test",
            "decompose",
            "deflated_sharpe",
            "did",
            "distribution_fit",
            "engle_granger",
            "equilibrium",
            "evaluate_events",
            "evaluate_forecasts",
            "explain_forecast",
            "fama_macbeth",
            "fixed_effects",
            "forecast",
            "forward_returns",
            "garch",
            "gmm",
            "half_life_interval",
            "hurst",
            "inverse_transform",
            "iv",
            "johansen",
            "joint_metric_test",
            "kalman",
            "kpss",
            "leontief",
            "linear",
            "logit",
            "markov_switching",
            "mean_reversion",
            "metric_test",
            "ou_fit",
            "panel_dependence",
            "panel_iv",
            "pca",
            "predict",
            "predict_logit",
            "predict_quantile",
            "predict_robust",
            "project_pca",
            "quantile",
            "rd",
            "reality_check",
            "reconstruct_pca",
            "reversion_report",
            "risk_backtest",
            "risk_replay",
            "robust",
            "rolling_linear",
            "sample",
            "schema",
            "select_lags",
            "sharpe_test",
            "signal_study",
            "spa_test",
            "spread_study",
            "transform",
            "var",
            "variance_ratio",
            "volatility_forecast",
            "wald_test",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)
}
