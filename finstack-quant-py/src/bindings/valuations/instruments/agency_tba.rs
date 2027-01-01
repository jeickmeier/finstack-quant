//! A forward purchase or sale of agency mortgage collateral under TBA terms.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fixed_income::tba::{AgencyTba, AgencyTbaBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyAgencyTba("AgencyTba"),
    AgencyTba,
    PyAgencyTbaBuilder("AgencyTbaBuilder"),
    AgencyTbaBuilder,
    module = "finstack_quant.valuations.instruments._agency_tba",
    seed = AgencyTba::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyAgencyTba("AgencyTba", module = "finstack_quant.valuations.instruments._agency_tba") |s| {
    coupon -> f64 = s.inner.coupon;
    settlement_year -> i32 = s.inner.settlement_year;
    settlement_month -> u8 = s.inner.settlement_month;
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    trade_price -> f64 = s.inner.trade_price;
    pool_factor -> Option<f64> = s.inner.pool_factor;
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
});

py_builder_setters!(PyAgencyTbaBuilder("AgencyTbaBuilder", module = "finstack_quant.valuations.instruments._agency_tba") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    agency(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "agency")?;
    } => |b| b.agency(value);
    coupon(value: f64) => |b| b.coupon(value);
    term(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "term")?;
    } => |b| b.term(value);
    settlement_year(value: i32) => |b| b.settlement_year(value);
    settlement_month(value: u8) => |b| b.settlement_month(value);
    settlement_class(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "settlement_class")?;
    } => |b| b.settlement_class(value);
    settlement_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.settlement_date_opt(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    trade_price(value: f64) => |b| b.trade_price(value);
    trade_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.trade_date_opt(value);
    pool_factor(value: Option<f64>) => |b| b.pool_factor_opt(value);
    assumed_pool(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "assumed_pool")?;
    } => |b| b.assumed_pool_opt(value);
    generic_assumptions(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "generic_assumptions")?,
            None => None,
        };
    } => |b| b.generic_assumptions_opt(value);
    delivery_allocation(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "delivery_allocation")?,
            None => None,
        };
    } => |b| b.delivery_allocation_opt(value);
    delivery_state(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "delivery_state")?;
    } => |b| b.delivery_state(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyAgencyTba("AgencyTba", module = "finstack_quant.valuations.instruments._agency_tba") |s, py, 'py| {
    agency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.agency);
    term -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.term);
    settlement_class -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.settlement_class);
    settlement_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::date_utils::opt_date_to_py(py, s.inner
            .settlement_date)
    };
    trade_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::date_utils::opt_date_to_py(py, s.inner
            .trade_date)
    };
    assumed_pool -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.assumed_pool);
    generic_assumptions -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.generic_assumptions.as_ref());
    delivery_allocation -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.delivery_allocation.as_ref());
    delivery_state -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.delivery_state);
});

#[pymethods]
impl PyAgencyTba {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._agency_tba", "AgencyTba.physical_exchange")]
    #[pyo3(text_signature = "($self, side)")]
    fn physical_exchange<'py>(&self, py: Python<'py>, side: &str) -> PyResult<Bound<'py, PyAny>> {
        let side: finstack_quant_valuations::instruments::fixed_income::tba::PhysicalExchangeSide =
            crate::bindings::extract::parse_label(side, "side")?;
        let report = self
            .inner
            .physical_exchange(side)
            .map_err(crate::errors::core_to_py)?;
        crate::bindings::json_bridge::serde_to_py(py, &report)
    }
}
