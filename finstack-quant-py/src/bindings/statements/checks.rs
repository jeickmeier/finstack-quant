//! Python wrappers for the financial statement checks framework.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::bindings::repr_support::py_bool;
use crate::errors::{core_to_py, statements_to_py, value_error};
use finstack_quant_statements::checks::{
    BuiltinCheckSpec, CheckConfig, CheckFinding, CheckSuiteSpec, FormulaCheckSpec,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckConfig")]
#[pyclass(
    name = "CheckConfig",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object,
    frozen
)]
#[derive(Clone, PartialEq)]
pub struct PyCheckConfig {
    pub(super) inner: CheckConfig,
}

impl PyCheckConfig {
    /// Wrap a Rust check configuration.
    pub(crate) fn from_inner(inner: CheckConfig) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCheckConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckConfig.__init__")]
    #[new]
    #[pyo3(
        signature = (default_tolerance=None, default_relative_tolerance=None, materiality_threshold=None, min_severity=None),
        text_signature = "(default_tolerance=None, default_relative_tolerance=None, materiality_threshold=None, min_severity=None)"
    )]
    fn new(
        default_tolerance: Option<f64>,
        default_relative_tolerance: Option<f64>,
        materiality_threshold: Option<f64>,
        min_severity: Option<&str>,
    ) -> PyResult<Self> {
        let defaults = CheckConfig::default();
        let inner = CheckConfig {
            default_tolerance: default_tolerance.unwrap_or(defaults.default_tolerance),
            default_relative_tolerance: default_relative_tolerance
                .unwrap_or(defaults.default_relative_tolerance),
            materiality_threshold: materiality_threshold.unwrap_or(defaults.materiality_threshold),
            min_severity: min_severity
                .map(|s| parse_label(s, "severity"))
                .transpose()?
                .unwrap_or(defaults.min_severity),
        };
        inner.validate().map_err(statements_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckConfig.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(statements_to_py)
    }
}

py_getters!(PyCheckConfig("CheckConfig", module = "finstack_quant.statements._checks") |s| {
    default_tolerance -> f64 = s.inner.default_tolerance;
    default_relative_tolerance -> f64 = s.inner.default_relative_tolerance;
    materiality_threshold -> f64 = s.inner.materiality_threshold;
    min_severity -> PyResult<String> = label(&s.inner.min_severity);
});

serde_repr!(PyCheckConfig, "CheckConfig", field_order);

wire_methods!(
    PyCheckConfig,
    CheckConfig,
    "CheckConfig",
    module = "finstack_quant.statements._checks",
    validate_with = statements_to_py
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec")]
#[pyclass(
    name = "FormulaCheckSpec",
    module = "finstack_quant.statements",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyFormulaCheckSpec {
    pub(super) inner: FormulaCheckSpec,
}

wire_methods!(
    PyFormulaCheckSpec,
    FormulaCheckSpec,
    "FormulaCheckSpec",
    module = "finstack_quant.statements._checks"
);

#[pymethods]
impl PyFormulaCheckSpec {
    #[doc = pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, id, name, category, severity, mode, scope, formula, message_template, eligibility=None, tolerance=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::json_bridge::fields_from_py(py, fields, "FormulaCheckSpec")?,
        })
    }
}

py_getters!(PyFormulaCheckSpec("FormulaCheckSpec", module = "finstack_quant.statements._checks") |s| {
    id -> &str = &s.inner.id;
    name -> &str = &s.inner.name;
    formula -> &str = &s.inner.formula;
    message_template -> &str = &s.inner.message_template;
    category -> PyResult<String> = label(&s.inner.category);
    severity -> PyResult<String> = label(&s.inner.severity);
    mode -> PyResult<String> = label(&s.inner.mode);
    scope -> PyResult<String> = label(&s.inner.scope);
    eligibility -> Option<&str> = s.inner.eligibility.as_deref();
    tolerance -> Option<f64> = s.inner.tolerance;
});

serde_repr!(PyFormulaCheckSpec, "FormulaCheckSpec", field_order);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec")]
#[pyclass(
    name = "CheckSuiteSpec",
    module = "finstack_quant.statements",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyCheckSuiteSpec {
    pub(crate) inner: finstack_quant_statements::checks::CheckSuiteSpec,
}

