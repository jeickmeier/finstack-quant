//! The published curve and the query that reads it.

use super::spec::PyModelSpec;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::json_bridge::extract_typed_or_serde;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, wire_methods,
};
use crate::errors::{contract_to_py, core_to_py};
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_curve_fit::{CurveQuery, Outcome, PublishedCurve};
use pyo3::prelude::*;
use std::collections::BTreeMap;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._publish", "CurveQuery")]
#[pyclass(name = "CurveQuery", module = "finstack_quant.curve_fit", frozen, eq)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyCurveQuery {
    /// Inner query.
    pub(crate) inner: CurveQuery,
}

#[pymethods]
impl PyCurveQuery {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._publish", "CurveQuery.__init__")]
    #[new]
    #[pyo3(signature = (cohort, x, levels=None), text_signature = "(cohort, x, levels=None)")]
    fn new(cohort: String, x: f64, levels: Option<BTreeMap<String, String>>) -> Self {
        Self {
            inner: CurveQuery {
                cohort,
                x,
                levels: levels.unwrap_or_default(),
            },
        }
    }

    fn __repr__(&self) -> String {
        format!(
            "CurveQuery(cohort={:?}, x={:?}, levels={:?})",
            self.inner.cohort, self.inner.x, self.inner.levels
        )
    }
}

py_getters!(
    PyCurveQuery("CurveQuery", module = "finstack_quant.curve_fit._publish") | s | {
        cohort -> String = s.inner.cohort.clone();
        x -> f64 = s.inner.x;
        levels -> BTreeMap<String, String> = s.inner.levels.clone();
    }
);
wire_methods!(
    PyCurveQuery,
    CurveQuery,
    "CurveQuery",
    module = "finstack_quant.curve_fit._publish"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._publish", "PublishedCurve")]
#[pyclass(
    name = "PublishedCurve",
    module = "finstack_quant.curve_fit",
    frozen,
    eq
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyPublishedCurve {
    /// Inner validated curve.
    pub(crate) inner: PublishedCurve,
}

impl PyPublishedCurve {
    pub(crate) fn from_inner(inner: PublishedCurve) -> Self {
        Self { inner }
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        py.detach(|| PublishedCurve::from_slice_strict(json.as_bytes(), &LoadLimits::default()))
            .map(Self::from_inner)
            .map_err(|error| contract_to_py(py, error))
    }
}

#[pymethods]
impl PyPublishedCurve {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._publish", "PublishedCurve.value")]
    #[pyo3(text_signature = "($self, query)")]
    fn value(&self, query: &Bound<'_, PyAny>) -> PyResult<f64> {
        let query: CurveQuery =
            extract_typed_or_serde(query, "curve query", |query: &PyCurveQuery| {
                query.inner.clone()
            })?;
        self.inner.value(&query).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._publish", "PublishedCurve.get_curve_rows")]
    #[pyo3(text_signature = "($self)")]
    fn get_curve_rows(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.get_curve_rows().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._publish", "PublishedCurve.get_effect_rows")]
    #[pyo3(text_signature = "($self)")]
    fn get_effect_rows(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.get_effect_rows().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        let published = self
            .inner
            .cohorts
            .iter()
            .filter(|cohort| cohort.summary.outcome == Outcome::Converged {})
            .count();
        format!(
            "PublishedCurve(as_of={}, cohorts={}, published={published})",
            self.inner.as_of,
            self.inner.cohorts.len()
        )
    }
}

py_getters!(
    PyPublishedCurve("PublishedCurve", module = "finstack_quant.curve_fit._publish") | s | {
        spec -> PyModelSpec = PyModelSpec::from_inner(s.inner.spec.clone());
    }
);
py_py_getters!(
    PyPublishedCurve("PublishedCurve", module = "finstack_quant.curve_fit._publish") | s, py, 'py | {
        as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
    }
);
serde_getters!(
    PyPublishedCurve(
        "PublishedCurve",
        module = "finstack_quant.curve_fit._publish"
    ) | s
        | {
            cohorts = &s.inner.cohorts;
            shared_degrees_of_freedom = &s.inner.shared_degrees_of_freedom;
            constraints = &s.inner.constraints;
        }
);
plot_accessor!(
    PyPublishedCurve,
    "PublishedCurve",
    module = "finstack_quant.curve_fit._publish"
);
wire_methods!(
    PyPublishedCurve,
    "PublishedCurve",
    module = "finstack_quant.curve_fit._publish",
    decode = decode_json
);
