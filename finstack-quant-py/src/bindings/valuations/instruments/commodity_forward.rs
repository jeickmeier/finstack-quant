//! A commodity forward with contractual delivery and settlement.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::commodity::commodity_forward::{
    CommodityForward, CommodityForwardBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;
use crate::bindings::core::dates::calendar::extract_business_day_convention;

py_typed_instrument!(
    PyCommodityForward("CommodityForward"),
    CommodityForward,
    PyCommodityForwardBuilder("CommodityForwardBuilder"),
    CommodityForwardBuilder,
    module = "finstack_quant.valuations.instruments._commodity_forward",
    seed = CommodityForward::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyCommodityForward("CommodityForward", module = "finstack_quant.valuations.instruments._commodity_forward") |s| {
    quantity -> f64 = s.inner.quantity;

    multiplier -> f64 = s.inner.multiplier;

    contract_price -> f64 = s.inner.contract_price;

    delivery_fulfilled -> bool = s.inner.delivery_fulfilled;

    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();

    quoted_forward -> Option<f64> = s.inner.quoted_forward;

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    spot_id -> Option<String> = s.inner.spot_id.as_ref().map(ToString::to_string);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    exchange -> Option<String> = s.inner.exchange.as_ref().map(ToString::to_string);

    contract_month -> Option<String> = s.inner.contract_month.as_ref().map(ToString::to_string);

    settlement_days -> Option<u32> = s.inner.settlement_days;

    settlement_calendar_id -> Option<String> = s.inner .settlement_calendar_id .as_ref() .map(ToString::to_string);

    settlement_business_day_convention -> PyResult<Option<String>> = s.inner .settlement_business_day_convention .as_ref() .map(label) .transpose();
    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    settlement -> PyResult<String> = crate::bindings::extract::label(&s.inner.settlement);

});

py_builder_setters!(PyCommodityForwardBuilder("CommodityForwardBuilder", module = "finstack_quant.valuations.instruments._commodity_forward") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "underlying")?;
    } => |b| b.underlying(value);
    quantity(value: f64) => |b| b.quantity(value);
    multiplier(value: f64) => |b| b.multiplier(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.maturity(value);
    settlement(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "settlement")?;
    } => |b| b.settlement(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    contract_price(value: f64) => |b| b.contract_price(value);
    payment_date_override(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.payment_date_override_opt(value);
    delivery_fulfilled(value: bool) => |b| b.delivery_fulfilled(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|s| crate::bindings::extract::parse_label(s, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    quoted_forward(value: Option<f64>) => |b| b.quoted_forward_opt(value);
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    spot_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.spot_id_opt(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    exchange(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.exchange_opt(value);
    contract_month(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.contract_month_opt(value);
    convention(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "convention")?;
    } => |b| b.convention_opt(value);
    settlement_days(value: Option<u32>) => |b| b.settlement_days_opt(value);
    settlement_calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.settlement_calendar_id_opt(value);
    settlement_business_day_convention(value: &Bound<'_, PyAny>) {
        let value = (!value.is_none())
            .then(|| extract_business_day_convention(value))
            .transpose()?;
    } => |b| b.settlement_business_day_convention_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCommodityForward("CommodityForward", module = "finstack_quant.valuations.instruments._commodity_forward") |s, py, 'py| {
    underlying -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.underlying);
    maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.maturity);
    payment_date_override -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.payment_date_override);
    convention -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.convention);
});
