//! A fixed-for-floating commodity swap across delivery periods.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::commodity::commodity_swap::{
    CommoditySwap, CommoditySwapBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyCommoditySwap("CommoditySwap"),
    CommoditySwap,
    PyCommoditySwapBuilder("CommoditySwapBuilder"),
    CommoditySwapBuilder,
    CommoditySwap,
    module = "finstack_quant.valuations.instruments._commodity_swap",
    seed = CommoditySwap::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyCommoditySwap {
    #[doc = pydoc!("finstack_quant.valuations.instruments._commodity_swap", "CommoditySwap.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        CommoditySwap::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyCommoditySwap("CommoditySwap", module = "finstack_quant.valuations.instruments._commodity_swap") |s| {
    quantity -> f64 = s.inner.quantity;

    fixed_price -> f64 = s.inner.fixed_price;

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    business_day_convention -> PyResult<String> = label(&s.inner.business_day_convention);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    index_lag_days -> Option<i32> = s.inner.index_lag_days;
});

py_builder_setters!(PyCommoditySwapBuilder("CommoditySwapBuilder", module = "finstack_quant.valuations.instruments._commodity_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "underlying")?;
    } => |b| b.underlying(value);
    quantity(value: f64) => |b| b.quantity(value);
    fixed_price(value: f64) => |b| b.fixed_price(value);
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    side(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "side")?;
    } => |b| b.side(value);
    start_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.start_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.maturity(value);
    frequency(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "frequency")?;
    } => |b| b.frequency(value);
    calendar_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.calendar_id_opt(value);
    business_day_convention(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "business_day_convention")?;
    } => |b| b.business_day_convention(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    index_lag_days(value: Option<i32>) => |b| b.index_lag_days_opt(value);
    past_fixings(value: Vec<(Bound<'_, PyAny>, f64)>) {
        let value = crate::bindings::date_utils::dated_values_from_py(&value)?;
    } => |b| b.past_fixings(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCommoditySwap("CommoditySwap", module = "finstack_quant.valuations.instruments._commodity_swap") |s, py, 'py| {
    underlying -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.underlying);
    side -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.side);
    start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.start_date);
    maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.maturity);
    frequency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.frequency);
    past_fixings -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = crate::bindings::date_utils::dated_values_to_py(py, &s.inner.past_fixings);
});
