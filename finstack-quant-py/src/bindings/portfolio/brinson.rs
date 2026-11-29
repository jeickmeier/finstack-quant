//! Python bindings for Brinson-Fachler attribution.
//!
//! The entry points (`brinson_fachler`, `carino_link`, `brinson_linked`) return `Py*` wrappers
//! over the canonical Rust results; each wrapper's `to_json()` gives the exact
//! JSON wire string for pipelines that exchange documents.

use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyList, PyModule};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_records;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::table_builders::serde_rows_to_arrow_table;
use crate::errors::portfolio_to_py;

/// Column schema shared by [`PyBrinsonPeriodResult::to_arrow_table`] and
/// [`PyCarinoLinkedAttribution::to_arrow_table`] (both tables are sector-effect
/// tables).
const SECTOR_EFFECT_COLUMNS: &[(&str, &str)] = &[
    ("sector", "str"),
    ("allocation", "float64"),
    ("selection", "float64"),
    ("interaction", "float64"),
    ("total", "float64"),
];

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

crate::bindings::macros::wire_methods!(
    PyBrinsonPeriodResult,
    finstack_quant_portfolio::brinson::BrinsonPeriodResult,
    "BrinsonPeriodResult",
    module = "finstack_quant.portfolio._brinson"
);

#[pymethods]
impl PyBrinsonPeriodResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "BrinsonPeriodResult.sectors")]
    #[getter]
    fn sectors<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.sectors)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "BrinsonPeriodResult.total_allocation")]
    #[getter]
    fn total_allocation(&self) -> f64 {
        self.inner.total_allocation
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "BrinsonPeriodResult.total_selection")]
    #[getter]
    fn total_selection(&self) -> f64 {
        self.inner.total_selection
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "BrinsonPeriodResult.total_interaction")]
    #[getter]
    fn total_interaction(&self) -> f64 {
        self.inner.total_interaction
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "BrinsonPeriodResult.portfolio_return")]
    #[getter]
    fn portfolio_return(&self) -> f64 {
        self.inner.portfolio_return
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "BrinsonPeriodResult.benchmark_return")]
    #[getter]
    fn benchmark_return(&self) -> f64 {
        self.inner.benchmark_return
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "BrinsonPeriodResult.total_excess_return")]
    #[getter]
    fn total_excess_return(&self) -> f64 {
        self.inner.total_excess_return
    }

    fn __repr__(&self) -> String {
        format!(
            "BrinsonPeriodResult(sectors={}, total_excess_return={})",
            self.inner.sectors.len(),
            self.inner.total_excess_return,
        )
    }
}

impl PyBrinsonPeriodResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        serde_rows_to_arrow_table(&self.inner.sectors, SECTOR_EFFECT_COLUMNS)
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

crate::bindings::macros::wire_methods!(
    PyCarinoLinkedAttribution,
    finstack_quant_portfolio::brinson::CarinoLinkedAttribution,
    "CarinoLinkedAttribution",
    module = "finstack_quant.portfolio._brinson"
);

#[pymethods]
impl PyCarinoLinkedAttribution {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "CarinoLinkedAttribution.periods")]
    #[getter]
    fn periods<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.periods)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "CarinoLinkedAttribution.portfolio_return_compounded")]
    #[getter]
    fn portfolio_return_compounded(&self) -> f64 {
        self.inner.portfolio_return_compounded
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "CarinoLinkedAttribution.benchmark_return_compounded")]
    #[getter]
    fn benchmark_return_compounded(&self) -> f64 {
        self.inner.benchmark_return_compounded
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "CarinoLinkedAttribution.linked_sectors")]
    #[getter]
    fn linked_sectors<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.linked_sectors)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "CarinoLinkedAttribution.linked_allocation")]
    #[getter]
    fn linked_allocation(&self) -> f64 {
        self.inner.linked_allocation
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "CarinoLinkedAttribution.linked_selection")]
    #[getter]
    fn linked_selection(&self) -> f64 {
        self.inner.linked_selection
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._brinson", "CarinoLinkedAttribution.linked_interaction")]
    #[getter]
    fn linked_interaction(&self) -> f64 {
        self.inner.linked_interaction
    }

    fn __repr__(&self) -> String {
        format!(
            "CarinoLinkedAttribution(periods={}, sectors={})",
            self.inner.periods.len(),
            self.inner.linked_sectors.len(),
        )
    }
}

impl PyCarinoLinkedAttribution {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        serde_rows_to_arrow_table(&self.inner.linked_sectors, SECTOR_EFFECT_COLUMNS)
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
