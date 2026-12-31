//! An autocallable equity-linked claim with explicit trigger and settlement terms.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::autocallable::{
    Autocallable, AutocallableBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyAutocallable("Autocallable"),
    Autocallable,
    PyAutocallableBuilder("AutocallableBuilder"),
    AutocallableBuilder,
    module = "finstack_quant.valuations.instruments._autocallable",
    seed = Autocallable::builder(),
    example,
);

py_getters!(PyAutocallable("Autocallable", module = "finstack_quant.valuations.instruments._autocallable") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.to_string();

    memory_coupons -> bool = s.inner.memory_coupons;

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    spot_id -> String = s.inner.spot_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(ToString::to_string);

    initial_level -> Option<f64> = s.inner.initial_level;
});

py_builder_setters!(PyAutocallableBuilder("AutocallableBuilder", module = "finstack_quant.valuations.instruments._autocallable") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying_ticker(value: &str) {
        let value = value.into();
    } => |b| b.underlying_ticker(value);
    observations(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "observations")?;
    } => |b| b.observations(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    memory_coupons(value: bool) => |b| b.memory_coupons(value);
    final_payoff_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "final_payoff_type")?;
    } => |b| b.final_payoff_type(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    spot_id(value: &str) {
        let value = value.into();
    } => |b| b.spot_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    div_yield_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.div_yield_id_opt(value);
    initial_level(value: Option<f64>) => |b| b.initial_level_opt(value);
    past_fixings(value: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>) {
        let value = crate::bindings::date_utils::dated_values_from_py(&value)?;
    } => |b| b.past_fixings(value);
    principal_status(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "principal_status")?;
    } => |b| b.principal_status_opt(value);
    strike_setting_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.strike_setting_date_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyAutocallable("Autocallable", module = "finstack_quant.valuations.instruments._autocallable") |s, py, 'py| {
    observations -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.observations);
    strike_setting_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.strike_setting_date);
    principal_status -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.principal_status);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    final_payoff_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.final_payoff_type);
    past_fixings -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = crate::bindings::date_utils::dated_values_to_py(py, &s.inner.past_fixings);
});
