//! A swap exchanging equity total return for contractual financing.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::equity::equity_trs::{
    EquityTotalReturnSwap, EquityTotalReturnSwapBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyEquityTotalReturnSwap("EquityTotalReturnSwap"),
    EquityTotalReturnSwap,
    PyEquityTotalReturnSwapBuilder("EquityTotalReturnSwapBuilder"),
    EquityTotalReturnSwapBuilder,
    module = "finstack_quant.valuations.instruments._equity_total_return_swap",
    seed = EquityTotalReturnSwap::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyEquityTotalReturnSwap("EquityTotalReturnSwap", module = "finstack_quant.valuations.instruments._equity_total_return_swap") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    initial_level -> Option<f64> = s.inner.initial_level;
    dividend_tax_rate -> f64 = s.inner.dividend_tax_rate;
    side -> PyResult<String> = crate::bindings::extract::label(&s.inner.side);
    carry_curve_id -> Option<String> = s.inner.carry_curve_id.as_ref().map(ToString::to_string);

});

py_builder_setters!(PyEquityTotalReturnSwapBuilder("EquityTotalReturnSwapBuilder", module = "finstack_quant.valuations.instruments._equity_total_return_swap") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    underlying(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "underlying")?;
    } => |b| b.underlying(value);
    financing_leg(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "financing_leg")?;
    } => |b| b.financing_leg(value);
    schedule(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "schedule")?;
    } => |b| b.schedule(value);
    side(value: &str) {
        let value = crate::bindings::extract::parse_label(value, "side")?;
    } => |b| b.side(value);
    initial_level(value: Option<f64>) => |b| b.initial_level_opt(value);
    past_fixings(value: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>) {
        let value = crate::bindings::date_utils::dated_values_from_py(&value)?;
    } => |b| b.past_fixings(value);
    margin_spec(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::margin::types::extract_opt_otc_margin_spec(value)?;
    } => |b| b.margin_spec_opt(value);
    dividend_tax_rate(value: f64) => |b| b.dividend_tax_rate(value);
    dividend_settlement(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "dividend_settlement")?;
    } => |b| b.dividend_settlement(value);
    discrete_dividends(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "discrete_dividends")?;
    } => |b| b.discrete_dividends(value);
    carry_curve_id(value: Option<&str>) {
        let value = value.map(finstack_quant_core::types::CurveId::new);
    } => |b| b.carry_curve_id_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyEquityTotalReturnSwap("EquityTotalReturnSwap", module = "finstack_quant.valuations.instruments._equity_total_return_swap") |s, py, 'py| {
    underlying -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.underlying);
    financing_leg -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.financing_leg);
    schedule -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.schedule);
    past_fixings -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = crate::bindings::date_utils::dated_values_to_py(py, &s.inner.past_fixings);
    margin_spec -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.margin_spec);
    dividend_settlement -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.dividend_settlement);
    discrete_dividends -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.discrete_dividends);
});
