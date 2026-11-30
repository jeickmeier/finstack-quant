//! `CovenantReport` Python wrapper.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, serde_getters, tabular_methods, wire_methods};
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

wire_methods!(
    PyCovenantReport,
    finstack_quant_covenants::CovenantReport,
    "CovenantReport",
    module = "finstack_quant.covenants._report"
);
py_getters!(PyCovenantReport("CovenantReport", module = "finstack_quant.covenants._report") |s| {
    covenant_type -> &str = &s.inner.covenant_type;
    covenant_id -> Option<&str> = s.inner.covenant_id.as_deref();
    passed -> bool = s.inner.passed;
    actual_value -> Option<f64> = s.inner.actual_value;
    threshold -> Option<f64> = s.inner.threshold;
    details -> Option<&str> = s.inner.details.as_deref();
    headroom -> Option<f64> = s.inner.headroom;
    headroom_raw -> Option<f64> = s.inner.headroom_raw;
});
serde_getters!(
    PyCovenantReport(
        "CovenantReport",
        module = "finstack_quant.covenants._report"
    ) | s
        | {
            meta = &s.inner.meta;
        }
);

#[pymethods]
impl PyCovenantReport {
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
