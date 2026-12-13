//! Python bindings for `finstack_quant_models::credit::liability_management`.

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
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
use pyo3::types::{PyList, PyModule};

#[doc = pydoc!("finstack_quant.models.credit.liability_management", "ExchangeOfferAnalysis")]
#[pyclass(
    name = "ExchangeOfferAnalysis",
    module = "finstack_quant.models.credit.liability_management",
    frozen,
    eq,
    skip_from_py_object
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

impl PyExchangeOfferAnalysis {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyExchangeOfferAnalysis,
    "ExchangeOfferAnalysis",
    module = "finstack_quant.models.credit.liability_management"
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
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyLeverageImpact {
    inner: LeverageImpact,
}

serde_repr!(PyLeverageImpact, "LeverageImpact");

py_getters!(PyLeverageImpact("LeverageImpact", module = "finstack_quant.models.credit.liability_management") |s| {
    pre_total_debt -> f64 = s.inner.pre_total_debt;
    post_total_debt -> f64 = s.inner.post_total_debt;
    pre_leverage -> f64 = s.inner.pre_leverage;
    post_leverage -> f64 = s.inner.post_leverage;
    leverage_reduction -> f64 = s.inner.leverage_reduction;
});

impl PyLeverageImpact {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyLeverageImpact,
    "LeverageImpact",
    module = "finstack_quant.models.credit.liability_management"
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
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyLmeAnalysis {
    inner: LmeAnalysis,
}

serde_repr!(PyLmeAnalysis, "LmeAnalysis");

py_getters!(PyLmeAnalysis("LmeAnalysis", module = "finstack_quant.models.credit.liability_management") |s| {
    lme_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.lme_type);
    cost -> f64 = s.inner.cost;
    notional_reduction -> f64 = s.inner.notional_reduction;
    discount_capture -> f64 = s.inner.discount_capture;
    discount_capture_fraction -> Option<f64> = s.inner.discount_capture_fraction;
    remaining_holder_impact_fraction -> f64 = s.inner.remaining_holder_impact_fraction;
    leverage_impact -> Option<PyLeverageImpact> = s
        .inner
        .leverage_impact
        .clone()
        .map(|inner| PyLeverageImpact { inner });
});

impl PyLmeAnalysis {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyLmeAnalysis,
    "LmeAnalysis",
    module = "finstack_quant.models.credit.liability_management"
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
        text_signature = "(*, lme_type, notional=..., participation_fraction=..., purchase_price_fraction=..., fee_fraction=..., asset_basis=..., transfer_fraction=..., ebitda=None)"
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
    notional -> Option<f64> = match s.inner {
        LmeTerms::OpenMarketRepurchase { notional, .. }
        | LmeTerms::TenderOffer { notional, .. }
        | LmeTerms::AmendAndExtend { notional, .. } => Some(notional),
        LmeTerms::Dropdown { .. } => None,
    };
    participation_fraction -> Option<f64> = match s.inner {
        LmeTerms::OpenMarketRepurchase { participation_fraction, .. }
        | LmeTerms::TenderOffer { participation_fraction, .. }
        | LmeTerms::AmendAndExtend { participation_fraction, .. } => Some(participation_fraction),
        LmeTerms::Dropdown { .. } => None,
    };
    purchase_price_fraction -> Option<f64> = match s.inner {
        LmeTerms::OpenMarketRepurchase { purchase_price_fraction, .. }
        | LmeTerms::TenderOffer { purchase_price_fraction, .. } => Some(purchase_price_fraction),
        _ => None,
    };
    fee_fraction -> Option<f64> = match s.inner {
        LmeTerms::AmendAndExtend { fee_fraction, .. } => Some(fee_fraction),
        _ => None,
    };
    asset_basis -> Option<String> = match &s.inner {
        LmeTerms::Dropdown { asset_basis, .. } => Some(asset_basis.clone()),
        _ => None,
    };
    transfer_fraction -> Option<f64> = match s.inner {
        LmeTerms::Dropdown { transfer_fraction, .. } => Some(transfer_fraction),
        _ => None,
    };
    ebitda -> Option<f64> = match s.inner {
        LmeTerms::OpenMarketRepurchase { ebitda, .. }
        | LmeTerms::TenderOffer { ebitda, .. }
        | LmeTerms::AmendAndExtend { ebitda, .. } => ebitda,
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
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "liability_management")?;
    m.setattr(
        "__doc__",
        pydoc!(
            "finstack_quant.models.credit.liability_management",
            "__module__"
        ),
    )?;

    m.add_class::<PyExchangeOffer>()?;
    m.add_class::<PyExchangeOfferAnalysis>()?;
    m.add_class::<PyLeverageImpact>()?;
    m.add_class::<PyLmeAnalysis>()?;
    m.add_class::<PyLmeTerms>()?;
    m.add_function(wrap_pyfunction!(analyze_exchange_offer, &m)?)?;
    m.add_function(wrap_pyfunction!(analyze_lme, &m)?)?;

    let all = PyList::new(
        py,
        [
            "ExchangeOffer",
            "ExchangeOfferAnalysis",
            "LeverageImpact",
            "LmeAnalysis",
            "LmeTerms",
            "analyze_exchange_offer",
            "analyze_lme",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}
