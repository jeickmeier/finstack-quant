//! Typed bindings for forward rate agreements.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::{PyDayCount, extract_day_count};
use crate::bindings::core::money::{PyMoney, decimal_from_py, decimal_to_py};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_valuations::instruments::rates::fra::{
    ForwardRateAgreement, ForwardRateAgreementBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyForwardRateAgreement("ForwardRateAgreement"),
    ForwardRateAgreement,
    PyForwardRateAgreementBuilder("ForwardRateAgreementBuilder"),
    ForwardRateAgreementBuilder,
    module = "finstack_quant.valuations.instruments._fra",
    seed = ForwardRateAgreement::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyForwardRateAgreement("ForwardRateAgreement", module = "finstack_quant.valuations.instruments._fra") |s| {
    side -> PyResult<String> = label(&s.inner.side);

    reset_lag_days -> i32 = s.inner.reset_lag_days;
    observed_fixing -> Option<f64> = s.inner.observed_fixing;
    forward_curve_id -> String = s.inner.forward_curve_id.to_string();
    index_id -> Option<String> = s.inner.index_id.as_ref().map(ToString::to_string);
    use_quote_replay -> bool = s.inner.use_quote_replay;
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);
    fixing_business_day_convention -> PyResult<Option<String>> =
        s.inner.fixing_business_day_convention.as_ref().map(label).transpose();
    fixing_calendar_id -> Option<String> = s.inner.fixing_calendar_id.as_ref().map(ToString::to_string);
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
});

py_builder_setters!(PyForwardRateAgreementBuilder("ForwardRateAgreementBuilder", module = "finstack_quant.valuations.instruments._fra") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    start_date(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.start_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.maturity(value);
    fixed_rate(value: &Bound<'_, PyAny>) {
        let value = decimal_from_py(value)?;
    } => |b| b.fixed_rate(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    discount_curve_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.discount_curve_id(value);
    fixing_business_day_convention(value: &str) {
        let value = parse_label(value, "fixing_business_day_convention")?;
    } => |b| b.fixing_business_day_convention(value);
    fixing_calendar_id(value: &str) {
        let value = CalendarId::new(value);
    } => |b| b.fixing_calendar_id(value);
    fixing_date(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.fixing_date(value);
    reset_lag_days(value: i32) => |b| b.reset_lag_days(value);
    observed_fixing(value: f64) => |b| b.observed_fixing(value);
    forward_curve_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.forward_curve_id(value);
    index_id(value: Option<&str>) {
        let value = value.map(finstack_quant_core::types::IndexId::new);
    } => |b| b.index_id_opt(value);
    use_quote_replay(value: bool) => |b| b.use_quote_replay(value);
    side(value: &str) {
        let value = parse_label(value, "side")?;
    } => |b| b.side(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyForwardRateAgreement("ForwardRateAgreement", module = "finstack_quant.valuations.instruments._fra") |s, py, 'py| {
    fixing_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::date_utils::opt_date_to_py(py, s.inner
            .fixing_date)
    };
    start_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    fixed_rate -> PyResult<Bound<'py, PyAny>> = decimal_to_py(py, s.inner.fixed_rate);
});
