//! Dated financial reviews and borrower downside scenarios.

use crate::bindings::json_bridge::{py_to_serde, serde_to_py};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_statements_analytics::analysis;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.statements_analytics._review", "financial_review")]
#[pyfunction]
fn financial_review<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: analysis::FinancialReviewSpec =
        py_to_serde(py, spec.as_any(), "FinancialReviewSpec")?;
    let review = py
        .detach(|| analysis::financial_review(&spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &review)
}

#[doc = pydoc!("finstack_quant.statements_analytics._review", "credit_downside")]
#[pyfunction]
fn credit_downside<'py>(py: Python<'py>, spec: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyAny>> {
    let spec: analysis::CreditDownsideSpec = py_to_serde(py, spec.as_any(), "CreditDownsideSpec")?;
    let downside = py
        .detach(|| analysis::credit_downside(&spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &downside)
}

pub(super) fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(financial_review, m)?)?;
    m.add_function(wrap_pyfunction!(credit_downside, m)?)?;
    Ok(())
}
