//! A listed future on a short-term rate.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::date_utils::optional_date_only;
use crate::bindings::module_utils::py_to_serde;
use finstack_quant_core::types::{CalendarId, CurveId, IndexId, InstrumentId};
use finstack_quant_valuations::instruments::rates::ir_future::{
    InterestRateFuture, InterestRateFutureBuilder,
};
use pyo3::prelude::*;

use super::super::convert::{
    attributes_from_py, label_from_py, optional_string_from_py, string_from_py,
};
use super::listed::PyListedFutureTerms;

py_typed_instrument!(
    PyInterestRateFuture("InterestRateFuture"),
    InterestRateFuture,
    PyInterestRateFutureBuilder("InterestRateFutureBuilder"),
    InterestRateFutureBuilder,
    InterestRateFuture,
    module = "finstack_quant.valuations.instruments._interest_rate_future",
    seed = InterestRateFuture::builder(),
    instrument_expiry,
    example,
);

py_instrument_getters!(PyInterestRateFuture("InterestRateFuture", module = "finstack_quant.valuations.instruments._interest_rate_future") |s| {
    terms -> PyListedFutureTerms = PyListedFutureTerms {
        inner: s.inner.terms.clone(),
    };

    day_count -> crate::bindings::core::dates::daycount::PyDayCount =
        crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    index_id -> Option<String> = s.inner.index_id.as_ref().map(|id| id.to_string());

    fixing_calendar_id -> Option<String> =
        s.inner.fixing_calendar_id.as_ref().map(|id| id.to_string());

    vol_surface_id -> Option<String> = s.inner.vol_surface_id.as_ref().map(|id| id.to_string());
});

py_builder_setters!(PyInterestRateFutureBuilder("InterestRateFutureBuilder", module = "finstack_quant.valuations.instruments._interest_rate_future") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    terms(value: &PyListedFutureTerms) {
        let value = value.inner.clone();
    } => |b| b.terms(value);
    fixing_date(value: &Bound<'_, PyAny>) {
        let value = optional_date_only(value, "fixing_date")?;
    } => |b| b.fixing_date_opt(value);
    period_start(value: &Bound<'_, PyAny>) {
        let value = optional_date_only(value, "period_start")?;
    } => |b| b.period_start_opt(value);
    period_end(value: &Bound<'_, PyAny>) {
        let value = optional_date_only(value, "period_end")?;
    } => |b| b.period_end_opt(value);
    day_count(value: &Bound<'_, PyAny>) {
        let value = if let Ok(day_count) = value.extract::<PyRef<'_, PyDayCount>>() {
            day_count.inner
        } else {
            label_from_py(value, "day_count")?
        };
    } => |b| b.day_count(value);
    contract_specs(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "contract_specs")?;
    } => |b| b.contract_specs(value);
    discount_curve_id(value: &Bound<'_, PyAny>) {
        let value = CurveId::new(string_from_py(value, "discount_curve_id")?);
    } => |b| b.discount_curve_id(value);
    forward_curve_id(value: &Bound<'_, PyAny>) {
        let value = CurveId::new(string_from_py(value, "forward_curve_id")?);
    } => |b| b.forward_curve_id(value);
    compounding(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "compounding")?;
    } => |b| b.compounding(value);
    index_id(value: &Bound<'_, PyAny>) {
        let value = optional_string_from_py(value, "index_id")?.map(IndexId::new);
    } => |b| b.index_id_opt(value);
    fixing_calendar_id(value: &Bound<'_, PyAny>) {
        let value = optional_string_from_py(value, "fixing_calendar_id")?.map(CalendarId::new);
    } => |b| b.fixing_calendar_id_opt(value);
    vol_surface_id(value: &Bound<'_, PyAny>) {
        let value = optional_string_from_py(value, "vol_surface_id")?.map(CurveId::new);
    } => |b| b.vol_surface_id_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyInterestRateFuture("InterestRateFuture", module = "finstack_quant.valuations.instruments._interest_rate_future") |s, py, 'py| {
    fixing_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .fixing_date
            .map(|d| crate::bindings::date_utils::date_to_py(py, d))
            .transpose()
    };
    period_start -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .period_start
            .map(|d| crate::bindings::date_utils::date_to_py(py, d))
            .transpose()
    };
    period_end -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .period_end
            .map(|d| crate::bindings::date_utils::date_to_py(py, d))
            .transpose()
    };
    contract_specs -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.contract_specs);
    compounding -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.compounding);
});
