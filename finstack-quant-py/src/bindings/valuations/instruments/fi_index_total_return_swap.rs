//! A swap exchanging fixed-income index total return for contractual financing.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fixed_income::fi_trs::{
    FiIndexTotalReturnSwap, FiIndexTotalReturnSwapBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyFiIndexTotalReturnSwap("FiIndexTotalReturnSwap"),
    FiIndexTotalReturnSwap,
    PyFiIndexTotalReturnSwapBuilder("FiIndexTotalReturnSwapBuilder"),
    FiIndexTotalReturnSwapBuilder,
    FiIndexTotalReturnSwap,
    module = "finstack_quant.valuations.instruments._fi_index_total_return_swap",
    seed = FiIndexTotalReturnSwap::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyFiIndexTotalReturnSwap {
    #[doc = pydoc!("finstack_quant.valuations.instruments._fi_index_total_return_swap", "FiIndexTotalReturnSwap.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        FiIndexTotalReturnSwap::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyFiIndexTotalReturnSwap("FiIndexTotalReturnSwap", module = "finstack_quant.valuations.instruments._fi_index_total_return_swap") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    initial_level -> Option<f64> = s.inner.initial_level;
    fixing_series_id -> Option<String> = s.inner.fixing_series_id.as_ref().map(ToString::to_string);
});

py_builder_setters!(PyFiIndexTotalReturnSwapBuilder("FiIndexTotalReturnSwapBuilder", module = "finstack_quant.valuations.instruments._fi_index_total_return_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    underlying(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "underlying")?;
    } => |b| b.underlying(value);
    financing_leg(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "financing_leg")?;
    } => |b| b.financing_leg(value);
    schedule(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "schedule")?;
    } => |b| b.schedule(value);
    side(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "side")?;
    } => |b| b.side(value);
    initial_level(value: Option<f64>) => |b| b.initial_level_opt(value);
    fixing_series_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.fixing_series_id_opt(value);
    margin_spec(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "margin_spec")?;
    } => |b| b.margin_spec_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyFiIndexTotalReturnSwap("FiIndexTotalReturnSwap", module = "finstack_quant.valuations.instruments._fi_index_total_return_swap") |s, py, 'py| {
    underlying -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.underlying);
    financing_leg -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.financing_leg);
    schedule -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.schedule);
    side -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.side);
    margin_spec -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.margin_spec);
});
