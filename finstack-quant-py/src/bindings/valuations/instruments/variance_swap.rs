//! A swap on annualized realized equity variance.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::extract::label;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::variance_swap::{
    VarianceSwap, VarianceSwapBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyVarianceSwap("VarianceSwap"),
    VarianceSwap,
    PyVarianceSwapBuilder("VarianceSwapBuilder"),
    VarianceSwapBuilder,
    VarianceSwap,
    module = "finstack_quant.valuations.instruments._variance_swap",
    seed = VarianceSwap::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyVarianceSwap {
    #[doc = pydoc!("finstack_quant.valuations.instruments._variance_swap", "VarianceSwap.example")]
    #[staticmethod]
    fn example() -> PyResult<Self> {
        VarianceSwap::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyVarianceSwap("VarianceSwap", module = "finstack_quant.valuations.instruments._variance_swap") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.to_string();

    spot_id -> String = s.inner.spot_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(ToString::to_string);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    strike_variance -> f64 = s.inner.strike_variance;

    observation_calendar_id -> String = s.inner.observation_calendar_id.to_string();

    observation_business_day_convention -> PyResult<String> = label(&s.inner.observation_business_day_convention);

    observation_end_of_month -> bool = s.inner.observation_end_of_month;

    trading_days_per_year -> f64 = s.inner.trading_days_per_year;

    open_series_id -> Option<String> = s.inner.open_series_id.as_ref().map(ToString::to_string);

    high_series_id -> Option<String> = s.inner.high_series_id.as_ref().map(ToString::to_string);

    low_series_id -> Option<String> = s.inner.low_series_id.as_ref().map(ToString::to_string);

    close_series_id -> Option<String> = s.inner.close_series_id.as_ref().map(ToString::to_string);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    day_count -> crate::bindings::core::dates::daycount::PyDayCount = crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
});

py_builder_setters!(PyVarianceSwapBuilder("VarianceSwapBuilder", module = "finstack_quant.valuations.instruments._variance_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    underlying_ticker(value: &str) {
        let value = value.into();
    } => |b| b.underlying_ticker(value);
    spot_id(value: &str) {
        let value = value.into();
    } => |b| b.spot_id(value);
    vol_surface_id(value: &str) {
        let value = value.into();
    } => |b| b.vol_surface_id(value);
    div_yield_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.div_yield_id_opt(value);
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    strike_variance(value: f64) => |b| b.strike_variance(value);
    start_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.start_date(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.maturity(value);
    settlement_date(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.settlement_date_opt(value);
    observation_frequency(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "observation_frequency")?;
    } => |b| b.observation_frequency(value);
    observation_calendar_id(value: &str) {
        let value = value.into();
    } => |b| b.observation_calendar_id(value);
    observation_business_day_convention(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "observation_business_day_convention")?;
    } => |b| b.observation_business_day_convention(value);
    observation_end_of_month(value: bool) => |b| b.observation_end_of_month(value);
    realized_var_method(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "realized_var_method")?;
    } => |b| b.realized_var_method(value);
    trading_days_per_year(value: f64) => |b| b.trading_days_per_year(value);
    price_series_policy(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "price_series_policy")?;
    } => |b| b.price_series_policy(value);
    open_series_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.open_series_id_opt(value);
    high_series_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.high_series_id_opt(value);
    low_series_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.low_series_id_opt(value);
    close_series_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.close_series_id_opt(value);
    previous_close_date(value: Option<&Bound<'_, PyAny>>) {
        let value = value
            .map(crate::bindings::date_utils::py_to_date)
            .transpose()?;
    } => |b| b.previous_close_date_opt(value);
    side(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "side")?;
    } => |b| b.side(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = extract_day_count(value)?;
    } => |b| b.day_count(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyVarianceSwap("VarianceSwap", module = "finstack_quant.valuations.instruments._variance_swap") |s, py, 'py| {
    start_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.start_date);
    maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.maturity);
    settlement_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .settlement_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
    observation_frequency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.observation_frequency);
    realized_var_method -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.realized_var_method);
    price_series_policy -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.price_series_policy);
    previous_close_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .previous_close_date
            .map(|value| crate::bindings::date_utils::date_to_py(py, value))
            .transpose()
    };
    side -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.side);
});
