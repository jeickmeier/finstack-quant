//! A listed currency future with quote-currency variation margin.

use super::macros::{py_builder_setters, py_getters, py_py_getters, py_typed_instrument};
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fx::fx_future::{FxFuture, FxFutureBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;
use super::listed::PyListedFutureTerms;

py_typed_instrument!(
    PyFxFuture("FxFuture"),
    FxFuture,
    PyFxFutureBuilder("FxFutureBuilder"),
    FxFutureBuilder,
    module = "finstack_quant.valuations.instruments._fx_future",
    seed = FxFuture::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyFxFuture("FxFuture", module = "finstack_quant.valuations.instruments._fx_future") |s| {
    terms -> PyListedFutureTerms = PyListedFutureTerms {
        inner: s.inner.terms.clone(),
    };

    base_currency -> String = s.inner.base_currency.to_string();

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    quoted_spot -> Option<f64> = s.inner.quoted_spot;

    mark_source -> PyResult<String> = crate::bindings::extract::label(&s.inner.mark_source);

    settlement_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.settlement_type);

    applied_clearing_price -> Option<f64> = s.inner.applied_clearing_price;

    variation_margin_status -> PyResult<Option<String>> = s.inner.variation_margin_status.as_ref().map(crate::bindings::extract::label).transpose();

    delivery_payment_status -> PyResult<Option<String>> = s.inner.delivery_payment_status.as_ref().map(crate::bindings::extract::label).transpose();
});

py_builder_setters!(PyFxFutureBuilder("FxFutureBuilder", module = "finstack_quant.valuations.instruments._fx_future") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    terms(value: &PyListedFutureTerms) {
        let value = value.inner.clone();
    } => |b| b.terms(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    domestic_discount_curve_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.domestic_discount_curve_id(value);
    foreign_discount_curve_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.foreign_discount_curve_id(value);
    quoted_spot(value: Option<f64>) => |b| b.quoted_spot_opt(value);
    mark_source(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "mark_source")?;
    } => |b| b.mark_source(value);
    spot_basis(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::json_bridge::py_to_serde(value.py(), value, "spot_basis")?;
    } => |b| b.spot_basis(value);
    settlement_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "settlement_type")?;
    } => |b| b.settlement_type(value);
    applied_clearing_price(value: Option<f64>) => |b| b.applied_clearing_price_opt(value);
    variation_margin_payment_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.variation_margin_payment_date_opt(value);
    variation_margin_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "variation_margin_status"))
            .transpose()?;
    } => |b| b.variation_margin_status_opt(value);
    delivery_payment_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "delivery_payment_status"))
            .transpose()?;
    } => |b| b.delivery_payment_status_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyFxFuture("FxFuture", module = "finstack_quant.valuations.instruments._fx_future") |s, py, 'py| {
    spot_basis -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.spot_basis);
    variation_margin_payment_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.variation_margin_payment_date);
});
