//! Relative value report (`relative_value_report`): the comps table, peer
//! statistics, regression scatter and composite score of one subject. The request
//! is the Rust serde form, a dict, the same document WASM takes.

use super::comps::{
    PyPeerStats, PyRegressionResult, PyRelativeValueResult, extract_company_metrics,
    period_basis_label,
};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::label;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_statements_analytics::analysis::{
    self, CompanyMetrics, RelativeValueCompany, RelativeValueDimension, RelativeValueMultiple,
    RelativeValuePoint, RelativeValueReport, RelativeValueReportConfig,
};
use pyo3::prelude::*;
use pyo3::types::PyString;

#[doc = pydoc!("finstack_quant.statements_analytics._relative_value", "RelativeValueCompany")]
#[pyclass(
    module = "finstack_quant.statements_analytics",
    name = "RelativeValueCompany",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyRelativeValueCompany {
    /// Inner canonical Rust value.
    pub(crate) inner: RelativeValueCompany,
}

wire_methods!(
    PyRelativeValueCompany,
    RelativeValueCompany,
    "RelativeValueCompany",
    module = "finstack_quant.statements_analytics._relative_value",
    to_dict
);

py_getters!(PyRelativeValueCompany("RelativeValueCompany", module = "finstack_quant.statements_analytics._relative_value") |s| {
    id -> String = s.inner.id.to_string();
    is_subject -> bool = s.inner.is_subject;
    values -> Vec<Option<f64>> = s.inner.values.clone();
});

serde_repr!(PyRelativeValueCompany, "RelativeValueCompany");

#[doc = pydoc!("finstack_quant.statements_analytics._relative_value", "RelativeValueMultiple")]
#[pyclass(
    module = "finstack_quant.statements_analytics",
    name = "RelativeValueMultiple",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyRelativeValueMultiple {
    /// Inner canonical Rust value.
    pub(crate) inner: RelativeValueMultiple,
}

wire_methods!(
    PyRelativeValueMultiple,
    RelativeValueMultiple,
    "RelativeValueMultiple",
    module = "finstack_quant.statements_analytics._relative_value",
    to_dict
);

py_getters!(PyRelativeValueMultiple("RelativeValueMultiple", module = "finstack_quant.statements_analytics._relative_value") |s| {
    multiple -> PyResult<String> = label(&s.inner.multiple);
    subject_value -> Option<f64> = s.inner.subject_value;
    peer_stats -> Option<PyPeerStats> = s.inner.peer_stats.clone().map(|inner| PyPeerStats { inner });
    percentile -> Option<f64> = s.inner.percentile;
    z_score -> Option<f64> = s.inner.z_score;
});

serde_repr!(PyRelativeValueMultiple, "RelativeValueMultiple");

#[doc = pydoc!("finstack_quant.statements_analytics._relative_value", "RelativeValuePoint")]
#[pyclass(
    module = "finstack_quant.statements_analytics",
    name = "RelativeValuePoint",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyRelativeValuePoint {
    /// Inner canonical Rust value.
    pub(crate) inner: RelativeValuePoint,
}

wire_methods!(
    PyRelativeValuePoint,
    RelativeValuePoint,
    "RelativeValuePoint",
    module = "finstack_quant.statements_analytics._relative_value",
    to_dict
);

py_getters!(PyRelativeValuePoint("RelativeValuePoint", module = "finstack_quant.statements_analytics._relative_value") |s| {
    company_id -> String = s.inner.company_id.to_string();
    is_subject -> bool = s.inner.is_subject;
    x -> f64 = s.inner.x;
    y -> f64 = s.inner.y;
    fitted_y -> Option<f64> = s.inner.fitted_y;
});

serde_repr!(PyRelativeValuePoint, "RelativeValuePoint");

#[doc = pydoc!("finstack_quant.statements_analytics._relative_value", "RelativeValueDimension")]
#[pyclass(
    module = "finstack_quant.statements_analytics",
    name = "RelativeValueDimension",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyRelativeValueDimension {
    /// Inner canonical Rust value.
    pub(crate) inner: RelativeValueDimension,
}

wire_methods!(
    PyRelativeValueDimension,
    RelativeValueDimension,
    "RelativeValueDimension",
    module = "finstack_quant.statements_analytics._relative_value",
    to_dict
);

