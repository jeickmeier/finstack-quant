//! LBO check mappings, WACC, and orchestrated corporate analysis Python bindings.

use super::sensitivity::PyCorporateValuationResult;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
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
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyLboCheckMappings {
    pub(crate) inner: LboCheckMappings,
}

serde_repr!(PyLboCheckMappings, "LboCheckMappings", field_order);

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
}

py_getters!(PyLboCheckMappings("LboCheckMappings", module = "finstack_quant.statements_analytics._valuation.corporate") |s| {
    three_statement -> PyThreeStatementMapping = PyThreeStatementMapping {
        inner: s.inner.three_statement.clone(),
    };
    credit -> PyCreditMapping = PyCreditMapping {
        inner: s.inner.credit.clone(),
    };
});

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
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyCorporateAnalysis {
    pub(crate) inner: CorporateAnalysis,
}

py_getters!(PyCorporateAnalysis("CorporateAnalysis", module = "finstack_quant.statements_analytics._valuation.corporate") |s| {
    statement -> PyStatementResult = PyStatementResult {
        inner: s.inner.statement.clone(),
    };
    equity -> Option<PyCorporateValuationResult> = s
        .inner
        .equity
        .clone()
        .map(|inner| PyCorporateValuationResult { inner });
});

py_py_getters!(PyCorporateAnalysis("CorporateAnalysis", module = "finstack_quant.statements_analytics._valuation.corporate") |s, py, 'py| {
    credit -> PyResult<Bound<'py, pyo3::types::PyDict>> = {
        let reports = pyo3::types::PyDict::new(py);
        for (id, report) in &s.inner.credit {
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
    };
});

serde_repr!(PyCorporateAnalysis, "CorporateAnalysis");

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

serde_repr!(PyWaccInputs, "WaccInputs", field_order);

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
}

py_getters!(PyWaccInputs("WaccInputs", module = "finstack_quant.statements_analytics._valuation.corporate") |s| {
    cost_of_equity -> f64 = s.inner.cost_of_equity;
    cost_of_debt -> f64 = s.inner.cost_of_debt;
    tax_rate -> f64 = s.inner.tax_rate;
});

py_py_getters!(PyWaccInputs("WaccInputs", module = "finstack_quant.statements_analytics._valuation.corporate") |s, py, 'py| {
    equity_weight -> PyResult<Bound<'py, PyAny>> =
        crate::bindings::core::money::decimal_to_py(py, s.inner.equity_weight.0);
    debt_weight -> PyResult<Bound<'py, PyAny>> =
        crate::bindings::core::money::decimal_to_py(py, s.inner.debt_weight.0);
});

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
        crate::bindings::json_bridge::opt_py_to_serde(py, options, "CorporateAnalysisOptions")?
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
