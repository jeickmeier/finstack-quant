//! `CovenantReport` Python wrapper.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use finstack_quant_covenants::CovenantReport;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport")]
#[pyclass(
    name = "CovenantReport",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantReport {
    pub(crate) inner: CovenantReport,
}

crate::bindings::macros::wire_methods!(
    PyCovenantReport,
    finstack_quant_covenants::CovenantReport,
    "CovenantReport",
    module = "finstack_quant.covenants._report"
);
crate::bindings::macros::py_getters!(PyCovenantReport |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport.covenant_type")]
    covenant_type -> &str = &s.inner.covenant_type;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport.covenant_id")]
    covenant_id -> Option<&str> = s.inner.covenant_id.as_deref();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport.passed")]
    passed -> bool = s.inner.passed;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport.actual_value")]
    actual_value -> Option<f64> = s.inner.actual_value;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport.threshold")]
    threshold -> Option<f64> = s.inner.threshold;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport.details")]
    details -> Option<&str> = s.inner.details.as_deref();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport.headroom")]
    headroom -> Option<f64> = s.inner.headroom;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport.headroom_raw")]
    headroom_raw -> Option<f64> = s.inner.headroom_raw;
});

#[pymethods]
impl PyCovenantReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta)
    }

    fn __repr__(&self) -> String {
        fn opt(value: Option<f64>) -> String {
            value.map_or("None".to_string(), |v| v.to_string())
        }
        format!(
            "CovenantReport(covenant_id={}, covenant_type={:?}, passed={}, actual_value={}, threshold={}, headroom={})",
            self.inner
                .covenant_id
                .as_deref()
                .map_or("None".to_string(), |id| format!("{id:?}")),
            self.inner.covenant_type,
            crate::bindings::repr_support::py_bool(self.inner.passed),
            opt(self.inner.actual_value),
            opt(self.inner.threshold),
            opt(self.inner.headroom),
        )
    }
}

impl PyCovenantReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCovenantReport,
    "CovenantReport",
    module = "finstack_quant.covenants._report"
);
