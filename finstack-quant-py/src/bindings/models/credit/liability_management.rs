//! Python bindings for `finstack_quant_models::credit::liability_management`.

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::credit::liability_management::{
    self as lm, ExchangeOffer, ExchangeOfferAnalysis, LeverageImpact, LmeAnalysis, LmeTerms,
};
use pyo3::prelude::*;
use pyo3::types::PyModule;

#[doc = pydoc!("finstack_quant.models.credit.liability_management", "ExchangeOfferAnalysis")]
#[pyclass(
    name = "ExchangeOfferAnalysis",
    module = "finstack_quant.models.credit.liability_management",
    frozen,
    eq
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyExchangeOfferAnalysis {
    inner: ExchangeOfferAnalysis,
}

serde_repr!(PyExchangeOfferAnalysis, "ExchangeOfferAnalysis");

py_getters!(PyExchangeOfferAnalysis("ExchangeOfferAnalysis", module = "finstack_quant.models.credit.liability_management") |s| {
    offer -> PyExchangeOffer = PyExchangeOffer { inner: s.inner.offer.clone() };
    tender_pv -> PyMoney = PyMoney::from_inner(s.inner.tender_pv);
    pv_gain -> PyMoney = PyMoney::from_inner(s.inner.pv_gain);
    breakeven_holdout_pv -> PyMoney = PyMoney::from_inner(s.inner.breakeven_holdout_pv);
    tender_pv_per_old_par -> Option<f64> = s.inner.tender_pv_per_old_par;
    clears_hurdle -> bool = s.inner.clears_hurdle;
});

tabular_methods!(
    PyExchangeOfferAnalysis,
    "ExchangeOfferAnalysis",
    module = "finstack_quant.models.credit.liability_management",
    table = to_table
);
wire_methods!(
    PyExchangeOfferAnalysis,
    ExchangeOfferAnalysis,
    "ExchangeOfferAnalysis",
    module = "finstack_quant.models.credit.liability_management"
);

#[doc = pydoc!("finstack_quant.models.credit.liability_management", "LeverageImpact")]
#[pyclass(
    name = "LeverageImpact",
    module = "finstack_quant.models.credit.liability_management",
    frozen,
    eq
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyLeverageImpact {
    inner: LeverageImpact,
}

serde_repr!(PyLeverageImpact, "LeverageImpact");

py_getters!(PyLeverageImpact("LeverageImpact", module = "finstack_quant.models.credit.liability_management") |s| {
    pre_total_debt -> PyMoney = PyMoney::from_inner(s.inner.pre_total_debt);
    post_total_debt -> PyMoney = PyMoney::from_inner(s.inner.post_total_debt);
    pre_leverage -> f64 = s.inner.pre_leverage;
    post_leverage -> f64 = s.inner.post_leverage;
    leverage_reduction -> f64 = s.inner.leverage_reduction;
});

tabular_methods!(
    PyLeverageImpact,
    "LeverageImpact",
    module = "finstack_quant.models.credit.liability_management",
    table = to_table
);
wire_methods!(
    PyLeverageImpact,
    LeverageImpact,
    "LeverageImpact",
    module = "finstack_quant.models.credit.liability_management"
);

#[doc = pydoc!("finstack_quant.models.credit.liability_management", "LmeAnalysis")]
#[pyclass(
    name = "LmeAnalysis",
    module = "finstack_quant.models.credit.liability_management",
    frozen,
    eq
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyLmeAnalysis {
    inner: LmeAnalysis,
}

serde_repr!(PyLmeAnalysis, "LmeAnalysis");

py_getters!(PyLmeAnalysis("LmeAnalysis", module = "finstack_quant.models.credit.liability_management") |s| {
    lme_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.lme_type);
    cost -> PyMoney = PyMoney::from_inner(s.inner.cost);
    notional_reduction -> PyMoney = PyMoney::from_inner(s.inner.notional_reduction);
    terms -> PyLmeTerms = PyLmeTerms {inner: s.inner.terms.clone()};
    participating_par -> PyMoney = PyMoney::from_inner(s.inner.participating_par);
    remaining_target_par -> Option<PyMoney> = s.inner.remaining_target_par.map(PyMoney::from_inner);
    discount_capture -> Option<PyMoney> = s.inner.discount_capture.map(PyMoney::from_inner);
    discount_capture_fraction -> Option<String> = s.inner.discount_capture_fraction.map(|v|v.normalize().to_string());
    transfer_fraction -> Option<String> = s.inner.transfer_fraction.map(|v|v.normalize().to_string());
    leverage_impact -> Option<PyLeverageImpact> = s
        .inner
        .leverage_impact
        .clone()
        .map(|inner| PyLeverageImpact { inner });
});

