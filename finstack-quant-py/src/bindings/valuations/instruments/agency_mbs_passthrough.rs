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

    servicing_fee_bp -> Option<f64> = s.inner.servicing_fee_bp;

    guarantee_fee_bp -> Option<f64> = s.inner.guarantee_fee_bp;

    wam_months -> u32 = s.inner.wam_months;

    issue_loan_age_months -> u32 = s.inner.issue_loan_age_months;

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
    servicing_fee_bp(value: Option<f64>) => |b| b.servicing_fee_bp_opt(value);
    guarantee_fee_bp(value: Option<f64>) => |b| b.guarantee_fee_bp_opt(value);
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
    payment_rule(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "payment_rule")?;
    } => |b| b.payment_rule(value);
    factor_vintage(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "factor_vintage")?,
            None => None,
        };
    } => |b| b.factor_vintage_opt(value);
    pending_distributions(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "pending_distributions")?;
    } => |b| b.pending_distributions(value);
    terminal_principal_rule(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "terminal_principal_rule")?,
            None => None,
        };
    } => |b| b.terminal_principal_rule_opt(value);
    prepayment_spec(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "prepayment_spec")?;
    } => |b| b.prepayment_spec(value);
    prepayment_response(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "prepayment_response")?,
            None => None,
        };
    } => |b| b.prepayment_response_opt(value);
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
    payment_rule -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.payment_rule);
    factor_vintage -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.factor_vintage.as_ref());
    pending_distributions -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.pending_distributions);
    terminal_principal_rule -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.terminal_principal_rule.as_ref());
    prepayment_spec -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.prepayment_spec);
    prepayment_response -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.prepayment_response.as_ref());
});

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct McOasSolverControlsWire {
    bracket: (f64, f64),
    spread_tolerance: f64,
    max_iterations: usize,
    price_residual_tolerance: f64,
}

#[derive(serde::Serialize)]
struct FrozenStripZSpreadResultWire {
    z_spread: f64,
    dirty_target: f64,
    model_price: f64,
    price_residual: f64,
    bracket: (f64, f64),
}

fn parse_mc_oas_solver_controls(
    py: Python<'_>,
    controls: &Bound<'_, PyAny>,
) -> PyResult<
    finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::McOasSolverControls,
> {
    let wire: McOasSolverControlsWire = py_to_serde(py, controls, "controls")?;
    finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::McOasSolverControls::new(
        wire.bracket.0,
        wire.bracket.1,
        wire.spread_tolerance,
        wire.max_iterations,
        wire.price_residual_tolerance,
    )
    .map_err(crate::errors::core_to_py)
}

#[pymethods]
impl PyAgencyMbsPassthrough {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._agency_mbs_passthrough", "AgencyMbsPassthrough.frozen_strip_z_spread")]
    #[pyo3(text_signature = "($self, dirty_target, market, settlement, controls)")]
    fn frozen_strip_z_spread<'py>(
        &self,
        py: Python<'py>,
        dirty_target: f64,
        market: PyRef<'_, crate::bindings::core::market_data::context::PyMarketContext>,
        settlement: &Bound<'_, PyAny>,
        controls: &Bound<'_, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let settlement = crate::bindings::date_utils::py_to_date(settlement)?;
        let controls = parse_mc_oas_solver_controls(py, controls)?;
        let market = &market.inner;
        let result = py
            .detach(|| {
                finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::frozen_strip_z_spread(
                    &self.inner,
                    dirty_target,
                    market,
                    settlement,
                    &controls,
                )
            })
            .map_err(crate::errors::core_to_py)?;
        let wire = FrozenStripZSpreadResultWire {
            z_spread: result.z_spread,
            dirty_target: result.dirty_target,
            model_price: result.model_price,
            price_residual: result.price_residual,
            bracket: result.bracket,
        };
        crate::bindings::json_bridge::serde_to_py(py, &wire)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._agency_mbs_passthrough", "AgencyMbsPassthrough.frozen_strip_z_spread_from_clean")]
    #[pyo3(text_signature = "($self, clean_price_pct, market, settlement, controls)")]
    fn frozen_strip_z_spread_from_clean<'py>(
        &self,
        py: Python<'py>,
        clean_price_pct: f64,
        market: PyRef<'_, crate::bindings::core::market_data::context::PyMarketContext>,
        settlement: &Bound<'_, PyAny>,
        controls: &Bound<'_, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let settlement = crate::bindings::date_utils::py_to_date(settlement)?;
        let controls = parse_mc_oas_solver_controls(py, controls)?;
        let market = &market.inner;
        let result = py
            .detach(|| {
                finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::frozen_strip_z_spread_from_clean(
                    &self.inner,
                    clean_price_pct,
                    market,
                    settlement,
                    &controls,
                )
            })
            .map_err(crate::errors::core_to_py)?;
        let wire = FrozenStripZSpreadResultWire {
            z_spread: result.z_spread,
            dirty_target: result.dirty_target,
            model_price: result.model_price,
            price_residual: result.price_residual,
            bracket: result.bracket,
        };
        crate::bindings::json_bridge::serde_to_py(py, &wire)
    }
}
