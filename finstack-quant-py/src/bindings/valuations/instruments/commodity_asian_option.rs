//! A commodity option on the documented average across a fixing schedule.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::commodity::commodity_asian_option::{
    CommodityAsianOption, CommodityAsianOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyCommodityAsianOption("CommodityAsianOption"),
    CommodityAsianOption,
    PyCommodityAsianOptionBuilder("CommodityAsianOptionBuilder"),
    CommodityAsianOptionBuilder,
    module = "finstack_quant.valuations.instruments._commodity_asian_option",
    seed = CommodityAsianOption::builder(),
    example,
);

py_getters!(PyCommodityAsianOption("CommodityAsianOption", module = "finstack_quant.valuations.instruments._commodity_asian_option") |s| {
    strike -> f64 = s.inner.strike;

    quantity -> f64 = s.inner.quantity;

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
    averaging_method -> PyResult<String> = crate::bindings::extract::label(&s.inner.averaging_method);

    option_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.option_type);

    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();

});

py_builder_setters!(PyCommodityAsianOptionBuilder("CommodityAsianOptionBuilder", module = "finstack_quant.valuations.instruments._commodity_asian_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "underlying")?;
    } => |b| b.underlying(value);
    strike(value: f64) => |b| b.strike(value);
    option_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "option_type")?;
    } => |b| b.option_type(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    averaging_method(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "averaging_method")?;
    } => |b| b.averaging_method(value);
    fixing_dates(value: Vec<Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::dates_from_py(&value)?;
    } => |b| b.fixing_dates(value);
    past_fixings(value: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>) {
        let value = crate::bindings::date_utils::dated_values_from_py(&value)?;
    } => |b| b.past_fixings(value);
    quantity(value: f64) => |b| b.quantity(value);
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
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCommodityAsianOption("CommodityAsianOption", module = "finstack_quant.valuations.instruments._commodity_asian_option") |s, py, 'py| {
    underlying -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.underlying);
    fixing_dates -> PyResult<Vec<Bound<'py, PyAny>>> = crate::bindings::date_utils::dates_to_pylist(py, &s.inner.fixing_dates);
    past_fixings -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = crate::bindings::date_utils::dated_values_to_py(py, &s.inner.past_fixings);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    payment_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.payment_date);
});
