//! An inflation cap or floor with specified coupon and observation terms.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::schedule::{PyStubKind, extract_stub_kind};
use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::core::money::PyMoney;
use crate::bindings::extract::label;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::rates::inflation_cap_floor::{
    InflationCapFloor, InflationCapFloorBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;
use crate::bindings::core::dates::calendar::extract_business_day_convention;

py_typed_instrument!(
    PyInflationCapFloor("InflationCapFloor"),
    InflationCapFloor,
    PyInflationCapFloorBuilder("InflationCapFloorBuilder"),
    InflationCapFloorBuilder,
    module = "finstack_quant.valuations.instruments._inflation_cap_floor",
    seed = InflationCapFloor::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyInflationCapFloor("InflationCapFloor", module = "finstack_quant.valuations.instruments._inflation_cap_floor") |s| {
    business_day_convention -> PyResult<String> = label(&s.inner.business_day_convention);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);
    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);
    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);
    inflation_index_id -> String = s.inner.inflation_index_id.to_string();
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
    vol_surface_id -> String = s.inner.vol_surface_id.to_string();
    rate_option_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.rate_option_type);

});

py_builder_setters!(PyInflationCapFloorBuilder("InflationCapFloorBuilder", module = "finstack_quant.valuations.instruments._inflation_cap_floor") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    rate_option_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "rate_option_type")?;
    } => |b| b.rate_option_type(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    strike(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::money::decimal_from_py(value)?;
    } => |b| b.strike(value);
    start_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.start_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.maturity(value);
    frequency(value: &Bound<'_, PyAny>) {
        let value = extract_tenor(value)?;
    } => |b| b.frequency(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    stub(value: &Bound<'_, PyAny>) {
        let value = extract_stub_kind(value)?;
    } => |b| b.stub(value);
    business_day_convention(value: &Bound<'_, PyAny>) {
        let value = extract_business_day_convention(value)?;
    } => |b| b.business_day_convention(value);
    calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.calendar_id_opt(value);
    inflation_series(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::json_bridge::py_to_serde(value.py(), value, "inflation_series")?;
    } => |b| b.inflation_series(value);
    inflation_index_id(value: &str) {
        let value = value.into();
    } => |b| b.inflation_index_id(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    lag(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "lag")?;
    } => |b| b.lag_opt(value);
    interpolation(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "interpolation")?;
    } => |b| b.interpolation_opt(value);
    volatility_expiry(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "volatility_expiry")?;
    } => |b| b.volatility_expiry(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyInflationCapFloor("InflationCapFloor", module = "finstack_quant.valuations.instruments._inflation_cap_floor") |s, py, 'py| {
    inflation_series -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.inflation_series);
    strike -> PyResult<Bound<'py, PyAny>> = crate::bindings::core::money::decimal_to_py(py, s.inner.strike);
    start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.start_date);
    maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.maturity);
    lag -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.lag);
    interpolation -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.interpolation);
    volatility_expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.volatility_expiry);
});
