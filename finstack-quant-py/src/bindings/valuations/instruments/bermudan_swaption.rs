//! An option to enter a swap on any admissible exercise date.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::rates::swaption::{
    BermudanSwaption, BermudanSwaptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyBermudanSwaption("BermudanSwaption"),
    BermudanSwaption,
    PyBermudanSwaptionBuilder("BermudanSwaptionBuilder"),
    BermudanSwaptionBuilder,
    BermudanSwaption,
    module = "finstack_quant.valuations.instruments._bermudan_swaption",
    seed = BermudanSwaption::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyBermudanSwaption {
    #[doc = pydoc!("finstack_quant.valuations.instruments._bermudan_swaption", "BermudanSwaption.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        BermudanSwaption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyBermudanSwaption("BermudanSwaption", module = "finstack_quant.valuations.instruments._bermudan_swaption") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    vol_surface_id -> String = s.inner.vol_surface_id.to_string();
    underlying_fixed_leg -> super::legs::PyFixedLegSpec = super::legs::PyFixedLegSpec::from_inner(s.inner.underlying_fixed_leg.clone());
    underlying_float_leg -> super::legs::PyFloatLegSpec = super::legs::PyFloatLegSpec::from_inner(s.inner.underlying_float_leg.clone());
});

py_builder_setters!(PyBermudanSwaptionBuilder("BermudanSwaptionBuilder", module = "finstack_quant.valuations.instruments._bermudan_swaption") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    option_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "option_type")?;
    } => |b| b.option_type(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    settlement(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "settlement")?;
    } => |b| b.settlement(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    exercise_schedule(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "exercise_schedule")?;
    } => |b| b.exercise_schedule(value);
    bermudan_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "bermudan_type")?;
    } => |b| b.bermudan_type(value);
    underlying_fixed_leg(value: &super::legs::PyFixedLegSpec) {
        let value = value.inner.clone();
    } => |b| b.underlying_fixed_leg(value);
    underlying_float_leg(value: &super::legs::PyFloatLegSpec) {
        let value = value.inner.clone();
    } => |b| b.underlying_float_leg(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyBermudanSwaption("BermudanSwaption", module = "finstack_quant.valuations.instruments._bermudan_swaption") |s, py, 'py| {
    option_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.option_type);
    settlement -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.settlement);
    exercise_schedule -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.exercise_schedule);
    bermudan_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.bermudan_type);
});
