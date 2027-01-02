//! Inflation, cross-currency, CDS tranche, FX spot, and price quote Python bindings.

use super::rates_vol::{PyCdsQuote, PyRateQuote, PyVolQuote, extract_pillar};
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::market_data::scalars::{PyInflationIndex, extract_market_scalar};
use crate::bindings::core::money::decimal_to_py;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::{self, extract_basis_points};
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{py_getters, py_py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_calibration::api::market_datum::{FxSpotDatum, MarketDatum, PriceDatum};
use finstack_quant_calibration::quotes::CdsTrancheQuote;
use finstack_quant_calibration::quotes::InflationQuote;
use finstack_quant_calibration::quotes::XccyQuote;
use pyo3::IntoPyObjectExt;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote")]
#[pyclass(name = "InflationQuote", module = "finstack_quant.calibration", frozen)]
#[derive(Clone)]
pub struct PyInflationQuote {
    pub(crate) inner: InflationQuote,
}

impl PyInflationQuote {
    pub(crate) fn from_inner(inner: InflationQuote) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyInflationQuote {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote.inflation_swap")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, maturity, rate, index, convention)")]
    fn inflation_swap(
        id: &str,
        maturity: &Bound<'_, PyAny>,
        rate: f64,
        index: &str,
        convention: &str,
    ) -> PyResult<Self> {
        InflationQuote::inflation_swap(id, py_to_date(maturity)?, rate, index, convention)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote.yoy_inflation_swap")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, maturity, rate, index, frequency, convention)")]
    fn yoy_inflation_swap(
        id: &str,
        maturity: &Bound<'_, PyAny>,
        rate: f64,
        index: &str,
        frequency: &str,
        convention: &str,
    ) -> PyResult<Self> {
        InflationQuote::yoy_inflation_swap(
            id,
            py_to_date(maturity)?,
            rate,
            index,
            frequency,
            convention,
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote.type")]
    #[getter]
    #[pyo3(name = "type")]
    fn quote_type(&self) -> PyResult<String> {
        extract::tag(&self.inner)
    }
}

py_getters!(PyInflationQuote("InflationQuote", module = "finstack_quant.calibration._quotes.market") |s| {
    id -> String = s.inner.id().as_str().to_string();
    rate -> f64 = s.inner.rate();
    index -> String = s.inner.index().to_string();
    convention -> String = s.inner.convention().to_string();
    frequency -> Option<String> = match &s.inner {
        InflationQuote::InflationSwap { .. } => None,
        InflationQuote::YoYInflationSwap { frequency, .. } => Some(frequency.to_string()),
    };
});

py_py_getters!(PyInflationQuote("InflationQuote", module = "finstack_quant.calibration._quotes.market") |s, py, 'py| {
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity());
});

serde_repr!(PyInflationQuote, "InflationQuote");

wire_methods!(
    PyInflationQuote,
    InflationQuote,
    "InflationQuote",
    module = "finstack_quant.calibration._quotes.market",
    validate
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "XccyQuote")]
#[pyclass(name = "XccyQuote", module = "finstack_quant.calibration", frozen)]
#[derive(Clone)]
pub struct PyXccyQuote {
    pub(crate) inner: XccyQuote,
}

#[pymethods]
impl PyXccyQuote {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "XccyQuote.__init__")]
    #[new]
    #[pyo3(signature = (id, convention, far_pillar, basis_spread_bp, spot_fx = None))]
    #[pyo3(text_signature = "(id, convention, far_pillar, basis_spread_bp, spot_fx=None)")]
    fn new(
        py: Python<'_>,
        id: &str,
        convention: &str,
        far_pillar: &Bound<'_, PyAny>,
        basis_spread_bp: &Bound<'_, PyAny>,
        spot_fx: Option<f64>,
    ) -> PyResult<Self> {
        XccyQuote::new(
            id,
            convention,
            extract_pillar(py, far_pillar)?,
            extract_basis_points(basis_spread_bp, "basis_spread_bp")?,
            spot_fx,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }
}

