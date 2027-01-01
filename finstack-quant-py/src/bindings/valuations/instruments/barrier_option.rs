//! An option whose payoff is conditional on an observed barrier.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::exotics::barrier_option::{
    BarrierOption, BarrierOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyBarrierOption("BarrierOption"),
    BarrierOption,
    PyBarrierOptionBuilder("BarrierOptionBuilder"),
    BarrierOptionBuilder,
    module = "finstack_quant.valuations.instruments._barrier_option",
    seed = BarrierOption::builder(),
    example,
);

py_getters!(PyBarrierOption("BarrierOption", module = "finstack_quant.valuations.instruments._barrier_option") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.to_string();

    strike -> f64 = s.inner.strike;

    barrier -> f64 = s.inner.barrier;

    rebate -> Option<PyMoney> = s.inner.rebate.map(PyMoney::from_inner);

    expiry_fixing -> Option<f64> = s.inner.expiry_fixing;

    observed_barrier_breached -> Option<bool> = s.inner.observed_barrier_breached;

    quantity -> f64 = s.inner.quantity;

    currency -> String = s.inner.currency.to_string();

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    spot_id -> String = s.inner.spot_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(ToString::to_string);
    barrier_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.barrier_type);

    option_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.option_type);
    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);
    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();
    flat_carry_policy -> PyResult<String> = crate::bindings::extract::label(&s.inner.flat_carry_policy);

});

py_builder_setters!(PyBarrierOptionBuilder("BarrierOptionBuilder", module = "finstack_quant.valuations.instruments._barrier_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying_ticker(value: &str) {
        let value = value.into();
    } => |b| b.underlying_ticker(value);
    strike(value: f64) => |b| b.strike(value);
    barrier(value: f64) => |b| b.barrier(value);
    rebate(value: Option<&PyMoney>) {
        let value = value.map(|money| money.inner);
    } => |b| b.rebate_opt(value);
    rebate_timing(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "rebate_timing")?;
    } => |b| b.rebate_timing_opt(value);
    option_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "option_type")?;
    } => |b| b.option_type(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    barrier_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "barrier_type")?;
    } => |b| b.barrier_type(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    payment_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.payment_date_opt(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|s| crate::bindings::extract::parse_label(s, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    expiry_fixing(value: Option<f64>) => |b| b.expiry_fixing_opt(value);
    observed_barrier_breached(value: Option<bool>) => |b| b.observed_barrier_breached_opt(value);
    monitoring_start_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.monitoring_start_date_opt(value);
    at_hit_payment(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "at_hit_payment")?;
    } => |b| b.at_hit_payment_opt(value);
    quantity(value: f64) => |b| b.quantity(value);
    currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    monitoring(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "monitoring")?;
    } => |b| b.monitoring(value);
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
    flat_carry_policy(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "flat_carry_policy")?;
    } => |b| b.flat_carry_policy(value);
    pde_config(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "pde_config")?,
            None => None,
        };
    } => |b| b.pde_config_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyBarrierOption("BarrierOption", module = "finstack_quant.valuations.instruments._barrier_option") |s, py, 'py| {
    monitoring_start_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py,s.inner.monitoring_start_date);
    at_hit_payment -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py,&s.inner.at_hit_payment);
    rebate_timing -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.rebate_timing);
    pde_config -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.pde_config.as_ref());
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    payment_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.payment_date);
    monitoring -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.monitoring);
});
