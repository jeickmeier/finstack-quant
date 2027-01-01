//! An FX option whose activation depends on its contractual barrier observations.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::fx_barrier_option::{
    FxBarrierOption, FxBarrierOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyFxBarrierOption("FxBarrierOption"),
    FxBarrierOption,
    PyFxBarrierOptionBuilder("FxBarrierOptionBuilder"),
    FxBarrierOptionBuilder,
    module = "finstack_quant.valuations.instruments._fx_barrier_option",
    seed = FxBarrierOption::builder(),
    example,
);

py_getters!(PyFxBarrierOption("FxBarrierOption", module = "finstack_quant.valuations.instruments._fx_barrier_option") |s| {
    strike -> f64 = s.inner.strike;

    barrier -> f64 = s.inner.barrier;

    rebate -> Option<PyMoney> = s.inner.rebate.map(PyMoney::from_inner);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    fx_spot_id -> Option<String> = s.inner.fx_spot_id.as_ref().map(ToString::to_string);

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();
    barrier_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.barrier_type);

    option_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.option_type);

    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    settlement_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.settlement_type);

    observed_fixing -> Option<f64> = s.inner.observed_fixing;

    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();
});

py_builder_setters!(PyFxBarrierOptionBuilder("FxBarrierOptionBuilder", module = "finstack_quant.valuations.instruments._fx_barrier_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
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
    spot_basis(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "spot_basis")?;
    } => |b| b.spot_basis(value);
    settlement_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "settlement_type")?;
    } => |b| b.settlement_type(value);
    observed_fixing(value: Option<f64>) => |b| b.observed_fixing_opt(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    payment_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.payment_date(value);
    barrier_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "barrier_type")?;
    } => |b| b.barrier_type(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    monitoring_start_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.monitoring_start_date_opt(value);
    barrier_observation(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "barrier_observation")?,
            None => None,
        };
    } => |b| b.barrier_observation_opt(value);
    at_hit_payment(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "at_hit_payment")?;
    } => |b| b.at_hit_payment_opt(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    quote_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    monitoring(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "monitoring")?;
    } => |b| b.monitoring(value);
    domestic_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.domestic_discount_curve_id(value);
    foreign_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.foreign_discount_curve_id(value);
    fx_spot_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.fx_spot_id_opt(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyFxBarrierOption("FxBarrierOption", module = "finstack_quant.valuations.instruments._fx_barrier_option") |s, py, 'py| {
    at_hit_payment -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py,&s.inner.at_hit_payment);
    barrier_observation -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.barrier_observation.as_ref());
    rebate_timing -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.rebate_timing);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    spot_basis -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.spot_basis);
    payment_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.payment_date);
    monitoring_start_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::date_utils::opt_date_to_py(py, s.inner
            .monitoring_start_date)
    };
    monitoring -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.monitoring);
});
