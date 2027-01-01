//! A fixed-for-floating commodity swap across delivery periods.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::commodity::commodity_swap::{
    CommoditySwap, CommoditySwapBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;
use crate::bindings::core::dates::calendar::extract_business_day_convention;
use crate::bindings::core::dates::daycount::{PyDayCount, extract_day_count};
use crate::bindings::core::dates::schedule::{PyStubKind, extract_stub_kind};
use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};

py_typed_instrument!(
    PyCommoditySwap("CommoditySwap"),
    CommoditySwap,
    PyCommoditySwapBuilder("CommoditySwapBuilder"),
    CommoditySwapBuilder,
    module = "finstack_quant.valuations.instruments._commodity_swap",
    seed = CommoditySwap::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyCommoditySwap("CommoditySwap", module = "finstack_quant.valuations.instruments._commodity_swap") |s| {
    quantity -> f64 = s.inner.quantity;

    period_quantities -> Option<Vec<f64>> = s.inner.period_quantities.clone();

    fixed_price -> f64 = s.inner.fixed_price;

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    observation_calendar_id -> Option<String> = s.inner.observation_calendar_id.as_ref().map(ToString::to_string);

    business_day_convention -> PyResult<String> = label(&s.inner.business_day_convention);

    payment_lag_days -> u32 = s.inner.payment_lag_days;

    include_end -> bool = s.inner.include_end;

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);

    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    index_lag_days -> Option<i32> = s.inner.index_lag_days;
    side -> PyResult<String> = crate::bindings::extract::label(&s.inner.side);

});

py_builder_setters!(PyCommoditySwapBuilder("CommoditySwapBuilder", module = "finstack_quant.valuations.instruments._commodity_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "underlying")?;
    } => |b| b.underlying(value);
    quantity(value: f64) => |b| b.quantity(value);
    period_quantities(value: Option<Vec<f64>>) => |b| b.period_quantities_opt(value);
    fixed_price(value: f64) => |b| b.fixed_price(value);
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    side(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "side")?;
    } => |b| b.side(value);
    start_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.start_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.maturity(value);
    frequency(value: &Bound<'_, PyAny>) {
        let value = extract_tenor(value)?;
    } => |b| b.frequency(value);
    stub(value: &Bound<'_, PyAny>) {
        let value = extract_stub_kind(value)?;
    } => |b| b.stub(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.calendar_id_opt(value);
    observation_calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.observation_calendar_id_opt(value);
    business_day_convention(value: &Bound<'_, PyAny>) {
        let value = extract_business_day_convention(value)?;
    } => |b| b.business_day_convention(value);
    payment_lag_days(value: u32) => |b| b.payment_lag_days(value);
    include_end(value: bool) => |b| b.include_end(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    index_lag_days(value: Option<i32>) => |b| b.index_lag_days_opt(value);
    past_fixings(value: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>) {
        let value = crate::bindings::date_utils::dated_values_from_py(&value)?;
    } => |b| b.past_fixings(value);
    payment_dispositions(value: Vec<(Bound<'_, PyAny>, String)>) {
        let value = value
            .iter()
            .map(|(date, status)| {
                Ok((
                    crate::bindings::date_utils::py_to_date(date)?,
                    crate::bindings::extract::parse_label(status, "payment_dispositions")?,
                ))
            })
            .collect::<PyResult<Vec<_>>>()?;
    } => |b| b.payment_dispositions(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCommoditySwap("CommoditySwap", module = "finstack_quant.valuations.instruments._commodity_swap") |s, py, 'py| {
    underlying -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.underlying);
    start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.start_date);
    maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.maturity);
    past_fixings -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = crate::bindings::date_utils::dated_values_to_py(py, &s.inner.past_fixings);
    payment_dispositions -> PyResult<Vec<(Bound<'py, PyAny>, String)>> = s
        .inner
        .payment_dispositions
        .iter()
        .map(|(date, status)| {
            Ok((
                crate::bindings::date_utils::date_to_py(py, *date)?,
                crate::bindings::extract::label(status)?,
            ))
        })
        .collect();
});
