//! A constant-maturity swap on a specified swap-rate index.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::rates::cms_swap::{
    CmsSwap, CmsSwapBuilder, CmsSwapScheduleParams,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyCmsSwap("CmsSwap"),
    CmsSwap,
    PyCmsSwapBuilder("CmsSwapBuilder"),
    CmsSwapBuilder,
    CmsSwap,
    module = "finstack_quant.valuations.instruments._cms_swap",
    seed = CmsSwap::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyCmsSwap {
    #[doc = pydoc!("finstack_quant.valuations.instruments._cms_swap", "CmsSwap.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        CmsSwap::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.valuations.instruments._cms_swap", "CmsSwap.from_schedule")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn from_schedule(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params: CmsSwapScheduleParams =
            py_to_serde(params.py(), params, "CmsSwapScheduleParams")?;
        CmsSwap::from_schedule(params)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyCmsSwap("CmsSwap", module = "finstack_quant.valuations.instruments._cms_swap") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
    cms_cap -> Option<f64> = s.inner.cms_cap;
    cms_floor -> Option<f64> = s.inner.cms_floor;
    index_id -> Option<String> = s.inner.index_id.as_ref().map(ToString::to_string);
    cms_fixing_index_id -> Option<String> = s.inner.cms_fixing_index_id.as_ref().map(ToString::to_string);
    swap_fixed_day_count -> Option<crate::bindings::core::dates::daycount::PyDayCount> = s.inner.swap_fixed_day_count.map(crate::bindings::core::dates::daycount::PyDayCount::from_inner);
    swap_float_day_count -> Option<crate::bindings::core::dates::daycount::PyDayCount> = s.inner.swap_float_day_count.map(crate::bindings::core::dates::daycount::PyDayCount::from_inner);
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
    forward_curve_id -> String = s.inner.forward_curve_id.to_string();
    vol_surface_id -> String = s.inner.vol_surface_id.to_string();
});

py_builder_setters!(PyCmsSwapBuilder("CmsSwapBuilder", module = "finstack_quant.valuations.instruments._cms_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    side(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "side")?;
    } => |b| b.side(value);
    cms_tenor(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "cms_tenor")?;
    } => |b| b.cms_tenor(value);
    fixing_dates(value: Vec<Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::dates_from_py(&value)?;
    } => |b| b.fixing_dates(value);
    payment_dates(value: Vec<Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::dates_from_py(&value)?;
    } => |b| b.payment_dates(value);
    accrual_fractions(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "accrual_fractions")?;
    } => |b| b.accrual_fractions(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    cms_spread_bp(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::money::decimal_from_py(value)?;
    } => |b| b.cms_spread_bp(value);
    cms_cap(value: Option<f64>) => |b| b.cms_cap_opt(value);
    cms_floor(value: Option<f64>) => |b| b.cms_floor_opt(value);
    index_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.index_id_opt(value);
    cms_fixing_index_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.cms_fixing_index_id_opt(value);
    swap_fixed_frequency(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "swap_fixed_frequency")?;
    } => |b| b.swap_fixed_frequency_opt(value);
    swap_float_frequency(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "swap_float_frequency")?;
    } => |b| b.swap_float_frequency_opt(value);
    swap_fixed_day_count(value: Option<&Bound<'_, PyAny>>) {
        let value = value.map(|term| extract_day_count(term)).transpose()?;
    } => |b| b.swap_fixed_day_count_opt(value);
    swap_float_day_count(value: Option<&Bound<'_, PyAny>>) {
        let value = value.map(|term| extract_day_count(term)).transpose()?;
    } => |b| b.swap_float_day_count_opt(value);
    funding_leg(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "funding_leg")?;
    } => |b| b.funding_leg(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCmsSwap("CmsSwap", module = "finstack_quant.valuations.instruments._cms_swap") |s, py, 'py| {
    side -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.side);
    cms_tenor -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.cms_tenor);
    fixing_dates -> PyResult<Vec<Bound<'py, PyAny>>> = crate::bindings::date_utils::dates_to_pylist(py, &s.inner.fixing_dates);
    payment_dates -> PyResult<Vec<Bound<'py, PyAny>>> = crate::bindings::date_utils::dates_to_pylist(py, &s.inner.payment_dates);
    accrual_fractions -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.accrual_fractions);
    cms_spread_bp -> PyResult<Bound<'py, PyAny>> = crate::bindings::core::money::decimal_to_py(py, s.inner.cms_spread_bp);
    swap_fixed_frequency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.swap_fixed_frequency);
    swap_float_frequency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.swap_float_frequency);
    funding_leg -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.funding_leg);
});
