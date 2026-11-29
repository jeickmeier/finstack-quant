//! A sequence of year-on-year inflation-linked exchanges.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::extract::label;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::rates::inflation_swap::{
    YoYInflationSwap, YoYInflationSwapBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyYoYInflationSwap("YoYInflationSwap"),
    YoYInflationSwap,
    PyYoYInflationSwapBuilder("YoYInflationSwapBuilder"),
    YoYInflationSwapBuilder,
    YoYInflationSwap,
    module = "finstack_quant.valuations.instruments._yoy_inflation_swap",
    seed = YoYInflationSwap::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyYoYInflationSwap {
    #[doc = pydoc!("finstack_quant.valuations.instruments._yoy_inflation_swap", "YoYInflationSwap.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        YoYInflationSwap::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyYoYInflationSwap("YoYInflationSwap", module = "finstack_quant.valuations.instruments._yoy_inflation_swap") |s| {
    business_day_convention -> PyResult<String> = label(&s.inner.business_day_convention);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    inflation_index_id -> String = s.inner.inflation_index_id.to_string();
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
    base_cpi -> Option<f64> = s.inner.base_cpi;
    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);
});

py_builder_setters!(PyYoYInflationSwapBuilder("YoYInflationSwapBuilder", module = "finstack_quant.valuations.instruments._yoy_inflation_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    start_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.start_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.maturity(value);
    fixed_rate(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::money::decimal_from_py(value)?;
    } => |b| b.fixed_rate(value);
    frequency(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "frequency")?;
    } => |b| b.frequency(value);
    inflation_index_id(value: &str) {
        let value = value.into();
    } => |b| b.inflation_index_id(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    side(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "side")?;
    } => |b| b.side(value);
    lag(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "lag")?;
    } => |b| b.lag_opt(value);
    interpolation(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "interpolation")?;
    } => |b| b.interpolation_opt(value);
    base_cpi(value: Option<f64>) => |b| b.base_cpi_opt(value);
    business_day_convention(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "business_day_convention")?;
    } => |b| b.business_day_convention(value);
    calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.calendar_id_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyYoYInflationSwap("YoYInflationSwap", module = "finstack_quant.valuations.instruments._yoy_inflation_swap") |s, py, 'py| {
    start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.start_date);
    maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.maturity);
    fixed_rate -> PyResult<Bound<'py, PyAny>> = crate::bindings::core::money::decimal_to_py(py, s.inner.fixed_rate);
    frequency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.frequency);
    side -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.side);
    lag -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.lag);
    interpolation -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.interpolation);
});
