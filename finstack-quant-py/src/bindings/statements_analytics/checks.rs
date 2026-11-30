//! Python bindings for the statement check suites.
//!
//! Exposes the typed node mappings (`ThreeStatementMapping`, `CreditMapping`)
//! that drive the built-in three-statement and credit-underwriting suites, the
//! suite runners (`run_checks`, `run_three_statement_checks`,
//! `run_credit_underwriting_checks`) and the report renderers. Every entry
//! point takes the typed object or its dict; JSON text is loaded with the
//! class's `from_json`.

use crate::bindings::macros::{py_getters, py_py_getters, serde_repr, wire_methods};
use crate::bindings::module_utils::extract_typed_or_serde;
use crate::bindings::statements::checks::{PyCheckReport, PyCheckSuiteSpec};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::statements_to_py;
use finstack_quant_statements::checks::{CheckReport, CheckSuite, CheckSuiteSpec};
use finstack_quant_statements::types::NodeId;
use finstack_quant_statements_analytics::analysis::{CreditMapping, ThreeStatementMapping};
use pyo3::prelude::*;

type NodePair = (String, Option<String>);

fn node_strings(values: &[NodeId]) -> Vec<String> {
    values.iter().map(ToString::to_string).collect()
}

fn opt_node_str(value: &Option<NodeId>) -> Option<&str> {
    value.as_ref().map(NodeId::as_str)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping")]
#[pyclass(
    name = "ThreeStatementMapping",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyThreeStatementMapping {
    pub(crate) inner: ThreeStatementMapping,
}

serde_repr!(
    PyThreeStatementMapping,
    "ThreeStatementMapping",
    field_order
);

#[pymethods]
impl PyThreeStatementMapping {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, cash_node, retained_earnings_node, net_income_node, assets_nodes, liabilities_nodes, equity_nodes, ppe_node=None, depreciation_node=None, interest_expense_node=None, tax_expense_node=None, pretax_income_node=None, cfo_node=None, cfi_node=None, cff_node=None, total_cf_node=None, capex_node=None, dividends_node=None, ppe_additions_node=None, intangible_additions_node=None, dividends_equity_node=None, debt_balance_nodes=[], cs_interest_node=None, wc_change_cf_node=None, current_assets_nodes=[], current_liabilities_nodes=[], opening_cash=None, opening_retained_earnings=None, config=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: ThreeStatementMapping =
            crate::bindings::module_utils::fields_from_py(py, fields, "ThreeStatementMapping")?;
        Ok(Self { inner })
    }
}

py_getters!(PyThreeStatementMapping("ThreeStatementMapping", module = "finstack_quant.statements_analytics._checks") |s| {
    cash_node -> &str = s.inner.cash_node.as_str();
    retained_earnings_node -> &str = s.inner.retained_earnings_node.as_str();
    net_income_node -> &str = s.inner.net_income_node.as_str();
    assets_nodes -> Vec<String> = node_strings(&s.inner.assets_nodes);
    liabilities_nodes -> Vec<String> = node_strings(&s.inner.liabilities_nodes);
    equity_nodes -> Vec<String> = node_strings(&s.inner.equity_nodes);
    ppe_node -> Option<&str> = opt_node_str(&s.inner.ppe_node);
    depreciation_node -> Option<&str> = opt_node_str(&s.inner.depreciation_node);
    interest_expense_node -> Option<&str> = opt_node_str(&s.inner.interest_expense_node);
    tax_expense_node -> Option<&str> = opt_node_str(&s.inner.tax_expense_node);
    pretax_income_node -> Option<&str> = opt_node_str(&s.inner.pretax_income_node);
    cfo_node -> Option<&str> = opt_node_str(&s.inner.cfo_node);
    cfi_node -> Option<&str> = opt_node_str(&s.inner.cfi_node);
    cff_node -> Option<&str> = opt_node_str(&s.inner.cff_node);
    total_cf_node -> Option<&str> = opt_node_str(&s.inner.total_cf_node);
    capex_node -> Option<&str> = opt_node_str(&s.inner.capex_node);
    dividends_node -> Option<&str> = opt_node_str(&s.inner.dividends_node);
    ppe_additions_node -> Option<&str> = opt_node_str(&s.inner.ppe_additions_node);
    intangible_additions_node -> Option<&str> = opt_node_str(&s.inner.intangible_additions_node);
    dividends_equity_node -> Option<&str> = opt_node_str(&s.inner.dividends_equity_node);
    debt_balance_nodes -> Vec<NodePair> = s
        .inner
        .debt_balance_nodes
        .iter()
        .map(|(balance, rate)| (balance.to_string(), rate.as_ref().map(ToString::to_string)))
        .collect();
    cs_interest_node -> Option<&str> = opt_node_str(&s.inner.cs_interest_node);
    wc_change_cf_node -> Option<&str> = opt_node_str(&s.inner.wc_change_cf_node);
    current_assets_nodes -> Vec<String> = node_strings(&s.inner.current_assets_nodes);
    current_liabilities_nodes -> Vec<String> = node_strings(&s.inner.current_liabilities_nodes);
    config -> crate::bindings::statements::checks::PyCheckConfig =
        crate::bindings::statements::checks::PyCheckConfig::from_inner(s.inner.config.clone());
    all_nodes -> Vec<String> = node_strings(&s.inner.all_nodes());
});

py_py_getters!(PyThreeStatementMapping("ThreeStatementMapping", module = "finstack_quant.statements_analytics._checks") |s, py, 'py| {
    opening_cash -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .opening_cash
        .as_ref()
        .map(|opening| crate::bindings::json_bridge::serde_to_py(py, opening))
        .transpose();
    opening_retained_earnings -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .opening_retained_earnings
        .as_ref()
        .map(|opening| crate::bindings::json_bridge::serde_to_py(py, opening))
        .transpose();
});

