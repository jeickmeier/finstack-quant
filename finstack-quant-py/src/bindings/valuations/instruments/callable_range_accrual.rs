//! A range accrual with explicit issuer call rights.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_typed_instrument};
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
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
    CallableRangeAccrual,
    module = "finstack_quant.valuations.instruments._callable_range_accrual",
    seed = CallableRangeAccrual::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyCallableRangeAccrual {
    #[doc = pydoc!("finstack_quant.valuations.instruments._callable_range_accrual", "CallableRangeAccrual.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        CallableRangeAccrual::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_builder_setters!(PyCallableRangeAccrualBuilder("CallableRangeAccrualBuilder", module = "finstack_quant.valuations.instruments._callable_range_accrual") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    range_accrual(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "range_accrual")?;
    } => |b| b.range_accrual(value);
    call_provision(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "call_provision")?;
    } => |b| b.call_provision(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCallableRangeAccrual("CallableRangeAccrual", module = "finstack_quant.valuations.instruments._callable_range_accrual") |s, py, 'py| {
    range_accrual -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.range_accrual);
    call_provision -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.call_provision);
});
