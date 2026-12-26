//! An agency mortgage pass-through with projected scheduled and prepaid principal.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::{InstrumentId, PoolId};
use finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyMbsPassthroughBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyAgencyMbsPassthrough("AgencyMbsPassthrough"),
    AgencyMbsPassthrough,
    PyAgencyMbsPassthroughBuilder("AgencyMbsPassthroughBuilder"),
    AgencyMbsPassthroughBuilder,
    module = "finstack_quant.valuations.instruments._agency_mbs_passthrough",
    seed = AgencyMbsPassthrough::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyAgencyMbsPassthrough("AgencyMbsPassthrough", module = "finstack_quant.valuations.instruments._agency_mbs_passthrough") |s| {
    pool_id -> String = s.inner.pool_id.to_string();

    original_face -> PyMoney = PyMoney::from_inner(s.inner.original_face);

    current_face -> PyMoney = PyMoney::from_inner(s.inner.current_face);

    wac -> f64 = s.inner.wac;

    coupon -> f64 = s.inner.coupon;

    servicing_fee_bp -> f64 = s.inner.servicing_fee_bp;

    guarantee_fee_bp -> f64 = s.inner.guarantee_fee_bp;

    wam_months -> u32 = s.inner.wam_months;

    issue_loan_age_months -> u32 = s.inner.issue_loan_age_months;

    stated_delay_days -> Option<u32> = s.inner.stated_delay_days;

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    day_count -> crate::bindings::core::dates::daycount::PyDayCount =
        crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);
});

py_builder_setters!(PyAgencyMbsPassthroughBuilder("AgencyMbsPassthroughBuilder", module = "finstack_quant.valuations.instruments._agency_mbs_passthrough") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    pool_id(value: &str) {
        let value = PoolId::new(value);
    } => |b| b.pool_id(value);
    agency(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "agency")?;
    } => |b| b.agency(value);
    pool_type(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "pool_type")?;
    } => |b| b.pool_type(value);
    original_face(value: &PyMoney) {
        let value = value.inner;
    } => |b| b.original_face(value);
    current_face(value: &PyMoney) {
        let value = value.inner;
    } => |b| b.current_face(value);
    wac(value: f64) => |b| b.wac(value);
    coupon(value: f64) => |b| b.coupon(value);
    servicing_fee_bp(value: f64) => |b| b.servicing_fee_bp(value);
    guarantee_fee_bp(value: f64) => |b| b.guarantee_fee_bp(value);
    wam_months(value: u32) => |b| b.wam_months(value);
    issue_loan_age_months(value: u32) => |b| b.issue_loan_age_months(value);
    issue_date(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.issue_date(value);
    last_paid_accrual_end(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.last_paid_accrual_end_opt(value);
    maturity(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::date_utils::py_to_date(value)?;
    } => |b| b.maturity(value);
    stated_delay_days(value: Option<u32>) => |b| b.stated_delay_days_opt(value);
    prepayment_spec(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "prepayment_spec")?;
    } => |b| b.prepayment_spec(value);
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

py_py_getters!(PyAgencyMbsPassthrough("AgencyMbsPassthrough", module = "finstack_quant.valuations.instruments._agency_mbs_passthrough") |s, py, 'py| {
    agency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.agency);
    pool_type -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.pool_type);
    issue_date -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.issue_date);
    last_paid_accrual_end -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::date_utils::opt_date_to_py(py, s.inner
            .last_paid_accrual_end)
    };
    maturity -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.maturity);
    prepayment_spec -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.prepayment_spec);
});
