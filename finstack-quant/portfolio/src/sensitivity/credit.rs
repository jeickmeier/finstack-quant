//! Credit spread bumps: the one "credit 1bp" every factor path uses.
//!
//! A credit factor moves an issuer's CDS par spreads, and the hazard curve
//! is re-solved from the shocked quotes. Hierarchy factors, curve-mapped
//! credit factors, stresses and P&L profiles all go through
//! [`shift_credit_curves`], so a credit exposure is always per par-spread
//! basis point (the unit credit covariances are estimated in), never per
//! hazard-intensity basis point.

use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
};
use std::sync::Arc;

/// Recalibrate the hazard curve `curve_id` after shocking its stored CDS
/// par-spread quotes by `bump_bp` basis points.
///
/// `provider` proves each source curve once, so an up and a down bump should
/// share it.
///
/// # Errors
///
/// Fails naming the curve when it carries no lossless calibration recipe (a
/// curve built from hazard knots has no par spreads to shock), when the
/// recipe parameters do not parse, or when the re-solve fails.
pub(crate) fn bump_credit_spreads(
    provider: &CachedRecalibrationProvider,
    market: &Arc<MarketContext>,
    curve_id: &CurveId,
    bump_bp: f64,
) -> Result<Arc<HazardCurve>> {
    let hazard = market.get_hazard(curve_id.as_str())?;
    if hazard.hazard_calibration().is_none() {
        return Err(Error::Validation(format!(
            "Credit spread factor requires a lossless calibration recipe for '{curve_id}': \
             a credit factor moves CDS par spreads, and a curve built from hazard knots \
             has none to move"
        )));
    }
    provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
        discount_curve_id: provider.get_hazard_discount_curve_id(&hazard)?,
        hazard,
        source_market: Arc::clone(market),
        target_market: Arc::clone(market),
        doc_clause: None,
        cds_valuation_convention: None,
        deal_quote_override: None,
        action: HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(bump_bp)),
    })
}

/// Shift each curve's CDS par spreads by `beta × delta_bp` and recalibrate.
///
/// Under the hierarchy model `Δs_i = β_i · ΔF`, a factor shock of
/// `delta_bp` moves issuer `i`'s spread by its calibrated loading times the
/// shock; a curve-mapped credit factor uses `β = 1`.
///
/// # Errors
///
/// Propagates [`bump_credit_spreads`] failures and curve-insertion errors.
pub(crate) fn shift_credit_curves(
    market: &MarketContext,
    curve_betas: &[(CurveId, f64)],
    delta_bp: f64,
) -> Result<MarketContext> {
    if delta_bp == 0.0 {
        return Ok(market.clone());
    }
    let provider = CachedRecalibrationProvider::default();
    let mut out = Arc::new(market.clone());
    for (curve_id, beta) in curve_betas {
        let scaled = beta * delta_bp;
        if scaled == 0.0 {
            continue;
        }
        let bumped = bump_credit_spreads(&provider, &out, curve_id, scaled)?;
        Arc::make_mut(&mut out).insert_mut(bumped)?;
    }
    Ok(Arc::unwrap_or_clone(out))
}