py_getters!(PyXccyQuote("XccyQuote", module = "finstack_quant.calibration._quotes.market") |s| {
    id -> String = s.inner.id.as_str().to_string();
    convention -> String = s.inner.convention.to_string();
    basis_spread_bp -> f64 = s.inner.basis_spread_bp;
    spot_fx -> Option<f64> = s.inner.spot_fx;
});

serde_getters!(
    PyXccyQuote(
        "XccyQuote",
        module = "finstack_quant.calibration._quotes.market"
    ) | s
        | {
            far_pillar = &s.inner.far_pillar;
        }
);

serde_repr!(PyXccyQuote, "XccyQuote");

wire_methods!(
    PyXccyQuote,
    XccyQuote,
    "XccyQuote",
    module = "finstack_quant.calibration._quotes.market",
    validate
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote")]
#[pyclass(
    name = "CdsTrancheQuote",
    module = "finstack_quant.calibration",
    frozen
)]
#[derive(Clone)]
pub struct PyCdsTrancheQuote {
    pub(crate) inner: CdsTrancheQuote,
}

#[pymethods]
impl PyCdsTrancheQuote {
    #[doc = pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote.__init__")]
    #[new]
    #[pyo3(text_signature = "(params)")]
    fn new(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: py_to_serde(params.py(), params, "CdsTrancheQuote params")?,
        })
    }
}

py_getters!(PyCdsTrancheQuote("CdsTrancheQuote", module = "finstack_quant.calibration._quotes.market") |s| {
    id -> String = s.inner.id.as_str().to_string();
    index -> String = s.inner.index.clone();
    series -> u16 = s.inner.series;
    index_version -> u16 = s.inner.index_version;
    upfront_basis -> PyResult<String> = extract::label(&s.inner.upfront_basis);
    fit_tolerance -> f64 = s.inner.fit_tolerance;
    attachment -> f64 = s.inner.attachment;
    detachment -> f64 = s.inner.detachment;
    upfront_fraction -> f64 = s.inner.upfront_fraction;
    coupon_bp -> f64 = s.inner.coupon_bp;
});

py_py_getters!(PyCdsTrancheQuote("CdsTrancheQuote", module = "finstack_quant.calibration._quotes.market") |s, py, 'py| {
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    settlement_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.settlement_date);
});

serde_getters!(
    PyCdsTrancheQuote(
        "CdsTrancheQuote",
        module = "finstack_quant.calibration._quotes.market"
    ) | s
        | {
            convention = &s.inner.convention;
            credit_events = &s.inner.credit_events;
            schedule = &s.inner.schedule;
            terms = &s.inner.terms;
        }
);

serde_repr!(PyCdsTrancheQuote, "CdsTrancheQuote");

wire_methods!(
    PyCdsTrancheQuote,
    CdsTrancheQuote,
    "CdsTrancheQuote",
    module = "finstack_quant.calibration._quotes.market",
    validate
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "FxSpotDatum")]
#[pyclass(name = "FxSpotDatum", module = "finstack_quant.calibration", frozen)]
#[derive(Clone)]
pub struct PyFxSpotDatum {
    pub(crate) inner: FxSpotDatum,
}

#[pymethods]
impl PyFxSpotDatum {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "FxSpotDatum.__init__")]
    #[new]
    #[pyo3(text_signature = "(id, from_, to, rate)")]
    fn new(
        id: &str,
        from_: &Bound<'_, PyAny>,
        to: &Bound<'_, PyAny>,
        rate: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let from = extract_currency(from_)?;
        let to = extract_currency(to)?;
        let rate = crate::bindings::extract::extract_f64(rate, "rate")?;
        Ok(Self {
            inner: FxSpotDatum::new(id, from, to, rate).map_err(core_to_py)?,
        })
    }
}

py_getters!(PyFxSpotDatum("FxSpotDatum", module = "finstack_quant.calibration._quotes.market") |s| {
    id -> String = s.inner.id.clone();
    from_ -> String = s.inner.from.to_string();
    to -> String = s.inner.to.to_string();
    rate -> f64 = s.inner.rate;
});

