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

#[doc = pydoc!("finstack_quant.statements_analytics._review", "credit_watchlist")]
#[pyfunction]
fn credit_watchlist<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: analysis::CreditWatchlistSpec =
        py_to_serde(py, spec.as_any(), "CreditWatchlistSpec")?;
    let rows = py
        .detach(|| analysis::credit_watchlist(&spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &rows)
}

#[doc = pydoc!("finstack_quant.statements_analytics._review", "financial_review_table")]
#[pyfunction]
fn financial_review_table(
    py: Python<'_>,
    review: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let review: analysis::FinancialReview = py_to_serde(py, review, "FinancialReview")?;
    crate::bindings::core::table::PyArrowTable::from_envelope(
        &review.to_table().map_err(core_to_py)?,
    )
}

#[doc = pydoc!("finstack_quant.statements_analytics._review", "financial_review_variance_table")]
#[pyfunction]
fn financial_review_variance_table(
    py: Python<'_>,
    review: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let review: analysis::FinancialReview = py_to_serde(py, review, "FinancialReview")?;
    crate::bindings::core::table::PyArrowTable::from_envelope(
        &review.to_variance_table().map_err(core_to_py)?,
    )
}

#[doc = pydoc!("finstack_quant.statements_analytics._review", "financial_review_flags_table")]
#[pyfunction]
fn financial_review_flags_table(
    py: Python<'_>,
    review: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let review: analysis::FinancialReview = py_to_serde(py, review, "FinancialReview")?;
    crate::bindings::core::table::PyArrowTable::from_envelope(
        &review.to_flags_table().map_err(core_to_py)?,
    )
}

#[doc = pydoc!("finstack_quant.statements_analytics._review", "credit_downside_table")]
#[pyfunction]
fn credit_downside_table(
    py: Python<'_>,
    downside: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let downside: analysis::CreditDownside = py_to_serde(py, downside, "CreditDownside")?;
    crate::bindings::core::table::PyArrowTable::from_envelope(
        &downside.to_table().map_err(core_to_py)?,
    )
}

pub(super) fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(financial_review, m)?)?;
    m.add_function(wrap_pyfunction!(credit_downside, m)?)?;
    m.add_function(wrap_pyfunction!(credit_watchlist, m)?)?;
    m.add_function(wrap_pyfunction!(financial_review_table, m)?)?;
    m.add_function(wrap_pyfunction!(financial_review_variance_table, m)?)?;
    m.add_function(wrap_pyfunction!(financial_review_flags_table, m)?)?;
    m.add_function(wrap_pyfunction!(credit_downside_table, m)?)?;
    Ok(())
}
