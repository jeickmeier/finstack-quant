//! Python bindings for the statement reports: structured credit assessment
//! and the P&L summary.
//!
//! `credit_assessment` returns the typed `CreditAssessment` (with a
//! per-period `series`); `pl_summary_report` returns a `PLSummaryReport`
//! that renders to text, a table envelope, or a pandas frame from one Rust
//! implementation.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::parse_period_id;
use crate::errors::core_to_py;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements_analytics::analysis::{
    CreditAssessment, CreditAssessmentConfig, CreditAssessmentPoint, PLSummaryReport,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessmentPoint")]
#[pyclass(
    name = "CreditAssessmentPoint",
    module = "finstack_quant.statements_analytics",
    eq,
    frozen,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyCreditAssessmentPoint {
    pub(crate) inner: CreditAssessmentPoint,
}

serde_repr!(PyCreditAssessmentPoint, "CreditAssessmentPoint");
wire_methods!(
    PyCreditAssessmentPoint,
    CreditAssessmentPoint,
    "CreditAssessmentPoint",
    module = "finstack_quant.statements_analytics._reports"
);

py_getters!(PyCreditAssessmentPoint("CreditAssessmentPoint", module = "finstack_quant.statements_analytics._reports") |s| {
    period -> &str = &s.inner.period;
    leverage_ratio -> Option<f64> = s.inner.leverage_ratio;
    net_leverage -> Option<f64> = s.inner.net_leverage;
    interest_coverage -> Option<f64> = s.inner.interest_coverage;
    cash_interest_coverage -> Option<f64> = s.inner.cash_interest_coverage;
    ebitda_less_capex_coverage -> Option<f64> = s.inner.ebitda_less_capex_coverage;
    fcf_to_debt -> Option<f64> = s.inner.fcf_to_debt;
    free_cash_flow -> Option<f64> = s.inner.free_cash_flow;
    total_liquidity -> Option<f64> = s.inner.total_liquidity;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessment")]
#[pyclass(
    name = "CreditAssessment",
    module = "finstack_quant.statements_analytics",
    eq,
    from_py_object,
    frozen
)]
#[derive(Clone, PartialEq)]
pub struct PyCreditAssessment {
    pub(crate) inner: CreditAssessment,
}

serde_repr!(PyCreditAssessment, "CreditAssessment", field_order);

#[pymethods]
impl PyCreditAssessment {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessment.to_text")]
    fn to_text(&self) -> String {
        self.inner.to_text()
    }
}

py_getters!(PyCreditAssessment("CreditAssessment", module = "finstack_quant.statements_analytics._reports") |s| {
    period -> &str = &s.inner.period;
    currency -> Option<String> = s.inner.currency.map(|c| c.to_string());
    leverage_ratio -> Option<f64> = s.inner.leverage_ratio;
    net_leverage -> Option<f64> = s.inner.net_leverage;
    interest_coverage -> Option<f64> = s.inner.interest_coverage;
    cash_interest_coverage -> Option<f64> = s.inner.cash_interest_coverage;
    ebitda_less_capex_coverage -> Option<f64> = s.inner.ebitda_less_capex_coverage;
    fcf_to_debt -> Option<f64> = s.inner.fcf_to_debt;
    free_cash_flow -> Option<f64> = s.inner.free_cash_flow;
    total_liquidity -> Option<f64> = s.inner.total_liquidity;
    series -> Vec<PyCreditAssessmentPoint> = s
        .inner
        .series
        .iter()
        .cloned()
        .map(|inner| PyCreditAssessmentPoint { inner })
        .collect();
});

wire_methods!(
    PyCreditAssessment,
    CreditAssessment,
    "CreditAssessment",
    module = "finstack_quant.statements_analytics._reports"
);

impl PyCreditAssessment {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table())
    }
}

tabular_methods!(
    PyCreditAssessment,
    "CreditAssessment",
    module = "finstack_quant.statements_analytics._reports"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "credit_assessment")]
#[pyfunction]
#[pyo3(signature = (results, period, config=None))]
fn credit_assessment(
    py: Python<'_>,
    results: PyRef<'_, PyStatementResult>,
    period: &str,
    config: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyCreditAssessment> {
    let results = &results.inner;
    let period = parse_period_id(period)?;
    let config: CreditAssessmentConfig = match config {
        Some(obj) => crate::bindings::json_bridge::py_to_serde(py, obj, "config")?,
        None => CreditAssessmentConfig::standard(),
    };
    Ok(PyCreditAssessment {
        inner: finstack_quant_statements_analytics::analysis::credit_assessment(
            results, period, &config,
        )
        .map_err(crate::errors::statements_to_py)?,
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "PLSummaryReport")]
#[pyclass(
    name = "PLSummaryReport",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyPLSummaryReport {
    results: StatementResult,
    line_items: Vec<String>,
    periods: Vec<PeriodId>,
}

impl PyPLSummaryReport {
    fn report(&self) -> PLSummaryReport<'_> {
        PLSummaryReport::from_slices(&self.results, &self.line_items, &self.periods)
    }

    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.report().to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

type PlSummaryReduce<'py> = (
    Bound<'py, PyAny>,
    (PyStatementResult, Vec<String>, Vec<String>),
);

#[pymethods]
impl PyPLSummaryReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "PLSummaryReport.to_text")]
    fn to_text(&self) -> String {
        self.report().to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "PLSummaryReport.__reduce__")]
    fn __reduce__<'py>(&self, py: Python<'py>) -> PyResult<PlSummaryReduce<'py>> {
        let factory = py
            .import("finstack_quant.statements_analytics")?
            .getattr("pl_summary_report")?;
        Ok((
            factory,
            (
                PyStatementResult {
                    inner: self.results.clone(),
                },
                self.line_items.clone(),
                self.periods.iter().map(ToString::to_string).collect(),
            ),
        ))
    }

    fn __str__(&self) -> String {
        self.to_text()
    }

    fn __repr__(&self) -> String {
        format!(
            "PLSummaryReport(line_items={:?}, periods={:?})",
            self.line_items,
            self.periods
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        )
    }
}

py_getters!(PyPLSummaryReport("PLSummaryReport", module = "finstack_quant.statements_analytics._reports") |s| {
    line_items -> Vec<String> = s.line_items.clone();
    periods -> Vec<String> = s.periods.iter().map(ToString::to_string).collect();
});

tabular_methods!(
    PyPLSummaryReport,
    "PLSummaryReport",
    module = "finstack_quant.statements_analytics._reports"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "pl_summary_report")]
#[pyfunction]
#[pyo3(text_signature = "(results, line_items, periods)")]
fn pl_summary_report(
    results: PyRef<'_, PyStatementResult>,
    line_items: Vec<String>,
    periods: Vec<String>,
) -> PyResult<PyPLSummaryReport> {
    let results = results.inner.clone();
    let periods = periods
        .iter()
        .map(|p| parse_period_id(p))
        .collect::<PyResult<Vec<_>>>()?;
    Ok(PyPLSummaryReport {
        results,
        line_items,
        periods,
    })
}

/// Register report types and functions.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyCreditAssessmentPoint>()?;
    m.add_class::<PyCreditAssessment>()?;
    m.add_class::<PyPLSummaryReport>()?;
    m.add_function(pyo3::wrap_pyfunction!(credit_assessment, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(pl_summary_report, m)?)?;
    Ok(())
}
