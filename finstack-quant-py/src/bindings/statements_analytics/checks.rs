//! Python bindings for the statement check suites.
//!
//! Exposes the typed node mappings (`ThreeStatementMapping`, `CreditMapping`)
//! that drive the built-in three-statement and credit-underwriting suites, the
//! suite runners (`run_checks`, `run_three_statement_checks`,
//! `run_credit_underwriting_checks`) and the report renderers. Every entry
//! point takes the typed object or its dict; JSON text is loaded with the
//! class's `from_json`.

use crate::bindings::macros::wire_methods;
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

crate::bindings::macros::serde_repr!(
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.cash_node")]
    #[getter]
    fn cash_node(&self) -> &str {
        self.inner.cash_node.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.retained_earnings_node")]
    #[getter]
    fn retained_earnings_node(&self) -> &str {
        self.inner.retained_earnings_node.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.net_income_node")]
    #[getter]
    fn net_income_node(&self) -> &str {
        self.inner.net_income_node.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.assets_nodes")]
    #[getter]
    fn assets_nodes(&self) -> Vec<String> {
        node_strings(&self.inner.assets_nodes)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.liabilities_nodes")]
    #[getter]
    fn liabilities_nodes(&self) -> Vec<String> {
        node_strings(&self.inner.liabilities_nodes)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.equity_nodes")]
    #[getter]
    fn equity_nodes(&self) -> Vec<String> {
        node_strings(&self.inner.equity_nodes)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.ppe_node")]
    #[getter]
    fn ppe_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.ppe_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.depreciation_node")]
    #[getter]
    fn depreciation_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.depreciation_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.interest_expense_node")]
    #[getter]
    fn interest_expense_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.interest_expense_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.tax_expense_node")]
    #[getter]
    fn tax_expense_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.tax_expense_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.pretax_income_node")]
    #[getter]
    fn pretax_income_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.pretax_income_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.cfo_node")]
    #[getter]
    fn cfo_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.cfo_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.cfi_node")]
    #[getter]
    fn cfi_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.cfi_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.cff_node")]
    #[getter]
    fn cff_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.cff_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.total_cf_node")]
    #[getter]
    fn total_cf_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.total_cf_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.capex_node")]
    #[getter]
    fn capex_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.capex_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.dividends_node")]
    #[getter]
    fn dividends_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.dividends_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.ppe_additions_node")]
    #[getter]
    fn ppe_additions_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.ppe_additions_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.intangible_additions_node")]
    #[getter]
    fn intangible_additions_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.intangible_additions_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.dividends_equity_node")]
    #[getter]
    fn dividends_equity_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.dividends_equity_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.debt_balance_nodes")]
    #[getter]
    fn debt_balance_nodes(&self) -> Vec<NodePair> {
        self.inner
            .debt_balance_nodes
            .iter()
            .map(|(balance, rate)| (balance.to_string(), rate.as_ref().map(ToString::to_string)))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.cs_interest_node")]
    #[getter]
    fn cs_interest_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.cs_interest_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.wc_change_cf_node")]
    #[getter]
    fn wc_change_cf_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.wc_change_cf_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.current_assets_nodes")]
    #[getter]
    fn current_assets_nodes(&self) -> Vec<String> {
        node_strings(&self.inner.current_assets_nodes)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.current_liabilities_nodes")]
    #[getter]
    fn current_liabilities_nodes(&self) -> Vec<String> {
        node_strings(&self.inner.current_liabilities_nodes)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.config")]
    #[getter]
    fn config(&self) -> crate::bindings::statements::checks::PyCheckConfig {
        crate::bindings::statements::checks::PyCheckConfig::from_inner(self.inner.config.clone())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.opening_cash")]
    #[getter]
    fn opening_cash<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .opening_cash
            .as_ref()
            .map(|opening| crate::bindings::json_bridge::serde_to_py(py, opening))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.opening_retained_earnings")]
    #[getter]
    fn opening_retained_earnings<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .opening_retained_earnings
            .as_ref()
            .map(|opening| crate::bindings::json_bridge::serde_to_py(py, opening))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "ThreeStatementMapping.all_nodes")]
    #[getter]
    fn all_nodes(&self) -> Vec<String> {
        node_strings(&self.inner.all_nodes())
    }
}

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

crate::bindings::macros::serde_repr!(PyCreditMapping, "CreditMapping", field_order);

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditMapping.debt_node")]
    #[getter]
    fn debt_node(&self) -> &str {
        self.inner.debt_node.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditMapping.ebitda_node")]
    #[getter]
    fn ebitda_node(&self) -> &str {
        self.inner.ebitda_node.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditMapping.interest_expense_node")]
    #[getter]
    fn interest_expense_node(&self) -> &str {
        self.inner.interest_expense_node.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditMapping.fcf_node")]
    #[getter]
    fn fcf_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.fcf_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditMapping.cash_node")]
    #[getter]
    fn cash_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.cash_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditMapping.cash_burn_node")]
    #[getter]
    fn cash_burn_node(&self) -> Option<&str> {
        opt_node_str(&self.inner.cash_burn_node)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditMapping.leverage_warn")]
    #[getter]
    fn leverage_warn(&self) -> Option<(f64, f64)> {
        self.inner.leverage_warn
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditMapping.coverage_min_warn")]
    #[getter]
    fn coverage_min_warn(&self) -> Option<f64> {
        self.inner.coverage_min_warn
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._checks", "CreditMapping.config")]
    #[getter]
    fn config(&self) -> crate::bindings::statements::checks::PyCheckConfig {
        crate::bindings::statements::checks::PyCheckConfig::from_inner(self.inner.config.clone())
    }
}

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
