//! A listed future on a commodity and an exchange settlement price.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::json_bridge::py_to_serde;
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
    module = "finstack_quant.valuations.instruments._commodity_future",
    seed = CommodityFuture::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyCommodityFuture("CommodityFuture", module = "finstack_quant.valuations.instruments._commodity_future") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.to_string();

    terms -> super::listed::PyListedFutureTerms = super::listed::PyListedFutureTerms { inner: s.inner.terms.clone(), };

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    mark_basis -> PyResult<String> = crate::bindings::extract::label(&s.inner.mark_basis);

    discount_curve_id -> Option<String> = s.inner.discount_curve_id.as_ref().map(ToString::to_string);

    variation_margin_status -> PyResult<Option<String>> = s.inner.variation_margin_status.as_ref().map(crate::bindings::extract::label).transpose();

    delivery_fulfilled -> bool = s.inner.delivery_fulfilled;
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
    mark_basis(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "mark_basis")?;
    } => |b| b.mark_basis(value);
    discount_curve_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.discount_curve_id_opt(value);
    variation_margin_status(value: Option<&str>) {
        let value = value
            .map(|s| crate::bindings::extract::parse_label(s, "variation_margin_status"))
            .transpose()?;
    } => |b| b.variation_margin_status_opt(value);
    delivery_fulfilled(value: bool) => |b| b.delivery_fulfilled(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCommodityFuture("CommodityFuture", module = "finstack_quant.valuations.instruments._commodity_future") |s, py, 'py| {
    fixing -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.fixing);
});
