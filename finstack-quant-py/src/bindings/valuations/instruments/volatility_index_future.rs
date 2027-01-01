//! A listed future on a forward volatility index level.

use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::vol_index_future::{
    VolatilityIndexFuture, VolatilityIndexFutureBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;
use super::listed::PyListedFutureTerms;

py_typed_instrument!(
    PyVolatilityIndexFuture("VolatilityIndexFuture"),
    VolatilityIndexFuture,
    PyVolatilityIndexFutureBuilder("VolatilityIndexFutureBuilder"),
    VolatilityIndexFutureBuilder,
    module = "finstack_quant.valuations.instruments._volatility_index_future",
    seed = VolatilityIndexFuture::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyVolatilityIndexFuture("VolatilityIndexFuture", module = "finstack_quant.valuations.instruments._volatility_index_future") |s| {
    terms -> PyListedFutureTerms = PyListedFutureTerms {
        inner: s.inner.terms.clone(),
    };

    vol_index_curve_id -> String = s.inner.vol_index_curve_id.to_string();

    discount_curve_id -> Option<String> = s.inner.discount_curve_id.as_ref().map(ToString::to_string);
});

py_builder_setters!(PyVolatilityIndexFutureBuilder("VolatilityIndexFutureBuilder", module = "finstack_quant.valuations.instruments._volatility_index_future") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    terms(value: &PyListedFutureTerms) {
        let value = value.inner.clone();
    } => |b| b.terms(value);
    vol_index_curve_id(value: &str) => |b| b.vol_index_curve_id(value.into());
    payment_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.payment_date_opt(value);
    discount_curve_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.discount_curve_id_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

crate::bindings::valuations::instruments::macros::py_py_getters!(PyVolatilityIndexFuture("VolatilityIndexFuture", module = "finstack_quant.valuations.instruments._volatility_index_future") |s, py, 'py| {
    payment_date -> PyResult<Option<Bound<'py, PyAny>>> = s.inner.payment_date.map(|d| crate::bindings::date_utils::date_to_py(py, d)).transpose();
});
