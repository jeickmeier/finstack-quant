//! Python bindings for `finstack_quant_models::credit::liability_management`.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::credit::liability_management::{
    self as lm, ExchangeOffer, ExchangeOfferAnalysis, ExchangeType, LeverageImpact, LmeAnalysis,
    LmeTerms, TENDER_RECOMMENDATION_HURDLE,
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
    exchange_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.exchange_type);
    old_npv -> f64 = s.inner.old_npv;
    new_npv -> f64 = s.inner.new_npv;
    consent_fee -> f64 = s.inner.consent_fee;
    equity_sweetener_value -> f64 = s.inner.equity_sweetener_value;
    tender_total -> f64 = s.inner.tender_total;
    delta_npv -> f64 = s.inner.delta_npv;
    breakeven_recovery -> f64 = s.inner.breakeven_recovery;
    tender_recommended -> bool = s.inner.tender_recommended;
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
    #[pyo3(signature = (*, old_pv, new_pv, consent_fee, equity_sweetener_value, exchange_type))]
    fn new(
        old_pv: f64,
        new_pv: f64,
        consent_fee: f64,
        equity_sweetener_value: f64,
        exchange_type: &str,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: ExchangeOffer {
                old_pv,
                new_pv,
                consent_fee,
                equity_sweetener_value,
                exchange_type: crate::bindings::extract::parse_label::<ExchangeType>(
                    exchange_type,
                    "exchange_type",
                )?,
            },
        })
    }
}

serde_repr!(PyExchangeOffer, "ExchangeOffer");

py_getters!(PyExchangeOffer("ExchangeOffer", module = "finstack_quant.models.credit.liability_management") |s| {
    old_pv -> f64 = s.inner.old_pv;
    new_pv -> f64 = s.inner.new_pv;
    consent_fee -> f64 = s.inner.consent_fee;
    equity_sweetener_value -> f64 = s.inner.equity_sweetener_value;
    exchange_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.exchange_type);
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
fn analyze_exchange_offer(offer: PyExchangeOffer) -> PyResult<PyExchangeOfferAnalysis> {
    lm::analyze_exchange_offer(&offer.inner)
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

    m.add("TENDER_RECOMMENDATION_HURDLE", TENDER_RECOMMENDATION_HURDLE)?;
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
            "TENDER_RECOMMENDATION_HURDLE",
            "analyze_exchange_offer",
            "analyze_lme",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}
