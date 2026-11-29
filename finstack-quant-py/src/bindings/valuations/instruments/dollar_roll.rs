//! A paired purchase and sale of agency TBA contracts on distinct value dates.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fixed_income::dollar_roll::{
    DollarRoll, DollarRollBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyDollarRoll("DollarRoll"),
    DollarRoll,
    PyDollarRollBuilder("DollarRollBuilder"),
    DollarRollBuilder,
    DollarRoll,
    module = "finstack_quant.valuations.instruments._dollar_roll",
    seed = DollarRoll::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyDollarRoll {
    #[doc = pydoc!("finstack_quant.valuations.instruments._dollar_roll", "DollarRoll.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        DollarRoll::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyDollarRoll("DollarRoll", module = "finstack_quant.valuations.instruments._dollar_roll") |s| {
    coupon -> f64 = s.inner.coupon;
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    front_settlement_year -> i32 = s.inner.front_settlement_year;
    front_settlement_month -> u8 = s.inner.front_settlement_month;
    back_settlement_year -> i32 = s.inner.back_settlement_year;
    back_settlement_month -> u8 = s.inner.back_settlement_month;
    front_price -> f64 = s.inner.front_price;
    back_price -> f64 = s.inner.back_price;
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
    repo_curve_id -> Option<String> = s.inner.repo_curve_id.as_ref().map(ToString::to_string);
});

py_builder_setters!(PyDollarRollBuilder("DollarRollBuilder", module = "finstack_quant.valuations.instruments._dollar_roll") |slf| {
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
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    front_settlement_year(value: i32) => |b| b.front_settlement_year(value);
    front_settlement_month(value: u8) => |b| b.front_settlement_month(value);
    back_settlement_year(value: i32) => |b| b.back_settlement_year(value);
    back_settlement_month(value: u8) => |b| b.back_settlement_month(value);
    settlement_class(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "settlement_class")?;
    } => |b| b.settlement_class(value);
    front_settlement_date(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.front_settlement_date_opt(value);
    back_settlement_date(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.back_settlement_date_opt(value);
    front_price(value: f64) => |b| b.front_price(value);
    back_price(value: f64) => |b| b.back_price(value);
    trade_date(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.trade_date_opt(value);
    prepayment_spec(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "prepayment_spec")?;
    } => |b| b.prepayment_spec_opt(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    repo_curve_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.repo_curve_id_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyDollarRoll("DollarRoll", module = "finstack_quant.valuations.instruments._dollar_roll") |s, py, 'py| {
    agency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.agency);
    term -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.term);
    settlement_class -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.settlement_class);
    front_settlement_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .front_settlement_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
    back_settlement_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .back_settlement_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
    trade_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .trade_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
    prepayment_spec -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.prepayment_spec);
});
