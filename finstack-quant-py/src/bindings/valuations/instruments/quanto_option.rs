//! An equity option with contractually specified foreign-exchange conversion.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::quanto_option::{
    QuantoOption, QuantoOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyQuantoOption("QuantoOption"),
    QuantoOption,
    PyQuantoOptionBuilder("QuantoOptionBuilder"),
    QuantoOptionBuilder,
    module = "finstack_quant.valuations.instruments._quanto_option",
    seed = QuantoOption::builder(),
    example,
);

py_getters!(PyQuantoOption("QuantoOption", module = "finstack_quant.valuations.instruments._quanto_option") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.to_string();

    strike -> f64 = s.inner.strike;

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    quantity -> f64 = s.inner.quantity;

    payoff_fx_rate -> f64 = s.inner.payoff_fx_rate;

    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    spot_id -> String = s.inner.spot_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(ToString::to_string);

    fx_spot_id -> Option<String> = s.inner.fx_spot_id.as_ref().map(ToString::to_string);

    fx_vol_surface_id -> Option<String> = s
        .inner
        .fx_vol_surface_id
        .as_ref()
        .map(ToString::to_string);
    option_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.option_type);

    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    observed_fixing -> Option<f64> = s.inner.observed_fixing;

    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();
});

py_builder_setters!(PyQuantoOptionBuilder("QuantoOptionBuilder", module = "finstack_quant.valuations.instruments._quanto_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying_ticker(value: &str) {
        let value = value.into();
    } => |b| b.underlying_ticker(value);
    strike(value: f64) => |b| b.strike(value);
    option_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "option_type")?;
    } => |b| b.option_type(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    spot_basis(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "spot_basis")?;
    } => |b| b.spot_basis(value);
    payment_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.payment_date(value);
    fx_value_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.fx_value_date_opt(value);
    observed_fixing(value: Option<f64>) => |b| b.observed_fixing_opt(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    quantity(value: f64) => |b| b.quantity(value);
    payoff_fx_rate(value: f64) => |b| b.payoff_fx_rate(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    quote_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(value);
    correlation(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "correlation")?;
    } => |b| b.correlation(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    domestic_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.domestic_discount_curve_id(value);
    foreign_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.foreign_discount_curve_id(value);
    spot_id(value: &str) {
        let value = value.into();
    } => |b| b.spot_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    div_yield_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.div_yield_id_opt(value);
    fx_spot_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.fx_spot_id_opt(value);
    fx_vol_surface_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.fx_vol_surface_id_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyQuantoOption("QuantoOption", module = "finstack_quant.valuations.instruments._quanto_option") |s, py, 'py| {
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    spot_basis -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.spot_basis);
    payment_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.payment_date);
    fx_value_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.fx_value_date);
    correlation -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.correlation);
});
