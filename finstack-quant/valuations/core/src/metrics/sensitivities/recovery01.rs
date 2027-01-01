//! Recovery-rate bump helpers shared by every `recovery01` calculator.
//!
//! `recovery01` is the PV change per +1% (0.01 absolute) recovery-rate move, in
//! currency, by coherent finite differences over all live recovery sources:
//!
//! - **Central difference** (interior): `0.01 * (PV(R+h) - PV(R-h)) / (2h)`
//! - **Forward difference** (near `R=0`): `0.01 * (PV(R+h) - PV(R)) / h`
//! - **Backward difference** (near `R=1`): `0.01 * (PV(R) - PV(R-h)) / h`
//!
//! Every live recovery rate must lie in `[0, 1)`. Both full moves are prechecked
//! across the complete recovery vector before repricing; member-wise clamping,
//! width cutoffs, and silent zero returns are rejected.
//!
//! ## Hazard curve recalibration
//!
//! Per the 2026-12-11 owner amendment, `recovery01` holds the credit spread
//! quotes constant, shocks the recovery rate and recalibrates the hazard rates
//! the instrument prices on. A curve with no stored recipe (a hand-built knot
//! curve) has no quotes to hold, so `recovery01` on it is an error.

use crate::market::conventions::CdsValuationConvention;
use crate::market::conventions::ids::CdsDocClause;
use crate::metrics::MetricContext;
use crate::recalibration::{
    DealCdsQuoteOverride, HazardRecalibrationAction, HazardRecalibrationRequest,
};
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::types::CurveId;
use std::sync::Arc;

/// Standard recovery rate bump and reporting increment: 1% (0.01).
pub const RECOVERY_BUMP: f64 = 0.01;

/// Validate that a live recovery fraction is finite and lies in `[0, 1)`.
///
/// # Arguments
///
/// * `recovery` - Recovery rate as a decimal fraction of par/claim.
///
/// # Errors
///
/// Returns a validation error when `recovery` is non-finite, negative, or `>= 1.0`.
pub fn validate_recovery(recovery: f64) -> Result<()> {
    if !recovery.is_finite() || !(0.0..1.0).contains(&recovery) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "recovery rate must be finite and in [0, 1), got {recovery}"
        )));
    }
    Ok(())
}

/// Select one coherent signed recovery shift pair across every live source
/// before any replay or repricing.
///
/// Returns `(up_shift, down_shift, width_in_points)` where `0.0` denotes the
/// unshocked base market and `width_in_points = (up_shift - down_shift) / 0.01`.
/// Returns `Ok(None)` when `recoveries` is empty (no live recovery source).
///
/// # Arguments
///
/// * `recoveries` - Every live recovery fraction moved together.
/// * `step` - Positive finite absolute recovery step (for example [`RECOVERY_BUMP`]).
///
/// # Errors
///
/// Returns a validation error when `step` is non-positive/non-finite, any
/// recovery is outside `[0, 1)`, or neither full direction is admissible for
/// every live source.
pub fn recovery_stencil_with_step(
    recoveries: impl IntoIterator<Item = f64>,
    step: f64,
) -> Result<Option<(f64, f64, f64)>> {
    if !step.is_finite() || step <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "recovery bump step must be finite and positive, got {step}"
        )));
    }
    let mut up = true;
    let mut down = true;
    let mut live = false;
    for recovery in recoveries {
        validate_recovery(recovery)?;
        live = true;
        let r_up = recovery + step;
        let r_down = recovery - step;
        up &= r_up.is_finite() && r_up < 1.0 && r_up > recovery;
        down &= r_down.is_finite() && r_down >= 0.0 && r_down < recovery;
    }
    if !live {
        return Ok(None);
    }
    let step_points = step / RECOVERY_BUMP;
    Ok(Some(match (up, down) {
        (true, true) => (step, -step, 2.0 * step_points),
        (true, false) => (step, 0.0, step_points),
        (false, true) => (0.0, -step, step_points),
        (false, false) => {
            return Err(finstack_quant_core::Error::Validation(
                "No common full recovery shock is admissible for every live source".into(),
            ));
        }
    }))
}

/// Select the coherent [`RECOVERY_BUMP`] stencil across every live recovery source.
///
/// # Arguments
///
/// * `recoveries` - Every live recovery fraction moved together.
///
/// # Errors
///
/// Propagates validation errors from [`recovery_stencil_with_step`].
pub fn recovery_stencil(
    recoveries: impl IntoIterator<Item = f64>,
) -> Result<Option<(f64, f64, f64)>> {
    recovery_stencil_with_step(recoveries, RECOVERY_BUMP)
}

