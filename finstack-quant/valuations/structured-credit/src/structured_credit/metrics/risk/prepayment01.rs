//! Prepayment01 calculator for StructuredCredit.
//!
//! Computes Prepayment01 (prepayment rate sensitivity) using finite differences.
//! Prepayment01 is the PV change per 1bp (0.0001) move in the prepayment
//! rate (CPR), in currency.
//!
//! # Formula
//! ```text
//! Prepayment01 = (PV(CPR + 1bp) - PV(CPR - 1bp)) / achieved_bump × 1bp
//! ```
//! Where the nominal bump is 1bp (0.0001) of annual CPR and `achieved_bump`
//! is the realized two-sided width after clamping at zero.
//!
//! For curve-shaped specs the bump targets the parameter the curve actually
//! reads: `Psa` ignores `cpr` entirely (the rate is `speed_multiplier × ramp`),
//! so the multiplier is bumped such that the peak CPR shifts by 1bp (matching
//! the attribution layer's PSA ≈ 6% terminal-CPR convention). `CmbsLockout`
//! and `Constant` read `cpr` directly.

use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::Result;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Standard prepayment bump: 1bp (0.0001) of annual CPR
const PREPAYMENT_BUMP_CPR: f64 = 0.0001;

/// Build up/down bumped specs and the achieved bump width in annual-CPR terms.
fn bumped_prepayment_specs(
    spec: &PrepaymentModelSpec,
) -> (PrepaymentModelSpec, PrepaymentModelSpec, f64) {
    match spec {
        PrepaymentModelSpec::Psa { speed_multiplier } => {
            // The PSA curve derives CPR from `speed_multiplier` alone; bump the
            // multiplier so the peak CPR moves by 1bp: Δmult = bump / 0.06.
            let mult_bump =
                PREPAYMENT_BUMP_CPR / finstack_quant_cashflows::builder::PSA_TERMINAL_CPR;
            let mult_up = speed_multiplier + mult_bump;
            let mult_down = (speed_multiplier - mult_bump).max(0.0);
            let up = PrepaymentModelSpec::Psa {
                speed_multiplier: mult_up,
            };
            let down = PrepaymentModelSpec::Psa {
                speed_multiplier: mult_down,
            };
            let achieved =
                (mult_up - mult_down) * finstack_quant_cashflows::builder::PSA_TERMINAL_CPR;
            (up, down, achieved)
        }
        // ABS speed is a monthly share of the original balance: 1bp of annual
        // CPR is roughly 1/12bp of ABS; the achieved width is reported in
        // annual terms so the metric keeps its per-bp-CPR unit.
        PrepaymentModelSpec::Abs { speed } => {
            let monthly_bump = PREPAYMENT_BUMP_CPR / 12.0;
            let speed_up = (speed + monthly_bump).min(1.0);
            let speed_down = (speed - monthly_bump).max(0.0);
            (
                PrepaymentModelSpec::Abs { speed: speed_up },
                PrepaymentModelSpec::Abs { speed: speed_down },
                (speed_up - speed_down) * 12.0,
            )
        }
        // Explicit vectors are bumped additively, entry by entry.
        PrepaymentModelSpec::Vector { monthly_cpr } => {
            let shifted = |delta: f64| -> Vec<f64> {
                monthly_cpr
                    .iter()
                    .map(|cpr| (cpr + delta).clamp(0.0, 1.0))
                    .collect()
            };
            let up_vec = shifted(PREPAYMENT_BUMP_CPR);
            let down_vec = shifted(-PREPAYMENT_BUMP_CPR);
            let achieved = up_vec
                .iter()
                .zip(&down_vec)
                .map(|(u, d)| u - d)
                .fold(0.0_f64, f64::max);
            (
                PrepaymentModelSpec::Vector {
                    monthly_cpr: up_vec,
                },
                PrepaymentModelSpec::Vector {
                    monthly_cpr: down_vec,
                },
                achieved,
            )
        }
        PrepaymentModelSpec::Constant { cpr } => {
            let up = (cpr + PREPAYMENT_BUMP_CPR).max(0.0);
            let down = (cpr - PREPAYMENT_BUMP_CPR).max(0.0);
            (
                PrepaymentModelSpec::Constant { cpr: up },
                PrepaymentModelSpec::Constant { cpr: down },
                up - down,
            )
        }
        PrepaymentModelSpec::CmbsLockout {
            lockout_months,
            post_lockout_cpr,
        } => {
            let up = (post_lockout_cpr + PREPAYMENT_BUMP_CPR).max(0.0);
            let down = (post_lockout_cpr - PREPAYMENT_BUMP_CPR).max(0.0);
            (
                PrepaymentModelSpec::CmbsLockout {
                    lockout_months: *lockout_months,
                    post_lockout_cpr: up,
                },
                PrepaymentModelSpec::CmbsLockout {
                    lockout_months: *lockout_months,
                    post_lockout_cpr: down,
                },
                up - down,
            )
        }
    }
}

/// Prepayment01 calculator for StructuredCredit.
pub(crate) struct Prepayment01Calculator;

impl MetricCalculator for Prepayment01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let instrument =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;
        let as_of = context.as_of;

        let (prepayment_up, prepayment_down, achieved_bump) =
            bumped_prepayment_specs(&instrument.credit_model.prepayment_spec);

        let mut inst_up = instrument.clone();
        inst_up.credit_model.prepayment_spec = prepayment_up;
        let pv_up = super::super::reprice_in_scope(context, &inst_up, as_of)?;

        let mut inst_down = instrument;
        inst_down.credit_model.prepayment_spec = prepayment_down;
        let pv_down = super::super::reprice_in_scope(context, &inst_down, as_of)?;

        // Near a 0 rate the down bump clamps and the move becomes one-sided,
        // so divide by the achieved width rather than the nominal 2·bump.
        //
        // Quant review Note: the slope `(ΔPV / achieved_bump)` is in dollars
        // per UNIT of CPR; multiply by 1bp (0.0001) so the metric matches its
        // documented `$ per 1bp` convention used by model-parameter attribution.
        let prepayment01 = if achieved_bump > 0.0 {
            (pv_up - pv_down) / achieved_bump * ONE_BASIS_POINT
        } else {
            0.0
        };

        Ok(prepayment01)
    }
}
