//! Python bindings for Brinson-Fachler attribution.
//!
//! The entry points (`brinson_fachler`, `carino_link`, `brinson_linked`) return `Py*` wrappers
//! over the canonical Rust results; each wrapper's `to_json()` gives the exact
//! JSON wire string for pipelines that exchange documents.

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyList, PyModule};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::{core_to_py, portfolio_to_py};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "BrinsonPeriodResult")]
#[pyclass(
    name = "BrinsonPeriodResult",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyBrinsonPeriodResult {
    pub(crate) inner: finstack_quant_portfolio::brinson::BrinsonPeriodResult,
}

wire_methods!(
    PyBrinsonPeriodResult,
    finstack_quant_portfolio::brinson::BrinsonPeriodResult,
    "BrinsonPeriodResult",
    module = "finstack_quant.portfolio._brinson"
);
py_getters!(PyBrinsonPeriodResult("BrinsonPeriodResult", module = "finstack_quant.portfolio._brinson") |s| {
    total_allocation -> f64 = s.inner.total_allocation;
    total_selection -> f64 = s.inner.total_selection;
    total_interaction -> f64 = s.inner.total_interaction;
    portfolio_return -> f64 = s.inner.portfolio_return;
    benchmark_return -> f64 = s.inner.benchmark_return;
    total_excess_return -> f64 = s.inner.total_excess_return;
});
serde_getters!(
    PyBrinsonPeriodResult(
        "BrinsonPeriodResult",
        module = "finstack_quant.portfolio._brinson"
    ) | s
        | {
            sectors = &s.inner.sectors;
        }
);
serde_repr!(PyBrinsonPeriodResult, "BrinsonPeriodResult");

impl PyBrinsonPeriodResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyBrinsonPeriodResult,
    "BrinsonPeriodResult",
    module = "finstack_quant.portfolio._brinson"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "CarinoLinkedAttribution")]
#[pyclass(
    name = "CarinoLinkedAttribution",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCarinoLinkedAttribution {
    pub(crate) inner: finstack_quant_portfolio::brinson::CarinoLinkedAttribution,
}

wire_methods!(
    PyCarinoLinkedAttribution,
    finstack_quant_portfolio::brinson::CarinoLinkedAttribution,
    "CarinoLinkedAttribution",
    module = "finstack_quant.portfolio._brinson"
);
py_getters!(PyCarinoLinkedAttribution("CarinoLinkedAttribution", module = "finstack_quant.portfolio._brinson") |s| {
    portfolio_return_compounded -> f64 = s.inner.portfolio_return_compounded;
    benchmark_return_compounded -> f64 = s.inner.benchmark_return_compounded;
    linked_allocation -> f64 = s.inner.linked_allocation;
    linked_selection -> f64 = s.inner.linked_selection;
    linked_interaction -> f64 = s.inner.linked_interaction;
});
serde_getters!(
    PyCarinoLinkedAttribution(
        "CarinoLinkedAttribution",
        module = "finstack_quant.portfolio._brinson"
    ) | s
        | {
            periods = &s.inner.periods;
            linked_sectors = &s.inner.linked_sectors;
        }
);
serde_repr!(PyCarinoLinkedAttribution, "CarinoLinkedAttribution");

impl PyCarinoLinkedAttribution {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyCarinoLinkedAttribution,
    "CarinoLinkedAttribution",
    module = "finstack_quant.portfolio._brinson"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "brinson_fachler")]
#[pyfunction]
#[pyo3(text_signature = "(sectors)")]
fn brinson_fachler(py: Python<'_>, sectors: &Bound<'_, PyAny>) -> PyResult<PyBrinsonPeriodResult> {
    let sectors: Vec<finstack_quant_portfolio::brinson::SectorPeriod> =
        extract_records(py, sectors, "sectors")?;
    Ok(PyBrinsonPeriodResult {
        inner: py.detach(move || {
            finstack_quant_portfolio::brinson::brinson_fachler(&sectors).map_err(portfolio_to_py)
        })?,
    })
}
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "carino_link")]
#[pyfunction]
#[pyo3(text_signature = "(periods)")]
fn carino_link(py: Python<'_>, periods: &Bound<'_, PyAny>) -> PyResult<PyCarinoLinkedAttribution> {
    if let Ok(typed) = periods.extract::<Vec<PyRef<'_, PyBrinsonPeriodResult>>>() {
        let items: Vec<_> = typed.into_iter().map(|item| item.inner.clone()).collect();
        return Ok(PyCarinoLinkedAttribution {
            inner: py
                .detach(move || finstack_quant_portfolio::brinson::carino_link(&items))
                .map_err(portfolio_to_py)?,
        });
    }
    let periods: Vec<finstack_quant_portfolio::brinson::BrinsonPeriodResult> =
        extract_records(py, periods, "periods")?;
    Ok(PyCarinoLinkedAttribution {
        inner: py.detach(move || {
            finstack_quant_portfolio::brinson::carino_link(&periods).map_err(portfolio_to_py)
        })?,
    })
}
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "brinson_linked")]
#[pyfunction]
#[pyo3(text_signature = "(periods)")]
fn brinson_linked(
    py: Python<'_>,
    periods: &Bound<'_, PyAny>,
) -> PyResult<PyCarinoLinkedAttribution> {
    use finstack_quant_portfolio::brinson::{SectorPeriod, brinson_linked_from_rows};

    if let Some(records) = crate::bindings::dataframe_utils::table_to_py_records(py, periods)? {
        let rows: Vec<Bound<'_, PyDict>> = records.extract()?;
        let mut observations = Vec::with_capacity(rows.len());
        for row in rows {
            let fields = row.copy()?;
            let period = fields
                .call_method1("pop", ("period",))
                .map_err(|_| {
                    crate::errors::value_error(
                        "brinson_linked expects a 'period' column when given a single DataFrame",
                    )
                })?
                .str()?
                .to_string();
            observations.push((period, fields));
        }
        let paired_records = PyList::new(py, observations)?;
        let observations = crate::bindings::module_utils::py_to_serde(
            py,
            paired_records.as_any(),
            "Brinson sector periods",
        )?;
        let inner = py
            .detach(move || brinson_linked_from_rows(observations))
            .map_err(portfolio_to_py)?;
        return Ok(PyCarinoLinkedAttribution { inner });
    }
    let periods: Vec<Vec<SectorPeriod>> = extract_records(py, periods, "periods")?;
    Ok(PyCarinoLinkedAttribution {
        inner: py.detach(move || {
            finstack_quant_portfolio::brinson::brinson_linked(&periods).map_err(portfolio_to_py)
        })?,
    })
}
/// Register Brinson attribution functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyBrinsonPeriodResult>()?;
    m.add_class::<PyCarinoLinkedAttribution>()?;
    m.add_function(wrap_pyfunction!(brinson_fachler, m)?)?;
    m.add_function(wrap_pyfunction!(carino_link, m)?)?;
    m.add_function(wrap_pyfunction!(brinson_linked, m)?)?;
    Ok(())
}
