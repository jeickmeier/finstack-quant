//! A range accrual paying coupons weighted by eligible observations.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_typed_instrument};
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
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
    RangeAccrual,
    module = "finstack_quant.valuations.instruments._range_accrual",
    seed = RangeAccrual::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyRangeAccrual {
    #[doc = pydoc!("finstack_quant.valuations.instruments._range_accrual", "RangeAccrual.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        RangeAccrual::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_builder_setters!(PyRangeAccrualBuilder("RangeAccrualBuilder", module = "finstack_quant.valuations.instruments._range_accrual") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    terms(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "terms")?;
    } => |b| b.terms(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyRangeAccrual("RangeAccrual", module = "finstack_quant.valuations.instruments._range_accrual") |s, py, 'py| {
    terms -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.terms);
});