#[pymethods]
impl PyCheckSuiteSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec.__init__")]
    #[new]
    #[pyo3(
        signature = (name, builtin_checks=None, formula_checks=None, config=None, description=None),
        text_signature = "(name, builtin_checks=None, formula_checks=None, config=None, description=None)"
    )]
    fn new(
        py: Python<'_>,
        name: String,
        builtin_checks: Option<Vec<Bound<'_, PyAny>>>,
        formula_checks: Option<Vec<PyRef<'_, PyFormulaCheckSpec>>>,
        config: Option<PyRef<'_, PyCheckConfig>>,
        description: Option<String>,
    ) -> PyResult<Self> {
        let builtin_checks = builtin_checks
            .unwrap_or_default()
            .iter()
            .map(|entry| parse_builtin_check(py, entry))
            .collect::<PyResult<Vec<_>>>()?;
        let formula_checks = formula_checks
            .unwrap_or_default()
            .iter()
            .map(|check| check.inner.clone())
            .collect();
        let inner = finstack_quant_statements::checks::CheckSuiteSpec {
            name,
            description,
            builtin_checks,
            formula_checks,
            config: config.map(|c| c.inner.clone()).unwrap_or_default(),
        };
        inner.config.validate().map_err(statements_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec.builtin_check_names")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn builtin_check_names() -> Vec<&'static str> {
        CheckSuiteSpec::builtin_check_names().to_vec()
    }
}

py_getters!(PyCheckSuiteSpec("CheckSuiteSpec", module = "finstack_quant.statements._checks") |s| {
    name -> &str = &s.inner.name;
    description -> Option<&str> = s.inner.description.as_deref();
    formula_checks -> Vec<PyFormulaCheckSpec> = s
        .inner
        .formula_checks
        .iter()
        .cloned()
        .map(|inner| PyFormulaCheckSpec { inner })
        .collect();
    config -> PyCheckConfig = PyCheckConfig {
        inner: s.inner.config.clone(),
    };
    builtin_check_count -> usize = s.inner.builtin_check_count();
    formula_check_count -> usize = s.inner.formula_check_count();
});

serde_getters!(
    PyCheckSuiteSpec(
        "CheckSuiteSpec",
        module = "finstack_quant.statements._checks"
    ) | s
        | {
            builtin_checks = &s.inner.builtin_checks;
        }
);

serde_repr!(PyCheckSuiteSpec, "CheckSuiteSpec");

wire_methods!(
    PyCheckSuiteSpec,
    CheckSuiteSpec,
    "CheckSuiteSpec",
    module = "finstack_quant.statements._checks",
    validate_with = statements_to_py
);

/// Parse one ``builtin_checks`` entry: the ``{"type": ...}`` serde dict.
fn parse_builtin_check(py: Python<'_>, entry: &Bound<'_, PyAny>) -> PyResult<BuiltinCheckSpec> {
    if !entry.is_instance_of::<pyo3::types::PyDict>() {
        return Err(value_error(format!(
            "builtin_checks entries must be a dict with a 'type' key, got {}",
            entry.get_type().name()?
        )));
    }
    let value = crate::bindings::json_bridge::py_to_json_value(py, entry, "builtin check")?;
    serde_json::from_value(value).map_err(|e| {
        value_error(format!(
            "invalid builtin check: {e}; known checks: {}",
            CheckSuiteSpec::builtin_check_names().join(", ")
        ))
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckFinding")]
#[pyclass(
    name = "CheckFinding",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object,
    frozen
)]
#[derive(Clone, PartialEq)]
pub struct PyCheckFinding {
    inner: CheckFinding,
}

wire_methods!(
    PyCheckFinding,
    CheckFinding,
    "CheckFinding",
    module = "finstack_quant.statements._checks"
);

py_getters!(PyCheckFinding("CheckFinding", module = "finstack_quant.statements._checks") |s| {
    check_id -> &str = &s.inner.check_id;
    severity -> PyResult<String> = label(&s.inner.severity);
    message -> &str = &s.inner.message;
    period -> Option<String> = s.inner.period.map(|p| p.to_string());
    nodes -> Vec<String> = s.inner.nodes.iter().map(ToString::to_string).collect();
    materiality_absolute -> Option<f64> = s.inner.materiality.as_ref().map(|m| m.absolute);
    materiality_relative -> Option<f64> = s.inner.materiality.as_ref().and_then(|m| m.relative);
    materiality_reference_value -> Option<f64> = s.inner.materiality.as_ref().map(|m| m.reference_value);
    materiality_reference_label -> Option<String> = s
        .inner
        .materiality
        .as_ref()
        .map(|m| m.reference_label.clone());
});

py_py_getters!(PyCheckFinding("CheckFinding", module = "finstack_quant.statements._checks") |s, py, 'py| {
    comparison -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s
        .inner
        .comparison
        .as_ref());
});

