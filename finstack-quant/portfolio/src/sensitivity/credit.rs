//! Credit spread bumps: the one "credit 1bp" every factor path uses.
//!
//! A credit factor moves an issuer's CDS par spreads, and the hazard curve
//! is re-solved from the shocked quotes. Hierarchy factors, curve-mapped
//! credit factors, stresses and P&L profiles all go through
//! [`shift_credit_curves`], so a credit exposure is always per par-spread
//! basis point (the unit credit covariances are estimated in), never per
//! hazard-intensity basis point.

use finstack_quant_calibration::api::schema::HazardCurveParams;
use finstack_quant_calibration::recalibration::bump_hazard_spreads;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations::recalibration::QuoteBump;

/// Recalibrate the hazard curve `curve_id` after shocking its stored CDS
/// par-spread quotes by `bump_bp` basis points.
///
/// # Errors
///
/// Fails naming the curve when it carries no lossless calibration recipe (a
/// curve built from hazard knots has no par spreads to shock), when the
/// recipe parameters do not parse, or when the re-solve fails.
pub(crate) fn bump_credit_spreads(
    market: &MarketContext,
    curve_id: &CurveId,
    bump_bp: f64,
) -> Result<HazardCurve> {
    let curve = market.get_hazard(curve_id.as_str())?;
    let recipe = curve.hazard_calibration().ok_or_else(|| {
        Error::Validation(format!(
            "Credit spread factor requires a lossless calibration recipe for '{curve_id}': \
             a credit factor moves CDS par spreads, and a curve built from hazard knots \
             has none to move"
        ))
    })?;
    let params: HazardCurveParams = serde_json::from_value(recipe.hazard_params().clone())
        .map_err(|err| {
            Error::Validation(format!(
                "Invalid credit replay parameters for '{curve_id}': {err}"
            ))
        })?;
    bump_hazard_spreads(
        &curve,
        market,
        &QuoteBump::ParallelBp(bump_bp),
        &params.discount_curve_id,
        None,
        None,
    )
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
    let mut out = market.clone();
    if delta_bp == 0.0 {
        return Ok(out);
    }
    for (curve_id, beta) in curve_betas {
        let scaled = beta * delta_bp;
        if scaled == 0.0 {
            continue;
        }
        let bumped = bump_credit_spreads(&out, curve_id, scaled)?;
        out.insert_mut(bumped)?;
    }
    Ok(out)
}
