//! The exact quote coordinates a calibrated curve recorded.

use super::CalibrationQuoteCoordinate;
use super::hazard::hazard_spread_risk_buckets;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::RateCalibrationRecipe;

fn rate_coordinates(
    curve_id: &str,
    recipe: Option<&RateCalibrationRecipe>,
) -> finstack_quant_core::Result<Option<Vec<CalibrationQuoteCoordinate>>> {
    let Some(recipe) = recipe else {
        return Ok(None);
    };
    let execution = recipe.execution.as_ref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "rate curve '{curve_id}' carries a transcribed quote list without executed quote coordinates"
        ))
    })?;
    Ok(Some(
        execution
            .bindings
            .iter()
            .map(|binding| CalibrationQuoteCoordinate {
                quote_id: binding.quote_id.clone(),
                pillar_date: binding.pillar_date,
            })
            .collect(),
    ))
}

/// The quote coordinates a calibrated curve recorded, in quote order.
///
/// Each coordinate names an authored quote and the contractual date it
/// matured on after holiday rules, exactly as the calibration executed it.
/// These are the coordinates the quote-space risk workflows take (for
/// example the regulatory GIRR targets and CSR sources). A rate curve reads
/// its executed quote bindings; a hazard curve reads its par-spread replay
/// quotes.
///
/// # Arguments
///
/// * `market` - Market holding the calibrated curve.
/// * `curve_id` - Identifier of a discount, forward or hazard curve in
///   `market` that was built by calibration. When the identifier names curves
///   of more than one kind that record quotes, they must record the same
///   coordinates.
///
/// # Errors
///
/// Returns a validation error when no discount, forward or hazard curve with
/// that identifier carries recorded quotes, when a rate curve carries only a
/// transcribed quote list, or when curves of different kinds under the same
/// identifier record different coordinates.
pub fn quote_coordinates(
    market: &MarketContext,
    curve_id: &str,
) -> finstack_quant_core::Result<Vec<CalibrationQuoteCoordinate>> {
    let mut found: Vec<Vec<CalibrationQuoteCoordinate>> = Vec::new();
    if let Ok(curve) = market.get_discount(curve_id) {
        found.extend(rate_coordinates(curve_id, curve.rate_calibration())?);
    }
    if let Ok(curve) = market.get_forward(curve_id) {
        found.extend(rate_coordinates(curve_id, curve.rate_calibration())?);
    }
    if let Ok(curve) = market.get_hazard(curve_id)
        && curve.hazard_calibration().is_some()
    {
        found.push(
            hazard_spread_risk_buckets(&curve)?
                .into_iter()
                .map(|bucket| CalibrationQuoteCoordinate {
                    quote_id: bucket.quote_id,
                    pillar_date: bucket.pillar_date,
                })
                .collect(),
        );
    }
    let mut found = found.into_iter();
    let first = found.next().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "no calibrated discount, forward or hazard curve '{curve_id}' records its quotes"
        ))
    })?;
    if found.any(|other| other != first) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "curves of different kinds named '{curve_id}' record different quote coordinates"
        )));
    }
    Ok(first)
}
