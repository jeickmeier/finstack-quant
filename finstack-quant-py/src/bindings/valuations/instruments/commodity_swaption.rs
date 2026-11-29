//! An option to enter a commodity swap.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::extract::label;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::commodity::commodity_swaption::{
    CommoditySwaption, CommoditySwaptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyCommoditySwaption("CommoditySwaption"),
    CommoditySwaption,
    PyCommoditySwaptionBuilder("CommoditySwaptionBuilder"),
    CommoditySwaptionBuilder,
    CommoditySwaption,
    module = "finstack_quant.valuations.instruments._commodity_swaption",
    seed = CommoditySwaption::builder(),
);

#[pymethods]
impl PyCommoditySwaption {
    #[doc = pydoc!("finstack_quant.valuations.instruments._commodity_swaption", "CommoditySwaption.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        CommoditySwaption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyCommoditySwaption("CommoditySwaption", module = "finstack_quant.valuations.instruments._commodity_swaption") |s| {
    fixed_price -> f64 = s.inner.fixed_price;

    quantity -> f64 = s.inner.quantity;

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    business_day_convention -> PyResult<String> = label(&s.inner.business_day_convention);

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
});

py_builder_setters!(PyCommoditySwaptionBuilder("CommoditySwaptionBuilder", module = "finstack_quant.valuations.instruments._commodity_swaption") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "underlying")?;
    } => |b| b.underlying(value);
    option_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "option_type")?;
    } => |b| b.option_type(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    underlying_start_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.underlying_start_date(value);
    underlying_maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.underlying_maturity(value);
    swap_frequency(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "swap_frequency")?;
    } => |b| b.swap_frequency(value);
    fixed_price(value: f64) => |b| b.fixed_price(value);
    quantity(value: f64) => |b| b.quantity(value);
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.calendar_id_opt(value);
    business_day_convention(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "business_day_convention")?;
    } => |b| b.business_day_convention(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCommoditySwaption("CommoditySwaption", module = "finstack_quant.valuations.instruments._commodity_swaption") |s, py, 'py| {
    underlying -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.underlying);
    option_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.option_type);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    underlying_start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.underlying_start_date);
    underlying_maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.underlying_maturity);
    swap_frequency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.swap_frequency);
});
