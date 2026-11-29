//! An option on the spread between two constant-maturity swap rates.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::rates::cms_spread_option::{
    CmsSpreadOption, CmsSpreadOptionBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyCmsSpreadOption("CmsSpreadOption"),
    CmsSpreadOption,
    PyCmsSpreadOptionBuilder("CmsSpreadOptionBuilder"),
    CmsSpreadOptionBuilder,
    CmsSpreadOption,
    module = "finstack_quant.valuations.instruments._cms_spread_option",
    seed = CmsSpreadOption::builder(),
);

#[pymethods]
impl PyCmsSpreadOption {
    #[doc = pydoc!("finstack_quant.valuations.instruments._cms_spread_option", "CmsSpreadOption.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        CmsSpreadOption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyCmsSpreadOption("CmsSpreadOption", module = "finstack_quant.valuations.instruments._cms_spread_option") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    long_vol_surface_id -> String = s.inner.long_vol_surface_id.to_string();
    short_vol_surface_id -> String = s.inner.short_vol_surface_id.to_string();
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
    forward_curve_id -> String = s.inner.forward_curve_id.to_string();
    correlation -> f64 = s.inner.correlation;
    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
    index_id -> Option<String> = s.inner.index_id.as_ref().map(ToString::to_string);
    long_cms_fixing_index_id -> Option<String> = s.inner.long_cms_fixing_index_id.as_ref().map(ToString::to_string);
    short_cms_fixing_index_id -> Option<String> = s.inner.short_cms_fixing_index_id.as_ref().map(ToString::to_string);
    swap_fixed_day_count -> Option<crate::bindings::core::dates::daycount::PyDayCount> = s.inner.swap_fixed_day_count.map(crate::bindings::core::dates::daycount::PyDayCount::from_inner);
    swap_float_day_count -> Option<crate::bindings::core::dates::daycount::PyDayCount> = s.inner.swap_float_day_count.map(crate::bindings::core::dates::daycount::PyDayCount::from_inner);
});

py_builder_setters!(PyCmsSpreadOptionBuilder("CmsSpreadOptionBuilder", module = "finstack_quant.valuations.instruments._cms_spread_option") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    long_cms_tenor(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "long_cms_tenor")?;
    } => |b| b.long_cms_tenor(value);
    short_cms_tenor(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "short_cms_tenor")?;
    } => |b| b.short_cms_tenor(value);
    strike(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::core::money::decimal_from_py(value)?;
    } => |b| b.strike(value);
    option_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "option_type")?;
    } => |b| b.option_type(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    expiry(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.expiry(value);
    payment_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.payment_date(value);
    long_vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.long_vol_surface_id(value);
    short_vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.short_vol_surface_id(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    forward_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.forward_curve_id(value);
    correlation(value: f64) => |b| b.correlation(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    index_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.index_id_opt(value);
    long_cms_fixing_index_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.long_cms_fixing_index_id_opt(value);
    short_cms_fixing_index_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.short_cms_fixing_index_id_opt(value);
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
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyCmsSpreadOption("CmsSpreadOption", module = "finstack_quant.valuations.instruments._cms_spread_option") |s, py, 'py| {
    long_cms_tenor -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.long_cms_tenor);
    short_cms_tenor -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.short_cms_tenor);
    strike -> PyResult<Bound<'py, PyAny>> = crate::bindings::core::money::decimal_to_py(py, s.inner.strike);
    option_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.option_type);
    expiry -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.expiry);
    payment_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.payment_date);
    swap_fixed_frequency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.swap_fixed_frequency);
    swap_float_frequency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.swap_float_frequency);
});
