//! Typed FX instruments: `FxForward` and `FxOption`.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::bindings::core::currency::PyCurrency;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fx::fx_option::FxDeltaConvention;

use super::super::convert::attributes_from_py;

use crate::bindings::core::market_data::context::PyMarketContext;
use finstack_quant_valuations::instruments::fx::fx_forward::FxForwardBuilder;
use finstack_quant_valuations::instruments::fx::fx_option::FxOptionBuilder;

py_typed_instrument!(
    PyFxForward("FxForward"),
    finstack_quant_valuations::instruments::fx::fx_forward::FxForward,
    PyFxForwardBuilder("FxForwardBuilder"),
    FxForwardBuilder,
    FxForward,
    module = "finstack_quant.valuations.instruments._fx",
    seed = finstack_quant_valuations::instruments::fx::fx_forward::FxForward::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyFxForward {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxForward.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fx::fx_forward::FxForward::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxForward.from_trade_date")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn from_trade_date(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params = crate::bindings::module_utils::py_to_serde::<
            finstack_quant_valuations::instruments::fx::fx_forward::FxForwardTradeDateParams,
        >(params.py(), params, "FxForwardTradeDateParams")?;
        finstack_quant_valuations::instruments::fx::fx_forward::FxForward::from_trade_date(params)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxForward.with_forward_points")]
    #[pyo3(text_signature = "($self, spot_rate, forward_points)")]
    fn with_forward_points(&self, spot_rate: f64, forward_points: f64) -> PyResult<Self> {
        self.inner
            .clone()
            .with_forward_points(spot_rate, forward_points)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxForward.with_forward_pips")]
    #[pyo3(text_signature = "($self, spot_rate, pips, convention)")]
    fn with_forward_pips(
        &self,
        spot_rate: f64,
        pips: f64,
        convention: PyRef<'_, crate::bindings::core::market_data::fx::PyFxPairConvention>,
    ) -> PyResult<Self> {
        self.inner
            .clone()
            .with_forward_pips(spot_rate, pips, &convention.inner)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxForward.market_forward_rate")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn market_forward_rate(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        py.detach(|| self.inner.market_forward_rate(market, as_of))
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyFxForward("FxForward", module = "finstack_quant.valuations.instruments._fx") |s| {
    base_currency -> PyCurrency = PyCurrency::from_inner(s.inner.base_currency);

    quote_currency -> PyCurrency = PyCurrency::from_inner(s.inner.quote_currency);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    contract_rate -> Option<f64> = s.inner.contract_rate;

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    quoted_spot -> Option<f64> = s.inner.quoted_spot;

    base_calendar_id -> Option<String> = s.inner.base_calendar_id.as_ref().map(ToString::to_string);

    quote_calendar_id -> Option<String> =
        s.inner.quote_calendar_id.as_ref().map(ToString::to_string);
});

py_typed_instrument!(
    PyFxOption("FxOption"),
    finstack_quant_valuations::instruments::fx::fx_option::FxOption,
    PyFxOptionBuilder("FxOptionBuilder"),
    FxOptionBuilder,
    FxOption,
    module = "finstack_quant.valuations.instruments._fx",
    seed = finstack_quant_valuations::instruments::fx::fx_option::FxOption::builder(),
);

#[pymethods]
impl PyFxOption {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxOption.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fx::fx_option::FxOption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxOption.european")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn european(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params = crate::bindings::module_utils::py_to_serde::<
            finstack_quant_valuations::instruments::fx::fx_option::FxOptionParams,
        >(params.py(), params, "FxOptionParams")?;
        finstack_quant_valuations::instruments::fx::fx_option::FxOption::european(params)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxOption.implied_vol")]
    #[pyo3(text_signature = "($self, market, as_of, target_price)")]
    fn implied_vol(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        target_price: f64,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        py.detach(|| self.inner.implied_vol(market, as_of, target_price))
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyFxOption("FxOption", module = "finstack_quant.valuations.instruments._fx") |s| {
    base_currency -> PyCurrency = PyCurrency::from_inner(s.inner.base_currency);

    quote_currency -> PyCurrency = PyCurrency::from_inner(s.inner.quote_currency);

    strike -> f64 = s.inner.strike;

    option_type -> PyResult<String> = label(&s.inner.option_type);

    day_count -> crate::bindings::core::dates::daycount::PyDayCount =
        crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();
});

py_builder_setters!(PyFxForwardBuilder("FxForwardBuilder", module = "finstack_quant.valuations.instruments._fx") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    spot_basis(value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fx::FxSpotBasis =
            crate::bindings::module_utils::py_to_serde(value.py(), value, "FxSpotBasis")?;
    } => |b| b.spot_basis(spec);
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    base_currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(ccy);
    #[pyo3(text_signature = "($self, value)")]
    quote_currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(ccy);
    #[pyo3(text_signature = "($self, value)")]
    maturity(value: &Bound<'_, PyAny>) {
        let maturity = py_to_date(value)?;
    } => |b| b.maturity(maturity);
    #[pyo3(text_signature = "($self, value)")]
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    #[pyo3(text_signature = "($self, value)")]
    contract_rate(value: f64) => |b| b.contract_rate(value);
    #[pyo3(text_signature = "($self, value)")]
    domestic_discount_curve_id(value: &str) => |b| b.domestic_discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    foreign_discount_curve_id(value: &str) => |b| b.foreign_discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    quoted_spot(value: f64) => |b| b.quoted_spot(value);
    #[pyo3(text_signature = "($self, value)")]
    base_calendar_id(value: &str) => |b| b.base_calendar_id(value.into());
    #[pyo3(text_signature = "($self, value)")]
    quote_calendar_id(value: &str) => |b| b.quote_calendar_id(value.into());
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_builder_setters!(PyFxOptionBuilder("FxOptionBuilder", module = "finstack_quant.valuations.instruments._fx") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    delivery(value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fx::fx_option::FxOptionDelivery =
            crate::bindings::module_utils::py_to_serde(value.py(), value, "FxOptionDelivery")?;
    } => |b| b.delivery(spec);
    #[pyo3(text_signature = "($self, value)")]
    spot_basis(value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fx::FxSpotBasis =
            crate::bindings::module_utils::py_to_serde(value.py(), value, "FxSpotBasis")?;
    } => |b| b.spot_basis(spec);
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    base_currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(ccy);
    #[pyo3(text_signature = "($self, value)")]
    quote_currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(ccy);
    #[pyo3(text_signature = "($self, value)")]
    strike(value: f64) => |b| b.strike(value);
    #[pyo3(text_signature = "($self, value)")]
    option_type(value: &str) {
        let option_type = parse_label(value, "option_type")?;
    } => |b| b.option_type(option_type);
    #[pyo3(text_signature = "($self, value)")]
    delta_convention(value: &Bound<'_, PyAny>) {
        let convention: FxDeltaConvention =
            crate::bindings::module_utils::py_to_serde(value.py(), value, "FxDeltaConvention")?;
        convention.validate().map_err(core_to_py)?;
    } => |b| b.delta_convention(convention);
    #[pyo3(text_signature = "($self, value)")]
    expiry(value: &Bound<'_, PyAny>) {
        let expiry = py_to_date(value)?;
    } => |b| b.expiry(expiry);
    #[pyo3(text_signature = "($self, value)")]
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    #[pyo3(text_signature = "($self, value)")]
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    #[pyo3(text_signature = "($self, value)")]
    domestic_discount_curve_id(value: &str) => |b| b.domestic_discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    foreign_discount_curve_id(value: &str) => |b| b.foreign_discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyFxForward("FxForward", module = "finstack_quant.valuations.instruments._fx") |s, py, 'py| {
    spot_basis -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.spot_basis);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
});

py_py_getters!(PyFxOption("FxOption", module = "finstack_quant.valuations.instruments._fx") |s, py, 'py| {
    delivery -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.delivery);
    spot_basis -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.spot_basis);
    delta_convention -> PyResult<Bound<'py, PyDict>> = {
        let out = PyDict::new(py);
        out.set_item("kind", s.inner.delta_convention.kind.to_string())?;
        out.set_item(
            "premium_currency",
            s.inner.delta_convention.premium_currency.to_string(),
        )?;
        out.set_item("venue", s.inner.delta_convention.venue.clone())?;
        Ok(out)
    };
    expiry -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.expiry);
});
