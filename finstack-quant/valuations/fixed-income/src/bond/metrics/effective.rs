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
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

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
/// `context.ext` so sibling `EffectiveDuration` and `EffectiveConvexity`
/// calculators share one set of three repricings instead of repeating them.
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

/// Active rate curves bumped together in effective duration/convexity,
/// resolving linked overnight projections to their source curve without duplicates.
fn active_rate_curve_ids(
    bond: &Bond,
    market: &finstack_quant_core::market_data::context::MarketContext,
) -> Result<Vec<CurveId>> {
    use finstack_quant_valuations_core::instruments::Instrument;

    let deps = bond.market_dependencies()?.curves;
    let mut ids = Vec::new();
    for disc in &deps.discount_curves {
        if !ids.contains(disc) {
            ids.push(disc.clone());
        }
    }
    let tree_disc = option_risk_curve_id(bond);
    if !ids.contains(&tree_disc) {
        ids.push(tree_disc);
    }
    for fwd in &deps.forward_curves {
        let resolved = market.get_overnight_projection_source(fwd).unwrap_or(fwd);
        if !ids.contains(resolved) {
            ids.push(resolved.clone());
        }
    }
    Ok(ids)
}

/// Calculate both effective duration and convexity in one pass (three
/// pricings) using parallel curve bumps across all active rate sources.
///
/// Honors `BumpConfig.rate_bump_bp` when `shock_bp` is `None`.
fn effective_duration_convexity(
    context: &MetricContext,
    shock_bp: Option<f64>,
) -> Result<EffectiveDurationResult> {
    let shock_bp = match shock_bp {
        Some(bp) => bp,
        None => bump_config::resolve(context)?.rate_bump_bp,
    };
    if !shock_bp.is_finite() || shock_bp <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "effective duration/convexity requires finite positive rate bump in bp, got {shock_bp}"
        )));
    }
    let shock = shock_bp / 10_000.0;

    let risk_bond: &Bond = context.instrument_as()?;
    let base_price = context.reprice_instrument_raw(risk_bond, &context.curves, context.as_of)?;

    if !base_price.is_finite() || base_price <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "effective duration/convexity requires a strictly positive finite base price ({base_price})"
        )));
    }

    let curve_ids = active_rate_curve_ids(risk_bond, &context.curves)?;
    let up_bumps = curve_ids
        .iter()
        .map(|id| {
            context
                .curves
                .curve_target(id)
                .map(|target| target.into_bump(BumpSpec::parallel_bp(shock_bp)))
        })
        .collect::<Result<Vec<_>>>()?;
    let down_bumps = curve_ids
        .iter()
        .map(|id| {
            context
                .curves
                .curve_target(id)
                .map(|target| target.into_bump(BumpSpec::parallel_bp(-shock_bp)))
        })
        .collect::<Result<Vec<_>>>()?;
    let market_up = context.curves.bump(up_bumps)?;
    let market_down = context.curves.bump(down_bumps)?;

    let price_up = context.reprice_instrument_raw(risk_bond, &market_up, context.as_of)?;
    let price_down = context.reprice_instrument_raw(risk_bond, &market_down, context.as_of)?;

    let duration = (price_down - price_up) / (2.0 * base_price * shock);
    let convexity = (price_up + price_down - 2.0 * base_price) / (base_price * shock * shock);

    Ok(EffectiveDurationResult {
        duration,
        convexity,
    })
}

/// Effective duration calculator for bonds (registered under `effective_duration`).
pub(crate) struct EffectiveDurationCalculator;

impl MetricCalculator for EffectiveDurationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        Ok(effective_duration_convexity_cached(context, None)?.duration)
    }

    fn dynamic_dependencies<'a>(
        &'a self,
        context: &MetricContext,
    ) -> std::borrow::Cow<'a, [finstack_quant_valuations_core::metrics::MetricId]> {
        if context
            .instrument_as::<Bond>()
            .is_ok_and(|bond| super::risk_view::plain_rate_quote_requires_z_spread(context, bond))
        {
            std::borrow::Cow::Borrowed(&[
                finstack_quant_valuations_core::metrics::MetricId::ZSpread,
            ])
        } else {
            std::borrow::Cow::Borrowed(&[])
        }
    }
}

/// Effective convexity calculator for bonds (registered under `effective_convexity`).
pub(crate) struct EffectiveConvexityCalculator;

impl MetricCalculator for EffectiveConvexityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        Ok(effective_duration_convexity_cached(context, None)?.convexity)
    }

    fn dynamic_dependencies<'a>(
        &'a self,
        context: &MetricContext,
    ) -> std::borrow::Cow<'a, [finstack_quant_valuations_core::metrics::MetricId]> {
        EffectiveDurationCalculator.dynamic_dependencies(context)
    }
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
