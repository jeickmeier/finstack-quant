//! A non-deliverable FX forward with an explicit fixing regime.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::ndf::{Ndf, NdfBuilder, NdfTradeDateParams};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyNdf("Ndf"),
    Ndf,
    PyNdfBuilder("NdfBuilder"),
    NdfBuilder,
    module = "finstack_quant.valuations.instruments._ndf",
    seed = Ndf::builder(),
    instrument_expiry,
    example,
);

#[pymethods]
impl PyNdf {
    #[doc = pydoc!("finstack_quant.valuations.instruments._ndf", "Ndf.from_trade_date")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn from_trade_date(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params: NdfTradeDateParams = py_to_serde(params.py(), params, "NdfTradeDateParams")?;
        Ndf::from_trade_date(params)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_getters!(PyNdf("Ndf", module = "finstack_quant.valuations.instruments._ndf") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    settlement_currency -> String = s.inner.settlement_currency.to_string();

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    contract_rate -> f64 = s.inner.contract_rate;

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> Option<String> = s
        .inner
        .foreign_discount_curve_id
        .as_ref()
        .map(ToString::to_string);

    observed_fixing -> Option<f64> = s.inner.observed_fixing;

    quoted_spot -> Option<f64> = s.inner.quoted_spot;

    quoted_forward -> Option<f64> = s.inner.quoted_forward;

    base_calendar_id -> Option<String> = s
        .inner
        .base_calendar_id
        .as_ref()
        .map(ToString::to_string);

    settlement_calendar_id -> Option<String> = s
        .inner
        .settlement_calendar_id
        .as_ref()
        .map(ToString::to_string);

    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();
});

py_builder_setters!(PyNdfBuilder("NdfBuilder", module = "finstack_quant.valuations.instruments._ndf") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    settlement_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.settlement_currency(value);
    fixing_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.fixing_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.maturity(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    contract_rate(value: f64) => |b| b.contract_rate(value);
    spot_basis(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "spot_basis")?;
    } => |b| b.spot_basis(value);
    benchmark_value_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.benchmark_value_date_opt(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    domestic_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.domestic_discount_curve_id(value);
    quote_convention(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "quote_convention")?;
    } => |b| b.quote_convention(value);
    foreign_discount_curve_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.foreign_discount_curve_id_opt(value);
    observed_fixing(value: Option<f64>) => |b| b.observed_fixing_opt(value);
    fixing_source(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "fixing_source")?;
    } => |b| b.fixing_source_opt(value);
    quoted_spot(value: Option<f64>) => |b| b.quoted_spot_opt(value);
    quoted_forward(value: Option<f64>) => |b| b.quoted_forward_opt(value);
    base_calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.base_calendar_id_opt(value);
    settlement_calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.settlement_calendar_id_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyNdf("Ndf", module = "finstack_quant.valuations.instruments._ndf") |s, py, 'py| {
    fixing_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.fixing_date);
    maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.maturity);
    quote_convention -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.quote_convention);
    fixing_source -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.fixing_source);
    spot_basis -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.spot_basis);
    benchmark_value_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.benchmark_value_date);
});
