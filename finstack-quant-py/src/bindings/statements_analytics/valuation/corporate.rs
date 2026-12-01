//! LBO check mappings, WACC, and orchestrated corporate analysis Python bindings.

use super::sensitivity::PyCorporateValuationResult;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::bindings::statements_analytics::checks::{
    PyCreditMapping, PyThreeStatementMapping, extract_credit_mapping,
    extract_three_statement_mapping,
};
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::analysis::{
    CorporateAnalysis, CorporateAnalysisOptions, LboCheckMappings, WaccInputs,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "LboCheckMappings")]
#[pyclass(
    name = "LboCheckMappings",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyLboCheckMappings {
    pub(crate) inner: LboCheckMappings,
}

crate::bindings::macros::serde_repr!(PyLboCheckMappings, "LboCheckMappings", field_order);

#[pymethods]
impl PyLboCheckMappings {
    #[new]
    fn new(three_statement: &Bound<'_, PyAny>, credit: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: LboCheckMappings {
                three_statement: extract_three_statement_mapping(three_statement)?,
                credit: extract_credit_mapping(credit)?,
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "LboCheckMappings.three_statement")]
    #[getter]
    fn three_statement(&self) -> PyThreeStatementMapping {
        PyThreeStatementMapping {
            inner: self.inner.three_statement.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "LboCheckMappings.credit")]
    #[getter]
    fn credit(&self) -> PyCreditMapping {
        PyCreditMapping {
            inner: self.inner.credit.clone(),
        }
    }
}

wire_methods!(
    PyLboCheckMappings,
    LboCheckMappings,
    "LboCheckMappings",
    module = "finstack_quant.statements_analytics._valuation.corporate"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "CorporateAnalysis")]
#[pyclass(
    name = "CorporateAnalysis",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyCorporateAnalysis {
    pub(crate) inner: CorporateAnalysis,
}

#[pymethods]
impl PyCorporateAnalysis {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "CorporateAnalysis.statement")]
    #[getter]
    fn statement(&self) -> PyStatementResult {
        PyStatementResult {
            inner: self.inner.statement.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "CorporateAnalysis.equity")]
    #[getter]
    fn equity(&self) -> Option<PyCorporateValuationResult> {
        self.inner
            .equity
            .clone()
            .map(|inner| PyCorporateValuationResult { inner })
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "CorporateAnalysis.credit")]
    fn credit<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        let reports = pyo3::types::PyDict::new(py);
        for (id, report) in &self.inner.credit {
            reports.set_item(
                id,
                Bound::new(
                    py,
                    super::super::credit_context::PyCreditContextReport {
                        inner: report.clone(),
                    },
                )?,
            )?;
        }
        Ok(reports)
    }

    fn __repr__(&self) -> String {
        format!(
            "CorporateAnalysis(statement_nodes={}, equity={}, credit_instruments={})",
            self.inner.statement.cells.len(),
            if self.inner.equity.is_some() {
                "CorporateValuationResult(...)"
            } else {
                "None"
            },
            self.inner.credit.len()
        )
    }
}

wire_methods!(
    PyCorporateAnalysis,
    CorporateAnalysis,
    "CorporateAnalysis",
    module = "finstack_quant.statements_analytics._valuation.corporate"
);

impl PyCorporateAnalysis {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCorporateAnalysis,
    "CorporateAnalysis",
    module = "finstack_quant.statements_analytics._valuation.corporate"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "WaccInputs")]
#[pyclass(
    name = "WaccInputs",
    module = "finstack_quant.statements_analytics",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyWaccInputs {
    pub(crate) inner: WaccInputs,
}

crate::bindings::macros::serde_repr!(PyWaccInputs, "WaccInputs", field_order);

#[pymethods]
impl PyWaccInputs {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "WaccInputs.__init__")]
    #[new]
    #[pyo3(signature = (*, equity_weight, cost_of_equity, debt_weight, cost_of_debt, tax_rate))]
    fn new(
        equity_weight: &Bound<'_, PyAny>,
        cost_of_equity: f64,
        debt_weight: &Bound<'_, PyAny>,
        cost_of_debt: f64,
        tax_rate: f64,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: WaccInputs {
                equity_weight: finstack_quant_core::wire::DecimalWire(
                    crate::bindings::core::money::extract_exact_decimal(
                        equity_weight,
                        "equity_weight must be an exact decimal",
                    )?,
                ),
                cost_of_equity,
                debt_weight: finstack_quant_core::wire::DecimalWire(
                    crate::bindings::core::money::extract_exact_decimal(
                        debt_weight,
                        "debt_weight must be an exact decimal",
                    )?,
                ),
                cost_of_debt,
                tax_rate,
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "WaccInputs.equity_weight")]
    #[getter]
    fn equity_weight<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::core::money::decimal_to_py(py, self.inner.equity_weight.0)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "WaccInputs.cost_of_equity")]
    #[getter]
    fn cost_of_equity(&self) -> f64 {
        self.inner.cost_of_equity
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "WaccInputs.debt_weight")]
    #[getter]
    fn debt_weight<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::core::money::decimal_to_py(py, self.inner.debt_weight.0)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "WaccInputs.cost_of_debt")]
    #[getter]
    fn cost_of_debt(&self) -> f64 {
        self.inner.cost_of_debt
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "WaccInputs.tax_rate")]
    #[getter]
    fn tax_rate(&self) -> f64 {
        self.inner.tax_rate
    }
}

wire_methods!(
    PyWaccInputs,
    WaccInputs,
    "WaccInputs",
    module = "finstack_quant.statements_analytics._valuation.corporate"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "wacc")]
#[pyfunction]
#[pyo3(signature = (inputs))]
pub(super) fn wacc(inputs: PyWaccInputs) -> PyResult<f64> {
    finstack_quant_statements_analytics::analysis::wacc(&inputs.inner).map_err(statements_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.corporate", "run_corporate_analysis")]
#[pyfunction]
#[pyo3(signature = (model, options=None, market=None))]
pub(super) fn run_corporate_analysis<'py>(
    py: Python<'py>,
    model: PyRef<'py, PyFinancialModelSpec>,
    options: Option<&Bound<'py, PyAny>>,
    market: Option<PyRef<'py, PyMarketContext>>,
) -> PyResult<PyCorporateAnalysis> {
    let model = model.inner.clone();
    let options: CorporateAnalysisOptions =
        crate::bindings::module_utils::opt_py_to_serde(py, options, "CorporateAnalysisOptions")?
            .unwrap_or_default();
    let market = market.map(|market| market.inner.clone());

    let inner = py
        .detach(move || {
            finstack_quant_statements_analytics::analysis::run_corporate_analysis(
                model, options, market,
            )
        })
        .map_err(statements_to_py)?;
    Ok(PyCorporateAnalysis { inner })
}