py_getters!(PyRelativeValueDimension("RelativeValueDimension", module = "finstack_quant.statements_analytics._relative_value") |s| {
    direction -> PyResult<String> = label(&s.inner.direction);
    excluded_reason -> PyResult<Option<String>> = s.inner.excluded_reason.as_ref().map(label).transpose();
    label -> String = s.inner.label.clone();
    weight -> f64 = s.inner.weight;
    subject_y -> Option<f64> = s.inner.subject_y;
    subject_x -> Option<f64> = s.inner.subject_x;
    peer_stats -> Option<PyPeerStats> = s.inner.peer_stats.clone().map(|inner| PyPeerStats { inner });
    percentile -> Option<f64> = s.inner.percentile;
    z_score -> Option<f64> = s.inner.z_score;
    regression -> Option<PyRegressionResult> = s.inner.regression.clone().map(|inner| PyRegressionResult { inner });
    signal -> Option<f64> = s.inner.signal;
    points -> Vec<PyRelativeValuePoint> = s
        .inner
        .points
        .iter()
        .map(|inner| PyRelativeValuePoint { inner: inner.clone() })
        .collect();
});

serde_getters!(
    PyRelativeValueDimension(
        "RelativeValueDimension",
        module = "finstack_quant.statements_analytics._relative_value"
    ) | s
        | {
            y = &s.inner.y;
        }
);

py_py_getters!(PyRelativeValueDimension("RelativeValueDimension", module = "finstack_quant.statements_analytics._relative_value") |s, py, 'py| {
    x -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .x
        .as_ref()
        .map(|x| serde_to_py(py, x))
        .transpose();
});

serde_repr!(PyRelativeValueDimension, "RelativeValueDimension");

#[doc = pydoc!("finstack_quant.statements_analytics._relative_value", "RelativeValueReport")]
#[pyclass(
    module = "finstack_quant.statements_analytics",
    name = "RelativeValueReport",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyRelativeValueReport {
    /// Inner canonical Rust value.
    pub(crate) inner: RelativeValueReport,
}

wire_methods!(
    PyRelativeValueReport,
    RelativeValueReport,
    "RelativeValueReport",
    module = "finstack_quant.statements_analytics._relative_value",
    to_dict
);

serde_repr!(PyRelativeValueReport, "RelativeValueReport");

impl PyRelativeValueReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyRelativeValueReport,
    "RelativeValueReport",
    module = "finstack_quant.statements_analytics._relative_value"
);

py_getters!(PyRelativeValueReport("RelativeValueReport", module = "finstack_quant.statements_analytics._relative_value") |s| {
    composite_excluded_reason -> PyResult<Option<String>> = s
        .inner
        .composite_excluded_reason
        .as_ref()
        .map(label)
        .transpose();
    subject_id -> String = s.inner.subject_id.to_string();
    period_basis -> PyResult<String> = period_basis_label(&s.inner.period_basis);
    peer_count -> usize = s.inner.peer_count;
    excluded_count -> usize = s.inner.excluded_count;
    companies -> Vec<PyRelativeValueCompany> = s
        .inner
        .companies
        .iter()
        .map(|inner| PyRelativeValueCompany { inner: inner.clone() })
        .collect();
    multiples -> Vec<PyRelativeValueMultiple> = s
        .inner
        .multiples
        .iter()
        .map(|inner| PyRelativeValueMultiple { inner: inner.clone() })
        .collect();
    dimensions -> Vec<PyRelativeValueDimension> = s
        .inner
        .dimensions
        .iter()
        .map(|inner| PyRelativeValueDimension { inner: inner.clone() })
        .collect();
    composite -> Option<PyRelativeValueResult> = s.inner.composite.clone().map(|inner| PyRelativeValueResult { inner });
});

#[doc = pydoc!("finstack_quant.statements_analytics._relative_value", "relative_value_report")]
#[pyfunction]
#[pyo3(text_signature = "(subject, universe, config)")]
fn relative_value_report<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
    universe: &Bound<'py, PyAny>,
    config: &Bound<'py, PyAny>,
) -> PyResult<PyRelativeValueReport> {
    let subject = extract_company_metrics(subject)?;
    // A string is a value, not a document; a mapping would iterate its keys.
    if universe.is_instance_of::<PyString>() || universe.is_instance_of::<pyo3::types::PyDict>() {
        return Err(crate::errors::type_error(
            "universe must be a list of CompanyMetrics objects or dicts",
        ));
    }
    let universe: Vec<CompanyMetrics> = universe
        .try_iter()?
        .map(|company| extract_company_metrics(&company?))
        .collect::<PyResult<_>>()?;
    let config: RelativeValueReportConfig =
        crate::bindings::module_utils::py_to_serde(py, config, "config")?;
    let inner =
        analysis::relative_value_report(&subject, &universe, &config).map_err(core_to_py)?;
    Ok(PyRelativeValueReport { inner })
}

/// Register the report on the `statements_analytics` submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyRelativeValueCompany>()?;
    m.add_class::<PyRelativeValueMultiple>()?;
    m.add_class::<PyRelativeValuePoint>()?;
    m.add_class::<PyRelativeValueDimension>()?;
    m.add_class::<PyRelativeValueReport>()?;
    m.add_function(pyo3::wrap_pyfunction!(relative_value_report, m)?)?;
    Ok(())
}
