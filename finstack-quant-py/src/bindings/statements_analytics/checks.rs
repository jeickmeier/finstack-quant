//! Python bindings for the statement check suites.
//!
//! Exposes the suite policies (`ThreeStatementPolicy`, `CreditPolicy`) of the
//! built-in three-statement and credit-underwriting suites, which read
//! standard taxonomy items from the model by id, the suite runners
//! (`run_checks`, `run_three_statement_checks`,
//! `run_credit_underwriting_checks`) and the report renderers. Every entry
//! point takes the typed object or its dict; JSON text is loaded with the
//! class's `from_json`.

use crate::bindings::json_bridge::{extract_typed_or_serde, fields_from_py};
use crate::bindings::macros::{py_getters, py_py_getters, serde_repr, wire_methods};
use crate::bindings::statements::checks::{PyCheckReport, PyCheckSuiteSpec};
use crate::bindings::statements::evaluator::{PyStatementResult, extract_observation_cutoff};
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::statements_to_py;
use finstack_quant_statements::checks::{CheckReport, CheckSuite, CheckSuiteSpec};
use finstack_quant_statements::evaluator::{ObservationCutoff, StatementResult};
use finstack_quant_statements_analytics::analysis::{CreditPolicy, ThreeStatementPolicy};
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// In these two constructors, Python `config=None` requests the Rust default.
/// Serde applies that default to an absent field and rejects an explicit JSON null.
fn policy_from_keywords<T: serde::de::DeserializeOwned + Send>(
    py: Python<'_>,
    fields: Option<&Bound<'_, PyDict>>,
    label: &str,
) -> PyResult<T> {
    if let Some(fields) = fields
        && fields
            .get_item("config")?
            .is_some_and(|value| value.is_none())
    {
        let normalized = fields.copy()?;
        normalized.del_item("config")?;
        return fields_from_py(py, Some(&normalized), label);
    }
    fields_from_py(py, fields, label)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementPolicy")]
#[pyclass(
    name = "ThreeStatementPolicy",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyThreeStatementPolicy {
    pub(crate) inner: ThreeStatementPolicy,
}

serde_repr!(PyThreeStatementPolicy, "ThreeStatementPolicy", field_order);

#[pymethods]
impl PyThreeStatementPolicy {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, opening_cash=None, opening_retained_earnings=None, opening_dividends_payable=None, config=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: policy_from_keywords(py, fields, "ThreeStatementPolicy")?,
        })
    }
}

py_getters!(PyThreeStatementPolicy("ThreeStatementPolicy", module = "finstack_quant.statements_analytics._checks") |s| {
    config -> crate::bindings::statements::checks::PyCheckConfig =
        crate::bindings::statements::checks::PyCheckConfig::from_inner(s.inner.config.clone());
});

py_py_getters!(PyThreeStatementPolicy("ThreeStatementPolicy", module = "finstack_quant.statements_analytics._checks") |s, py, 'py| {
    opening_cash -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s
        .inner
        .opening_cash
        .as_ref());
    opening_retained_earnings -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s
        .inner
        .opening_retained_earnings
        .as_ref());
    opening_dividends_payable -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s
        .inner
        .opening_dividends_payable
        .as_ref());
});

wire_methods!(
    PyThreeStatementPolicy,
    ThreeStatementPolicy,
    "ThreeStatementPolicy",
    module = "finstack_quant.statements_analytics._checks"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditPolicy")]
#[pyclass(
    name = "CreditPolicy",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyCreditPolicy {
    pub(crate) inner: CreditPolicy,
}

serde_repr!(PyCreditPolicy, "CreditPolicy", field_order);

#[pymethods]
impl PyCreditPolicy {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, leverage_warn=None, coverage_min_warn=None, config=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: policy_from_keywords(py, fields, "CreditPolicy")?,
        })
    }
}

py_getters!(PyCreditPolicy("CreditPolicy", module = "finstack_quant.statements_analytics._checks") |s| {
    leverage_warn -> Option<(f64, f64)> = s.inner.leverage_warn;
    coverage_min_warn -> Option<f64> = s.inner.coverage_min_warn;
    config -> crate::bindings::statements::checks::PyCheckConfig =
        crate::bindings::statements::checks::PyCheckConfig::from_inner(s.inner.config.clone());
});

wire_methods!(
    PyCreditPolicy,
    CreditPolicy,
    "CreditPolicy",
    module = "finstack_quant.statements_analytics._checks"
);

/// Extract a `ThreeStatementPolicy` from the typed object or a dict; the
/// default policy when none is given.
pub(super) fn extract_three_statement_policy(
    obj: Option<&Bound<'_, PyAny>>,
) -> PyResult<ThreeStatementPolicy> {
    match obj {
        None => Ok(ThreeStatementPolicy::default()),
        Some(obj) => extract_typed_or_serde(
            obj,
            "ThreeStatementPolicy",
            |value: &PyThreeStatementPolicy| value.inner.clone(),
        ),
    }
}

