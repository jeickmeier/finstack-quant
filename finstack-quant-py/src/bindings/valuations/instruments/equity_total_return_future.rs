//! A listed futures contract referencing an equity total-return index.

use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::equity_total_return_future::{
    EquityTotalReturnFuture, EquityTotalReturnFutureBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyEquityTotalReturnFuture("EquityTotalReturnFuture"),
    EquityTotalReturnFuture,
    PyEquityTotalReturnFutureBuilder("EquityTotalReturnFutureBuilder"),
    EquityTotalReturnFutureBuilder,
    EquityTotalReturnFuture,
    module = "finstack_quant.valuations.instruments._equity_total_return_future",
    seed = EquityTotalReturnFuture::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyEquityTotalReturnFuture {
    #[doc = pydoc!("finstack_quant.valuations.instruments._equity_total_return_future", "EquityTotalReturnFuture.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        EquityTotalReturnFuture::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyEquityTotalReturnFuture("EquityTotalReturnFuture", module = "finstack_quant.valuations.instruments._equity_total_return_future") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.to_string();
    terms -> super::listed::PyListedFutureTerms = super::listed::PyListedFutureTerms {
            inner: s.inner.terms.clone(),
        };
    spot_id -> String = s.inner.spot_id.to_string();
    accrued_distributions_id -> String = s.inner.accrued_distributions_id.to_string();
    accrued_funding_id -> String = s.inner.accrued_funding_id.to_string();
    spread_bp_id -> String = s.inner.spread_bp_id.to_string();
    spread_day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.spread_day_count);
});

py_builder_setters!(PyEquityTotalReturnFutureBuilder("EquityTotalReturnFutureBuilder", module = "finstack_quant.valuations.instruments._equity_total_return_future") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying_ticker(value: &str) {
        let value = value.into();
    } => |b| b.underlying_ticker(value);
    terms(value: &super::listed::PyListedFutureTerms) {
        let value = value.inner.clone();
    } => |b| b.terms(value);
    spot_id(value: &str) {
        let value = value.into();
    } => |b| b.spot_id(value);
    accrued_distributions_id(value: &str) {
        let value = value.into();
    } => |b| b.accrued_distributions_id(value);
    accrued_funding_id(value: &str) {
        let value = value.into();
    } => |b| b.accrued_funding_id(value);
    spread_bp_id(value: &str) {
        let value = value.into();
    } => |b| b.spread_bp_id(value);
    spread_day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.spread_day_count(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});
