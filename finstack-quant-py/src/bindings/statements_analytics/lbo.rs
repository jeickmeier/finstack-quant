//! Dated leveraged buyout authoring and results.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::fields_from_py;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::analysis as native;
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyModule};

#[pyclass(
    name = "LboEarnings",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboEarnings")]
#[derive(Clone)]
struct PyLboEarnings {
    inner: native::LboEarnings,
}

serde_repr!(PyLboEarnings, "LboEarnings");

#[pymethods]
impl PyLboEarnings {
    #[new]
    #[pyo3(signature = (**fields), text_signature = "(*, node, period, multiple, basis)")]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboEarnings.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: fields_from_py(py, fields, "LboEarnings")?,
        })
    }
}

py_getters!(PyLboEarnings("LboEarnings", module = "finstack_quant.statements_analytics._lbo") |s| {
    node -> String = s.inner.node.clone();
    period -> String = s.inner.period.to_string();
    basis -> PyResult<String> = crate::bindings::extract::label(&s.inner.basis);
});

py_py_getters!(PyLboEarnings("LboEarnings", module = "finstack_quant.statements_analytics._lbo") |s, py, 'py| {
    multiple -> PyResult<Bound<'py, PyAny>> = crate::bindings::core::money::decimal_to_py(py, s.inner.multiple.0);
});

wire_methods!(
    PyLboEarnings,
    native::LboEarnings,
    "LboEarnings",
    module = "finstack_quant.statements_analytics._lbo"
);

#[pyclass(
    name = "LboDebtFunding",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboDebtFunding")]
#[derive(Clone)]
struct PyLboDebtFunding {
    inner: native::LboDebtFunding,
}

serde_repr!(PyLboDebtFunding, "LboDebtFunding");

#[pymethods]
impl PyLboDebtFunding {
    #[new]
    #[pyo3(signature = (**fields), text_signature = "(*, name, cash_proceeds, opening_face)")]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboDebtFunding.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: fields_from_py(py, fields, "LboDebtFunding")?,
        })
    }
}

py_getters!(PyLboDebtFunding("LboDebtFunding", module = "finstack_quant.statements_analytics._lbo") |s| {
    name -> String = s.inner.name.clone();
    cash_proceeds -> PyMoney = PyMoney::from_inner(s.inner.cash_proceeds);
    opening_face -> PyMoney = PyMoney::from_inner(s.inner.opening_face);
});

wire_methods!(
    PyLboDebtFunding,
    native::LboDebtFunding,
    "LboDebtFunding",
    module = "finstack_quant.statements_analytics._lbo"
);

#[pyclass(
    name = "LboFunding",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFunding")]
#[derive(Clone)]
struct PyLboFunding {
    inner: native::LboFunding,
}

serde_repr!(PyLboFunding, "LboFunding");

#[pymethods]
impl PyLboFunding {
    #[new]
    #[pyo3(signature = (**fields), text_signature = "(*, date, acquisition, transaction_fees, closing_credits, debt, sponsor_commitment=None)")]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFunding.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: fields_from_py(py, fields, "LboFunding")?,
        })
    }
}

py_getters!(PyLboFunding("LboFunding", module = "finstack_quant.statements_analytics._lbo") |s| {
    transaction_fees -> PyMoney = PyMoney::from_inner(s.inner.transaction_fees);
    closing_credits -> PyMoney = PyMoney::from_inner(s.inner.closing_credits);
    debt -> Vec<PyLboDebtFunding> = s
        .inner
        .debt
        .iter()
        .cloned()
        .map(|inner| PyLboDebtFunding { inner })
        .collect();
    sponsor_commitment -> Option<PyMoney> = s.inner.sponsor_commitment.map(PyMoney::from_inner);
});

py_py_getters!(PyLboFunding("LboFunding", module = "finstack_quant.statements_analytics._lbo") |s, py, 'py| {
    date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.date);
});

serde_getters!(
    PyLboFunding(
        "LboFunding",
        module = "finstack_quant.statements_analytics._lbo"
    ) | s
        | {
            acquisition = &s.inner.acquisition;
        }
);

