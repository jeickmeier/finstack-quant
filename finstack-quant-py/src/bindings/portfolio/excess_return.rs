//! Python bindings for duration-matched credit excess returns.
//!
//! Binds `finstack_quant_portfolio::excess_return`: duration-cell base-return
//! tables built either from a reference universe (Dynkin, Hyman & Vankudre
//! 1998, Appendix B) or from discount-curve snapshots, plus position-level
//! duration-matched excess returns measured against either table. The typed
//! entry points return `Py*` wrappers; the paired `*_json` functions keep the
//! exact JSON wire strings. The curve-snapshot path takes typed
//! `DiscountCurve` objects directly (same pattern as the XVA bindings in
//! `crate::bindings::margin::xva`).

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyModule};

use crate::bindings::core::market_data::curves::PyDiscountCurve;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::table_builders::serde_rows_to_arrow_table;
use crate::errors::portfolio_to_py;

/// Column schema for [`PyDurationCellTable::to_arrow_table`].
const CELL_COLUMNS: &[(&str, &str)] = &[
    ("label", "str"),
    ("lower", "float64"),
    ("upper", "float64"),
    ("base_return", "float64"),
    ("observed", "bool"),
];

/// Column schema for [`PyExcessReturnResult::to_arrow_table`].
const POSITION_EXCESS_COLUMNS: &[(&str, &str)] = &[
    ("id", "str"),
    ("cell", "str"),
    ("base_return", "float64"),
    ("excess_return", "float64"),
];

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

crate::bindings::macros::wire_methods!(
    PyDurationCellTable,
    finstack_quant_portfolio::excess_return::DurationCellTable,
    "DurationCellTable",
    module = "finstack_quant.portfolio._excess_return"
);

#[pymethods]
impl PyDurationCellTable {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "DurationCellTable.base_label")]
    #[getter]
    fn base_label(&self) -> String {
        self.inner.base_label.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "DurationCellTable.cells")]
    #[getter]
    fn cells<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.cells)
    }

    fn __repr__(&self) -> String {
        format!(
            "DurationCellTable(base_label={:?}, cells={})",
            self.inner.base_label,
            self.inner.cells.len(),
        )
    }
}

impl PyDurationCellTable {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        serde_rows_to_arrow_table(&self.inner.cells, CELL_COLUMNS)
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

crate::bindings::macros::wire_methods!(
    PyExcessReturnResult,
    finstack_quant_portfolio::excess_return::ExcessReturnResult,
    "ExcessReturnResult",
    module = "finstack_quant.portfolio._excess_return"
);

#[pymethods]
impl PyExcessReturnResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "ExcessReturnResult.base_label")]
    #[getter]
    fn base_label(&self) -> String {
        self.inner.base_label.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "ExcessReturnResult.positions")]
    #[getter]
    fn positions<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.positions)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "ExcessReturnResult.portfolio_total_return")]
    #[getter]
    fn portfolio_total_return(&self) -> f64 {
        self.inner.portfolio_total_return
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "ExcessReturnResult.portfolio_base_return")]
    #[getter]
    fn portfolio_base_return(&self) -> f64 {
        self.inner.portfolio_base_return
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._excess_return", "ExcessReturnResult.portfolio_excess_return")]
    #[getter]
    fn portfolio_excess_return(&self) -> f64 {
        self.inner.portfolio_excess_return
    }

    fn __repr__(&self) -> String {
        format!(
            "ExcessReturnResult(positions={}, portfolio_excess_return={})",
            self.inner.positions.len(),
            self.inner.portfolio_excess_return,
        )
    }
}

impl PyExcessReturnResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        serde_rows_to_arrow_table(&self.inner.positions, POSITION_EXCESS_COLUMNS)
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
    let table = if let Ok(typed) = table.cast::<PyDurationCellTable>() {
        typed.try_borrow()?.inner.clone()
    } else {
        extract_records(py, table, "table")?
    };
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
