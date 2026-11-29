//! A forward purchase or sale of agency mortgage collateral under TBA terms.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fixed_income::tba::{AgencyTba, AgencyTbaBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyAgencyTba("AgencyTba"),
    AgencyTba,
    PyAgencyTbaBuilder("AgencyTbaBuilder"),
    AgencyTbaBuilder,
    AgencyTba,
    module = "finstack_quant.valuations.instruments._agency_tba",
    seed = AgencyTba::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyAgencyTba {
    #[doc = pydoc!("finstack_quant.valuations.instruments._agency_tba", "AgencyTba.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        AgencyTba::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyAgencyTba("AgencyTba", module = "finstack_quant.valuations.instruments._agency_tba") |s| {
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
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.settlement_date_opt(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    trade_price(value: f64) => |b| b.trade_price(value);
    trade_date(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.trade_date_opt(value);
    pool_factor(value: Option<f64>) => |b| b.pool_factor_opt(value);
    assumed_pool(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "assumed_pool")?;
    } => |b| b.assumed_pool_opt(value);
    prepayment_spec(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "prepayment_spec")?;
    } => |b| b.prepayment_spec_opt(value);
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
        s.inner
            .settlement_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
    trade_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .trade_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
    assumed_pool -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.assumed_pool);
    prepayment_spec -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.prepayment_spec);
});
