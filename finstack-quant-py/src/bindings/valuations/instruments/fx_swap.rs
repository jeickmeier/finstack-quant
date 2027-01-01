//! A matched exchange of two currencies on distinct near and far settlement dates.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::fx_swap::{
    FxSwap, FxSwapBuilder, FxSwapTradeDateParams,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyFxSwap("FxSwap"),
    FxSwap,
    PyFxSwapBuilder("FxSwapBuilder"),
    FxSwapBuilder,
    module = "finstack_quant.valuations.instruments._fx_swap",
    seed = FxSwap::builder(),
    instrument_expiry,
    example,
);

#[pymethods]
impl PyFxSwap {
    #[doc = pydoc!("finstack_quant.valuations.instruments._fx_swap", "FxSwap.from_trade_date")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn from_trade_date(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params: FxSwapTradeDateParams = crate::bindings::json_bridge::py_to_serde(
            params.py(),
            params,
            "FxSwapTradeDateParams",
        )?;
        FxSwap::from_trade_date(params)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_getters!(PyFxSwap("FxSwap", module = "finstack_quant.valuations.instruments._fx_swap") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    domestic_discount_curve_id -> String = s.inner.domestic_discount_curve_id.to_string();

    foreign_discount_curve_id -> String = s.inner.foreign_discount_curve_id.to_string();

    near_rate -> f64 = s.inner.near_rate;

    far_rate -> f64 = s.inner.far_rate;

    near_quote_amount -> Option<PyMoney> = s.inner.near_quote_amount.map(PyMoney::from_inner);

    far_quote_amount -> Option<PyMoney> = s.inner.far_quote_amount.map(PyMoney::from_inner);

    base_calendar_id -> Option<String> = s
        .inner
        .base_calendar_id
        .as_ref()
        .map(ToString::to_string);

    quote_calendar_id -> Option<String> = s
        .inner
        .quote_calendar_id
        .as_ref()
        .map(ToString::to_string);

    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    near_payment_status -> PyResult<Option<String>> = s.inner.near_payment_status.as_ref().map(crate::bindings::extract::label).transpose();

    far_payment_status -> PyResult<Option<String>> = s.inner.far_payment_status.as_ref().map(crate::bindings::extract::label).transpose();
});

py_builder_setters!(PyFxSwapBuilder("FxSwapBuilder", module = "finstack_quant.valuations.instruments._fx_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    quote_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(value);
    near_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.near_date(value);
    far_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.far_date(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    domestic_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.domestic_discount_curve_id(value);
    foreign_discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.foreign_discount_curve_id(value);
    near_rate(value: f64) => |b| b.near_rate(value);
    far_rate(value: f64) => |b| b.far_rate(value);
    near_quote_amount(value: Option<&PyMoney>) {
        let value = value.map(|m| m.inner);
    } => |b| b.near_quote_amount_opt(value);
    far_quote_amount(value: Option<&PyMoney>) {
        let value = value.map(|m| m.inner);
    } => |b| b.far_quote_amount_opt(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    spot_basis(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::json_bridge::py_to_serde(value.py(), value, "spot_basis")?;
    } => |b| b.spot_basis(value);
    near_payment_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "near_payment_status"))
            .transpose()?;
    } => |b| b.near_payment_status_opt(value);
    far_payment_status(value: Option<&str>) {
        let value = value
            .map(|v| crate::bindings::extract::parse_label(v, "far_payment_status"))
            .transpose()?;
    } => |b| b.far_payment_status_opt(value);
    base_calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.base_calendar_id_opt(value);
    quote_calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.quote_calendar_id_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyFxSwap("FxSwap", module = "finstack_quant.valuations.instruments._fx_swap") |s, py, 'py| {
    near_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.near_date);
    far_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.far_date);
    spot_basis -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.spot_basis);
});
