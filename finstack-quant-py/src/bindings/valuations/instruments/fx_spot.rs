//! A spot FX receipt with optional domestic discounting.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fx::fx_spot::{FxSpot, FxSpotBuilder};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyFxSpot("FxSpot"),
    FxSpot,
    PyFxSpotBuilder("FxSpotBuilder"),
    FxSpotBuilder,
    module = "finstack_quant.valuations.instruments._fx_spot",
    seed = FxSpot::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyFxSpot("FxSpot", module = "finstack_quant.valuations.instruments._fx_spot") |s| {
    base_currency -> String = s.inner.base_currency.to_string();

    quote_currency -> String = s.inner.quote_currency.to_string();

    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    contract_rate -> f64 = s.inner.contract_rate;

    quote_amount -> Option<PyMoney> = s.inner.quote_amount.map(PyMoney::from_inner);

    quoted_spot -> Option<f64> = s.inner.quoted_spot;

    domestic_discount_curve_id -> Option<String> = s
        .inner
        .domestic_discount_curve_id
        .as_ref()
        .map(ToString::to_string);

    foreign_discount_curve_id -> Option<String> = s
        .inner
        .foreign_discount_curve_id
        .as_ref()
        .map(ToString::to_string);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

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
});

py_builder_setters!(PyFxSpotBuilder("FxSpotBuilder", module = "finstack_quant.valuations.instruments._fx_spot") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    base_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.base_currency(value);
    quote_currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.quote_currency(value);
    settlement_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.settlement_date(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    contract_rate(value: f64) => |b| b.contract_rate(value);
    quote_amount(value: Option<&PyMoney>) {
        let value = value.map(|money| money.inner);
    } => |b| b.quote_amount_opt(value);
    spot_basis(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::json_bridge::py_to_serde(value.py(), value, "spot_basis")?;
    } => |b| b.spot_basis(value);
    quoted_spot(value: Option<f64>) => |b| b.quoted_spot_opt(value);
    domestic_discount_curve_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.domestic_discount_curve_id_opt(value);
    foreign_discount_curve_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.foreign_discount_curve_id_opt(value);
    payment_status(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "payment_status")?,
            None => None,
        };
    } => |b| b.payment_status_opt(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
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

py_py_getters!(PyFxSpot("FxSpot", module = "finstack_quant.valuations.instruments._fx_spot") |s, py, 'py| {
    settlement_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.settlement_date);
    spot_basis -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.spot_basis);
    payment_status -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.payment_status.as_ref());
});
