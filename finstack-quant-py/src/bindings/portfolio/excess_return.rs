//! Python bindings for duration-matched credit excess returns.
//!
//! Binds `finstack_quant_portfolio::excess_return`: duration-cell base-return
//! tables built either from a reference universe (Dynkin, Hyman & Vankudre
//! 1998, Appendix B) or from discount-curve snapshots, plus position-level
//! duration-matched excess returns measured against either table. The entry
//! points return typed `Py*` wrappers. The curve-snapshot path takes typed
//! `DiscountCurve` objects directly (same pattern as the XVA bindings in
//! `crate::bindings::margin::xva`).

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyModule};

use crate::bindings::core::market_data::curves::PyDiscountCurve;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{extract_records, extract_typed_or_records};
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::{core_to_py, portfolio_to_py};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "DurationCellTable")]
#[pyclass(
    name = "DurationCellTable",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyDurationCellTable {
    pub(crate) inner: finstack_quant_portfolio::excess_return::DurationCellTable,
}

wire_methods!(
    PyDurationCellTable,
    finstack_quant_portfolio::excess_return::DurationCellTable,
    "DurationCellTable",
    module = "finstack_quant.portfolio._excess_return"
);
py_getters!(PyDurationCellTable("DurationCellTable", module = "finstack_quant.portfolio._excess_return") |s| {
    base_label -> String = s.inner.base_label.clone();
});
serde_getters!(
    PyDurationCellTable(
        "DurationCellTable",
        module = "finstack_quant.portfolio._excess_return"
    ) | s
        | {
            cells = &s.inner.cells;
        }
);
serde_repr!(PyDurationCellTable, "DurationCellTable");

impl PyDurationCellTable {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyDurationCellTable,
    "DurationCellTable",
    module = "finstack_quant.portfolio._excess_return"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "ExcessReturnResult")]
#[pyclass(
    name = "ExcessReturnResult",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyExcessReturnResult {
    pub(crate) inner: finstack_quant_portfolio::excess_return::ExcessReturnResult,
}

wire_methods!(
    PyExcessReturnResult,
    finstack_quant_portfolio::excess_return::ExcessReturnResult,
    "ExcessReturnResult",
    module = "finstack_quant.portfolio._excess_return"
);
py_getters!(PyExcessReturnResult("ExcessReturnResult", module = "finstack_quant.portfolio._excess_return") |s| {
    base_label -> String = s.inner.base_label.clone();
    portfolio_total_return -> f64 = s.inner.portfolio_total_return;
    portfolio_base_return -> f64 = s.inner.portfolio_base_return;
    portfolio_excess_return -> f64 = s.inner.portfolio_excess_return;
});
serde_getters!(
    PyExcessReturnResult(
        "ExcessReturnResult",
        module = "finstack_quant.portfolio._excess_return"
    ) | s
        | {
            positions = &s.inner.positions;
        }
);
serde_repr!(PyExcessReturnResult, "ExcessReturnResult");

impl PyExcessReturnResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyExcessReturnResult,
    "ExcessReturnResult",
    module = "finstack_quant.portfolio._excess_return"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "cell_returns_from_reference")]
#[pyfunction]
#[pyo3(text_signature = "(reference, base_label, config)")]
fn cell_returns_from_reference(
    py: Python<'_>,
    reference: &Bound<'_, PyAny>,
    base_label: &str,
    config: &Bound<'_, PyAny>,
) -> PyResult<PyDurationCellTable> {
    let reference: Vec<finstack_quant_portfolio::excess_return::ReferenceReturn> =
        extract_records(py, reference, "reference")?;
    let config = extract_records(py, config, "config")?;
    Ok(PyDurationCellTable {
        inner: py.detach(move || {
            finstack_quant_portfolio::excess_return::cell_returns_from_reference(
                &reference, base_label, &config,
            )
            .map_err(portfolio_to_py)
        })?,
    })
}
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "cell_returns_from_curves")]
#[pyfunction]
#[pyo3(text_signature = "(start, end, horizon_years, max_duration, base_label, config)")]
fn cell_returns_from_curves(
    py: Python<'_>,
    start: &PyDiscountCurve,
    end: &PyDiscountCurve,
    horizon_years: f64,
    max_duration: f64,
    base_label: &str,
    config: &Bound<'_, PyAny>,
) -> PyResult<PyDurationCellTable> {
    let config = extract_records(py, config, "config")?;
    let start_curve = std::sync::Arc::clone(&start.inner);
    let end_curve = std::sync::Arc::clone(&end.inner);
    Ok(PyDurationCellTable {
        inner: py.detach(move || {
            finstack_quant_portfolio::excess_return::cell_returns_from_curves(
                &start_curve,
                &end_curve,
                horizon_years,
                max_duration,
                base_label,
                &config,
            )
            .map_err(portfolio_to_py)
        })?,
    })
}
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "excess_returns")]
#[pyfunction]
#[pyo3(text_signature = "(positions, table)")]
fn excess_returns(
    py: Python<'_>,
    positions: &Bound<'_, PyAny>,
    table: &Bound<'_, PyAny>,
) -> PyResult<PyExcessReturnResult> {
    let positions: Vec<finstack_quant_portfolio::excess_return::ExcessReturnPosition> =
        extract_records(py, positions, "positions")?;
    let table: finstack_quant_portfolio::excess_return::DurationCellTable =
        extract_typed_or_records::<PyDurationCellTable, _>(py, table, "table", |t| {
            t.inner.clone()
        })?;
    Ok(PyExcessReturnResult {
        inner: py.detach(move || {
            finstack_quant_portfolio::excess_return::excess_returns(&positions, &table)
                .map_err(portfolio_to_py)
        })?,
    })
}
/// Register duration-matched credit excess return functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyDurationCellTable>()?;
    m.add_class::<PyExcessReturnResult>()?;
    m.add_function(wrap_pyfunction!(cell_returns_from_reference, m)?)?;
    m.add_function(wrap_pyfunction!(cell_returns_from_curves, m)?)?;
    m.add_function(wrap_pyfunction!(excess_returns, m)?)?;
    Ok(())
}
