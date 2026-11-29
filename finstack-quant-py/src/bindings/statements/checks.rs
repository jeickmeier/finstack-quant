//! Python wrappers for the financial statement checks framework.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::bindings::repr_support::py_bool;
use crate::bindings::table_builders::serde_rows_to_arrow_table;
use crate::errors::{statements_to_py, value_error};
use finstack_quant_statements::checks::{
    BuiltinCheckSpec, CheckConfig, CheckFinding, CheckSuiteSpec, FormulaCheckSpec, Severity,
};
use pyo3::prelude::*;

/// Columns emitted by [`PyCheckReport`] tabular exports.
const CHECK_RESULT_COLUMNS: [(&str, &str); 6] = [
    ("check_id", "str"),
    ("check_name", "str"),
    ("category", "str"),
    ("outcome", "str"),
    ("evaluated", "int64"),
    ("finding_count", "int64"),
];

/// Columns emitted by [`PyCheckReport::to_findings_table`].
const CHECK_FINDING_COLUMNS: [(&str, &str); 15] = [
    ("check_id", "str"),
    ("check_name", "str"),
    ("category", "str"),
    ("severity", "str"),
    ("message", "str"),
    ("period", "str"),
    ("nodes", "str"),
    ("materiality_absolute", "float64"),
    ("materiality_relative", "float64"),
    ("materiality_reference_value", "float64"),
    ("materiality_reference_label", "str"),
    ("comparison_actual", "float64"),
    ("comparison_expected", "float64"),
    ("comparison_tolerance", "float64"),
    ("comparison_currency", "str"),
];

/// Columns emitted by [`PyCheckReport::to_comparisons_table`].
const CHECK_COMPARISON_COLUMNS: [(&str, &str); 11] = [
    ("check_id", "str"),
    ("check_name", "str"),
    ("category", "str"),
    ("identity", "str"),
    ("period", "str"),
    ("actual", "float64"),
    ("expected", "float64"),
    ("difference", "float64"),
    ("tolerance", "float64"),
    ("currency", "str"),
    ("within_tolerance", "bool"),
];

/// ISO code of a comparison's currency; `None` for a scalar comparison.
fn comparison_currency(
    comparison: &finstack_quant_statements::checks::CheckComparison,
) -> Option<String> {
    comparison
        .difference
        .as_money()
        .map(|money| money.currency().to_string())
}

