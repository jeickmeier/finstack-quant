//! An FX option whose activation depends on its contractual barrier observations.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::fx_barrier_option::{
    FxBarrierOption, FxBarrierOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyFxBarrierOption("FxBarrierOption"),
    FxBarrierOption,
    PyFxBarrierOptionBuilder("FxBarrierOptionBuilder"),
    FxBarrierOptionBuilder,
    FxBarrierOption,
    module = "finstack_quant.valuations.instruments._fx_barrier_option",
    seed = FxBarrierOption::builder(),
);

#[pymethods]
impl PyFxBarrierOption {
    #[doc = pydoc!("finstack_quant.valuations.instruments._fx_barrier_option", "FxBarrierOption.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        FxBarrierOption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyFxBarrierOption("FxBarrierOption", module = "finstack_quant.valuations.instruments._fx_barrier_option") |s| {
    strike -> f64 = s.inner.strike;

    barrier -> f64 = s.inner.barrier;

    rebate -> Option<PyMoney> = s.inner.rebate.map(PyMoney::from_inner);

    observed_barrier_breached -> Option<bool> = s.inner.observed_barrier_breached;

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    fx_spot_id -> Option<String> = s.inner.fx_spot_id.as_ref().map(ToString::to_string);

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();
});

py_builder_setters!(PyFxBarrierOptionBuilder("FxBarrierOptionBuilder", module = "finstack_quant.valuations.instruments._fx_barrier_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    strike(value: f64) => |b| b.strike(value);
    barrier(value: f64) => |b| b.barrier(value);
    rebate(value: Option<&PyMoney>) {
        let value = value.map(|money| money.inner);
    } => |b| b.rebate_opt(value);
    rebate_timing(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "rebate_timing")?;
    } => |b| b.rebate_timing_opt(value);
    option_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "option_type")?;
    } => |b| b.option_type(value);
    barrier_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "barrier_type")?;
    } => |b| b.barrier_type(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    monitoring_start_date(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.monitoring_start_date_opt(value);
    observed_barrier_breached(value: Option<bool>) => |b| b.observed_barrier_breached_opt(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    quote_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    monitoring(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "monitoring")?;
    } => |b| b.monitoring(value);
    domestic_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.domestic_discount_curve_id(value);
    foreign_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.foreign_discount_curve_id(value);
    fx_spot_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.fx_spot_id_opt(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyFxBarrierOption("FxBarrierOption", module = "finstack_quant.valuations.instruments._fx_barrier_option") |s, py, 'py| {
    rebate_timing -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.rebate_timing);
    option_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.option_type);
    barrier_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.barrier_type);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    monitoring_start_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .monitoring_start_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
    monitoring -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.monitoring);
});
