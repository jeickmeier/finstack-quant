//! Typed FX instruments: `FxForward` and `FxOption`.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;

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
    module = "finstack_quant.valuations.instruments._fx",
    seed = finstack_quant_valuations::instruments::fx::fx_forward::FxForward::builder(),
    instrument_expiry,
    example,
);

#[pymethods]
impl PyFxForward {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxForward.from_trade_date")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn from_trade_date(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params = crate::bindings::json_bridge::py_to_serde::<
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

py_getters!(PyFxForward("FxForward", module = "finstack_quant.valuations.instruments._fx") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    contract_rate -> f64 = s.inner.contract_rate;

    quote_amount -> Option<PyMoney> = s.inner.quote_amount.map(PyMoney::from_inner);

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    quoted_spot -> Option<f64> = s.inner.quoted_spot;

    base_calendar_id -> Option<String> = s.inner.base_calendar_id.as_ref().map(ToString::to_string);

    quote_calendar_id -> Option<String> =
        s.inner.quote_calendar_id.as_ref().map(ToString::to_string);

    position -> PyResult<String> = label(&s.inner.position);

    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(label).transpose();
});

py_typed_instrument!(
    PyFxOption("FxOption"),
    finstack_quant_valuations::instruments::fx::fx_option::FxOption,
    PyFxOptionBuilder("FxOptionBuilder"),
    FxOptionBuilder,
    module = "finstack_quant.valuations.instruments._fx",
    seed = finstack_quant_valuations::instruments::fx::fx_option::FxOption::builder(),
    example,
);

#[pymethods]
impl PyFxOption {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxOption.european")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn european(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params = crate::bindings::json_bridge::py_to_serde::<
            finstack_quant_valuations::instruments::fx::fx_option::FxOptionParams,
        >(params.py(), params, "FxOptionParams")?;
        finstack_quant_valuations::instruments::fx::fx_option::FxOption::european(params)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._fx", "FxOption.implied_vol")]
    #[pyo3(text_signature = "($self, market, as_of, target_price, controls)")]
    fn implied_vol(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        target_price: f64,
        controls: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let controls: finstack_quant_models::closed_form::IvControls =
            crate::bindings::json_bridge::py_to_serde(py, controls, "controls")?;
        py.detach(|| {
            self.inner
                .implied_vol(market, as_of, target_price, &controls)
        })
        .map_err(core_to_py)
    }
}

py_getters!(PyFxOption("FxOption", module = "finstack_quant.valuations.instruments._fx") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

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
    spot_basis(value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fx::FxSpotBasis =
            crate::bindings::json_bridge::py_to_serde(value.py(), value, "FxSpotBasis")?;
    } => |b| b.spot_basis(spec);
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    base_currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(ccy);
    quote_currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(ccy);
    maturity(value: &Bound<'_, PyAny>) {
        let maturity = py_to_date(value)?;
    } => |b| b.maturity(maturity);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    contract_rate(value: f64) => |b| b.contract_rate(value);
    quote_amount(value: Option<&PyMoney>) {
        let value = value.map(|m| m.inner);
    } => |b| b.quote_amount_opt(value);
    domestic_discount_curve_id(value: &str) => |b| b.domestic_discount_curve_id(CurveId::new(value.to_string()));
    foreign_discount_curve_id(value: &str) => |b| b.foreign_discount_curve_id(CurveId::new(value.to_string()));
    quoted_spot(value: f64) => |b| b.quoted_spot(value);
    base_calendar_id(value: &str) => |b| b.base_calendar_id(value.into());
    quote_calendar_id(value: &str) => |b| b.quote_calendar_id(value.into());
    position(value: &str) {
        let value = parse_label(value, "position")?;
    } => |b| b.position(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|v| parse_label(v, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_builder_setters!(PyFxOptionBuilder("FxOptionBuilder", module = "finstack_quant.valuations.instruments._fx") |slf| {
    delivery(value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fx::fx_option::FxOptionDelivery =
            crate::bindings::json_bridge::py_to_serde(value.py(), value, "FxOptionDelivery")?;
    } => |b| b.delivery(spec);
    booked_premium(value: Option<&Bound<'_, PyAny>>) {
        let spec: Option<finstack_quant_valuations::instruments::fx::fx_option::FxOptionPremium> = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "booked_premium")?,
            None => None,
        };
    } => |b| b.booked_premium_opt(spec);
    spot_basis(value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fx::FxSpotBasis =
            crate::bindings::json_bridge::py_to_serde(value.py(), value, "FxSpotBasis")?;
    } => |b| b.spot_basis(spec);
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    base_currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(ccy);
    quote_currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(ccy);
    strike(value: f64) => |b| b.strike(value);
    option_type(value: &str) {
        let option_type = parse_label(value, "option_type")?;
    } => |b| b.option_type(option_type);
    delta_convention(value: &Bound<'_, PyAny>) {
        let convention: FxDeltaConvention =
            crate::bindings::json_bridge::py_to_serde(value.py(), value, "FxDeltaConvention")?;
    } => |b| b.delta_convention(convention);
    expiry(value: &Bound<'_, PyAny>) {
        let expiry = py_to_date(value)?;
    } => |b| b.expiry(expiry);
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    domestic_discount_curve_id(value: &str) => |b| b.domestic_discount_curve_id(CurveId::new(value.to_string()));
    foreign_discount_curve_id(value: &str) => |b| b.foreign_discount_curve_id(CurveId::new(value.to_string()));
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value.to_string()));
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
    booked_premium -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.booked_premium.as_ref());
    spot_basis -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.spot_basis);
    delta_convention -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.delta_convention);
    expiry -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.expiry);
});
