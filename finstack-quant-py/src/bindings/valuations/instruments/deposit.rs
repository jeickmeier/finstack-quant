//! Typed bindings for money-market deposits.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::{PyDayCount, extract_day_count};
use crate::bindings::core::money::{PyMoney, decimal_from_py, decimal_to_py};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};
use finstack_quant_valuations::instruments::rates::deposit::{Deposit, DepositBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyDeposit("Deposit"),
    Deposit,
    PyDepositBuilder("DepositBuilder"),
    DepositBuilder,
    Deposit,
    module = "finstack_quant.valuations.instruments._deposit",
    seed = Deposit::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyDeposit {
    #[doc = pydoc!("finstack_quant.valuations.instruments._deposit", "Deposit.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        Deposit::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyDeposit("Deposit", module = "finstack_quant.valuations.instruments._deposit") |s| {
    business_day_convention -> PyResult<String> = label(&s.inner.business_day_convention);

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);
    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
});

py_builder_setters!(PyDepositBuilder("DepositBuilder", module = "finstack_quant.valuations.instruments._deposit") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    start_date(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.start_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = py_to_date(value)?;
    } => |b| b.maturity(value);
    fixed_rate(value: &Bound<'_, PyAny>) {
        let value = decimal_from_py(value)?;
    } => |b| b.fixed_rate(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    discount_curve_id(value: &str) {
        let value = CurveId::new(value);
    } => |b| b.discount_curve_id(value);
    business_day_convention(value: &str) {
        let value = parse_label(value, "business_day_convention")?;
    } => |b| b.business_day_convention(value);
    calendar_id(value: &str) {
        let value = CalendarId::new(value);
    } => |b| b.calendar_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyDeposit("Deposit", module = "finstack_quant.valuations.instruments._deposit") |s, py, 'py| {
    start_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    fixed_rate -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .fixed_rate
            .map(|rate| decimal_to_py(py, rate))
            .transpose()
    };
});
