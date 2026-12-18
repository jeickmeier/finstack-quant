//! Python bindings for hierarchical duration-cell x sector grid attribution.
//!
//! Binds `finstack_quant_portfolio::grid_attribution::grid_attribution` (Dynkin, Hyman &
//! Vankudre 1998, Appendix A). The typed entry points return `Py*` wrappers;
//! Result wrappers serialize through the canonical Rust wire format.

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyModule};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::{core_to_py, portfolio_to_py};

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

wire_methods!(
    PyGridAttributionResult,
    finstack_quant_portfolio::grid_attribution::GridAttributionResult,
    "GridAttributionResult",
    module = "finstack_quant.portfolio._grid_attribution"
);
py_getters!(PyGridAttributionResult("GridAttributionResult", module = "finstack_quant.portfolio._grid_attribution") |s| {
    portfolio_return -> f64 = s.inner.portfolio_return;
    benchmark_return -> f64 = s.inner.benchmark_return;
    active_return -> f64 = s.inner.active_return;
    total_curve -> f64 = s.inner.total_curve;
    total_sector -> f64 = s.inner.total_sector;
    total_selection -> f64 = s.inner.total_selection;
});
serde_getters!(
    PyGridAttributionResult(
        "GridAttributionResult",
        module = "finstack_quant.portfolio._grid_attribution"
    ) | s
        | {
            source = &s.inner.source;
            curve_effects = &s.inner.curve_effects;
            sector_effects = &s.inner.sector_effects;
        }
);
serde_repr!(PyGridAttributionResult, "GridAttributionResult");

#[pymethods]
impl PyGridAttributionResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._grid_attribution", "GridAttributionResult.to_sector_effects_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_sector_effects_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_sector_effects_table().map_err(core_to_py)?)
    }
}

impl PyGridAttributionResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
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

wire_methods!(
    PyGridCarinoLinkedResult,
    finstack_quant_portfolio::grid_attribution::GridCarinoLinkedResult,
    "GridCarinoLinkedResult",
    module = "finstack_quant.portfolio._grid_attribution"
);
py_getters!(PyGridCarinoLinkedResult("GridCarinoLinkedResult", module = "finstack_quant.portfolio._grid_attribution") |s| {
    portfolio_return_compounded -> f64 = s.inner.portfolio_return_compounded;
    benchmark_return_compounded -> f64 = s.inner.benchmark_return_compounded;
    active_return_compounded -> f64 = s.inner.active_return_compounded;
    linked_curve -> f64 = s.inner.linked_curve;
    linked_sector -> f64 = s.inner.linked_sector;
    linked_selection -> f64 = s.inner.linked_selection;
});
serde_getters!(
    PyGridCarinoLinkedResult(
        "GridCarinoLinkedResult",
        module = "finstack_quant.portfolio._grid_attribution"
    ) | s
        | {
            periods = &s.inner.periods;
        }
);
serde_repr!(PyGridCarinoLinkedResult, "GridCarinoLinkedResult");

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
#[pyo3(text_signature = "(portfolio, benchmark, config)")]
fn grid_attribution(
    py: Python<'_>,
    portfolio: &Bound<'_, PyAny>,
    benchmark: &Bound<'_, PyAny>,
    config: &Bound<'_, PyAny>,
) -> PyResult<PyGridAttributionResult> {
    let portfolio: Vec<finstack_quant_portfolio::grid_attribution::GridPosition> =
        extract_records(py, portfolio, "portfolio")?;
    let benchmark: Vec<finstack_quant_portfolio::grid_attribution::GridPosition> =
        extract_records(py, benchmark, "benchmark")?;
    let config: finstack_quant_portfolio::grid_attribution::GridAttributionConfig =
        crate::bindings::json_bridge::py_to_serde(py, config, "config")?;
    Ok(PyGridAttributionResult {
        inner: py.detach(move || {
            finstack_quant_portfolio::grid_attribution::grid_attribution(
                &portfolio, &benchmark, &config,
            )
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
    let periods: Vec<finstack_quant_portfolio::grid_attribution::GridAttributionResult> =
        if let Ok(typed) = periods.extract::<Vec<PyRef<'_, PyGridAttributionResult>>>() {
            typed.into_iter().map(|item| item.inner.clone()).collect()
        } else {
            extract_records(py, periods, "periods")?
        };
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
