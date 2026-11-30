//! Rates, CDS, and volatility calibration quote Python bindings.

use crate::bindings::core::currency::extract_currency;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::extract::{self, extract_basis_points, extract_rate_decimal};
use crate::bindings::macros::{py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_calibration::quotes::Pillar;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::VolQuote;
use finstack_quant_calibration::quotes::{CdsQuote, CdsUpfrontParams};
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// Pillar from a tenor / ISO-date string, ``datetime.date``, or wire mapping.
pub(crate) fn extract_pillar(py: Python<'_>, obj: &Bound<'_, PyAny>) -> PyResult<Pillar> {
    if let Ok(text) = obj.extract::<String>() {
        return text.parse::<Pillar>().map_err(core_to_py);
    }
    if obj.is_instance_of::<PyDict>() {
        return py_to_serde(py, obj, "pillar");
    }
    py_to_date(obj).map(Pillar::Date)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "RateQuote")]
#[pyclass(
    name = "RateQuote",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyRateQuote {
    pub(crate) inner: RateQuote,
}

impl PyRateQuote {
    pub(crate) fn from_inner(inner: RateQuote) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyRateQuote {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "RateQuote.deposit")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, index, pillar, rate)")]
    fn deposit(
        py: Python<'_>,
        id: &str,
        index: &str,
        pillar: &Bound<'_, PyAny>,
        rate: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        RateQuote::deposit(
            id,
            index,
            extract_pillar(py, pillar)?,
            extract_rate_decimal(rate, "rate")?,
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "RateQuote.fra")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, index, start, end, rate)")]
    fn fra(
        py: Python<'_>,
        id: &str,
        index: &str,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        rate: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        RateQuote::fra(
            id,
            index,
            extract_pillar(py, start)?,
            extract_pillar(py, end)?,
            extract_rate_decimal(rate, "rate")?,
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "RateQuote.futures")]
    #[staticmethod]
    #[pyo3(signature = (id, contract, expiry, price, convexity_adjustment = None))]
    #[pyo3(text_signature = "(id, contract, expiry, price, convexity_adjustment=None)")]
    fn futures(
        id: &str,
        contract: &str,
        expiry: &Bound<'_, PyAny>,
        price: f64,
        convexity_adjustment: Option<f64>,
    ) -> PyResult<Self> {
        RateQuote::futures(
            id,
            contract,
            py_to_date(expiry)?,
            price,
            convexity_adjustment,
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "RateQuote.swap")]
    #[staticmethod]
    #[pyo3(signature = (id, index, pillar, rate, spread_decimal = None))]
    #[pyo3(text_signature = "(id, index, pillar, rate, spread_decimal=None)")]
    fn swap(
        py: Python<'_>,
        id: &str,
        index: &str,
        pillar: &Bound<'_, PyAny>,
        rate: &Bound<'_, PyAny>,
        spread_decimal: Option<f64>,
    ) -> PyResult<Self> {
        RateQuote::swap(
            id,
            index,
            extract_pillar(py, pillar)?,
            extract_rate_decimal(rate, "rate")?,
            spread_decimal,
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "RateQuote.type")]
    #[getter]
    #[pyo3(name = "type")]
    fn quote_type(&self) -> &'static str {
        match self.inner {
            RateQuote::Deposit { .. } => "deposit",
            RateQuote::Fra { .. } => "fra",
            RateQuote::Futures { .. } => "futures",
            RateQuote::Swap { .. } => "swap",
        }
    }
}

py_getters!(PyRateQuote("RateQuote", module = "finstack_quant.calibration._quotes.rates_vol") |s| {
    id -> String = s.inner.id().as_str().to_string();
    value -> f64 = s.inner.value();
    implied_rate -> f64 = s.inner.implied_rate();
});

serde_repr!(PyRateQuote, "RateQuote");

wire_methods!(
    PyRateQuote,
    RateQuote,
    "RateQuote",
    module = "finstack_quant.calibration._quotes.rates_vol",
    validate
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "CdsQuote")]
#[pyclass(
    name = "CdsQuote",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCdsQuote {
    pub(crate) inner: CdsQuote,
}