wire_methods!(
    PyThreeStatementMapping,
    ThreeStatementMapping,
    "ThreeStatementMapping",
    module = "finstack_quant.statements_analytics._checks"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditMapping")]
#[pyclass(
    name = "CreditMapping",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyCreditMapping {
    pub(crate) inner: CreditMapping,
}

serde_repr!(PyCreditMapping, "CreditMapping", field_order);

#[pymethods]
impl PyCreditMapping {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, debt_node, ebitda_node, interest_expense_node, fcf_node=None, cash_node=None, cash_burn_node=None, leverage_warn=None, coverage_min_warn=None, config=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: CreditMapping =
            crate::bindings::module_utils::fields_from_py(py, fields, "CreditMapping")?;
        Ok(Self { inner })
    }
}

py_getters!(PyCreditMapping("CreditMapping", module = "finstack_quant.statements_analytics._checks") |s| {
    debt_node -> &str = s.inner.debt_node.as_str();
    ebitda_node -> &str = s.inner.ebitda_node.as_str();
    interest_expense_node -> &str = s.inner.interest_expense_node.as_str();
    fcf_node -> Option<&str> = opt_node_str(&s.inner.fcf_node);
    cash_node -> Option<&str> = opt_node_str(&s.inner.cash_node);
    cash_burn_node -> Option<&str> = opt_node_str(&s.inner.cash_burn_node);
    leverage_warn -> Option<(f64, f64)> = s.inner.leverage_warn;
    coverage_min_warn -> Option<f64> = s.inner.coverage_min_warn;
    config -> crate::bindings::statements::checks::PyCheckConfig =
        crate::bindings::statements::checks::PyCheckConfig::from_inner(s.inner.config.clone());
});

wire_methods!(
    PyCreditMapping,
    CreditMapping,
    "CreditMapping",
    module = "finstack_quant.statements_analytics._checks"
);

/// Extract a `ThreeStatementMapping` from the typed object or a dict.
pub(super) fn extract_three_statement_mapping(
    obj: &Bound<'_, PyAny>,
) -> PyResult<ThreeStatementMapping> {
    extract_typed_or_serde(
        obj,
        "ThreeStatementMapping",
        |value: &PyThreeStatementMapping| value.inner.clone(),
    )
}

/// Extract a `CreditMapping` from the typed object or a dict.
pub(super) fn extract_credit_mapping(obj: &Bound<'_, PyAny>) -> PyResult<CreditMapping> {
    extract_typed_or_serde(obj, "CreditMapping", |value: &PyCreditMapping| {
        value.inner.clone()
    })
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
    results: Option<&finstack_quant_statements::evaluator::StatementResult>,
) -> PyResult<PyCheckReport> {
    py.detach(move || {
        suite
            .run_model(
                model,
                &finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
                results,
            )
            .map(PyCheckReport::from_inner)
            .map_err(statements_to_py)
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "run_checks")]
#[pyfunction]
#[pyo3(signature = (model, spec, results=None))]
fn run_checks(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    spec: &Bound<'_, PyAny>,
    results: Option<PyRef<'_, PyStatementResult>>,
) -> PyResult<PyCheckReport> {
    let model = &model.inner;
    let spec = extract_check_suite_spec(spec)?;
    let suite = spec.resolve().map_err(statements_to_py)?;
    let results = results.as_ref().map(|results| &results.inner);
    run_check_suite(py, model, suite, results)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "run_three_statement_checks")]
#[pyfunction]
#[pyo3(signature = (model, mapping, results=None))]
fn run_three_statement_checks(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    mapping: &Bound<'_, PyAny>,
    results: Option<PyRef<'_, PyStatementResult>>,
) -> PyResult<PyCheckReport> {
    let model = &model.inner;
    let mapping = extract_three_statement_mapping(mapping)?;
    let suite = finstack_quant_statements_analytics::analysis::three_statement_checks(mapping)
        .map_err(statements_to_py)?;
    let results = results.as_ref().map(|results| &results.inner);
    run_check_suite(py, model, suite, results)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "run_credit_underwriting_checks")]
#[pyfunction]
#[pyo3(signature = (model, mapping, results=None))]
fn run_credit_underwriting_checks(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    mapping: &Bound<'_, PyAny>,
    results: Option<PyRef<'_, PyStatementResult>>,
) -> PyResult<PyCheckReport> {
    let model = &model.inner;
    let mapping = extract_credit_mapping(mapping)?;
    let suite = finstack_quant_statements_analytics::analysis::credit_underwriting_checks(mapping)
        .map_err(statements_to_py)?;
    let results = results.as_ref().map(|results| &results.inner);
    run_check_suite(py, model, suite, results)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "render_check_report_text")]
#[pyfunction]
fn render_check_report_text(report: &Bound<'_, PyAny>) -> PyResult<String> {
    let report = extract_check_report(report)?;
    Ok(finstack_quant_statements_analytics::analysis::render_check_report_text(&report))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "render_check_report_html")]
#[pyfunction]
fn render_check_report_html(report: &Bound<'_, PyAny>) -> PyResult<String> {
    let report = extract_check_report(report)?;
    Ok(finstack_quant_statements_analytics::analysis::render_check_report_html(&report))
}

/// Register check mappings and runners.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyThreeStatementMapping>()?;
    m.add_class::<PyCreditMapping>()?;
    m.add_function(pyo3::wrap_pyfunction!(run_checks, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(run_three_statement_checks, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(run_credit_underwriting_checks, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(render_check_report_text, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(render_check_report_html, m)?)?;
    Ok(())
}