/// Extract a `CreditPolicy` from the typed object or a dict; the default
/// policy when none is given.
pub(super) fn extract_credit_policy(obj: Option<&Bound<'_, PyAny>>) -> PyResult<CreditPolicy> {
    match obj {
        None => Ok(CreditPolicy::default()),
        Some(obj) => extract_typed_or_serde(obj, "CreditPolicy", |value: &PyCreditPolicy| {
            value.inner.clone()
        }),
    }
}

/// Extract a `CheckSuiteSpec` from the typed `finstack_quant.statements.CheckSuiteSpec`
/// or a dict.
fn extract_check_suite_spec(obj: &Bound<'_, PyAny>) -> PyResult<CheckSuiteSpec> {
    extract_typed_or_serde(obj, "CheckSuiteSpec", |value: &PyCheckSuiteSpec| {
        value.inner.clone()
    })
}

/// Extract a `CheckReport` from the typed wrapper or a dict.
fn extract_check_report(obj: &Bound<'_, PyAny>) -> PyResult<CheckReport> {
    extract_typed_or_serde(obj, "CheckReport", |value: &PyCheckReport| {
        value.inner.clone()
    })
}

fn run_check_suite(
    py: Python<'_>,
    model: &finstack_quant_statements::types::FinancialModelSpec,
    suite: CheckSuite,
    cutoff: ObservationCutoff,
    results: Option<&StatementResult>,
) -> PyResult<PyCheckReport> {
    py.detach(move || {
        suite
            .run_model(model, &cutoff, results)
            .map(PyCheckReport::from_inner)
            .map_err(statements_to_py)
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "run_checks")]
#[pyfunction]
#[pyo3(signature = (model, observation_cutoff, spec, results=None))]
fn run_checks(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    observation_cutoff: &Bound<'_, PyAny>,
    spec: &Bound<'_, PyAny>,
    results: Option<PyRef<'_, PyStatementResult>>,
) -> PyResult<PyCheckReport> {
    let model = &model.inner;
    let spec = extract_check_suite_spec(spec)?;
    let suite = spec.resolve().map_err(statements_to_py)?;
    let results = results.as_ref().map(|results| &results.inner);
    run_check_suite(
        py,
        model,
        suite,
        extract_observation_cutoff(observation_cutoff)?,
        results,
    )
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "run_three_statement_checks")]
#[pyfunction]
#[pyo3(signature = (model, observation_cutoff, policy=None, results=None))]
fn run_three_statement_checks(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    observation_cutoff: &Bound<'_, PyAny>,
    policy: Option<&Bound<'_, PyAny>>,
    results: Option<PyRef<'_, PyStatementResult>>,
) -> PyResult<PyCheckReport> {
    let model = &model.inner;
    let policy = extract_three_statement_policy(policy)?;
    let suite =
        finstack_quant_statements_analytics::analysis::three_statement_checks(model, policy)
            .map_err(statements_to_py)?;
    let results = results.as_ref().map(|results| &results.inner);
    run_check_suite(
        py,
        model,
        suite,
        extract_observation_cutoff(observation_cutoff)?,
        results,
    )
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "run_credit_underwriting_checks")]
#[pyfunction]
#[pyo3(signature = (model, observation_cutoff, policy=None, results=None))]
fn run_credit_underwriting_checks(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    observation_cutoff: &Bound<'_, PyAny>,
    policy: Option<&Bound<'_, PyAny>>,
    results: Option<PyRef<'_, PyStatementResult>>,
) -> PyResult<PyCheckReport> {
    let model = &model.inner;
    let policy = extract_credit_policy(policy)?;
    let suite =
        finstack_quant_statements_analytics::analysis::credit_underwriting_checks(model, policy)
            .map_err(statements_to_py)?;
    let results = results.as_ref().map(|results| &results.inner);
    run_check_suite(
        py,
        model,
        suite,
        extract_observation_cutoff(observation_cutoff)?,
        results,
    )
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "render_check_report_text")]
#[pyfunction]
fn render_check_report_text(report: &Bound<'_, PyAny>) -> PyResult<String> {
    let report = extract_check_report(report)?;
    Ok(finstack_quant_statements_analytics::analysis::render_check_report_text(&report))
}

/// Register check policies and runners.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyThreeStatementPolicy>()?;
    m.add_class::<PyCreditPolicy>()?;
    m.add_function(pyo3::wrap_pyfunction!(run_checks, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(run_three_statement_checks, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(run_credit_underwriting_checks, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(render_check_report_text, m)?)?;
    Ok(())
}
