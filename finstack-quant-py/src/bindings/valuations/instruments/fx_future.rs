//! A listed currency future with quote-currency variation margin.

use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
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
    FxFuture,
    module = "finstack_quant.valuations.instruments._fx_future",
    seed = FxFuture::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyFxFuture {
    #[doc = pydoc!("finstack_quant.valuations.instruments._fx_future", "FxFuture.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        FxFuture::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyFxFuture("FxFuture", module = "finstack_quant.valuations.instruments._fx_future") |s| {
    terms -> PyListedFutureTerms = PyListedFutureTerms {
        inner: s.inner.terms.clone(),
    };

    base_currency -> String = s.inner.base_currency.to_string();

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    quoted_spot -> Option<f64> = s.inner.quoted_spot;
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
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});
