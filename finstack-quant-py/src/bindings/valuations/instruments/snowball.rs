//! A structured note whose future coupons depend on prior coupon states.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::exotics::snowball::{Snowball, SnowballBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PySnowball("Snowball"),
    Snowball,
    PySnowballBuilder("SnowballBuilder"),
    SnowballBuilder,
    Snowball,
    module = "finstack_quant.valuations.instruments._snowball",
    seed = Snowball::builder(),
    instrument_expiry,
);

#[pymethods]
impl PySnowball {
    #[doc = pydoc!("finstack_quant.valuations.instruments._snowball", "Snowball.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        Snowball::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PySnowball("Snowball", module = "finstack_quant.valuations.instruments._snowball") |s| {
    initial_coupon -> f64 = s.inner.initial_coupon;

    gearing -> f64 = s.inner.gearing;

    coupon_floor -> f64 = s.inner.coupon_floor;

    coupon_cap -> Option<f64> = s.inner.coupon_cap;

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    vol_surface_id -> Option<String> = s.inner.vol_surface_id.as_ref().map(ToString::to_string);

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
});

py_builder_setters!(PySnowballBuilder("SnowballBuilder", module = "finstack_quant.valuations.instruments._snowball") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    variant(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "variant")?;
    } => |b| b.variant(value);
    initial_coupon(value: f64) => |b| b.initial_coupon(value);
    fixed_rate(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::money::decimal_from_py(value)?;
    } => |b| b.fixed_rate(value);
    gearing(value: f64) => |b| b.gearing(value);
    coupon_floor(value: f64) => |b| b.coupon_floor(value);
    coupon_cap(value: Option<f64>) => |b| b.coupon_cap_opt(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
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
        let value = py_to_serde(value.py(), value, "index_tenor")?;
    } => |b| b.index_tenor(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    vol_surface_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.vol_surface_id_opt(value);
    call_provision(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "call_provision")?;
    } => |b| b.call_provision_opt(value);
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
    start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.start_date);
    payment_dates -> PyResult<Vec<Bound<'py, PyAny>>> = crate::bindings::date_utils::dates_to_pylist(py, &s.inner.payment_dates);
    index_tenor -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.index_tenor);
    call_provision -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.call_provision);
});