serde_repr!(PyFxSpotDatum, "FxSpotDatum");

wire_methods!(
    PyFxSpotDatum,
    FxSpotDatum,
    "FxSpotDatum",
    module = "finstack_quant.calibration._quotes.market"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "PriceDatum")]
#[pyclass(name = "PriceDatum", module = "finstack_quant.calibration", frozen)]
#[derive(Clone)]
pub struct PyPriceDatum {
    pub(crate) inner: PriceDatum,
}

#[pymethods]
impl PyPriceDatum {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "PriceDatum.__init__")]
    #[new]
    #[pyo3(signature = (id, value, currency = None))]
    #[pyo3(text_signature = "(id, value, currency=None)")]
    fn new(
        id: &str,
        value: &Bound<'_, PyAny>,
        currency: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let scalar = extract_market_scalar(value, currency)?;
        Ok(Self {
            inner: PriceDatum {
                id: id.to_string(),
                scalar,
            },
        })
    }
}

py_getters!(PyPriceDatum("PriceDatum", module = "finstack_quant.calibration._quotes.market") |s| {
    id -> String = s.inner.id.clone();
    currency -> Option<String> = s.inner.scalar.get_price_currency().map(|currency| currency.to_string());
});

py_py_getters!(PyPriceDatum("PriceDatum", module = "finstack_quant.calibration._quotes.market") |s, py, 'py| {
    value -> PyResult<Py<PyAny>> = {
        use finstack_quant_core::market_data::scalars::MarketScalarKind;
        match s.inner.scalar.get_kind() {
            MarketScalarKind::Unitless(value) | MarketScalarKind::EquityQuote { value, .. } => value.into_py_any(py),
            MarketScalarKind::Price(money) => Ok(decimal_to_py(py, money.amount_decimal())?.unbind()),
        }
    };
});

serde_repr!(PyPriceDatum, "PriceDatum");

wire_methods!(
    PyPriceDatum,
    PriceDatum,
    "PriceDatum",
    module = "finstack_quant.calibration._quotes.market"
);

/// Convert one market-data entry (typed quote or datum, or dict) into a `MarketDatum`.
pub(crate) fn extract_market_datum(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
) -> PyResult<MarketDatum> {
    if let Ok(quote) = obj.cast::<PyRateQuote>() {
        return Ok(MarketDatum::RateQuote(quote.borrow().inner.clone()));
    }
    if let Ok(quote) = obj.cast::<PyCdsQuote>() {
        return Ok(MarketDatum::CdsQuote(quote.borrow().inner.clone()));
    }
    if let Ok(quote) = obj.cast::<PyVolQuote>() {
        return Ok(MarketDatum::VolQuote(quote.borrow().inner.clone()));
    }
    if let Ok(quote) = obj.cast::<PyInflationQuote>() {
        return Ok(MarketDatum::InflationQuote(quote.borrow().inner.clone()));
    }
    if let Ok(quote) = obj.cast::<PyXccyQuote>() {
        return Ok(MarketDatum::XccyQuote(quote.borrow().inner.clone()));
    }
    if let Ok(quote) = obj.cast::<PyCdsTrancheQuote>() {
        return Ok(MarketDatum::CdsTrancheQuote(quote.borrow().inner.clone()));
    }
    if let Ok(datum) = obj.cast::<PyFxSpotDatum>() {
        return Ok(MarketDatum::FxSpot(datum.borrow().inner.clone()));
    }
    if let Ok(datum) = obj.cast::<PyPriceDatum>() {
        return Ok(MarketDatum::Price(datum.borrow().inner.clone()));
    }
    if let Ok(state) = obj.cast::<crate::bindings::core::market_data::curves::PyCreditIndexState>()
    {
        return Ok(MarketDatum::CreditIndex(state.borrow().inner.clone()));
    }
    if let Ok(index) = obj.cast::<PyInflationIndex>() {
        return Ok(MarketDatum::InflationFixings(
            (*index.borrow().inner).clone(),
        ));
    }
    py_to_serde(py, obj, "market datum (expected {\"kind\": ..., ...})")
}
