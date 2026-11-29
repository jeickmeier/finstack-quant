//! An agency collateralized mortgage obligation priced through its waterfall.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::{DealId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::cmo::{AgencyCmo, AgencyCmoBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyAgencyCmo("AgencyCmo"),
    AgencyCmo,
    PyAgencyCmoBuilder("AgencyCmoBuilder"),
    AgencyCmoBuilder,
    AgencyCmo,
    module = "finstack_quant.valuations.instruments._agency_cmo",
    seed = AgencyCmo::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyAgencyCmo {
    #[doc = pydoc!("finstack_quant.valuations.instruments._agency_cmo", "AgencyCmo.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        AgencyCmo::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyAgencyCmo("AgencyCmo", module = "finstack_quant.valuations.instruments._agency_cmo") |s| {
    deal_name -> String = s.inner.deal_name.to_string();

    reference_tranche_id -> String = s.inner.reference_tranche_id.to_string();

    collateral_wac -> Option<f64> = s.inner.collateral_wac;

    collateral_wam_months -> Option<u32> = s.inner.collateral_wam_months;

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
});

py_builder_setters!(PyAgencyCmoBuilder("AgencyCmoBuilder", module = "finstack_quant.valuations.instruments._agency_cmo") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    deal_name(value: &str) {
        let value = DealId::new(value);
    } => |b| b.deal_name(value);
    agency(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "agency")?;
    } => |b| b.agency(value);
    issue_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.issue_date(value);
    waterfall(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "waterfall")?;
    } => |b| b.waterfall(value);
    reference_tranche_id(value: &str) {
        let value = value.into();
    } => |b| b.reference_tranche_id(value);
    collateral(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "collateral")?;
    } => |b| b.collateral_opt(value);
    collateral_wac(value: Option<f64>) => |b| b.collateral_wac_opt(value);
    collateral_wam_months(value: Option<u32>) => |b| b.collateral_wam_months_opt(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyAgencyCmo("AgencyCmo", module = "finstack_quant.valuations.instruments._agency_cmo") |s, py, 'py| {
    agency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.agency);
    issue_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.issue_date);
    waterfall -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.waterfall);
    collateral -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.collateral);
});
