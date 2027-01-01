//! A commodity option on a specified spot or forward pricing basis.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::commodity::commodity_spot_option::{
    CommoditySpotOption, CommoditySpotOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyCommoditySpotOption("CommoditySpotOption"),
    CommoditySpotOption,
    PyCommoditySpotOptionBuilder("CommoditySpotOptionBuilder"),
    CommoditySpotOptionBuilder,
    module = "finstack_quant.valuations.instruments._commodity_spot_option",
    seed = CommoditySpotOption::builder(),
    example,
);

py_getters!(PyCommoditySpotOption("CommoditySpotOption", module = "finstack_quant.valuations.instruments._commodity_spot_option") |s| {
    strike -> f64 = s.inner.strike;

    quantity -> f64 = s.inner.quantity;

    multiplier -> f64 = s.inner.multiplier;

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    spot_id -> Option<String> = s.inner.spot_id.as_ref().map(ToString::to_string);

    quoted_forward -> Option<f64> = s.inner.quoted_forward;

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
    exercise_style -> PyResult<String> = crate::bindings::extract::label(&s.inner.exercise_style);

    option_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.option_type);

    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    settlement -> PyResult<String> = crate::bindings::extract::label(&s.inner.settlement);

    delivery_fulfilled -> bool = s.inner.delivery_fulfilled;

    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();

});

py_builder_setters!(PyCommoditySpotOptionBuilder("CommoditySpotOptionBuilder", module = "finstack_quant.valuations.instruments._commodity_spot_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "underlying")?;
    } => |b| b.underlying(value);
    strike(value: f64) => |b| b.strike(value);
    option_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "option_type")?;
    } => |b| b.option_type(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    exercise_style(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "exercise_style")?;
    } => |b| b.exercise_style(value);
    exercise_dates(value: Option<Vec<Bound<'_, PyAny>>>) {
        let value = value
            .as_deref()
            .map(crate::bindings::date_utils::dates_from_py)
            .transpose()?;
    } => |b| b.exercise_dates_opt(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    payment_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.payment_date_opt(value);
    delivery_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.delivery_date_opt(value);
    invoice_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.invoice_date_opt(value);
    delivery_fulfilled(value: bool) => |b| b.delivery_fulfilled(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|s| crate::bindings::extract::parse_label(s, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    quantity(value: f64) => |b| b.quantity(value);
    multiplier(value: f64) => |b| b.multiplier(value);
    settlement(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "settlement")?;
    } => |b| b.settlement(value);
    exercise(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "exercise")?;
    } => |b| b.exercise_opt(value);
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    spot_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.spot_id_opt(value);
    quoted_forward(value: Option<f64>) => |b| b.quoted_forward_opt(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    mc_params(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "mc_params")?,
            None => None,
        };
    } => |b| b.mc_params_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCommoditySpotOption("CommoditySpotOption", module = "finstack_quant.valuations.instruments._commodity_spot_option") |s, py, 'py| {
    underlying -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.underlying);
    exercise_dates -> PyResult<Option<Vec<Bound<'py, PyAny>>>> = {
        s.inner
            .exercise_dates
            .as_ref()
            .map(|dates| {
                dates
                    .iter()
                    .map(|date| crate::bindings::date_utils::date_to_py(py, *date))
                    .collect::<PyResult<Vec<_>>>()
            })
            .transpose()
    };
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    payment_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.payment_date);
    delivery_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.delivery_date);
    invoice_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.invoice_date);
    exercise -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.exercise);
    mc_params -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.mc_params.as_ref());
});