/// Recovery01 by coherent finite differences on `pv_at(recovery)`: central
/// inside `[0, 1)`, one-sided against `base_pv` at a single bound, and error
/// when neither full direction is admissible.
///
/// # Arguments
///
/// * `base_recovery` - Recovery rate the instrument prices at, as a decimal in `[0, 1)`.
/// * `base_pv` - Current PV in currency, the anchor of a one-sided difference.
/// * `pv_at` - Full reprice in currency at a bumped recovery rate.
///
/// # Returns
///
/// PV change in currency for a +0.01 recovery move.
///
/// # Errors
///
/// Returns a validation error when `base_recovery` is invalid, neither full
/// direction is admissible, or the resulting sensitivity is non-finite;
/// propagates errors from `pv_at`.
pub fn recovery01_fd(
    base_recovery: f64,
    base_pv: f64,
    mut pv_at: impl FnMut(f64) -> Result<f64>,
) -> Result<f64> {
    let Some((up_shift, down_shift, width_points)) = recovery_stencil([base_recovery])? else {
        return Err(finstack_quant_core::Error::Validation(
            "recovery01 requires at least one live recovery source".into(),
        ));
    };
    let mut eval = |shift: f64| {
        if shift == 0.0 {
            Ok(base_pv)
        } else {
            pv_at(base_recovery + shift)
        }
    };
    let sensitivity = (eval(up_shift)? - eval(down_shift)?) / width_points;
    if !sensitivity.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Non-finite recovery01 sensitivity: {sensitivity}"
        )));
    }
    Ok(sensitivity)
}

/// Deal terms of the hazard re-bootstrap at a bumped recovery.
pub struct RecoveryReplayTerms {
    /// Discount curve used by the re-bootstrap.
    pub discount_curve_id: CurveId,
    /// Deal doc clause asserted against the stored recipe.
    pub doc_clause: Option<CdsDocClause>,
    /// Deal valuation convention of the replayed quotes.
    pub cds_valuation_convention: Option<CdsValuationConvention>,
    /// Optional deal-level clean-spread override.
    pub deal_quote_override: Option<DealCdsQuoteOverride>,
}

impl RecoveryReplayTerms {
    /// Terms of a non-CDS instrument: the recipe's own clause and convention.
    ///
    /// # Arguments
    ///
    /// * `discount_curve_id` - Instrument discount curve the re-bootstrap uses.
    pub fn on_discount_curve(discount_curve_id: CurveId) -> Self {
        Self {
            discount_curve_id,
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
        }
    }
}

/// Re-bootstrap `hazard` at a bumped `recovery` rate against `market`.
///
/// # Arguments
///
/// * `context` - Metric context holding the recalibration provider.
/// * `market` - Market holding the calibration inputs.
/// * `hazard` - Hazard curve carrying a stored calibration recipe to replay.
/// * `recovery` - New curve recovery rate, as a decimal in `[0, 1)`.
/// * `terms` - Deal terms of the re-bootstrap.
/// * `label` - Prefix of the re-bootstrap error message.
///
/// # Errors
///
/// Returns a calibration error when the re-bootstrap fails; never silently
/// falls back to a frozen curve.
pub fn rebootstrap_hazard_at_recovery(
    context: &MetricContext,
    market: &Arc<MarketContext>,
    hazard: Arc<HazardCurve>,
    recovery: f64,
    terms: &RecoveryReplayTerms,
    label: &str,
) -> Result<Arc<HazardCurve>> {
    let hazard_id = hazard.id().as_str().to_owned();
    context
        .rebuild_hazard_curve(
            HazardRecalibrationRequest {
                hazard,
                source_market: Arc::clone(market),
                target_market: Arc::clone(market),
                discount_curve_id: terms.discount_curve_id.clone(),
                doc_clause: terms.doc_clause,
                cds_valuation_convention: terms.cds_valuation_convention,
                deal_quote_override: terms.deal_quote_override,
                action: HazardRecalibrationAction::RecoveryRateReplay {
                    recovery_rate: recovery,
                },
            },
            "recovery01",
        )
        .map_err(|e| finstack_quant_core::Error::Calibration {
            message: format!(
                "{label}: recovery re-bootstrap failed for curve '{hazard_id}' ({e}); refusing silent frozen-curve fallback"
            ),
            category: "recovery01_rebootstrap".to_string(),
        })
}

/// `market` with hazard curve `hazard_id` re-bootstrapped to its par-spread
/// quotes at `recovery`.
///
/// # Arguments
///
/// * `context` - Metric context holding the recalibration provider.
/// * `market` - Market to copy, holding the hazard curve.
/// * `hazard_id` - Hazard curve to re-express.
/// * `recovery` - New curve recovery rate, as a decimal in `[0, 1)`.
/// * `terms` - Deal terms of the re-bootstrap.
/// * `label` - Prefix of the re-bootstrap error message.
///
/// # Errors
///
/// Returns not-found when the curve is missing, and a calibration error when
/// the curve carries no calibration recipe or the re-bootstrap fails. There is
/// no fallback to a frozen curve.
pub fn market_with_recovery(
    context: &MetricContext,
    market: &Arc<MarketContext>,
    hazard_id: &str,
    recovery: f64,
    terms: &RecoveryReplayTerms,
    label: &str,
) -> Result<MarketContext> {
    let hazard = market.get_hazard(hazard_id)?;
    super::cs01::require_hazard_replay(hazard.as_ref(), label)?;
    let recalibrated =
        rebootstrap_hazard_at_recovery(context, market, hazard, recovery, terms, label)?;
    market
        .as_ref()
        .clone()
        .insert(recalibrated.as_ref().clone())
}