tabular_methods!(
    PyLmeAnalysis,
    "LmeAnalysis",
    module = "finstack_quant.models.credit.liability_management",
    table = to_table
);
wire_methods!(
    PyLmeAnalysis,
    LmeAnalysis,
    "LmeAnalysis",
    module = "finstack_quant.models.credit.liability_management"
);

#[doc = pydoc!("finstack_quant.models.credit.liability_management", "ExchangeOffer")]
#[pyclass(
    name = "ExchangeOffer",
    module = "finstack_quant.models.credit.liability_management",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyExchangeOffer {
    inner: ExchangeOffer,
}

#[pymethods]
impl PyExchangeOffer {
    #[doc = pydoc!("finstack_quant.models.credit.liability_management", "ExchangeOffer.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, position_id, valuation_date, exchange_type, holdout_pv, replacement_claims_pv, tender_cash_pv, equity_pv, minimum_gain, old_par=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::json_bridge::fields_from_py(py, fields, "ExchangeOffer")?,
        })
    }
}

serde_repr!(PyExchangeOffer, "ExchangeOffer");

py_getters!(PyExchangeOffer("ExchangeOffer", module = "finstack_quant.models.credit.liability_management") |s| {
    position_id -> String = s.inner.position_id.clone();
    exchange_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.exchange_type);
    holdout_pv -> PyMoney = PyMoney::from_inner(s.inner.holdout_pv);
    replacement_claims_pv -> PyMoney = PyMoney::from_inner(s.inner.replacement_claims_pv);
    tender_cash_pv -> PyMoney = PyMoney::from_inner(s.inner.tender_cash_pv);
    equity_pv -> PyMoney = PyMoney::from_inner(s.inner.equity_pv);
    minimum_gain -> PyMoney = PyMoney::from_inner(s.inner.minimum_gain);
    old_par -> Option<PyMoney> = s.inner.old_par.map(PyMoney::from_inner);
});

py_py_getters!(PyExchangeOffer("ExchangeOffer", module = "finstack_quant.models.credit.liability_management") |s, py, 'py| {
    valuation_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.valuation_date);
});

wire_methods!(
    PyExchangeOffer,
    ExchangeOffer,
    "ExchangeOffer",
    module = "finstack_quant.models.credit.liability_management"
);

#[doc = pydoc!("finstack_quant.models.credit.liability_management", "LmeTerms")]
#[pyclass(
    name = "LmeTerms",
    module = "finstack_quant.models.credit.liability_management",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyLmeTerms {
    inner: LmeTerms,
}

#[pymethods]
impl PyLmeTerms {
    #[doc = pydoc!("finstack_quant.models.credit.liability_management", "LmeTerms.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, lme_type, notional=..., participation_fraction=..., purchase_price_fraction=..., fee_fraction=..., asset_basis=..., transfer_fraction=..., currency=..., gross_debt=None, ebitda=None)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        Ok(Self {
            inner: crate::bindings::json_bridge::fields_from_py(py, fields, "LmeTerms")?,
        })
    }
}

serde_repr!(PyLmeTerms, "LmeTerms");

