//! Host conversions and registration for the econometric estimators.

mod diagnostics;
mod estimators;
mod evaluation;
mod input;
mod models;
mod schema;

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
    m.add_function(wrap_pyfunction!(estimators::anderson_rubin, &m)?)?;
    m.add_function(wrap_pyfunction!(models::arima, &m)?)?;
    m.add_function(wrap_pyfunction!(models::balance, &m)?)?;
    m.add_function(wrap_pyfunction!(models::bellman, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::coefficient_table, &m)?)?;
    m.add_function(wrap_pyfunction!(models::correlogram, &m)?)?;
    m.add_function(wrap_pyfunction!(models::decompose, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::did, &m)?)?;
    m.add_function(wrap_pyfunction!(models::equilibrium, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::evaluate_events, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::evaluate_forecasts, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::explain_forecast, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::fixed_effects, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::forecast, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::gmm, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::hurst, &m)?)?;
    m.add_function(wrap_pyfunction!(models::inverse_transform, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::iv, &m)?)?;
    m.add_function(wrap_pyfunction!(models::kalman, &m)?)?;
    m.add_function(wrap_pyfunction!(models::leontief, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::linear, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::logit, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::mean_reversion, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::metric_test, &m)?)?;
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
    m.add_function(wrap_pyfunction!(models::reconstruct_pca, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::robust, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::sample, &m)?)?;
    m.add_function(wrap_pyfunction!(models::select_lags, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::sharpe_test, &m)?)?;
    m.add_function(wrap_pyfunction!(models::transform, &m)?)?;
    m.add_function(wrap_pyfunction!(models::var, &m)?)?;
    schema::register(py, &m)?;
    let all = PyList::new(
        py,
        [
            "adf",
            "anderson_rubin",
            "arima",
            "balance",
            "bellman",
            "coefficient_table",
            "correlogram",
            "decompose",
            "did",
            "equilibrium",
            "evaluate_events",
            "evaluate_forecasts",
            "explain_forecast",
            "fixed_effects",
            "forecast",
            "gmm",
            "hurst",
            "inverse_transform",
            "iv",
            "kalman",
            "leontief",
            "linear",
            "logit",
            "mean_reversion",
            "metric_test",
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
            "reconstruct_pca",
            "robust",
            "sample",
            "schema",
            "select_lags",
            "sharpe_test",
            "transform",
            "var",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)
}
