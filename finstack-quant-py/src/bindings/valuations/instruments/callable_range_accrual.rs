//! A range accrual with explicit issuer call rights.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::exotics::callable_range_accrual::{
    CallableRangeAccrual, CallableRangeAccrualBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyCallableRangeAccrual("CallableRangeAccrual"),
    CallableRangeAccrual,
    PyCallableRangeAccrualBuilder("CallableRangeAccrualBuilder"),
    CallableRangeAccrualBuilder,
    module = "finstack_quant.valuations.instruments._callable_range_accrual",
    seed = CallableRangeAccrual::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyCallableRangeAccrual("CallableRangeAccrual", module = "finstack_quant.valuations.instruments._callable_range_accrual") |s| {
    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);
    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();
});

py_builder_setters!(PyCallableRangeAccrualBuilder("CallableRangeAccrualBuilder", module = "finstack_quant.valuations.instruments._callable_range_accrual") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    range_accrual(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "range_accrual")?;
    } => |b| b.range_accrual(value);
    call_provision(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "call_provision")?;
    } => |b| b.call_provision(value);
    call_state(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "call_state")?,
            None => None,
        };
    } => |b| b.call_state_opt(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|s| crate::bindings::extract::parse_label(s, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCallableRangeAccrual("CallableRangeAccrual", module = "finstack_quant.valuations.instruments._callable_range_accrual") |s, py, 'py| {
    range_accrual -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.range_accrual);
    call_provision -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.call_provision);
    call_state -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.call_state.as_ref());
});
