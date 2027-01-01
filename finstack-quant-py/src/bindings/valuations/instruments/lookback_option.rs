//! An option referencing the observed extreme of the underlying asset.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::exotics::lookback_option::{
    LookbackOption, LookbackOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyLookbackOption("LookbackOption"),
    LookbackOption,
    PyLookbackOptionBuilder("LookbackOptionBuilder"),
    LookbackOptionBuilder,
    module = "finstack_quant.valuations.instruments._lookback_option",
    seed = LookbackOption::builder(),
    example,
);

py_getters!(PyLookbackOption("LookbackOption", module = "finstack_quant.valuations.instruments._lookback_option") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.to_string();

    expiry_fixing -> Option<f64> = s.inner.expiry_fixing;

    quantity -> f64 = s.inner.quantity;

    currency -> String = s.inner.currency.to_string();

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    spot_id -> String = s.inner.spot_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(ToString::to_string);

    observed_min -> Option<f64> = s.inner.observed_min;

    observed_max -> Option<f64> = s.inner.observed_max;
    option_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.option_type);
    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);
    flat_carry_policy -> PyResult<String> = crate::bindings::extract::label(&s.inner.flat_carry_policy);
    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();
});

py_builder_setters!(PyLookbackOptionBuilder("LookbackOptionBuilder", module = "finstack_quant.valuations.instruments._lookback_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying_ticker(value: &str) {
        let value = value.into();
    } => |b| b.underlying_ticker(value);
    strike(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "strike")?;
    } => |b| b.strike_opt(value);
    option_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "option_type")?;
    } => |b| b.option_type(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    lookback_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "lookback_type")?;
    } => |b| b.lookback_type(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    monitoring_start(value: Option<&Bound<'_, PyAny>>) {
        let value=crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.monitoring_start_opt(value);
    expiry_fixing(value: Option<f64>) => |b| b.expiry_fixing_opt(value);
    quantity(value: f64) => |b| b.quantity(value);
    currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    spot_id(value: &str) {
        let value = value.into();
    } => |b| b.spot_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    div_yield_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.div_yield_id_opt(value);
    monitoring(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "monitoring")?;
    } => |b| b.monitoring(value);
    observed_min(value: Option<f64>) => |b| b.observed_min_opt(value);
    observed_max(value: Option<f64>) => |b| b.observed_max_opt(value);
    flat_carry_policy(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "flat_carry_policy")?;
    } => |b| b.flat_carry_policy(value);
    payment_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.payment_date_opt(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    fixing_authority(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(|v| py_to_serde(v.py(), v, "fixing_authority"))
            .transpose()?;
    } => |b| b.fixing_authority_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyLookbackOption("LookbackOption", module = "finstack_quant.valuations.instruments._lookback_option") |s, py, 'py| {
    strike -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.strike);
    lookback_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.lookback_type);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    monitoring_start -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.monitoring_start);
    monitoring -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.monitoring);
    payment_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.payment_date);
    fixing_authority -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.fixing_authority.as_ref());
});
