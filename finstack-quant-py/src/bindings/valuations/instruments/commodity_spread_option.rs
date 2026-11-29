//! An option on the spread between two commodity prices.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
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
    CommoditySpreadOption,
    module = "finstack_quant.valuations.instruments._commodity_spread_option",
    seed = CommoditySpreadOption::builder(),
);

#[pymethods]
impl PyCommoditySpreadOption {
    #[doc = pydoc!("finstack_quant.valuations.instruments._commodity_spread_option", "CommoditySpreadOption.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        CommoditySpreadOption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyCommoditySpreadOption("CommoditySpreadOption", module = "finstack_quant.valuations.instruments._commodity_spread_option") |s| {
    currency -> String = s.inner.currency.to_string();

    strike -> f64 = s.inner.strike;

    quantity -> f64 = s.inner.quantity;

    leg1_forward_curve_id -> String = s.inner.leg1_forward_curve_id.to_string();

    leg2_forward_curve_id -> String = s.inner.leg2_forward_curve_id.to_string();

    leg1_vol_surface_id -> String = s.inner.leg1_vol_surface_id.to_string();

    leg2_vol_surface_id -> String = s.inner.leg2_vol_surface_id.to_string();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    correlation -> f64 = s.inner.correlation;

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
});

py_builder_setters!(PyCommoditySpreadOptionBuilder("CommoditySpreadOptionBuilder", module = "finstack_quant.valuations.instruments._commodity_spread_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    currency(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(value);
    option_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "option_type")?;
    } => |b| b.option_type(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    strike(value: f64) => |b| b.strike(value);
    quantity(value: f64) => |b| b.quantity(value);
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
    option_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.option_type);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
});
