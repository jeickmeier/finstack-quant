//! Python bindings for the statement reports: structured credit assessment
//! and the P&L summary.
//!
//! `credit_assessment` returns the typed `CreditAssessment` (with a
//! per-period `series`); `pl_summary_report` returns a `PLSummaryReport`
//! that renders to text, a table envelope, or a pandas frame from one Rust
//! implementation. The `*_text` twins remain for WASM parity.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::parse_period_id;
use crate::errors::core_to_py;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::evaluator::StatementResult;
use finstack_quant_statements_analytics::analysis::{
    CreditAssessment, CreditAssessmentPoint, PLSummaryReport,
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

crate::bindings::macros::serde_repr!(PyCreditAssessmentPoint, "CreditAssessmentPoint");
crate::bindings::macros::wire_methods!(
    PyCreditAssessmentPoint,
    CreditAssessmentPoint,
    "CreditAssessmentPoint",
    module = "finstack_quant.statements_analytics._reports"
);

#[pymethods]
impl PyCreditAssessmentPoint {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessmentPoint.period")]
    #[getter]
    fn period(&self) -> &str {
        &self.inner.period
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessmentPoint.leverage_ratio")]
    #[getter]
    fn leverage_ratio(&self) -> Option<f64> {
        self.inner.leverage_ratio
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessmentPoint.interest_coverage")]
    #[getter]
    fn interest_coverage(&self) -> Option<f64> {
        self.inner.interest_coverage
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessmentPoint.free_cash_flow")]
    #[getter]
    fn free_cash_flow(&self) -> Option<f64> {
        self.inner.free_cash_flow
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessment")]
#[pyclass(
    name = "CreditAssessment",
    module = "finstack_quant.statements_analytics",
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyCreditAssessment {
    pub(crate) inner: CreditAssessment,
}

crate::bindings::macros::serde_repr!(PyCreditAssessment, "CreditAssessment", field_order);

#[pymethods]
impl PyCreditAssessment {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessment.period")]
    #[getter]
    fn period(&self) -> &str {
        &self.inner.period
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessment.leverage_ratio")]
    #[getter]
    fn leverage_ratio(&self) -> Option<f64> {
        self.inner.leverage_ratio
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessment.interest_coverage")]
    #[getter]
    fn interest_coverage(&self) -> Option<f64> {
        self.inner.interest_coverage
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessment.free_cash_flow")]
    #[getter]
    fn free_cash_flow(&self) -> Option<f64> {
        self.inner.free_cash_flow
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessment.series")]
    #[getter]
    fn series(&self) -> Vec<PyCreditAssessmentPoint> {
        self.inner
            .series
            .iter()
            .cloned()
            .map(|inner| PyCreditAssessmentPoint { inner })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "CreditAssessment.to_text")]
    fn to_text(&self) -> String {
        self.inner.to_text()
    }
}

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
#[pyo3(text_signature = "(results, period)")]
fn credit_assessment(
    results: PyRef<'_, PyStatementResult>,
    period: &str,
) -> PyResult<PyCreditAssessment> {
    let results = &results.inner;
    let period = parse_period_id(period)?;
    Ok(PyCreditAssessment {
        inner: finstack_quant_statements_analytics::analysis::credit_assessment(results, period)
            .map_err(crate::errors::statements_to_py)?,
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "PLSummaryReport")]
#[pyclass(
    name = "PLSummaryReport",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyPLSummaryReport {
    results: StatementResult,
    line_items: Vec<String>,
    periods: Vec<PeriodId>,
}

impl PyPLSummaryReport {
    fn report(&self) -> PLSummaryReport<'_> {
        PLSummaryReport::new(&self.results, self.line_items.clone(), self.periods.clone())
    }

    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.report().to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

#[pymethods]
impl PyPLSummaryReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "PLSummaryReport.line_items")]
    #[getter]
    fn line_items(&self) -> Vec<String> {
        self.line_items.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "PLSummaryReport.periods")]
    #[getter]
    fn periods(&self) -> Vec<String> {
        self.periods.iter().map(ToString::to_string).collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._reports", "PLSummaryReport.to_text")]
    fn to_text(&self) -> String {
        self.report().to_string()
    }

    fn __str__(&self) -> String {
        self.to_text()
    }

    fn __repr__(&self) -> String {
        format!(
            "PLSummaryReport(line_items={:?}, periods={:?})",
            self.line_items,
            self.periods()
        )
    }
}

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