py_getters!(PyLmeTerms("LmeTerms", module = "finstack_quant.models.credit.liability_management") |s| {
    lme_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.lme_type());
    notional -> Option<PyMoney> = match s.inner {
        LmeTerms::OpenMarketRepurchase { notional, .. }
        | LmeTerms::TenderOffer { notional, .. }
        | LmeTerms::AmendAndExtend { notional, .. } => Some(PyMoney::from_inner(notional)),
        LmeTerms::Dropdown { .. } => None,
    };
    participation_fraction -> Option<String> = match s.inner {
        LmeTerms::OpenMarketRepurchase { participation_fraction, .. }
        | LmeTerms::TenderOffer { participation_fraction, .. }
        | LmeTerms::AmendAndExtend { participation_fraction, .. } => Some(participation_fraction.normalize().to_string()),
        LmeTerms::Dropdown { .. } => None,
    };
    purchase_price_fraction -> Option<String> = match s.inner {
        LmeTerms::OpenMarketRepurchase { purchase_price_fraction, .. }
        | LmeTerms::TenderOffer { purchase_price_fraction, .. } => Some(purchase_price_fraction.normalize().to_string()),
        _ => None,
    };
    fee_fraction -> Option<String> = match s.inner {
        LmeTerms::AmendAndExtend { fee_fraction, .. } => Some(fee_fraction.normalize().to_string()),
        _ => None,
    };
    asset_basis -> Option<String> = match &s.inner {
        LmeTerms::Dropdown { asset_basis, .. } => Some(asset_basis.clone()),
        _ => None,
    };
    transfer_fraction -> Option<String> = match s.inner {
        LmeTerms::Dropdown { transfer_fraction, .. } => Some(transfer_fraction.normalize().to_string()),
        _ => None,
    };
    currency -> Option<String> = match s.inner {
        LmeTerms::Dropdown { currency, .. } => Some(currency.to_string()),
        _ => None,
    };
    gross_debt -> Option<PyMoney> = match s.inner {
        LmeTerms::OpenMarketRepurchase { gross_debt, .. }
        | LmeTerms::TenderOffer { gross_debt, .. }
        | LmeTerms::AmendAndExtend { gross_debt, .. } => gross_debt.map(PyMoney::from_inner),
        LmeTerms::Dropdown { .. } => None,
    };
    ebitda -> Option<PyMoney> = match s.inner {
        LmeTerms::OpenMarketRepurchase { ebitda, .. }
        | LmeTerms::TenderOffer { ebitda, .. }
        | LmeTerms::AmendAndExtend { ebitda, .. } => ebitda.map(PyMoney::from_inner),
        LmeTerms::Dropdown { .. } => None,
    };
});

wire_methods!(
    PyLmeTerms,
    LmeTerms,
    "LmeTerms",
    module = "finstack_quant.models.credit.liability_management"
);

#[doc = pydoc!("finstack_quant.models.credit.liability_management", "analyze_exchange_offer")]
#[pyfunction]
#[pyo3(text_signature = "(offer)")]
fn analyze_exchange_offer(offer: &Bound<'_, PyAny>) -> PyResult<PyExchangeOfferAnalysis> {
    let offer = crate::bindings::json_bridge::extract_typed_or_serde(
        offer,
        "ExchangeOffer",
        |typed: &PyExchangeOffer| typed.inner.clone(),
    )?;
    lm::analyze_exchange_offer(&offer)
        .map(|inner| PyExchangeOfferAnalysis { inner })
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models.credit.liability_management", "analyze_lme")]
#[pyfunction]
#[pyo3(text_signature = "(terms)")]
fn analyze_lme(terms: &Bound<'_, PyAny>) -> PyResult<PyLmeAnalysis> {
    let terms = crate::bindings::json_bridge::extract_typed_or_serde(
        terms,
        "LmeTerms",
        |typed: &PyLmeTerms| typed.inner.clone(),
    )?;
    lm::analyze_lme(&terms)
        .map(|inner| PyLmeAnalysis { inner })
        .map_err(core_to_py)
}

/// Build the `finstack_quant.models.credit.liability_management` submodule.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "liability_management",
        pydoc!(
            "finstack_quant.models.credit.liability_management",
            "__module__"
        ),
        &[
            "ExchangeOffer",
            "ExchangeOfferAnalysis",
            "LeverageImpact",
            "LmeAnalysis",
            "LmeTerms",
            "analyze_exchange_offer",
            "analyze_lme",
        ],
        |m| {
            m.add_class::<PyExchangeOffer>()?;
            m.add_class::<PyExchangeOfferAnalysis>()?;
            m.add_class::<PyLeverageImpact>()?;
            m.add_class::<PyLmeAnalysis>()?;
            m.add_class::<PyLmeTerms>()?;
            m.add_function(wrap_pyfunction!(analyze_exchange_offer, m)?)?;
            m.add_function(wrap_pyfunction!(analyze_lme, m)?)?;
            Ok(())
        },
    )
}
