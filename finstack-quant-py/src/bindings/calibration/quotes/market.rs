//! Inflation, cross-currency, CDS tranche, FX spot, and price quote Python bindings.

use super::super::envelope::from_value;
use super::rates_vol::{PyCdsQuote, PyRateQuote, PyVolQuote, extract_pillar};
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::market_data::scalars::extract_market_scalar;
use crate::bindings::core::money::decimal_to_py;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::extract_basis_points;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::wire_methods;
use crate::bindings::module_utils::{py_to_json_value, py_to_serde};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_calibration::api::market_datum::{FxSpotDatum, MarketDatum, PriceDatum};
use finstack_quant_calibration::quotes::CdsTrancheQuote;
use finstack_quant_calibration::quotes::InflationQuote;
use finstack_quant_calibration::quotes::XccyQuote;
use pyo3::IntoPyObjectExt;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote")]
#[pyclass(
    name = "InflationQuote",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote.type")]
    #[getter]
    #[pyo3(name = "type")]
    fn quote_type(&self) -> &'static str {
        match self.inner {
            InflationQuote::InflationSwap { .. } => "inflation_swap",
            InflationQuote::YoYInflationSwap { .. } => "yoy_inflation_swap",
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote.maturity")]
    #[getter]
    fn maturity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.maturity())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote.frequency")]
    #[getter]
    fn frequency(&self) -> Option<String> {
        match &self.inner {
            InflationQuote::InflationSwap { .. } => None,
            InflationQuote::YoYInflationSwap { frequency, .. } => Some(frequency.to_string()),
        }
    }
}

crate::bindings::macros::py_getters!(PyInflationQuote |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote.id")]
    id -> String = s.inner.id().as_str().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote.rate")]
    rate -> f64 = s.inner.rate();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote.index")]
    index -> String = s.inner.index().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "InflationQuote.convention")]
    convention -> String = s.inner.convention().to_string();
});

crate::bindings::macros::serde_repr!(PyInflationQuote, "InflationQuote");

wire_methods!(
    PyInflationQuote,
    InflationQuote,
    "InflationQuote",
    module = "finstack_quant.calibration._quotes.market",
    validate
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "XccyQuote")]
#[pyclass(
    name = "XccyQuote",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "XccyQuote.far_pillar")]
    #[getter]
    fn far_pillar<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.far_pillar)
    }
}

crate::bindings::macros::py_getters!(PyXccyQuote |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "XccyQuote.id")]
    id -> String = s.inner.id.as_str().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "XccyQuote.convention")]
    convention -> String = s.inner.convention.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "XccyQuote.basis_spread_bp")]
    basis_spread_bp -> f64 = s.inner.basis_spread_bp;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "XccyQuote.spot_fx")]
    spot_fx -> Option<f64> = s.inner.spot_fx;
});

crate::bindings::macros::serde_repr!(PyXccyQuote, "XccyQuote");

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
    frozen,
    skip_from_py_object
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
        let inner: CdsTrancheQuote = py_to_serde(params.py(), params, "CdsTrancheQuote params")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote.maturity")]
    #[getter]
    fn maturity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.maturity)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote.convention")]
    #[getter]
    fn convention<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.convention)
    }
}

crate::bindings::macros::py_getters!(PyCdsTrancheQuote |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote.id")]
    id -> String = s.inner.id.as_str().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote.index")]
    index -> String = s.inner.index.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote.series")]
    series -> u16 = s.inner.series;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote.attachment")]
    attachment -> f64 = s.inner.attachment;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote.detachment")]
    detachment -> f64 = s.inner.detachment;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote.upfront_pct")]
    upfront_pct -> f64 = s.inner.upfront_pct;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "CdsTrancheQuote.coupon_bp")]
    coupon_bp -> f64 = s.inner.coupon_bp;
});

crate::bindings::macros::serde_repr!(PyCdsTrancheQuote, "CdsTrancheQuote");

wire_methods!(
    PyCdsTrancheQuote,
    CdsTrancheQuote,
    "CdsTrancheQuote",
    module = "finstack_quant.calibration._quotes.market",
    validate
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "FxSpotDatum")]
#[pyclass(
    name = "FxSpotDatum",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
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
        let rate = crate::bindings::core::market_data::scalars::extract_f64(rate, "rate")?;
        Ok(Self {
            inner: FxSpotDatum::new(id, from, to, rate).map_err(core_to_py)?,
        })
    }
}

crate::bindings::macros::py_getters!(PyFxSpotDatum |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "FxSpotDatum.id")]
    id -> String = s.inner.id.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "FxSpotDatum.from_")]
    from_ -> String = s.inner.from.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "FxSpotDatum.to")]
    to -> String = s.inner.to.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "FxSpotDatum.rate")]
    rate -> f64 = s.inner.rate;
});

crate::bindings::macros::serde_repr!(PyFxSpotDatum, "FxSpotDatum");

wire_methods!(
    PyFxSpotDatum,
    FxSpotDatum,
    "FxSpotDatum",
    module = "finstack_quant.calibration._quotes.market"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "PriceDatum")]
#[pyclass(
    name = "PriceDatum",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "PriceDatum.value")]
    #[getter]
    fn value(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        use finstack_quant_core::market_data::scalars::MarketScalarKind;
        match self.inner.scalar.get_kind() {
            MarketScalarKind::Unitless(value) => value.into_py_any(py),
            MarketScalarKind::Price(money) => {
                Ok(decimal_to_py(py, money.amount_decimal())?.unbind())
            }
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "PriceDatum.currency")]
    #[getter]
    fn currency(&self) -> Option<String> {
        self.inner
            .scalar
            .get_price()
            .map(|money| money.currency().to_string())
    }
}

crate::bindings::macros::py_getters!(PyPriceDatum |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.market", "PriceDatum.id")]
    id -> String = s.inner.id.clone();
});

crate::bindings::macros::serde_repr!(PyPriceDatum, "PriceDatum");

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
    let value = py_to_json_value(py, obj, "market datum")?;
    from_value(value, "market datum (expected {\"kind\": ..., ...})")
}
