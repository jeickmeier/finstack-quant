//! A basket aggregating the prices of signed constituents.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::exotics::basket::{Basket, BasketBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyBasket("Basket"),
    Basket,
    PyBasketBuilder("BasketBuilder"),
    BasketBuilder,
    module = "finstack_quant.valuations.instruments._basket",
    seed = Basket::builder(),
    instrument_expiry,
    example,
);

crate::bindings::macros::plot_accessor!(
    PyBasket,
    "Basket",
    module = "finstack_quant.valuations.instruments._basket"
);

py_getters!(PyBasket("Basket", module = "finstack_quant.valuations.instruments._basket") |s| {
    reporting_currency -> String = s.inner.reporting_currency.to_string();

    unit_count -> f64 = s.inner.unit_count;
});

py_builder_setters!(PyBasketBuilder("BasketBuilder", module = "finstack_quant.valuations.instruments._basket") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    constituents(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "constituents")?;
    } => |b| b.constituents(value);
    expense(value: &Bound<'py, PyAny>) {
        let value = py_to_serde(value.py(), value, "expense")?;
    } => |b| b.expense(value);
    reporting_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.reporting_currency(value);
    unit_count(value: f64) => |b| b.unit_count(value);
    pricing_config(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "pricing_config")?;
    } => |b| b.pricing_config(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyBasket("Basket", module = "finstack_quant.valuations.instruments._basket") |s, py, 'py| {
    constituents -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.constituents);
    expense -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.expense);
    pricing_config -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.pricing_config);
});
