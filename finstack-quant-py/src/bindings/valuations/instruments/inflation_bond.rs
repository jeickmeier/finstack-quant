//! Typed inflation-linked bond construction and pricing.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::{PyDayCount, extract_day_count};
use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::core::money::{PyMoney, decimal_from_py, decimal_to_py};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::market_data::scalars::InflationLag;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::inflation_linked_bond::{
    InflationLinkedBond, InflationLinkedBondBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyInflationLinkedBond("InflationLinkedBond"),
    InflationLinkedBond,
    PyInflationLinkedBondBuilder("InflationLinkedBondBuilder"),
    InflationLinkedBondBuilder,
    InflationLinkedBond,
    module = "finstack_quant.valuations.instruments._inflation_bond",
    seed = InflationLinkedBond::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyInflationLinkedBond {
    #[doc = pydoc!("finstack_quant.valuations.instruments._inflation_bond", "InflationLinkedBond.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        InflationLinkedBond::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyInflationLinkedBond("InflationLinkedBond", module = "finstack_quant.valuations.instruments._inflation_bond") |s| {
    indexation_method -> PyResult<String> = label(&s.inner.indexation_method);
    deflation_protection -> PyResult<String> = label(&s.inner.deflation_protection);
    business_day_convention -> PyResult<String> = label(&s.inner.business_day_convention);
    stub -> PyResult<String> = label(&s.inner.stub);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);
    base_cpi -> f64 = s.inner.base_cpi;
    lag -> String = s.inner.lag.to_string();
    floor_vol_surface_id -> Option<String> = s.inner.floor_vol_surface_id.as_ref().map(ToString::to_string);
    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
    inflation_index_id -> String = s.inner.inflation_index_id.to_string();
});

py_builder_setters!(PyInflationLinkedBondBuilder("InflationLinkedBondBuilder", module = "finstack_quant.valuations.instruments._inflation_bond") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    issue_date(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.issue_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.maturity(value);
    real_coupon(value: &Bound<'_, PyAny>) {
        let value = decimal_from_py(value)?;
    } => |b| b.real_coupon(value);
    frequency(value: &Bound<'_, PyAny>) {
        let value = extract_tenor(value)?;
    } => |b| b.frequency(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    base_date(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.base_date(value);
    base_cpi(value: f64) => |b| b.base_cpi(value);
    indexation_method(value: &str) {
        let value = parse_label(value, "indexation_method")?;
    } => |b| b.indexation_method(value);
    lag(value: &str) {
        let value = value.parse::<InflationLag>().map_err(core_to_py)?;
    } => |b| b.lag(value);
    deflation_protection(value: &str) {
        let value = parse_label(value, "deflation_protection")?;
    } => |b| b.deflation_protection(value);
    floor_vol_surface_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.floor_vol_surface_id(value);
    business_day_convention(value: &str) {
        let value = parse_label(value, "business_day_convention")?;
    } => |b| b.business_day_convention(value);
    stub(value: &str) {
        let value = parse_label(value, "stub")?;
    } => |b| b.stub(value);
    calendar_id(value: &str) {
        let value = CalendarId::new(value);
    } => |b| b.calendar_id(value);
    discount_curve_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.discount_curve_id(value);
    inflation_index_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.inflation_index_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyInflationLinkedBond("InflationLinkedBond", module = "finstack_quant.valuations.instruments._inflation_bond") |s, py, 'py| {
    issue_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.issue_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    real_coupon -> PyResult<Bound<'py, PyAny>> = decimal_to_py(py, s.inner.real_coupon);
    base_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.base_date);
});
