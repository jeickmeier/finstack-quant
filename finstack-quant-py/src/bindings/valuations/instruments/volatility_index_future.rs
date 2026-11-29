//! A listed future on a forward volatility index level.

use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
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
    VolatilityIndexFuture,
    module = "finstack_quant.valuations.instruments._volatility_index_future",
    seed = VolatilityIndexFuture::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyVolatilityIndexFuture {
    #[doc = pydoc!("finstack_quant.valuations.instruments._volatility_index_future", "VolatilityIndexFuture.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        VolatilityIndexFuture::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyVolatilityIndexFuture("VolatilityIndexFuture", module = "finstack_quant.valuations.instruments._volatility_index_future") |s| {
    terms -> PyListedFutureTerms = PyListedFutureTerms {
        inner: s.inner.terms.clone(),
    };

    vol_index_curve_id -> String = s.inner.vol_index_curve_id.to_string();
});

py_builder_setters!(PyVolatilityIndexFutureBuilder("VolatilityIndexFutureBuilder", module = "finstack_quant.valuations.instruments._volatility_index_future") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    terms(value: &PyListedFutureTerms) {
        let value = value.inner.clone();
    } => |b| b.terms(value);
    vol_index_curve_id(value: &str) => |b| b.vol_index_curve_id(value.into());
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});
