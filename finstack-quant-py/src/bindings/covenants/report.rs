//! `CovenantReport` Python wrapper.

use super::spec::{PyComparisonRounding, opt_covenant_value_to_py};
use crate::bindings::date_utils::date_to_py;
use crate::bindings::extract::label;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, tabular_methods, wire_methods,
};
use finstack_quant_covenants::CovenantReport;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._report", "CovenantReport")]
#[pyclass(
    name = "CovenantReport",
    module = "finstack_quant.covenants",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantReport {
    pub(crate) inner: CovenantReport,
}

impl PyCovenantReport {
    pub(crate) fn from_inner(inner: CovenantReport) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCovenantReport,
    finstack_quant_covenants::CovenantReport,
    "CovenantReport",
    module = "finstack_quant.covenants._report",
    rust_json
);
py_getters!(PyCovenantReport("CovenantReport", module = "finstack_quant.covenants._report") |s| {
    covenant_id -> &str = &s.inner.covenant_id;
    covenant_type -> &str = &s.inner.covenant_type;
    scope -> PyResult<String> = label(&s.inner.scope);
    outcome -> PyResult<String> = label(&s.inner.outcome);
    passed -> Option<bool> = s.inner.passed();
    is_actual -> Option<bool> = s.inner.is_actual;
    threshold_source -> PyResult<Option<String>> = s.inner.threshold_source.as_ref().map(label).transpose();
    headroom -> Option<f64> = s.inner.headroom;
    headroom_overflow -> PyResult<Option<String>> = s.inner.headroom_overflow.as_ref().map(label).transpose();
    indeterminate_reason -> PyResult<Option<String>> = s.inner.indeterminate_reason.as_ref().map(label).transpose();
    missing_metric -> Option<&str> = s.inner.missing_metric.as_deref();
    applied_rounding -> Option<PyComparisonRounding> = s.inner.applied_rounding.map(PyComparisonRounding::from_inner);
    source_id -> Option<&str> = s.inner.source_id.as_deref();
    details -> Option<&str> = s.inner.details.as_deref();
});
py_py_getters!(PyCovenantReport("CovenantReport", module = "finstack_quant.covenants._report") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
    actual_value -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_covenant_value_to_py(py, s.inner.actual_value);
    threshold -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_covenant_value_to_py(py, s.inner.threshold);
    headroom_raw -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_covenant_value_to_py(py, s.inner.headroom_raw);
});
serde_getters!(
    PyCovenantReport(
        "CovenantReport",
        module = "finstack_quant.covenants._report"
    ) | s
        | {
            cure_status = &s.inner.cure_status;
            meta = &s.inner.meta;
        }
);

crate::bindings::macros::serde_repr!(PyCovenantReport, "CovenantReport", field_order);

tabular_methods!(
    PyCovenantReport,
    "CovenantReport",
    module = "finstack_quant.covenants._report",
    table = to_table
);