impl PyCdsQuote {
    pub(crate) fn from_inner(inner: CdsQuote) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCdsQuote {
    #[doc = pydoc!("finstack_quant.calibration._quotes.rates_vol", "CdsQuote.par_spread")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, entity, currency, doc_clause, pillar, spread_bp, recovery_rate)")]
    fn par_spread(
        id: &str,
        entity: &str,
        currency: &Bound<'_, PyAny>,
        doc_clause: &str,
        pillar: &Bound<'_, PyAny>,
        spread_bp: &Bound<'_, PyAny>,
        recovery_rate: f64,
    ) -> PyResult<Self> {
        let py = currency.py();
        CdsQuote::par_spread(
            id,
            entity,
            extract_currency(currency)?.as_ref(),
            doc_clause,
            extract_pillar(py, pillar)?,
            extract_basis_points(spread_bp, "spread_bp")?,
            recovery_rate,
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.calibration._quotes.rates_vol", "CdsQuote.upfront")]
    #[staticmethod]
    fn upfront(params: &Bound<'_, PyDict>) -> PyResult<Self> {
        let params: CdsUpfrontParams =
            py_to_serde(params.py(), params.as_any(), "CdsQuote.upfront params")?;
        CdsQuote::upfront(params)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.calibration._quotes.rates_vol", "CdsQuote.type")]
    #[getter]
    #[pyo3(name = "type")]
    fn quote_type(&self) -> &'static str {
        match self.inner {
            CdsQuote::CdsParSpread { .. } => "cds_par_spread",
            CdsQuote::CdsUpfront { .. } => "cds_upfront",
        }
    }
}

py_getters!(PyCdsQuote("CdsQuote", module = "finstack_quant.calibration._quotes.rates_vol") |s| {
    id -> String = s.inner.id().as_str().to_string();
    entity -> String = s.inner.entity().to_string();
    recovery_rate -> f64 = s.inner.recovery_rate();
    coupon_bp -> f64 = s.inner.coupon_bp();
});

serde_getters!(
    PyCdsQuote(
        "CdsQuote",
        module = "finstack_quant.calibration._quotes.rates_vol"
    ) | s
        | {
            convention = s.inner.convention();
            pillar = s.inner.pillar();
        }
);

serde_repr!(PyCdsQuote, "CdsQuote");

wire_methods!(
    PyCdsQuote,
    CdsQuote,
    "CdsQuote",
    module = "finstack_quant.calibration._quotes.rates_vol",
    validate
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "VolQuote")]
#[pyclass(
    name = "VolQuote",
    module = "finstack_quant.calibration",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyVolQuote {
    pub(crate) inner: VolQuote,
}

impl PyVolQuote {
    pub(crate) fn from_inner(inner: VolQuote) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyVolQuote {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "VolQuote.option_vol")]
    #[staticmethod]
    #[pyo3(signature = (id, underlying, expiry, strike, vol, option_type = None))]
    #[pyo3(text_signature = "(id, underlying, expiry, strike, vol, option_type=None)")]
    fn option_vol(
        id: &str,
        underlying: &str,
        expiry: &Bound<'_, PyAny>,
        strike: f64,
        vol: f64,
        option_type: Option<&str>,
    ) -> PyResult<Self> {
        VolQuote::option_vol(
            id,
            underlying,
            py_to_date(expiry)?,
            strike,
            vol,
            option_type,
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "VolQuote.swaption_vol")]
    #[staticmethod]
    #[pyo3(signature = (id, expiry, maturity, strike, vol, quote_type, convention = None))]
    #[pyo3(text_signature = "(id, expiry, maturity, strike, vol, quote_type, convention=None)")]
    fn swaption_vol(
        id: &str,
        expiry: &Bound<'_, PyAny>,
        maturity: &Bound<'_, PyAny>,
        strike: f64,
        vol: f64,
        quote_type: &str,
        convention: Option<&str>,
    ) -> PyResult<Self> {
        VolQuote::swaption_vol(
            id,
            py_to_date(expiry)?,
            py_to_date(maturity)?,
            strike,
            vol,
            quote_type,
            convention,
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.calibration._quotes.rates_vol", "VolQuote.cap_floor_vol")]
    #[staticmethod]
    #[pyo3(signature = (id, expiry, strike, vol, quote_type, is_cap = None))]
    #[pyo3(text_signature = "(id, expiry, strike, vol, quote_type, is_cap=None)")]
    fn cap_floor_vol(
        id: &str,
        expiry: &Bound<'_, PyAny>,
        strike: f64,
        vol: f64,
        quote_type: &str,
        is_cap: Option<bool>,
    ) -> PyResult<Self> {
        VolQuote::cap_floor_vol(id, py_to_date(expiry)?, strike, vol, quote_type, is_cap)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.calibration._quotes.rates_vol", "VolQuote.type")]
    #[getter]
    #[pyo3(name = "type")]
    fn quote_type(&self) -> PyResult<String> {
        extract::tag(&self.inner)
    }
}

py_getters!(PyVolQuote("VolQuote", module = "finstack_quant.calibration._quotes.rates_vol") |s| {
    id -> String = s.inner.id().as_str().to_string();
    volatility -> f64 = s.inner.volatility();
});

serde_repr!(PyVolQuote, "VolQuote");

wire_methods!(
    PyVolQuote,
    VolQuote,
    "VolQuote",
    module = "finstack_quant.calibration._quotes.rates_vol",
    validate
);
