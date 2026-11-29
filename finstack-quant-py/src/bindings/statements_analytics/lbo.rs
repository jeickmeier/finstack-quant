//! Dated leveraged buyout authoring and results.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::fields_from_py;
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

crate::bindings::macros::serde_repr!(PyLboEarnings, "LboEarnings");

crate::bindings::macros::py_getters!(PyLboEarnings |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboEarnings.node")]
    node -> String = s.inner.node.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboEarnings.period")]
    period -> String = s.inner.period.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboEarnings.basis")]
    basis -> PyResult<String> = crate::bindings::extract::label(&s.inner.basis);
});

#[pymethods]
impl PyLboEarnings {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboEarnings.multiple")]
    fn multiple<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::core::money::decimal_to_py(py, self.inner.multiple.0)
    }
}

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

crate::bindings::macros::wire_methods!(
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

crate::bindings::macros::serde_repr!(PyLboDebtFunding, "LboDebtFunding");

crate::bindings::macros::py_getters!(PyLboDebtFunding |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboDebtFunding.name")]
    name -> String = s.inner.name.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboDebtFunding.cash_proceeds")]
    cash_proceeds -> PyMoney = PyMoney::from_inner(s.inner.cash_proceeds);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboDebtFunding.opening_face")]
    opening_face -> PyMoney = PyMoney::from_inner(s.inner.opening_face);
});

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

crate::bindings::macros::wire_methods!(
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

crate::bindings::macros::serde_repr!(PyLboFunding, "LboFunding");

crate::bindings::macros::py_getters!(PyLboFunding |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFunding.transaction_fees")]
    transaction_fees -> PyMoney = PyMoney::from_inner(s.inner.transaction_fees);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFunding.closing_credits")]
    closing_credits -> PyMoney = PyMoney::from_inner(s.inner.closing_credits);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFunding.debt")]
    debt -> Vec<PyLboDebtFunding> = s.inner.debt.iter().cloned().map(|inner| PyLboDebtFunding { inner }).collect();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFunding.sponsor_commitment")]
    sponsor_commitment -> Option<PyMoney> = s.inner.sponsor_commitment.map(PyMoney::from_inner);
});

#[pymethods]
impl PyLboFunding {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFunding.date")]
    fn date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.date)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFunding.acquisition")]
    fn acquisition<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.acquisition)
    }
}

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

crate::bindings::macros::wire_methods!(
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

crate::bindings::macros::serde_repr!(PyLboRequest, "LboRequest");

crate::bindings::macros::py_getters!(PyLboRequest |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.cut")]
    cut -> super::valuation::PyStatementValuationCut = super::valuation::PyStatementValuationCut { inner: s.inner.cut.clone() };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.entry")]
    entry -> PyLboEarnings = PyLboEarnings { inner: s.inner.entry.clone() };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.funding")]
    funding -> PyLboFunding = PyLboFunding { inner: s.inner.funding.clone() };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.exit")]
    exit -> PyLboEarnings = PyLboEarnings { inner: s.inner.exit.clone() };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.exit_debt_node")]
    exit_debt_node -> String = s.inner.exit_debt_node.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.exit_cash_node")]
    exit_cash_node -> String = s.inner.exit_cash_node.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.exit_claims_node")]
    exit_claims_node -> Option<String> = s.inner.exit_claims_node.clone();
});

#[pymethods]
impl PyLboRequest {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.exit_valuation_date")]
    fn exit_valuation_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.exit_valuation_date)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.checks")]
    fn checks<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.checks)
    }
}

#[pymethods]
impl PyLboRequest {
    #[new]
    #[pyo3(signature = (**fields), text_signature = "(*, cut, exit_valuation_date, entry, funding, exit, exit_debt_node, exit_cash_node, exit_claims_node=None, checks=None)")]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboRequest.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: fields_from_py(py, fields, "LboRequest")?,
        })
    }
}

crate::bindings::macros::wire_methods!(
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

crate::bindings::macros::serde_repr!(PyLboFundingResult, "LboFundingResult");
crate::bindings::macros::wire_methods!(
    PyLboFundingResult,
    native::LboFundingResult,
    "LboFundingResult",
    module = "finstack_quant.statements_analytics._lbo"
);

#[pymethods]
impl PyLboFundingResult {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFundingResult.cash_uses")]
    fn cash_uses(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.cash_uses)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFundingResult.debt_cash_proceeds")]
    fn debt_cash_proceeds(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.debt_cash_proceeds)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFundingResult.opening_debt_face")]
    fn opening_debt_face(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.opening_debt_face)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFundingResult.required_sponsor_cash")]
    fn required_sponsor_cash(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.required_sponsor_cash)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFundingResult.committed_cash_sources")]
    fn committed_cash_sources(&self) -> Option<PyMoney> {
        self.inner.committed_cash_sources.map(PyMoney::from_inner)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboFundingResult.funding_gap")]
    fn funding_gap(&self) -> Option<PyMoney> {
        self.inner.funding_gap.map(PyMoney::from_inner)
    }
}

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

crate::bindings::macros::serde_repr!(PyLboExitBridge, "LboExitBridge");
crate::bindings::macros::wire_methods!(
    PyLboExitBridge,
    native::LboExitBridge,
    "LboExitBridge",
    module = "finstack_quant.statements_analytics._lbo"
);

#[pymethods]
impl PyLboExitBridge {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboExitBridge.enterprise_value")]
    fn enterprise_value(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.enterprise_value)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboExitBridge.net_debt")]
    fn net_debt(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.net_debt)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboExitBridge.other_claims")]
    fn other_claims(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.other_claims)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboExitBridge.common_equity_residual")]
    fn common_equity_residual(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.common_equity_residual)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboExitBridge.sponsor_proceeds")]
    fn sponsor_proceeds(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.sponsor_proceeds)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboExitBridge.sized_moic")]
    fn sized_moic(&self) -> Option<f64> {
        self.inner.sized_moic
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboExitBridge.funded_moic")]
    fn funded_moic(&self) -> Option<f64> {
        self.inner.funded_moic
    }
}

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

crate::bindings::macros::serde_repr!(PyLboResult, "LboResult");

#[pymethods]
impl PyLboResult {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboResult.entry_date")]
    fn entry_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.entry_date)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboResult.exit_valuation_date")]
    fn exit_valuation_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.exit_valuation_date)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboResult.run")]
    fn run<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.run)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboResult.checks")]
    fn checks(&self) -> Option<crate::bindings::statements::checks::PyCheckReport> {
        self.inner
            .checks
            .clone()
            .map(crate::bindings::statements::checks::PyCheckReport::from_inner)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboResult.entry_earnings")]
    fn entry_earnings(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.entry_earnings)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboResult.entry_enterprise_value")]
    fn entry_enterprise_value(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.entry_enterprise_value)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboResult.funding")]
    fn funding(&self) -> PyLboFundingResult {
        PyLboFundingResult {
            inner: self.inner.funding.clone(),
        }
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboResult.exit_earnings")]
    fn exit_earnings(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.exit_earnings)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._lbo", "LboResult.exit")]
    fn exit(&self) -> PyLboExitBridge {
        PyLboExitBridge {
            inner: self.inner.exit.clone(),
        }
    }
}

crate::bindings::macros::wire_methods!(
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

crate::bindings::macros::tabular_methods!(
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