serde_repr!(PyCheckFinding, "CheckFinding");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport")]
#[pyclass(
    name = "CheckReport",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object,
    frozen
)]
#[derive(Clone, PartialEq)]
pub struct PyCheckReport {
    pub(crate) inner: finstack_quant_statements::checks::CheckReport,
}

impl PyCheckReport {
    pub(crate) fn from_inner(inner: finstack_quant_statements::checks::CheckReport) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCheckReport,
    finstack_quant_statements::checks::CheckReport,
    "CheckReport",
    module = "finstack_quant.statements._checks"
);

#[pymethods]
impl PyCheckReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.has_errors")]
    #[pyo3(text_signature = "($self)")]
    fn has_errors(&self) -> bool {
        self.inner.has_errors()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.has_warnings")]
    #[pyo3(text_signature = "($self)")]
    fn has_warnings(&self) -> bool {
        self.inner.has_warnings()
    }

    #[doc = pydoc!("finstack_quant.statements._checks", "CheckReport.findings_by_severity")]
    #[pyo3(text_signature = "($self, severity)")]
    fn findings_by_severity(&self, severity: &str) -> PyResult<Vec<PyCheckFinding>> {
        let severity = parse_label(severity, "severity")?;
        Ok(self
            .inner
            .findings_by_severity(severity)
            .into_iter()
            .map(|finding| PyCheckFinding {
                inner: finding.clone(),
            })
            .collect())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.to_findings_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_findings_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_findings_table().map_err(core_to_py)?)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.to_comparisons_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_comparisons_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_comparisons_table().map_err(core_to_py)?)
    }

    fn __repr__(&self) -> String {
        format!(
            "CheckReport(checks={}, passed={}, errors={}, warnings={})",
            self.inner.summary.total_checks,
            py_bool(self.inner.passed()),
            self.inner.summary.errors,
            self.inner.summary.warnings,
        )
    }
}

py_getters!(PyCheckReport("CheckReport", module = "finstack_quant.statements._checks") |s| {
    outcome -> &'static str = s.inner.outcome.as_str();
    passed -> bool = s.inner.passed();
    total_checks -> usize = s.inner.summary.total_checks;
    findings -> Vec<PyCheckFinding> = s
        .inner
        .findings()
        .cloned()
        .map(|inner| PyCheckFinding { inner })
        .collect();
    total_findings -> usize = s.inner.total_findings();
    total_errors -> usize = s.inner.summary.errors;
    total_warnings -> usize = s.inner.summary.warnings;
});

impl PyCheckReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyCheckReport,
    "CheckReport",
    module = "finstack_quant.statements._checks"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "taxonomy_checks")]
#[pyfunction]
fn taxonomy_checks(model: &super::types::PyFinancialModelSpec) -> PyResult<PyCheckSuiteSpec> {
    finstack_quant_statements::checks::taxonomy_checks(&model.inner)
        .map(|inner| PyCheckSuiteSpec { inner })
        .map_err(statements_to_py)
}

/// Register check types on the parent module.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(pyo3::wrap_pyfunction!(taxonomy_checks, m)?)?;
    m.add_class::<PyCheckConfig>()?;
    m.add_class::<PyFormulaCheckSpec>()?;
    m.add_class::<PyCheckSuiteSpec>()?;
    m.add_class::<PyCheckFinding>()?;
    m.add_class::<PyCheckReport>()?;
    Ok(())
}
