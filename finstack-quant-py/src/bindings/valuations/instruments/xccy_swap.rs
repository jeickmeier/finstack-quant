//! A cross-currency swap exchanging flows in two currencies.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::rates::xccy_swap::{XccySwap, XccySwapBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyXccySwap("XccySwap"),
    XccySwap,
    PyXccySwapBuilder("XccySwapBuilder"),
    XccySwapBuilder,
    XccySwap,
    module = "finstack_quant.valuations.instruments._xccy_swap",
    seed = XccySwap::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyXccySwap {
    #[doc = pydoc!("finstack_quant.valuations.instruments._xccy_swap", "XccySwap.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        XccySwap::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyXccySwap("XccySwap", module = "finstack_quant.valuations.instruments._xccy_swap") |s| {
    reporting_currency -> String = s.inner.reporting_currency.to_string();
    allow_calendar_fallback -> bool = s.inner.allow_calendar_fallback;
});

py_builder_setters!(PyXccySwapBuilder("XccySwapBuilder", module = "finstack_quant.valuations.instruments._xccy_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    leg1(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "leg1")?;
    } => |b| b.leg1(value);
    leg2(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "leg2")?;
    } => |b| b.leg2(value);
    notional_exchange(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "notional_exchange")?;
    } => |b| b.notional_exchange(value);
    reporting_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.reporting_currency(value);
    allow_calendar_fallback(value: bool) => |b| b.allow_calendar_fallback(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyXccySwap("XccySwap", module = "finstack_quant.valuations.instruments._xccy_swap") |s, py, 'py| {
    leg1 -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.leg1);
    leg2 -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.leg2);
    notional_exchange -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.notional_exchange);
});
