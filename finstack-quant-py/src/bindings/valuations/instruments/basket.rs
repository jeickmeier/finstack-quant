//! A basket aggregating the prices of signed constituents.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::exotics::basket::{Basket, BasketBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyBasket("Basket"),
    Basket,
    PyBasketBuilder("BasketBuilder"),
    BasketBuilder,
    Basket,
    module = "finstack_quant.valuations.instruments._basket",
    seed = Basket::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyBasket {
    #[doc = pydoc!("finstack_quant.valuations.instruments._basket", "Basket.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        Basket::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyBasket("Basket", module = "finstack_quant.valuations.instruments._basket") |s| {
    expense_ratio -> f64 = s.inner.expense_ratio;

    reporting_currency -> String = s.inner.reporting_currency.to_string();

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
});

py_builder_setters!(PyBasketBuilder("BasketBuilder", module = "finstack_quant.valuations.instruments._basket") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    constituents(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "constituents")?;
    } => |b| b.constituents(value);
    expense_ratio(value: f64) => |b| b.expense_ratio(value);
    expense(value: &Bound<'py, PyAny>) {
        let value = py_to_serde(value.py(), value, "expense")?;
    } => |b| b.expense(value);
    reporting_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.reporting_currency(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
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
