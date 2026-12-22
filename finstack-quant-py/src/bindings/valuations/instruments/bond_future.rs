//! Typed deliverable bond futures based on the native contract builder.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::date_utils::py_to_date;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::bond_future::{
    BondFuture, BondFutureBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;
use super::PyBond;
use super::listed::PyListedFutureTerms;

py_typed_instrument!(
    PyBondFuture("BondFuture"),
    BondFuture,
    PyBondFutureBuilder("BondFutureBuilder"),
    BondFutureBuilder,
    module = "finstack_quant.valuations.instruments._bond_future",
    seed = BondFuture::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyBondFuture("BondFuture", module = "finstack_quant.valuations.instruments._bond_future") |s| {
    terms -> PyListedFutureTerms = PyListedFutureTerms {
        inner: s.inner.terms.clone(),
    };

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    repo_curve_id -> Option<String> = s.inner.repo_curve_id.as_ref().map(|id| id.to_string());
});

py_builder_setters!(PyBondFutureBuilder("BondFutureBuilder", module = "finstack_quant.valuations.instruments._bond_future") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    terms(value: &PyListedFutureTerms) {
        let value = value.inner.clone();
    } => |b| b.terms(value);
    delivery_start(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.delivery_start(value);
    repo_day_count(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::dates::daycount::extract_day_count(value)?;
    } => |b| b.repo_day_count(value);
    deliverable_basket(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "deliverable_basket")?;
    } => |b| b.deliverable_basket(value);
    discount_curve_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.discount_curve_id(value);
    repo_curve_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.repo_curve_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyBondFuture("BondFuture", module = "finstack_quant.valuations.instruments._bond_future") |s, py, 'py| {
    delivery_start -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.delivery_start);
    repo_day_count -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.repo_day_count);
    deliverable_basket -> PyResult<Vec<Bound<'py, PyAny>>> = s
        .inner
        .deliverable_basket
        .iter()
        .map(|deliverable| {
            let entry = pyo3::types::PyDict::new(py);
            entry.set_item("bond", PyBond { inner: deliverable.bond.clone() })?;
            entry.set_item("conversion_factor", deliverable.conversion_factor)?;
            Ok(entry.into_any())
        })
        .collect();
});
