//! An FX touch or no-touch claim under a specified monitoring interval.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::fx_touch_option::{
    FxTouchOption, FxTouchOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyFxTouchOption("FxTouchOption"),
    FxTouchOption,
    PyFxTouchOptionBuilder("FxTouchOptionBuilder"),
    FxTouchOptionBuilder,
    FxTouchOption,
    module = "finstack_quant.valuations.instruments._fx_touch_option",
    seed = FxTouchOption::builder(),
);

#[pymethods]
impl PyFxTouchOption {
    #[doc = pydoc!("finstack_quant.valuations.instruments._fx_touch_option", "FxTouchOption.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        FxTouchOption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyFxTouchOption("FxTouchOption", module = "finstack_quant.valuations.instruments._fx_touch_option") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    barrier -> f64 = s.inner.barrier;

    payout_amount -> PyMoney = PyMoney::from_inner(s.inner.payout_amount);

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    observed_barrier_breached -> Option<bool> = s.inner.observed_barrier_breached;
});

py_builder_setters!(PyFxTouchOptionBuilder("FxTouchOptionBuilder", module = "finstack_quant.valuations.instruments._fx_touch_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    quote_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(value);
    barrier(value: f64) => |b| b.barrier(value);
    touch_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "touch_type")?;
    } => |b| b.touch_type(value);
    barrier_direction(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "barrier_direction")?;
    } => |b| b.barrier_direction(value);
    payout_amount(value: &PyMoney) {
        let value = value.inner;
    } => |b| b.payout_amount(value);
    payout_timing(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "payout_timing")?;
    } => |b| b.payout_timing(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    monitoring_start_date(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.monitoring_start_date_opt(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    domestic_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.domestic_discount_curve_id(value);
    foreign_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.foreign_discount_curve_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    observed_barrier_breached(value: Option<bool>) => |b| b.observed_barrier_breached_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyFxTouchOption("FxTouchOption", module = "finstack_quant.valuations.instruments._fx_touch_option") |s, py, 'py| {
    touch_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.touch_type);
    barrier_direction -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.barrier_direction);
    payout_timing -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.payout_timing);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    monitoring_start_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .monitoring_start_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
});
