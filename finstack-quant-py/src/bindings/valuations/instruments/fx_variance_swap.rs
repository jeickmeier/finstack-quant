//! A swap on annualized realized FX variance.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::core::money::PyMoney;
use crate::bindings::extract::label;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::fx_variance_swap::{
    FxVarianceSwap, FxVarianceSwapBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;
use crate::bindings::core::dates::calendar::extract_business_day_convention;

py_typed_instrument!(
    PyFxVarianceSwap("FxVarianceSwap"),
    FxVarianceSwap,
    PyFxVarianceSwapBuilder("FxVarianceSwapBuilder"),
    FxVarianceSwapBuilder,
    module = "finstack_quant.valuations.instruments._fx_variance_swap",
    seed = FxVarianceSwap::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyFxVarianceSwap("FxVarianceSwap", module = "finstack_quant.valuations.instruments._fx_variance_swap") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    spot_id -> Option<String> = s.inner.spot_id.as_ref().map(ToString::to_string);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    strike_variance -> f64 = s.inner.strike_variance;

    base_calendar_id -> String = s.inner.base_calendar_id.to_string();

    quote_calendar_id -> String = s.inner.quote_calendar_id.to_string();

    observation_business_day_convention -> PyResult<String> =
        label(&s.inner.observation_business_day_convention);

    observation_end_of_month -> bool = s.inner.observation_end_of_month;

    observation_frequency -> PyTenor = PyTenor::from_inner(s.inner.observation_frequency);

    fixing_value_lag_days -> u32 = s.inner.fixing_value_lag_days;

    trading_days_per_year -> f64 = s.inner.trading_days_per_year;

    open_series_id -> Option<String> = s.inner.open_series_id.as_ref().map(ToString::to_string);

    high_series_id -> Option<String> = s.inner.high_series_id.as_ref().map(ToString::to_string);

    low_series_id -> Option<String> = s.inner.low_series_id.as_ref().map(ToString::to_string);

    close_series_id -> Option<String> = s.inner.close_series_id.as_ref().map(ToString::to_string);

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    day_count -> crate::bindings::core::dates::daycount::PyDayCount =
        crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
    side -> PyResult<String> = crate::bindings::extract::label(&s.inner.side);

});

py_builder_setters!(PyFxVarianceSwapBuilder("FxVarianceSwapBuilder", module = "finstack_quant.valuations.instruments._fx_variance_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    quote_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(value);
    spot_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.spot_id_opt(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    strike_variance(value: f64) => |b| b.strike_variance(value);
    start_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.start_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.maturity(value);
    settlement_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.settlement_date(value);
    publication(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "publication")?;
    } => |b| b.publication(value);
    payment(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "payment")?;
    } => |b| b.payment(value);
    observation_frequency(value: &Bound<'_, PyAny>) {
        let value = extract_tenor(value)?;
    } => |b| b.observation_frequency(value);
    base_calendar_id(value: &str) {
        let value = value.into();
    } => |b| b.base_calendar_id(value);
    quote_calendar_id(value: &str) {
        let value = value.into();
    } => |b| b.quote_calendar_id(value);
    observation_business_day_convention(value: &Bound<'_, PyAny>) {
        let value = extract_business_day_convention(value)?;
    } => |b| b.observation_business_day_convention(value);
    observation_end_of_month(value: bool) => |b| b.observation_end_of_month(value);
    realized_var_method(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "realized_var_method")?;
    } => |b| b.realized_var_method(value);
    fixing_value_lag_days(value: u32) => |b| b.fixing_value_lag_days(value);
    trading_days_per_year(value: f64) => |b| b.trading_days_per_year(value);
    open_series_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.open_series_id_opt(value);
    high_series_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.high_series_id_opt(value);
    low_series_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.low_series_id_opt(value);
    close_series_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.close_series_id_opt(value);
    previous_close_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.previous_close_date_opt(value);
    side(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "side")?;
    } => |b| b.side(value);
    domestic_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.domestic_discount_curve_id(value);
    foreign_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.foreign_discount_curve_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    wing_policy(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "wing_policy")?;
    } => |b| b.wing_policy(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyFxVarianceSwap("FxVarianceSwap", module = "finstack_quant.valuations.instruments._fx_variance_swap") |s, py, 'py| {
    start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.start_date);
    maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.maturity);
    settlement_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.settlement_date);
    publication -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.publication);
    payment -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.payment);
    realized_var_method -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.realized_var_method);
    wing_policy -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.wing_policy);
    previous_close_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::date_utils::opt_date_to_py(py, s.inner
            .previous_close_date)
    };
});
