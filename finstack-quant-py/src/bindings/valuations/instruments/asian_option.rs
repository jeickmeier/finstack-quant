//! An option on the documented average of an underlying asset.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::exotics::asian_option::{
    AsianOption, AsianOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyAsianOption("AsianOption"),
    AsianOption,
    PyAsianOptionBuilder("AsianOptionBuilder"),
    AsianOptionBuilder,
    AsianOption,
    module = "finstack_quant.valuations.instruments._asian_option",
    seed = AsianOption::builder(),
);

#[pymethods]
impl PyAsianOption {
    #[doc = pydoc!("finstack_quant.valuations.instruments._asian_option", "AsianOption.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        AsianOption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyAsianOption("AsianOption", module = "finstack_quant.valuations.instruments._asian_option") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.to_string();

    strike -> f64 = s.inner.strike;

    quantity -> f64 = s.inner.quantity;

    currency -> String = s.inner.currency.to_string();

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    spot_id -> String = s.inner.spot_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(ToString::to_string);
});

py_builder_setters!(PyAsianOptionBuilder("AsianOptionBuilder", module = "finstack_quant.valuations.instruments._asian_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying_ticker(value: &str) {
        let value = value.into();
    } => |b| b.underlying_ticker(value);
    strike(value: f64) => |b| b.strike(value);
    option_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "option_type")?;
    } => |b| b.option_type(value);
    averaging_method(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "averaging_method")?;
    } => |b| b.averaging_method(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    fixing_dates(value: Vec<Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::dates_from_py(&value)?;
    } => |b| b.fixing_dates(value);
    quantity(value: f64) => |b| b.quantity(value);
    currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(value);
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
    past_fixings(value: Vec<(Bound<'_, PyAny>, f64)>) {
        let value = crate::bindings::date_utils::dated_values_from_py(&value)?;
    } => |b| b.past_fixings(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyAsianOption("AsianOption", module = "finstack_quant.valuations.instruments._asian_option") |s, py, 'py| {
    option_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.option_type);
    averaging_method -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.averaging_method);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    fixing_dates -> PyResult<Vec<Bound<'py, PyAny>>> = crate::bindings::date_utils::dates_to_pylist(py, &s.inner.fixing_dates);
    past_fixings -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = crate::bindings::date_utils::dated_values_to_py(py, &s.inner.past_fixings);
});