/// Parse a severity discriminant (``"info"`` / ``"warning"`` / ``"error"``).
fn parse_severity(severity: &str) -> PyResult<Severity> {
    crate::bindings::extract::parse_label(severity, "severity")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckConfig")]
#[pyclass(
    name = "CheckConfig",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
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
                .map(parse_severity)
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckConfig.default_tolerance")]
    #[getter]
    fn default_tolerance(&self) -> f64 {
        self.inner.default_tolerance
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckConfig.default_relative_tolerance")]
    #[getter]
    fn default_relative_tolerance(&self) -> f64 {
        self.inner.default_relative_tolerance
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckConfig.materiality_threshold")]
    #[getter]
    fn materiality_threshold(&self) -> f64 {
        self.inner.materiality_threshold
    }

    #[doc = pydoc!("finstack_quant.statements._checks", "CheckConfig.min_severity")]
    #[getter]
    fn min_severity(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.min_severity)
    }
}

crate::bindings::macros::serde_repr!(PyCheckConfig, "CheckConfig", field_order);

impl PyCheckConfig {
    fn decode_json(_py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner: CheckConfig = crate::bindings::json_bridge::deserialize_json_with_context(
            json,
            "invalid CheckConfig JSON",
        )?;
        inner.validate().map_err(statements_to_py)?;
        Ok(Self { inner })
    }

    fn encode_json(&self, _py: Python<'_>) -> PyResult<String> {
        crate::bindings::json_bridge::serialize_json_with_context(
            &self.inner,
            "failed to serialize CheckConfig",
        )
    }
}

crate::bindings::macros::wire_methods!(
    PyCheckConfig,
    "CheckConfig",
    module = "finstack_quant.statements._checks",
    encode = encode_json,
    decode = decode_json,
    input = json,
    from_signature = "(json, /)"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec")]
#[pyclass(
    name = "FormulaCheckSpec",
    module = "finstack_quant.statements",
    skip_from_py_object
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
    #[pyo3(signature = (spec), text_signature = "(spec)")]
    fn new(spec: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::module_utils::py_to_serde(
                spec.py(),
                spec,
                "formula check spec",
            )?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.id")]
    #[getter]
    fn id(&self) -> &str {
        &self.inner.id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.name")]
    #[getter]
    fn name(&self) -> &str {
        &self.inner.name
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.formula")]
    #[getter]
    fn formula(&self) -> &str {
        &self.inner.formula
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.message_template")]
    #[getter]
    fn message_template(&self) -> &str {
        &self.inner.message_template
    }

    #[doc = pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.category")]
    #[getter]
    fn category(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.category)
    }

    #[doc = pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.severity")]
    #[getter]
    fn severity(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.severity)
    }

    #[doc = pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.mode")]
    #[getter]
    fn mode(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.mode)
    }

    #[doc = pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.scope")]
    #[getter]
    fn scope(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.scope)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.eligibility")]
    #[getter]
    fn eligibility(&self) -> Option<&str> {
        self.inner.eligibility.as_deref()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "FormulaCheckSpec.tolerance")]
    #[getter]
    fn tolerance(&self) -> Option<f64> {
        self.inner.tolerance
    }
}

crate::bindings::macros::serde_repr!(PyFormulaCheckSpec, "FormulaCheckSpec", field_order);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec")]
#[pyclass(
    name = "CheckSuiteSpec",
    module = "finstack_quant.statements",
    skip_from_py_object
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec.name")]
    #[getter]
    fn name(&self) -> &str {
        &self.inner.name
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec.description")]
    #[getter]
    fn description(&self) -> Option<&str> {
        self.inner.description.as_deref()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec.builtin_checks")]
    #[getter]
    fn builtin_checks<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.builtin_checks)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec.formula_checks")]
    #[getter]
    fn formula_checks(&self) -> Vec<PyFormulaCheckSpec> {
        self.inner
            .formula_checks
            .iter()
            .cloned()
            .map(|inner| PyFormulaCheckSpec { inner })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec.config")]
    #[getter]
    fn config(&self) -> PyCheckConfig {
        PyCheckConfig {
            inner: self.inner.config.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec.builtin_check_count")]
    #[getter]
    fn builtin_check_count(&self) -> usize {
        self.inner.builtin_check_count()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckSuiteSpec.formula_check_count")]
    #[getter]
    fn formula_check_count(&self) -> usize {
        self.inner.formula_check_count()
    }

    fn __repr__(&self) -> String {
        format!(
            "CheckSuiteSpec(name={:?}, builtins={}, formulas={})",
            self.inner.name,
            self.inner.builtin_checks.len(),
            self.inner.formula_checks.len(),
        )
    }
}

impl PyCheckSuiteSpec {
    fn decode_json(_py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner: CheckSuiteSpec = crate::bindings::json_bridge::deserialize_json_with_context(
            json,
            "invalid CheckSuiteSpec JSON",
        )?;
        inner.config.validate().map_err(statements_to_py)?;
        Ok(Self { inner })
    }

    fn encode_json(&self, _py: Python<'_>) -> PyResult<String> {
        crate::bindings::json_bridge::serialize_json_with_context(
            &self.inner,
            "failed to serialize CheckSuiteSpec",
        )
    }
}

crate::bindings::macros::wire_methods!(
    PyCheckSuiteSpec,
    "CheckSuiteSpec",
    module = "finstack_quant.statements._checks",
    encode = encode_json,
    decode = decode_json
);

/// Parse one ``builtin_checks`` entry: the ``{"type": ...}`` serde dict.
fn parse_builtin_check(py: Python<'_>, entry: &Bound<'_, PyAny>) -> PyResult<BuiltinCheckSpec> {
    if !entry.is_instance_of::<pyo3::types::PyDict>() {
        return Err(value_error(format!(
            "builtin_checks entries must be a dict with a 'type' key, got {}",
            entry.get_type().name()?
        )));
    }
    let value = crate::bindings::module_utils::py_to_json_value(py, entry, "builtin check")?;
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
    skip_from_py_object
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

#[pymethods]
impl PyCheckFinding {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckFinding.check_id")]
    #[getter]
    fn check_id(&self) -> &str {
        &self.inner.check_id
    }

    #[doc = pydoc!("finstack_quant.statements._checks", "CheckFinding.severity")]
    #[getter]
    fn severity(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.severity)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckFinding.message")]
    #[getter]
    fn message(&self) -> &str {
        &self.inner.message
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckFinding.period")]
    #[getter]
    fn period(&self) -> Option<String> {
        self.inner.period.map(|p| p.to_string())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckFinding.nodes")]
    #[getter]
    fn nodes(&self) -> Vec<String> {
        self.inner.nodes.iter().map(ToString::to_string).collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckFinding.materiality_absolute")]
    #[getter]
    fn materiality_absolute(&self) -> Option<f64> {
        self.inner.materiality.as_ref().map(|m| m.absolute)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckFinding.materiality_relative")]
    #[getter]
    fn materiality_relative(&self) -> Option<f64> {
        self.inner.materiality.as_ref().and_then(|m| m.relative)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckFinding.materiality_reference_value")]
    #[getter]
    fn materiality_reference_value(&self) -> Option<f64> {
        self.inner.materiality.as_ref().map(|m| m.reference_value)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckFinding.materiality_reference_label")]
    #[getter]
    fn materiality_reference_label(&self) -> Option<String> {
        self.inner
            .materiality
            .as_ref()
            .map(|m| m.reference_label.clone())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckFinding.comparison")]
    #[getter]
    fn comparison<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .comparison
            .as_ref()
            .map(|comparison| serde_to_py(py, comparison))
            .transpose()
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "CheckFinding(check_id={:?}, severity={:?}, period={}, message={:?})",
            self.inner.check_id,
            self.severity()?,
            self.period()
                .map_or_else(|| "None".to_string(), |p| format!("{p:?}")),
            self.inner.message,
        ))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport")]
#[pyclass(
    name = "CheckReport",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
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
    #[doc = pydoc!("finstack_quant.statements._checks", "CheckReport.outcome")]
    #[getter]
    fn outcome(&self) -> &'static str {
        self.inner.outcome.as_str()
    }

    #[doc = pydoc!("finstack_quant.statements._checks", "CheckReport.passed")]
    #[getter]
    fn passed(&self) -> bool {
        self.inner.passed()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.total_checks")]
    #[getter]
    fn total_checks(&self) -> usize {
        self.inner.summary.total_checks
    }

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
        let severity = parse_severity(severity)?;
        Ok(self
            .inner
            .findings_by_severity(severity)
            .into_iter()
            .map(|finding| PyCheckFinding {
                inner: finding.clone(),
            })
            .collect())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.findings")]
    #[getter]
    fn findings(&self) -> Vec<PyCheckFinding> {
        self.inner
            .findings()
            .cloned()
            .map(|inner| PyCheckFinding { inner })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.total_findings")]
    #[getter]
    fn total_findings(&self) -> usize {
        self.inner.total_findings()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.total_errors")]
    #[getter]
    fn total_errors(&self) -> usize {
        self.inner.summary.errors
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.total_warnings")]
    #[getter]
    fn total_warnings(&self) -> usize {
        self.inner.summary.warnings
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.to_findings_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_findings_table(&self) -> PyResult<PyArrowTable> {
        let rows: Vec<serde_json::Value> = self
            .inner
            .results
            .iter()
            .flat_map(|result| {
                result.findings.iter().map(move |finding| {
                    let materiality = finding.materiality.as_ref();
                    let comparison = finding.comparison.as_ref();
                    serde_json::json!({
                        "check_id": finding.check_id,
                        "check_name": result.check_name,
                        "category": result.category,
                        "severity": finding.severity,
                        "message": finding.message,
                        "period": finding.period.map(|p| p.to_string()),
                        "nodes": finding
                            .nodes
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(","),
                        "materiality_absolute": materiality.map(|m| m.absolute),
                        "materiality_relative": materiality.and_then(|m| m.relative),
                        "materiality_reference_value": materiality.map(|m| m.reference_value),
                        "materiality_reference_label": materiality
                            .map(|m| m.reference_label.clone()),
                        "comparison_actual": comparison.map(|c| c.actual.value()),
                        "comparison_expected": comparison.map(|c| c.expected.value()),
                        "comparison_tolerance": comparison.map(|c| c.tolerance.value()),
                        "comparison_currency": comparison.and_then(comparison_currency),
                    })
                })
            })
            .collect();
        serde_rows_to_arrow_table(&rows, &CHECK_FINDING_COLUMNS)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._checks", "CheckReport.to_comparisons_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_comparisons_table(&self) -> PyResult<PyArrowTable> {
        let rows: Vec<serde_json::Value> = self
            .inner
            .results
            .iter()
            .flat_map(|result| {
                result.comparisons.iter().map(move |comparison| {
                    serde_json::json!({
                        "check_id": result.check_id,
                        "check_name": result.check_name,
                        "category": result.category,
                        "identity": comparison.identity,
                        "period": comparison.period.map(|p| p.to_string()),
                        "actual": comparison.actual.value(),
                        "expected": comparison.expected.value(),
                        "difference": comparison.difference.value(),
                        "tolerance": comparison.tolerance.value(),
                        "currency": comparison_currency(comparison),
                        "within_tolerance": comparison.within_tolerance(),
                    })
                })
            })
            .collect();
        serde_rows_to_arrow_table(&rows, &CHECK_COMPARISON_COLUMNS)
    }

    fn __repr__(&self) -> String {
        format!(
            "CheckReport(checks={}, passed={}, errors={}, warnings={})",
            self.inner.summary.total_checks,
            py_bool(self.passed()),
            self.inner.summary.errors,
            self.inner.summary.warnings,
        )
    }
}

impl PyCheckReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let rows: Vec<serde_json::Value> = self
            .inner
            .results
            .iter()
            .map(|result| {
                serde_json::json!({
                    "check_id": result.check_id,
                    "check_name": result.check_name,
                    "category": result.category,
                    "outcome": result.outcome.as_str(),
                    "evaluated": result.evaluated,
                    "finding_count": result.findings.len(),
                })
            })
            .collect();
        serde_rows_to_arrow_table(&rows, &CHECK_RESULT_COLUMNS)
    }
}

tabular_methods!(
    PyCheckReport,
    "CheckReport",
    module = "finstack_quant.statements._checks"
);

/// Register check types on the parent module.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyCheckConfig>()?;
    m.add_class::<PyFormulaCheckSpec>()?;
    m.add_class::<PyCheckSuiteSpec>()?;
    m.add_class::<PyCheckFinding>()?;
    m.add_class::<PyCheckReport>()?;
    Ok(())
}