/// Recovery01 of a non-CDS instrument priced on hazard curve `hazard_id`, by
/// coherent [`recovery_stencil`] across both curve and instrument recovery
/// with each bumped market built by [`market_with_recovery`].
///
/// # Arguments
///
/// * `context` - Metric context holding the market and the base PV in currency.
/// * `hazard_id` - Hazard curve the instrument prices on.
/// * `discount_curve_id` - Instrument discount curve the re-bootstrap uses.
/// * `instrument_recovery` - Recovery the instrument's own terms apply, as a
///   decimal, when it carries one; the curve is then moved by the exact same
///   signed shift with no independent clamping. `None` bumps the curve's
///   recovery directly.
/// * `label` - Prefix of the re-bootstrap error message.
/// * `reprice` - Full reprice in currency on a bumped market at the bumped
///   instrument recovery.
///
/// # Errors
///
/// Returns not-found when the hazard curve is missing, a validation error when
/// neither full recovery direction is admissible for every live source or the
/// result is non-finite, and the first error from the re-bootstrap or `reprice`.
pub fn hazard_recovery01(
    context: &MetricContext,
    hazard_id: &str,
    discount_curve_id: CurveId,
    instrument_recovery: Option<f64>,
    label: &str,
    mut reprice: impl FnMut(&MarketContext, f64) -> Result<f64>,
) -> Result<f64> {
    let curve_recovery = context.curves.get_hazard(hazard_id)?.recovery_rate();
    let base_recovery = instrument_recovery.unwrap_or(curve_recovery);
    let terms = RecoveryReplayTerms::on_discount_curve(discount_curve_id);
    let recoveries: &[f64] = match instrument_recovery {
        Some(inst_r) => &[inst_r, curve_recovery],
        None => &[curve_recovery],
    };
    let Some((up_shift, down_shift, width_points)) = recovery_stencil(recoveries.iter().copied())?
    else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label}: no live recovery source"
        )));
    };
    let mut eval = |shift: f64| -> Result<f64> {
        if shift == 0.0 {
            // Reprice raw unrounded model center on one-sided stencils instead
            // of reusing potentially rounded `context.base_value` (VALUATIONS-BONDS-17 §2).
            return reprice(&context.curves, base_recovery);
        }
        let curve_at = curve_recovery + shift;
        let inst_at = base_recovery + shift;
        let market =
            market_with_recovery(context, &context.curves, hazard_id, curve_at, &terms, label)?;
        reprice(&market, inst_at)
    };
    let sensitivity = (eval(up_shift)? - eval(down_shift)?) / width_points;
    if !sensitivity.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label}: non-finite recovery01 sensitivity ({sensitivity})"
        )));
    }
    Ok(sensitivity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_stencil_rejects_opposite_bound_breaches_and_clamps() {
        // Record 10 independent review evidence:
        // recoveries 0.002 and 0.998 with step 0.003 breach opposite bounds.
        assert!(recovery_stencil_with_step([0.002, 0.998], 0.003).is_err());
        // Invalid out-of-domain recovery is rejected rather than clamped.
        assert!(recovery_stencil([1.0]).is_err());
        assert!(recovery_stencil([-0.01]).is_err());
        // Near lower bound selects full forward difference.
        let (up, down, width) = recovery_stencil([0.005]).expect("stencil").expect("live");
        assert_eq!((up, down, width), (0.01, 0.0, 1.0));
        // Near upper bound selects full backward difference.
        let (up, down, width) = recovery_stencil([0.995]).expect("stencil").expect("live");
        assert_eq!((up, down, width), (0.0, -0.01, 1.0));
        // Interior selects central difference.
        let (up, down, width) = recovery_stencil([0.40]).expect("stencil").expect("live");
        assert_eq!((up, down, width), (0.01, -0.01, 2.0));
        // Empty set returns None.
        assert_eq!(recovery_stencil([]).expect("empty"), None);
    }

    #[test]
    fn recovery01_fd_reports_exact_linear_sensitivity_without_clamping() {
        // Linear V(R) = 100 * R -> +100 * 0.01 = +1.0 per +0.01 recovery point.
        let central = recovery01_fd(0.40, 40.0, |r| Ok(100.0 * r)).expect("central");
        assert!((central - 1.0).abs() < 1e-12);
        let backward = recovery01_fd(0.999, 99.9, |r| Ok(100.0 * r)).expect("backward");
        assert!((backward - 1.0).abs() < 1e-12);
    }
}
