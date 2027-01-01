//! Prepayment01 calculator for StructuredCredit.
//!
//! Computes Prepayment01 (prepayment rate sensitivity) using finite differences.
//! Prepayment01 is the PV change per 1bp (0.0001) move in the prepayment
//! rate (CPR), in currency.
//!
//! Vector curves are shifted by a common admissible amplitude across all
//! entries (two-sided when both sides fit in `[0, 1]`, or one full admissible
//! side against base when the opposite side crosses a bound), never entrywise
//! clamped or normalized by maximum coordinate move (Record 21 item 4).

use super::default01::{shift_unit_interval_scalar, shift_unit_interval_vector};
use finstack_quant_cashflows::builder::{PrepaymentCurve, PrepaymentModelSpec};
use finstack_quant_core::Result;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Standard prepayment bump: 1bp (0.0001) of annual CPR.
const PREPAYMENT_BUMP_CPR: f64 = 0.0001;

/// Build up/down bumped specs and the achieved common bump width in annual-CPR terms.
fn bumped_prepayment_specs(
    spec: &PrepaymentModelSpec,
) -> Result<(PrepaymentModelSpec, PrepaymentModelSpec, f64)> {
    let (up, down, achieved) = match spec.curve() {
        PrepaymentCurve::Psa { speed_multiplier } => {
            let mult_bump =
                PREPAYMENT_BUMP_CPR / finstack_quant_cashflows::builder::PSA_TERMINAL_CPR;
            let mult_up = speed_multiplier + mult_bump;
            let mult_down = if *speed_multiplier >= mult_bump {
                speed_multiplier - mult_bump
            } else {
                *speed_multiplier
            };
            let up = PrepaymentModelSpec::psa(mult_up)?;
            let down = PrepaymentModelSpec::psa(mult_down)?;
            let achieved =
                (mult_up - mult_down) * finstack_quant_cashflows::builder::PSA_TERMINAL_CPR;
            (up, down, achieved)
        }
        PrepaymentCurve::Abs { speed } => {
            let monthly_bump = PREPAYMENT_BUMP_CPR / 12.0;
            let (speed_up, speed_down, width) =
                shift_unit_interval_scalar(*speed, monthly_bump, "Prepayment01 ABS")?;
            (
                PrepaymentModelSpec::abs(speed_up)?,
                PrepaymentModelSpec::abs(speed_down)?,
                width * 12.0,
            )
        }
        PrepaymentCurve::Vector { annual_cpr } => {
            let (up_vec, down_vec, achieved) =
                shift_unit_interval_vector(annual_cpr, PREPAYMENT_BUMP_CPR, "Prepayment01 vector")?;
            (
                PrepaymentModelSpec::vector(up_vec)?,
                PrepaymentModelSpec::vector(down_vec)?,
                achieved,
            )
        }
        PrepaymentCurve::Constant { cpr } => {
            let (up, down, achieved) =
                shift_unit_interval_scalar(*cpr, PREPAYMENT_BUMP_CPR, "Prepayment01 constant")?;
            (
                PrepaymentModelSpec::constant_cpr(up)?,
                PrepaymentModelSpec::constant_cpr(down)?,
                achieved,
            )
        }
        PrepaymentCurve::Lockout {
            lockout_months,
            post_lockout_cpr,
        } => {
            let (up, down, achieved) = shift_unit_interval_scalar(
                *post_lockout_cpr,
                PREPAYMENT_BUMP_CPR,
                "Prepayment01 lockout",
            )?;
            (
                PrepaymentModelSpec::lockout(*lockout_months, up)?,
                PrepaymentModelSpec::lockout(*lockout_months, down)?,
                achieved,
            )
        }
    };
    if !achieved.is_finite() || achieved <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Prepayment01 has no representable positive bump width".into(),
        ));
    }
    Ok((up, down, achieved))
}

/// Prepayment01 calculator for StructuredCredit.
pub(crate) struct Prepayment01Calculator;

impl MetricCalculator for Prepayment01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let instrument =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;
        let as_of = context.as_of;

        let (prepayment_up, prepayment_down, achieved_bump) =
            bumped_prepayment_specs(&instrument.credit_model.prepayment_spec)?;

        let mut inst_up = instrument.clone();
        inst_up.credit_model.prepayment_spec = prepayment_up;
        let pv_up = super::super::reprice_in_scope(context, &inst_up, as_of)?;

        let mut inst_down = instrument;
        inst_down.credit_model.prepayment_spec = prepayment_down;
        let pv_down = super::super::reprice_in_scope(context, &inst_down, as_of)?;

        let prepayment01 = (pv_up - pv_down) / achieved_bump * ONE_BASIS_POINT;

        Ok(prepayment01)
    }
}
