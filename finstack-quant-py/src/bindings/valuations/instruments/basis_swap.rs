//! A basis swap exchanging flows on the specified floating-rate indices.

use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::rates::basis_swap::{BasisSwap, BasisSwapBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyBasisSwap("BasisSwap"),
    BasisSwap,
    PyBasisSwapBuilder("BasisSwapBuilder"),
    BasisSwapBuilder,
    BasisSwap,
    module = "finstack_quant.valuations.instruments._basis_swap",
    seed = BasisSwap::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyBasisSwap {
    #[doc = pydoc!("finstack_quant.valuations.instruments._basis_swap", "BasisSwap.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        BasisSwap::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyBasisSwap("BasisSwap", module = "finstack_quant.valuations.instruments._basis_swap") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    primary_leg -> super::legs::PyFloatLegSpec = super::legs::PyFloatLegSpec::from_inner(s.inner.primary_leg.clone());
    reference_leg -> super::legs::PyFloatLegSpec = super::legs::PyFloatLegSpec::from_inner(s.inner.reference_leg.clone());
    allow_calendar_fallback -> bool = s.inner.allow_calendar_fallback;
    allow_same_curve -> bool = s.inner.allow_same_curve;
});

py_builder_setters!(PyBasisSwapBuilder("BasisSwapBuilder", module = "finstack_quant.valuations.instruments._basis_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    primary_leg(value: &super::legs::PyFloatLegSpec) {
        let value = value.inner.clone();
    } => |b| b.primary_leg(value);
    reference_leg(value: &super::legs::PyFloatLegSpec) {
        let value = value.inner.clone();
    } => |b| b.reference_leg(value);
    allow_calendar_fallback(value: bool) => |b| b.allow_calendar_fallback(value);
    allow_same_curve(value: bool) => |b| b.allow_same_curve(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});
