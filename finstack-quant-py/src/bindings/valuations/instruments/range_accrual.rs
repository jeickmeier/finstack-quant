//! A range accrual paying coupons weighted by eligible observations.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::exotics::range_accrual::{
    RangeAccrual, RangeAccrualBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyRangeAccrual("RangeAccrual"),
    RangeAccrual,
    PyRangeAccrualBuilder("RangeAccrualBuilder"),
    RangeAccrualBuilder,
    module = "finstack_quant.valuations.instruments._range_accrual",
    seed = RangeAccrual::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyRangeAccrual("RangeAccrual", module = "finstack_quant.valuations.instruments._range_accrual") |s| {
    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);
    static_replication_bandwidth -> Option<f64> = s.inner.static_replication_bandwidth;
});

py_builder_setters!(PyRangeAccrualBuilder("RangeAccrualBuilder", module = "finstack_quant.valuations.instruments._range_accrual") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    terms(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "terms")?;
    } => |b| b.terms(value);
    static_replication_bandwidth(value: Option<f64>) => |b| b.static_replication_bandwidth_opt(value);
    observation_authority(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "observation_authority")?,
            None => None,
        };
    } => |b| b.observation_authority_opt(value);
    payment_status(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::json_bridge::py_to_serde(value.py(), value, "payment_status")?;
    } => |b| b.payment_status_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyRangeAccrual("RangeAccrual", module = "finstack_quant.valuations.instruments._range_accrual") |s, py, 'py| {
    observation_authority -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.observation_authority.as_ref());
    payment_status -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.payment_status);
    terms -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.terms);
});
