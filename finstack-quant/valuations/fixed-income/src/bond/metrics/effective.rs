//! Effective duration and convexity for bonds with embedded options.
//!
//! For bonds with call, put, or return-floor rights, yield-based modified
//! duration and convexity are inappropriate because they assume fixed
//! cashflows. Effective duration and convexity measure price sensitivity by
//! bumping the discount curve and repricing through the option model, which
//! accounts for changes in exercise behavior as rates move.
//!
//! # Formulas
//!
//! ```text
//! D_eff = (P_down - P_up) / (2 * P_base * shock)
//! C_eff = (P_up + P_down - 2 * P_base) / (P_base * shock^2)
//! ```
//!
//! where `shock` is the parallel rate bump in decimal (e.g., 0.0025 for 25 bp).

use crate::bond::Bond;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::metrics::MetricContext;

const DEFAULT_SHOCK_BPS: f64 = 25.0;

/// Internal effective duration and convexity result.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EffectiveDurationResult {
    pub duration: f64,
    pub convexity: f64,
}

#[derive(Debug, Clone, Copy)]
struct CachedEffectiveDuration {
    shock_bp: Option<f64>,
    result: EffectiveDurationResult,
}

/// Cached variant of [`effective_duration_convexity`] storing the result in
/// `context.ext` so sibling `DurationMod` and `Convexity` calculators under
/// `BondRiskBasis::CallableOas` share one set of three tree pricings instead
/// of repeating them (6 -> 3).
pub(crate) fn effective_duration_convexity_cached(
    context: &mut MetricContext,
    shock_bp: Option<f64>,
) -> Result<EffectiveDurationResult> {
    if let Some(cached) = context.ext::<CachedEffectiveDuration>()
        && cached.shock_bp == shock_bp
    {
        return Ok(cached.result);
    }
    let result = super::risk_view::with_bond_risk_view(context, |ctx| {
        effective_duration_convexity(ctx, shock_bp)
    })?;
    context.set_ext(CachedEffectiveDuration { shock_bp, result });
    Ok(result)
}

/// Calculate both effective duration and convexity in one pass (three
/// pricings) using parallel curve bumps.
///
/// For bonds without embedded options, the duration is very close to
/// modified duration. For bonds with call, put, or return-floor rights, the
/// option model captures the change in exercise behavior as rates shift.
fn effective_duration_convexity(
    context: &MetricContext,
    shock_bp: Option<f64>,
) -> Result<EffectiveDurationResult> {
    let shock_bp = shock_bp.unwrap_or(DEFAULT_SHOCK_BPS);
    let shock = shock_bp / 10_000.0;

    let risk_bond: &Bond = context.instrument_as()?;
    let base_price = context.reprice_instrument_raw(risk_bond, &context.curves, context.as_of)?;

    if !base_price.is_finite() || base_price == 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "effective duration/convexity is undefined for zero or non-finite base price ({base_price})"
        )));
    }

    let curve_id = option_risk_curve_id(risk_bond);
    let target = context.curves.curve_target(&curve_id)?;
    let market_up = context
        .curves
        .bump([target.clone().into_bump(BumpSpec::parallel_bp(shock_bp))])?;
    let market_down = context
        .curves
        .bump([target.into_bump(BumpSpec::parallel_bp(-shock_bp))])?;

    let price_up = context.reprice_instrument_raw(risk_bond, &market_up, context.as_of)?;
    let price_down = context.reprice_instrument_raw(risk_bond, &market_down, context.as_of)?;

    let duration = (price_down - price_up) / (2.0 * base_price * shock);
    let convexity = (price_up + price_down - 2.0 * base_price) / (base_price * shock * shock);

    Ok(EffectiveDurationResult {
        duration,
        convexity,
    })
}

pub(crate) fn option_risk_curve_id(bond: &Bond) -> CurveId {
    bond.instrument_pricing_overrides
        .model_config
        .tree_discount_curve_id
        .clone()
        .unwrap_or_else(|| bond.discount_curve_id.clone())
}

#[cfg(test)]
#[path = "tests/effective.rs"]
mod tests;
