//! A structured note whose future coupons depend on prior coupon states.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::exotics::snowball::{Snowball, SnowballBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PySnowball("Snowball"),
    Snowball,
    PySnowballBuilder("SnowballBuilder"),
    SnowballBuilder,
    module = "finstack_quant.valuations.instruments._snowball",
    seed = Snowball::builder(),
    instrument_expiry,
    example,
);

py_getters!(PySnowball("Snowball", module = "finstack_quant.valuations.instruments._snowball") |s| {
    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    index_tenor -> PyTenor = PyTenor::from_inner(s.inner.index_tenor);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);

    principal_status -> PyResult<Option<String>> = s.inner.principal_status.as_ref().map(crate::bindings::extract::label).transpose();
});

py_builder_setters!(PySnowballBuilder("SnowballBuilder", module = "finstack_quant.valuations.instruments._snowball") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    variant(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "variant")?;
    } => |b| b.variant(value);
    fixed_rate(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::money::decimal_from_py(value)?;
    } => |b| b.fixed_rate(value);
    coupon_floor(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::money::decimal_from_py(value)?;
    } => |b| b.coupon_floor(value);
    coupon_cap(value: Option<&Bound<'_, PyAny>>) {
        let value = value.map(crate::bindings::core::money::decimal_from_py).transpose()?;
    } => |b| b.coupon_cap_opt(value);
    periods(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(|v| py_to_serde(v.py(), v, "periods"))
            .transpose()?;
    } => |b| b.periods_opt(value);
    seasoned_state(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(|v| py_to_serde(v.py(), v, "seasoned_state"))
            .transpose()?;
    } => |b| b.seasoned_state_opt(value);
    principal_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "principal_status"))
            .transpose()?;
    } => |b| b.principal_status_opt(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    start_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.start_date(value);
    payment_dates(value: Vec<Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::dates_from_py(&value)?;
    } => |b| b.payment_dates(value);
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    index_tenor(value: &Bound<'_, PyAny>) {
        let value = extract_tenor(value)?;
    } => |b| b.index_tenor(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PySnowball("Snowball", module = "finstack_quant.valuations.instruments._snowball") |s, py, 'py| {
    variant -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.variant);
    fixed_rate -> PyResult<Bound<'py, PyAny>> = crate::bindings::core::money::decimal_to_py(py, s.inner.fixed_rate);
    coupon_floor -> PyResult<Bound<'py, PyAny>> = crate::bindings::core::money::decimal_to_py(py, s.inner.coupon_floor);
    coupon_cap -> PyResult<Option<Bound<'py, PyAny>>> = s.inner.coupon_cap.map(|d| crate::bindings::core::money::decimal_to_py(py, d)).transpose();
    start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.start_date);
    payment_dates -> PyResult<Vec<Bound<'py, PyAny>>> = crate::bindings::date_utils::dates_to_pylist(py, &s.inner.payment_dates);
    periods -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.periods.as_ref());
    seasoned_state -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.seasoned_state.as_ref());
});
