//! An option on the spread between two commodity prices.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::commodity::commodity_spread_option::{
    CommoditySpreadOption, CommoditySpreadOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyCommoditySpreadOption("CommoditySpreadOption"),
    CommoditySpreadOption,
    PyCommoditySpreadOptionBuilder("CommoditySpreadOptionBuilder"),
    CommoditySpreadOptionBuilder,
    module = "finstack_quant.valuations.instruments._commodity_spread_option",
    seed = CommoditySpreadOption::builder(),
    example,
);

py_getters!(PyCommoditySpreadOption("CommoditySpreadOption", module = "finstack_quant.valuations.instruments._commodity_spread_option") |s| {
    currency -> String = s.inner.currency.to_string();

    strike -> f64 = s.inner.strike;

    quantity -> f64 = s.inner.quantity;

    leg1_conversion -> f64 = s.inner.leg1_conversion;

    leg2_conversion -> f64 = s.inner.leg2_conversion;

    leg1_forward_curve_id -> String = s.inner.leg1_forward_curve_id.to_string();

    leg2_forward_curve_id -> String = s.inner.leg2_forward_curve_id.to_string();

    leg1_vol_surface_id -> String = s.inner.leg1_vol_surface_id.to_string();

    leg2_vol_surface_id -> String = s.inner.leg2_vol_surface_id.to_string();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    correlation -> f64 = s.inner.correlation;

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
    option_type -> PyResult<String> = crate::bindings::extract::label(&s.inner.option_type);

    position -> PyResult<String> = crate::bindings::extract::label(&s.inner.position);

    payment_status -> PyResult<Option<String>> = s.inner.payment_status.as_ref().map(crate::bindings::extract::label).transpose();

});

py_builder_setters!(PyCommoditySpreadOptionBuilder("CommoditySpreadOptionBuilder", module = "finstack_quant.valuations.instruments._commodity_spread_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(value);
    option_type(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "option_type")?;
    } => |b| b.option_type(value);
    position(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "position")?;
    } => |b| b.position(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    payment_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.payment_date_opt(value);
    observed_fixing(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "observed_fixing")?,
            None => None,
        };
    } => |b| b.observed_fixing_opt(value);
    payment_status(value: Option<&str>) {
        let value = value
            .map(|s| crate::bindings::extract::parse_label(s, "payment_status"))
            .transpose()?;
    } => |b| b.payment_status_opt(value);
    strike(value: f64) => |b| b.strike(value);
    quantity(value: f64) => |b| b.quantity(value);
    leg1_conversion(value: f64) => |b| b.leg1_conversion(value);
    leg2_conversion(value: f64) => |b| b.leg2_conversion(value);
    leg1_forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.leg1_forward_curve_id(value);
    leg2_forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.leg2_forward_curve_id(value);
    leg1_vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.leg1_vol_surface_id(value);
    leg2_vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.leg2_vol_surface_id(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    correlation(value: f64) => |b| b.correlation(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCommoditySpreadOption("CommoditySpreadOption", module = "finstack_quant.valuations.instruments._commodity_spread_option") |s, py, 'py| {
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    payment_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.payment_date);
    observed_fixing -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.observed_fixing.as_ref());
});
