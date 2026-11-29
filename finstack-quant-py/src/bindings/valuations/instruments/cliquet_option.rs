//! An option on capped and floored returns over a sequence of equity resets.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::cliquet_option::{
    CliquetOption, CliquetOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyCliquetOption("CliquetOption"),
    CliquetOption,
    PyCliquetOptionBuilder("CliquetOptionBuilder"),
    CliquetOptionBuilder,
    CliquetOption,
    module = "finstack_quant.valuations.instruments._cliquet_option",
    seed = CliquetOption::builder(),
);

#[pymethods]
impl PyCliquetOption {
    #[doc = pydoc!("finstack_quant.valuations.instruments._cliquet_option", "CliquetOption.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        CliquetOption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyCliquetOption("CliquetOption", module = "finstack_quant.valuations.instruments._cliquet_option") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.to_string();

    local_cap -> f64 = s.inner.local_cap;

    local_floor -> f64 = s.inner.local_floor;

    global_cap -> f64 = s.inner.global_cap;

    global_floor -> f64 = s.inner.global_floor;

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    spot_id -> String = s.inner.spot_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(ToString::to_string);

    initial_level -> Option<f64> = s.inner.initial_level;
});

py_builder_setters!(PyCliquetOptionBuilder("CliquetOptionBuilder", module = "finstack_quant.valuations.instruments._cliquet_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying_ticker(value: &str) {
        let value = value.into();
    } => |b| b.underlying_ticker(value);
    reset_dates(value: Vec<Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::dates_from_py(&value)?;
    } => |b| b.reset_dates(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    local_cap(value: f64) => |b| b.local_cap(value);
    local_floor(value: f64) => |b| b.local_floor(value);
    global_cap(value: f64) => |b| b.global_cap(value);
    global_floor(value: f64) => |b| b.global_floor(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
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
    path_model(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "path_model")?;
    } => |b| b.path_model(value);
    div_yield_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.div_yield_id_opt(value);
    initial_level(value: Option<f64>) => |b| b.initial_level_opt(value);
    past_fixings(value: Vec<(Bound<'_, PyAny>, f64)>) {
        let value = crate::bindings::date_utils::dated_values_from_py(&value)?;
    } => |b| b.past_fixings(value);
    payoff_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "payoff_type")?;
    } => |b| b.payoff_type(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCliquetOption("CliquetOption", module = "finstack_quant.valuations.instruments._cliquet_option") |s, py, 'py| {
    reset_dates -> PyResult<Vec<Bound<'py, PyAny>>> = crate::bindings::date_utils::dates_to_pylist(py, &s.inner.reset_dates);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    path_model -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.path_model);
    past_fixings -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = crate::bindings::date_utils::dated_values_to_py(py, &s.inner.past_fixings);
    payoff_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.payoff_type);
});