wire_methods!(
    PyLboFunding,
    native::LboFunding,
    "LboFunding",
    module = "finstack_quant.statements_analytics._lbo"
);

#[pyclass(
    name = "LboRequest",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest")]
#[derive(Clone)]
struct PyLboRequest {
    inner: native::LboRequest,
}

serde_repr!(PyLboRequest, "LboRequest");

#[pymethods]
impl PyLboRequest {
    #[new]
    #[pyo3(signature = (**fields), text_signature = "(*, cut, exit_valuation_date, entry, funding, exit, exit_debt_node, exit_cash_node, exit_claims_node=None, interim_distributions_node=None, include_waterfall_equity_distributions=False, checks=None)")]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: fields_from_py(py, fields, "LboRequest")?,
        })
    }
}

py_getters!(PyLboRequest("LboRequest", module = "finstack_quant.statements_analytics._lbo") |s| {
    cut -> super::valuation::PyStatementValuationCut = super::valuation::PyStatementValuationCut { inner: s.inner.cut.clone() };
    entry -> PyLboEarnings = PyLboEarnings { inner: s.inner.entry.clone() };
    funding -> PyLboFunding = PyLboFunding { inner: s.inner.funding.clone() };
    exit -> PyLboEarnings = PyLboEarnings { inner: s.inner.exit.clone() };
    exit_debt_node -> String = s.inner.exit_debt_node.clone();
    exit_cash_node -> String = s.inner.exit_cash_node.clone();
    exit_claims_node -> Option<String> = s.inner.exit_claims_node.clone();
    interim_distributions_node -> Option<String> = s.inner.interim_distributions_node.clone();
    include_waterfall_equity_distributions -> bool = s.inner.include_waterfall_equity_distributions;
});

py_py_getters!(PyLboRequest("LboRequest", module = "finstack_quant.statements_analytics._lbo") |s, py, 'py| {
    exit_valuation_date -> PyResult<Bound<'py, PyAny>> =
        crate::bindings::date_utils::date_to_py(py, s.inner.exit_valuation_date);
});

serde_getters!(
    PyLboRequest(
        "LboRequest",
        module = "finstack_quant.statements_analytics._lbo"
    ) | s
        | {
            checks = &s.inner.checks;
        }
);

wire_methods!(
    PyLboRequest,
    native::LboRequest,
    "LboRequest",
    module = "finstack_quant.statements_analytics._lbo"
);

#[pyclass(
    name = "LboFundingResult",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFundingResult")]
#[derive(Clone)]
struct PyLboFundingResult {
    inner: native::LboFundingResult,
}

serde_repr!(PyLboFundingResult, "LboFundingResult");
wire_methods!(
    PyLboFundingResult,
    native::LboFundingResult,
    "LboFundingResult",
    module = "finstack_quant.statements_analytics._lbo"
);

py_getters!(PyLboFundingResult("LboFundingResult", module = "finstack_quant.statements_analytics._lbo") |s| {
    cash_uses -> PyMoney = PyMoney::from_inner(s.inner.cash_uses);
    debt_cash_proceeds -> PyMoney = PyMoney::from_inner(s.inner.debt_cash_proceeds);
    opening_debt_face -> PyMoney = PyMoney::from_inner(s.inner.opening_debt_face);
    required_sponsor_cash -> PyMoney = PyMoney::from_inner(s.inner.required_sponsor_cash);
    committed_cash_sources -> Option<PyMoney> = s.inner.committed_cash_sources.map(PyMoney::from_inner);
    funding_gap -> Option<PyMoney> = s.inner.funding_gap.map(PyMoney::from_inner);
});

#[pyclass(
    name = "LboExitBridge",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboExitBridge")]
#[derive(Clone)]
struct PyLboExitBridge {
    inner: native::LboExitBridge,
}

serde_repr!(PyLboExitBridge, "LboExitBridge");
wire_methods!(
    PyLboExitBridge,
    native::LboExitBridge,
    "LboExitBridge",
    module = "finstack_quant.statements_analytics._lbo"
);

