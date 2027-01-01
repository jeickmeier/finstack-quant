//! An option to enter a commodity swap.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::schedule::{PyStubKind, extract_stub_kind};
use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::extract::label;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::commodity::commodity_swaption::{
    CommoditySwaption, CommoditySwaptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;
use crate::bindings::core::dates::calendar::extract_business_day_convention;

py_typed_instrument!(
    PyCommoditySwaption("CommoditySwaption"),
    CommoditySwaption,
    PyCommoditySwaptionBuilder("CommoditySwaptionBuilder"),
    CommoditySwaptionBuilder,
    module = "finstack_quant.valuations.instruments._commodity_swaption",
    seed = CommoditySwaption::builder(),
    example,
);

py_getters!(PyCommoditySwaption("CommoditySwaption", module = "finstack_quant.valuations.instruments._commodity_swaption") |s| {
    fixed_price -> f64 = s.inner.fixed_price;

    quantity -> f64 = s.inner.quantity;

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    business_day_convention -> PyResult<String> = label(&s.inner.business_day_convention);

    swap_frequency -> PyTenor = PyTenor::from_inner(s.inner.swap_frequency);

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
    option_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.option_type);
    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);
    settlement -> PyResult<String> = crate::bindings::extract::label(&s.inner.settlement);
    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();
    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);
    period_quantities -> Option<Vec<f64>> = s.inner.period_quantities.clone();
    observation_calendar_id -> Option<String> = s.inner.observation_calendar_id.as_ref().map(ToString::to_string);
    payment_lag_days -> u32 = s.inner.payment_lag_days;
    index_lag_days -> Option<i32> = s.inner.index_lag_days;
    include_end -> bool = s.inner.include_end;
});

py_builder_setters!(PyCommoditySwaptionBuilder("CommoditySwaptionBuilder", module = "finstack_quant.valuations.instruments._commodity_swaption") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "underlying")?;
    } => |b| b.underlying(value);
    option_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "option_type")?;
    } => |b| b.option_type(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    underlying_start_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.underlying_start_date(value);
    underlying_maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.underlying_maturity(value);
    swap_frequency(value: &Bound<'_, PyAny>) {
        let value = extract_tenor(value)?;
    } => |b| b.swap_frequency(value);
    fixed_price(value: f64) => |b| b.fixed_price(value);
    quantity(value: f64) => |b| b.quantity(value);
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.calendar_id_opt(value);
    business_day_convention(value: &Bound<'_, PyAny>) {
        let value = extract_business_day_convention(value)?;
    } => |b| b.business_day_convention(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    settlement(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "settlement")?;
    } => |b| b.settlement(value);
    payment_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.payment_date_opt(value);
    observed_exercise(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(|v| py_to_serde(v.py(), v, "observed_exercise"))
            .transpose()?;
    } => |b| b.observed_exercise_opt(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    stub(value: &Bound<'_, PyAny>) {
        let value = extract_stub_kind(value)?;
    } => |b| b.stub(value);
    period_quantities(value: Option<Vec<f64>>) => |b| b.period_quantities_opt(value);
    observation_calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.observation_calendar_id_opt(value);
    payment_lag_days(value: u32) => |b| b.payment_lag_days(value);
    index_lag_days(value: Option<i32>) => |b| b.index_lag_days_opt(value);
    include_end(value: bool) => |b| b.include_end(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCommoditySwaption("CommoditySwaption", module = "finstack_quant.valuations.instruments._commodity_swaption") |s, py, 'py| {
    underlying -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.underlying);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    underlying_start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.underlying_start_date);
    underlying_maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.underlying_maturity);
    payment_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.payment_date);
    observed_exercise -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.observed_exercise.as_ref());
});
