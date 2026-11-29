//! A cash or asset payout contingent on the FX strike.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::fx_digital_option::{
    FxDigitalOption, FxDigitalOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyFxDigitalOption("FxDigitalOption"),
    FxDigitalOption,
    PyFxDigitalOptionBuilder("FxDigitalOptionBuilder"),
    FxDigitalOptionBuilder,
    FxDigitalOption,
    module = "finstack_quant.valuations.instruments._fx_digital_option",
    seed = FxDigitalOption::builder(),
);

#[pymethods]
impl PyFxDigitalOption {
    #[doc = pydoc!("finstack_quant.valuations.instruments._fx_digital_option", "FxDigitalOption.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        FxDigitalOption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyFxDigitalOption("FxDigitalOption", module = "finstack_quant.valuations.instruments._fx_digital_option") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    strike -> f64 = s.inner.strike;

    payout_amount -> PyMoney = PyMoney::from_inner(s.inner.payout_amount);

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();
});

py_builder_setters!(PyFxDigitalOptionBuilder("FxDigitalOptionBuilder", module = "finstack_quant.valuations.instruments._fx_digital_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    quote_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(value);
    strike(value: f64) => |b| b.strike(value);
    option_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "option_type")?;
    } => |b| b.option_type(value);
    payout_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "payout_type")?;
    } => |b| b.payout_type(value);
    payout_amount(value: &PyMoney) {
        let value = value.inner;
    } => |b| b.payout_amount(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    domestic_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.domestic_discount_curve_id(value);
    foreign_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.foreign_discount_curve_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyFxDigitalOption("FxDigitalOption", module = "finstack_quant.valuations.instruments._fx_digital_option") |s, py, 'py| {
    option_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.option_type);
    payout_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.payout_type);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
});
