//! A listed future on a commodity and an exchange settlement price.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::commodity::commodity_future::{
    CommodityFuture, CommodityFutureBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyCommodityFuture("CommodityFuture"),
    CommodityFuture,
    PyCommodityFutureBuilder("CommodityFutureBuilder"),
    CommodityFutureBuilder,
    CommodityFuture,
    module = "finstack_quant.valuations.instruments._commodity_future",
    seed = CommodityFuture::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyCommodityFuture {
    #[doc = pydoc!("finstack_quant.valuations.instruments._commodity_future", "CommodityFuture.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        CommodityFuture::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyCommodityFuture("CommodityFuture", module = "finstack_quant.valuations.instruments._commodity_future") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.to_string();

    terms -> super::listed::PyListedFutureTerms = super::listed::PyListedFutureTerms { inner: s.inner.terms.clone(), };

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();
});

py_builder_setters!(PyCommodityFutureBuilder("CommodityFutureBuilder", module = "finstack_quant.valuations.instruments._commodity_future") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying_ticker(value: &str) {
        let value = value.into();
    } => |b| b.underlying_ticker(value);
    terms(value: &super::listed::PyListedFutureTerms) {
        let value = value.inner.clone();
    } => |b| b.terms(value);
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    fixing(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "fixing")?;
    } => |b| b.fixing(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCommodityFuture("CommodityFuture", module = "finstack_quant.valuations.instruments._commodity_future") |s, py, 'py| {
    fixing -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.fixing);
});