py_getters!(PyLboExitBridge("LboExitBridge", module = "finstack_quant.statements_analytics._lbo") |s| {
    enterprise_value -> PyMoney = PyMoney::from_inner(s.inner.enterprise_value);
    net_debt -> PyMoney = PyMoney::from_inner(s.inner.net_debt);
    other_claims -> PyMoney = PyMoney::from_inner(s.inner.other_claims);
    common_equity_residual -> PyMoney = PyMoney::from_inner(s.inner.common_equity_residual);
    sponsor_proceeds -> PyMoney = PyMoney::from_inner(s.inner.sponsor_proceeds);
    sized_moic -> Option<f64> = s.inner.sized_moic;
    funded_moic -> Option<f64> = s.inner.funded_moic;
    sized_irr -> Option<f64> = s.inner.sized_irr;
    funded_irr -> Option<f64> = s.inner.funded_irr;
});

#[pyclass(
    name = "LboResult",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboResult")]
#[derive(Clone)]
struct PyLboResult {
    inner: native::LboResult,
}

serde_repr!(PyLboResult, "LboResult");

py_getters!(PyLboResult("LboResult", module = "finstack_quant.statements_analytics._lbo") |s| {
    checks -> Option<crate::bindings::statements::checks::PyCheckReport> = s
        .inner
        .checks
        .clone()
        .map(crate::bindings::statements::checks::PyCheckReport::from_inner);
    entry_earnings -> PyMoney = PyMoney::from_inner(s.inner.entry_earnings);
    entry_enterprise_value -> PyMoney = PyMoney::from_inner(s.inner.entry_enterprise_value);
    funding -> PyLboFundingResult = PyLboFundingResult {
        inner: s.inner.funding.clone(),
    };
    exit_earnings -> PyMoney = PyMoney::from_inner(s.inner.exit_earnings);
    exit -> PyLboExitBridge = PyLboExitBridge {
        inner: s.inner.exit.clone(),
    };
});

py_py_getters!(PyLboResult("LboResult", module = "finstack_quant.statements_analytics._lbo") |s, py, 'py| {
    entry_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.entry_date);
    exit_valuation_date -> PyResult<Bound<'py, PyAny>> =
        crate::bindings::date_utils::date_to_py(py, s.inner.exit_valuation_date);
});

serde_getters!(
    PyLboResult(
        "LboResult",
        module = "finstack_quant.statements_analytics._lbo"
    ) | s
        | {
            run = &s.inner.run;
        }
);

wire_methods!(
    PyLboResult,
    native::LboResult,
    "LboResult",
    module = "finstack_quant.statements_analytics._lbo"
);

impl PyLboResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        crate::bindings::core::table::PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyLboResult,
    "LboResult",
    module = "finstack_quant.statements_analytics._lbo"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "evaluate_lbo")]
#[pyfunction]
#[pyo3(signature = (model, request, market=None))]
fn evaluate_lbo<'py>(
    py: Python<'py>,
    model: PyRef<'py, PyFinancialModelSpec>,
    request: &PyLboRequest,
    market: Option<PyRef<'py, PyMarketContext>>,
) -> PyResult<PyLboResult> {
    let model = &model.inner;
    let request = &request.inner;
    let market = market.as_ref().map(|market| &market.inner);
    let inner = py
        .detach(move || native::evaluate_lbo(model, request, market))
        .map_err(statements_to_py)?;
    Ok(PyLboResult { inner })
}

/// Register dated LBO types and pricing.
pub(super) fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyLboEarnings>()?;
    m.add_class::<PyLboDebtFunding>()?;
    m.add_class::<PyLboFunding>()?;
    m.add_class::<PyLboRequest>()?;
    m.add_class::<PyLboFundingResult>()?;
    m.add_class::<PyLboExitBridge>()?;
    m.add_class::<PyLboResult>()?;
    m.add_function(wrap_pyfunction!(evaluate_lbo, m)?)
}
