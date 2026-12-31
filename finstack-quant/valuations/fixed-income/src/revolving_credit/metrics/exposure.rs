//! Credit exposure metrics that make the undrawn commitment visible: exposure
//! at default, the expected loss embedded in the valuation, recovery01 and
//! jump-to-default.

use crate::revolving_credit::RevolvingCredit;
use crate::revolving_credit::types::{CreditSpreadProcessSpec, DrawRepaySpec};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::recovery01::hazard_recovery01;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

use super::{drawn_at, undrawn_at};

/// Exposure at default on the valuation date, in the facility currency:
/// the drawn balance plus `leq` of the undrawn commitment plus the LC
/// sub-facility's `leq` of its outstanding face (Basel credit-conversion
/// treatment of the contingent exposure).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ExposureAtDefaultCalculator;

impl MetricCalculator for ExposureAtDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        let as_of = context.as_of;
        let drawn = drawn_at(facility, as_of, as_of)?.amount();
        let undrawn = undrawn_at(facility, as_of, drawn);
        Ok(drawn + facility.leq * undrawn + facility.lc_exposure_at_default(as_of))
    }
}

/// Expected credit loss embedded in the valuation, in the facility currency:
/// the value of the facility with its default model removed (no hazard
/// curve, no loan-equivalent or LC draw at default) less the base value.
/// Zero for a facility without a credit curve or active stochastic spread
/// model. A stochastic facility is repriced on the exact same utilization,
/// rate, and bank-discount paths with survival set to 1 and no default leg,
/// so the difference carries no Monte Carlo noise and works with
/// `spread_sensitivity != 0.0`.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ExpectedLossCalculator;

impl MetricCalculator for ExpectedLossCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        let has_mc_credit = matches!(
            &facility.draw_repay_spec,
            DrawRepaySpec::Stochastic(spec)
                if spec.mc_config.as_ref().is_some_and(|c| !matches!(
                    c.credit_spread_process,
                    CreditSpreadProcessSpec::Constant(s) if s == 0.0
                ))
        );
        if facility.credit_curve_id.is_none() && !has_mc_credit {
            return Ok(0.0);
        }
        let pv_risk_free = if facility.is_stochastic() {
            crate::revolving_credit::RevolvingCreditPricer::price_monte_carlo_risk_free(
                facility,
                &context.curves,
                context.as_of,
            )?
            .amount()
        } else {
            let mut risk_free = facility.clone();
            risk_free.credit_curve_id = None;
            risk_free.leq = 0.0;
            if let Some(lc) = risk_free.lc.as_mut() {
                lc.leq = 0.0;
            }
            risk_free.value(&context.curves, context.as_of)?.amount()
        };
        Ok(pv_risk_free - context.base_value.amount())
    }
}

/// Check whether a facility has active credit-default risk (either an explicit
/// `credit_curve_id` or a stochastic spread process with positive loss-given-default).
fn has_active_credit_risk(facility: &RevolvingCredit) -> bool {
    facility.credit_curve_id.is_some() || !facility.is_deterministic()
}

/// The hazard curve of a facility priced with one, or the error saying it is not.
fn hazard_curve_id(
    facility: &RevolvingCredit,
    metric: &str,
) -> finstack_quant_core::Result<CurveId> {
    facility.credit_curve_id.clone().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "{metric} for revolving credit '{}' requires an explicit credit_curve_id",
            facility.id
        ))
    })
}

/// `recovery01`: PV change in currency per +1% (0.01 absolute) move in the
/// facility's `recovery_rate`, the recovery its pricer applies; the hazard curve's
/// own recovery enters no default leg.
///
/// With a `credit_curve_id`, uses shared quote-preserving
/// [`hazard_recovery01`]. For stochastic spread-process facilities without a
/// hazard curve, uses a central finite difference directly on `recovery_rate`
/// (±0.01, one-sided at `[0, 1)` bounds).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Recovery01Calculator;

impl MetricCalculator for Recovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        let as_of = context.as_of;
        if let Ok(hazard_id) = hazard_curve_id(facility, "recovery01") {
            return hazard_recovery01(
                context,
                hazard_id.as_str(),
                facility.discount_curve_id.clone(),
                Some(facility.recovery_rate),
                "Revolving credit Recovery01",
                |market, recovery| {
                    let mut bumped = facility.clone();
                    bumped.recovery_rate = recovery;
                    bumped.value_raw(market, as_of)
                },
            );
        }
        if !has_active_credit_risk(facility) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "recovery01 for revolving credit '{}' requires credit_curve_id or stochastic credit risk",
                facility.id
            )));
        }
        let step = 0.01;
        let r0 = facility.recovery_rate;
        let r_lo = (r0 - step).max(0.0);
        let r_hi = (r0 + step).min(0.9999);
        let width = r_hi - r_lo;
        if width <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "recovery01 for revolving credit '{}': recovery_rate {r0} leaves no valid bump interval",
                facility.id
            )));
        }
        let mut lo_fac = facility.clone();
        lo_fac.recovery_rate = r_lo;
        let mut hi_fac = facility.clone();
        hi_fac.recovery_rate = r_hi;
        let pv_lo = lo_fac.value_raw(&context.curves, as_of)?;
        let pv_hi = hi_fac.value_raw(&context.curves, as_of)?;
        Ok(0.01 * (pv_hi - pv_lo) / width)
    }
}

/// `jump_to_default`: value on immediate default less current value, in currency,
/// for the whole facility, from the lender's perspective.
///
/// ```text
/// value on default = R × drawn + (R − 1) × (leq × undrawn + LC draw)
/// jump_to_default  = value on default − PV(as_of)
/// ```
///
/// Supports both deterministic hazard-curve facilities and stochastic
/// credit-spread facilities (Rec 12).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct JumpToDefaultCalculator;

impl MetricCalculator for JumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        if !has_active_credit_risk(facility) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "jump_to_default for revolving credit '{}' requires credit_curve_id or stochastic credit risk",
                facility.id
            )));
        }
        let as_of = context.as_of;
        let recovery = facility.recovery_rate;
        let drawn = drawn_at(facility, as_of, as_of)?.amount();
        let draw_at_default = facility.leq * undrawn_at(facility, as_of, drawn)
            + facility.lc_exposure_at_default(as_of);
        Ok(recovery * drawn + (recovery - 1.0) * draw_at_default - context.base_value.amount())
    }
}
