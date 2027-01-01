//! A cash or asset payout contingent on the FX strike.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::fx_digital_option::{
    FxDigitalOption, FxDigitalOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyFxDigitalOption("FxDigitalOption"),
    FxDigitalOption,
    PyFxDigitalOptionBuilder("FxDigitalOptionBuilder"),
    FxDigitalOptionBuilder,
    module = "finstack_quant.valuations.instruments._fx_digital_option",
    seed = FxDigitalOption::builder(),
    example,
);

py_getters!(PyFxDigitalOption("FxDigitalOption", module = "finstack_quant.valuations.instruments._fx_digital_option") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    strike -> f64 = s.inner.strike;

    payout_amount -> PyMoney = PyMoney::from_inner(s.inner.payout_amount);

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();
    option_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.option_type);

    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    observed_fixing -> Option<f64> = s.inner.observed_fixing;

    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();
});

py_builder_setters!(PyFxDigitalOptionBuilder("FxDigitalOptionBuilder", module = "finstack_quant.valuations.instruments._fx_digital_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    quote_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(value);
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
    benchmark_value_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.benchmark_value_date(value);
    payment_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.payment_date(value);
    observed_fixing(value: Option<f64>) => |b| b.observed_fixing_opt(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    payout_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "payout_type")?;
    } => |b| b.payout_type(value);
    payout_amount(value: &PyMoney) {
        let value = value.inner;
    } => |b| b.payout_amount(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    domestic_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.domestic_discount_curve_id(value);
    foreign_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.foreign_discount_curve_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyFxDigitalOption("FxDigitalOption", module = "finstack_quant.valuations.instruments._fx_digital_option") |s, py, 'py| {
    payout_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.payout_type);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    spot_basis -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.spot_basis);
    benchmark_value_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.benchmark_value_date);
    payment_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.payment_date);
});
