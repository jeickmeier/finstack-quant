//! Path simulation, process helpers and canonical Monte Carlo convenience functions.

use super::results::{PyMonteCarloResult, PyPathSummary};
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::monte_carlo::simulate::PathSimulationSpec;
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.models.monte_carlo._engine", "simulate_paths")]
#[pyfunction]
#[pyo3(text_signature = "(spec)")]
fn simulate_paths(py: Python<'_>, spec: &Bound<'_, PyAny>) -> PyResult<PyPathSummary> {
    let spec: PathSimulationSpec = py_to_serde(py, spec, "PathSimulationSpec")?;
    py.detach(move || {
        finstack_quant_models::monte_carlo::simulate::simulate_paths(&spec).map_err(core_to_py)
    })
    .map(PyPathSummary::from_inner)
}

#[doc = pydoc!("finstack_quant.models.monte_carlo._engine", "strong_error_table")]
#[pyfunction]
#[pyo3(text_signature = "(spec, schemes, steps, factor)")]
fn strong_error_table(
    py: Python<'_>,
    spec: &Bound<'_, PyAny>,
    schemes: &Bound<'_, PyAny>,
    steps: Vec<usize>,
    factor: usize,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    use finstack_quant_models::monte_carlo::simulate::SchemeSpec;
    let spec: PathSimulationSpec = py_to_serde(py, spec, "PathSimulationSpec")?;
    let schemes: Vec<SchemeSpec> = py_to_serde(py, schemes, "schemes")?;
    let table = py
        .detach(move || {
            finstack_quant_models::monte_carlo::simulate::strong_error_table(
                &spec, &schemes, &steps, factor,
            )
        })
        .map_err(core_to_py)?;
    crate::bindings::core::table::PyArrowTable::from_envelope(&table)
}

#[doc = pydoc!("finstack_quant.models.monte_carlo._engine", "price_heston")]
#[pyfunction]
#[pyo3(signature = (contract, heston, settings))]
fn price_heston(
    py: Python<'_>,
    contract: &Bound<'_, PyAny>,
    heston: &Bound<'_, PyAny>,
    settings: &Bound<'_, PyAny>,
) -> PyResult<PyMonteCarloResult> {
    use crate::bindings::models::closed_form::{heston_params, option_contract};
    use finstack_quant_models::monte_carlo::pricer::heston as canonical;

    let contract = option_contract(contract)?;
    let heston = heston_params(heston)?;
    let settings = py_to_serde(py, settings, "HestonMcSettings")?;
    py.detach(|| canonical::price_heston(&contract, &heston, &settings))
        .map(PyMonteCarloResult::from_inner)
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.monte_carlo._engine", "estimate_panel")]
#[pyfunction]
#[pyo3(signature = (estimates, reference=None))]
#[pyo3(text_signature = "(estimates, reference=None)")]
fn estimate_panel(
    estimates: Vec<PyRef<'_, super::results::PyMoneyEstimate>>,
    reference: Option<f64>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let estimates: Vec<_> = estimates.iter().map(|e| e.inner.clone()).collect();
    let table = finstack_quant_models::monte_carlo::results::estimate_panel(&estimates, reference)
        .map_err(core_to_py)?;
    crate::bindings::core::table::PyArrowTable::from_envelope(&table)
}

pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(simulate_paths, m)?)?;
    m.add_function(wrap_pyfunction!(strong_error_table, m)?)?;
    m.add_function(wrap_pyfunction!(estimate_panel, m)?)?;
    m.add_function(wrap_pyfunction!(price_heston, m)?)?;
    Ok(())
}
