//! Python bindings for hierarchical duration-cell x sector grid attribution.
//!
//! Binds `finstack_quant_portfolio::grid_attribution::grid_attribution` (Dynkin, Hyman &
//! Vankudre 1998, Appendix A). The typed entry points return `Py*` wrappers;
//! Result wrappers serialize through the canonical Rust wire format.

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyModule};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::table_builders::serde_rows_to_arrow_table;
use crate::errors::portfolio_to_py;

/// Column schema for [`PyGridAttributionResult::to_arrow_table`] (per-cell
/// curve effects).
const GRID_CURVE_COLUMNS: &[(&str, &str)] = &[
    ("cell", "str"),
    ("portfolio_weight", "float64"),
    ("benchmark_weight", "float64"),
    ("benchmark_cell_return", "float64"),
    ("curve_effect", "float64"),
];

/// Column schema for [`PyGridAttributionResult::to_sector_effects_table`].
const GRID_SECTOR_COLUMNS: &[(&str, &str)] = &[
    ("cell", "str"),
    ("sector", "str"),
    ("allocation_effect", "float64"),
    ("selection_effect", "float64"),
];

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult")]
#[pyclass(
    name = "GridAttributionResult",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyGridAttributionResult {
    pub(crate) inner: finstack_quant_portfolio::grid_attribution::GridAttributionResult,
}

crate::bindings::macros::wire_methods!(
    PyGridAttributionResult,
    finstack_quant_portfolio::grid_attribution::GridAttributionResult,
    "GridAttributionResult",
    module = "finstack_quant.portfolio._grid_attribution"
);

#[pymethods]
impl PyGridAttributionResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult.portfolio_return")]
    #[getter]
    fn portfolio_return(&self) -> f64 {
        self.inner.portfolio_return
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult.benchmark_return")]
    #[getter]
    fn benchmark_return(&self) -> f64 {
        self.inner.benchmark_return
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult.active_return")]
    #[getter]
    fn active_return(&self) -> f64 {
        self.inner.active_return
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult.curve_effects")]
    #[getter]
    fn curve_effects<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.curve_effects)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult.sector_effects")]
    #[getter]
    fn sector_effects<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.sector_effects)
    }
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult.total_curve")]
    #[getter]
    fn total_curve(&self) -> f64 {
        self.inner.total_curve
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult.total_sector")]
    #[getter]
    fn total_sector(&self) -> f64 {
        self.inner.total_sector
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult.total_selection")]
    #[getter]
    fn total_selection(&self) -> f64 {
        self.inner.total_selection
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult.to_sector_effects_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_sector_effects_table(&self) -> PyResult<PyArrowTable> {
        serde_rows_to_arrow_table(&self.inner.sector_effects, GRID_SECTOR_COLUMNS)
    }

    fn __repr__(&self) -> String {
        format!(
            "GridAttributionResult(cells={}, active_return={})",
            self.inner.curve_effects.len(),
            self.inner.active_return,
        )
    }
}

impl PyGridAttributionResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        serde_rows_to_arrow_table(&self.inner.curve_effects, GRID_CURVE_COLUMNS)
    }
}

tabular_methods!(
    PyGridAttributionResult,
    "GridAttributionResult",
    module = "finstack_quant.portfolio._grid_attribution"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridCarinoLinkedResult")]
#[pyclass(
    name = "GridCarinoLinkedResult",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyGridCarinoLinkedResult {
    pub(crate) inner: finstack_quant_portfolio::grid_attribution::GridCarinoLinkedResult,
}

crate::bindings::macros::wire_methods!(
    PyGridCarinoLinkedResult,
    finstack_quant_portfolio::grid_attribution::GridCarinoLinkedResult,
    "GridCarinoLinkedResult",
    module = "finstack_quant.portfolio._grid_attribution"
);

#[pymethods]
impl PyGridCarinoLinkedResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridCarinoLinkedResult.periods")]
    #[getter]
    fn periods<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.periods)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridCarinoLinkedResult.portfolio_return_compounded")]
    #[getter]
    fn portfolio_return_compounded(&self) -> f64 {
        self.inner.portfolio_return_compounded
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridCarinoLinkedResult.benchmark_return_compounded")]
    #[getter]
    fn benchmark_return_compounded(&self) -> f64 {
        self.inner.benchmark_return_compounded
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridCarinoLinkedResult.linked_curve")]
    #[getter]
    fn linked_curve(&self) -> f64 {
        self.inner.linked_curve
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridCarinoLinkedResult.linked_sector")]
    #[getter]
    fn linked_sector(&self) -> f64 {
        self.inner.linked_sector
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridCarinoLinkedResult.linked_selection")]
    #[getter]
    fn linked_selection(&self) -> f64 {
        self.inner.linked_selection
    }

    fn __repr__(&self) -> String {
        format!(
            "GridCarinoLinkedResult(periods={}, linked_selection={})",
            self.inner.periods.len(),
            self.inner.linked_selection,
        )
    }
}

impl PyGridCarinoLinkedResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyGridCarinoLinkedResult,
    "GridCarinoLinkedResult",
    module = "finstack_quant.portfolio._grid_attribution"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "grid_attribution")]
#[pyfunction]
#[pyo3(text_signature = "(portfolio, benchmark)")]
fn grid_attribution(
    py: Python<'_>,
    portfolio: &Bound<'_, PyAny>,
    benchmark: &Bound<'_, PyAny>,
) -> PyResult<PyGridAttributionResult> {
    let portfolio: Vec<finstack_quant_portfolio::grid_attribution::GridPosition> =
        extract_records(py, portfolio, "portfolio")?;
    let benchmark: Vec<finstack_quant_portfolio::grid_attribution::GridPosition> =
        extract_records(py, benchmark, "benchmark")?;
    Ok(PyGridAttributionResult {
        inner: py.detach(move || {
            finstack_quant_portfolio::grid_attribution::grid_attribution(&portfolio, &benchmark)
                .map_err(portfolio_to_py)
        })?,
    })
}
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "grid_carino_link")]
#[pyfunction]
#[pyo3(text_signature = "(periods)")]
fn grid_carino_link(
    py: Python<'_>,
    periods: &Bound<'_, PyAny>,
) -> PyResult<PyGridCarinoLinkedResult> {
    if let Ok(typed) = periods.extract::<Vec<PyRef<'_, PyGridAttributionResult>>>() {
        let items: Vec<_> = typed.into_iter().map(|item| item.inner.clone()).collect();
        return Ok(PyGridCarinoLinkedResult {
            inner: py
                .detach(move || {
                    finstack_quant_portfolio::grid_attribution::grid_carino_link(&items)
                })
                .map_err(portfolio_to_py)?,
        });
    }
    let periods: Vec<finstack_quant_portfolio::grid_attribution::GridAttributionResult> =
        extract_records(py, periods, "periods")?;
    Ok(PyGridCarinoLinkedResult {
        inner: py.detach(move || {
            finstack_quant_portfolio::grid_attribution::grid_carino_link(&periods)
                .map_err(portfolio_to_py)
        })?,
    })
}
/// Register grid attribution functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyGridAttributionResult>()?;
    m.add_class::<PyGridCarinoLinkedResult>()?;
    m.add_function(wrap_pyfunction!(grid_attribution, m)?)?;
    m.add_function(wrap_pyfunction!(grid_carino_link, m)?)?;
    Ok(())
}
