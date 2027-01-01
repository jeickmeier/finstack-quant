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
use crate::bond::pricing::tree::lsmc;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Internal effective duration and convexity result, with optional paired-group
/// 95% Student-t CI half-widths for `RatesCredit` LSMC raw stencils
/// (VALUATIONS-BONDS-15 §6–§7).
#[derive(Debug, Clone, Copy)]
pub(crate) struct EffectiveDurationResult {
    pub duration: f64,
    pub convexity: f64,
    pub duration_stencil_ci: Option<f64>,
    pub convexity_stencil_ci: Option<f64>,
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

/// Base-centered three-node Fornberg unequal-grid stencil for effective
/// duration and unscaled effective convexity (VALUATIONS-BONDS-15 §6).
///
/// For actual rate offsets `-c, 0, +a` in annual decimal units (`a > 0`, `c > 0`):
/// ```text
/// u = (H_up - H_0) / a,   l = (H_0 - H_down) / c
/// D_eff = -(c * u + a * l) / ((a + c) * H_0)
/// C_eff =  2 * (u - l)     / ((a + c) * H_0)
/// ```
/// Reduces identically to `(H_down - H_up) / (2 * H_0 * h)` and
/// `(H_up + H_down - 2 * H_0) / (H_0 * h^2)` when `a == c == h`.
pub(crate) fn unequal_grid_effective_stencil(
    base_price: f64,
    price_up: f64,
    price_down: f64,
    down_shock: f64,
    up_shock: f64,
) -> Result<(f64, f64)> {
    if !base_price.is_finite() || base_price <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "effective duration/convexity requires a strictly positive finite base price ({base_price})"
        )));
    }
    if !down_shock.is_finite() || down_shock <= 0.0 || !up_shock.is_finite() || up_shock <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "effective stencil requires finite positive offsets, got down={down_shock}, up={up_shock}"
        )));
    }
    let span = up_shock + down_shock;
    let u = (price_up - base_price) / up_shock;
    let l = (base_price - price_down) / down_shock;
    let duration = -(down_shock * u + up_shock * l) / (span * base_price);
    let convexity = 2.0 * (u - l) / (span * base_price);
    if !duration.is_finite() || !convexity.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "effective stencil produced non-finite metrics: duration={duration}, convexity={convexity}"
        )));
    }
    Ok((duration, convexity))
}

/// Compute paired-group 95% Student-t CI half-widths for the raw first- and
/// second-order Fornberg stencils across matched LSMC logical estimators
/// (VALUATIONS-BONDS-15 §7).
fn paired_effective_stencil_cis(
    base_est: &[f64],
    up_est: &[f64],
    down_est: &[f64],
    down_shock: f64,
    up_shock: f64,
) -> Result<(f64, f64)> {
    let n = base_est.len();
    if n < 2 || up_est.len() != n || down_est.len() != n {
        return Err(finstack_quant_core::Error::Validation(format!(
            "paired effective LSMC stencils require matching estimator lengths >= 2 \
             (got base={}, up={}, down={})",
            base_est.len(),
            up_est.len(),
            down_est.len()
        )));
    }
    let span = up_shock + down_shock;
    let mut d1_stats = OnlineStats::new();
    let mut d2_stats = OnlineStats::new();
    for i in 0..n {
        let u = (up_est[i] - base_est[i]) / up_shock;
        let l = (base_est[i] - down_est[i]) / down_shock;
        let raw_d1 = -(down_shock * u + up_shock * l) / span;
        let raw_d2 = 2.0 * (u - l) / span;
        d1_stats.update(raw_d1)?;
        d2_stats.update(raw_d2)?;
    }
    let d1_ci = d1_stats.get_ci_half_width(0.05)?.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "could not compute paired LSMC 95% Student-t CI for effective duration stencil".into(),
        )
    })?;
    let d2_ci = d2_stats.get_ci_half_width(0.05)?.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "could not compute paired LSMC 95% Student-t CI for effective convexity stencil".into(),
        )
    })?;
    if !d1_ci.is_finite() || !d2_ci.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "paired effective LSMC stencil CI produced non-finite value (d1_ci={d1_ci}, d2_ci={d2_ci})"
        )));
    }
    Ok((d1_ci, d2_ci))
}

/// Calculate both effective duration and convexity in one pass (three
/// pricings) using parallel curve bumps across all active rate sources.
///
/// Honors `bond.effective_shocks_bp` when set (unequal-grid three-node stencil
/// per VALUATIONS-BONDS-15 §6), falling back to symmetric
/// `BumpConfig.rate_bump_bp` when `shock_bp` is `None`.
fn effective_duration_convexity(
    context: &MetricContext,
    shock_bp: Option<f64>,
) -> Result<EffectiveDurationResult> {
    let bond: &Bond = context.instrument_as()?;
    let (down_bp, up_bp) = match (shock_bp, bond.effective_shocks_bp) {
        (Some(bp), _) => (bp, bp),
        (None, Some((down, up))) => (down, up),
        (None, None) => {
            let bp = bump_config::resolve(context)?.rate_bump_bp;
            (bp, bp)
        }
    };
    effective_duration_convexity_with_shocks(context, down_bp, up_bp)
}

/// Unequal-grid three-node effective duration and convexity with explicit
/// downward and upward rate shock widths in basis points
/// (VALUATIONS-BONDS-15 §6–§7).
pub(crate) fn effective_duration_convexity_with_shocks(
    context: &MetricContext,
    down_shock_bp: f64,
    up_shock_bp: f64,
) -> Result<EffectiveDurationResult> {
    if !down_shock_bp.is_finite()
        || down_shock_bp <= 0.0
        || !up_shock_bp.is_finite()
        || up_shock_bp <= 0.0
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "effective duration/convexity requires finite positive rate bumps in bp, \
             got down={down_shock_bp}, up={up_shock_bp}"
        )));
    }
    let down_shock = down_shock_bp / 10_000.0;
    let up_shock = up_shock_bp / 10_000.0;

    let risk_bond: &Bond = context.instrument_as()?;
    let target_ci = risk_bond
        .instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width;
    let (base_price, base_est) = lsmc::capture_estimators(|| {
        context.reprice_instrument_raw(risk_bond, &context.curves, context.as_of)
    })?;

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
                .map(|target| target.into_bump(BumpSpec::parallel_bp(up_shock_bp)))
        })
        .collect::<Result<Vec<_>>>()?;
    let down_bumps = curve_ids
        .iter()
        .map(|id| {
            context
                .curves
                .curve_target(id)
                .map(|target| target.into_bump(BumpSpec::parallel_bp(-down_shock_bp)))
        })
        .collect::<Result<Vec<_>>>()?;
    let market_up = context.curves.bump(up_bumps)?;
    let market_down = context.curves.bump(down_bumps)?;

    let (price_up, up_est) = lsmc::capture_estimators(|| {
        context.reprice_instrument_raw(risk_bond, &market_up, context.as_of)
    })?;
    let (price_down, down_est) = lsmc::capture_estimators(|| {
        context.reprice_instrument_raw(risk_bond, &market_down, context.as_of)
    })?;

    let (duration, convexity) =
        unequal_grid_effective_stencil(base_price, price_up, price_down, down_shock, up_shock)?;

    let (duration_stencil_ci, convexity_stencil_ci) = match (base_est, up_est, down_est) {
        (None, None, None) => (None, None),
        (b, u, d) => {
            let len = b.as_ref().or(u.as_ref()).or(d.as_ref()).map_or(0, Vec::len);
            let bv = b.unwrap_or_else(|| vec![base_price; len]);
            let uv = u.unwrap_or_else(|| vec![price_up; len]);
            let dv = d.unwrap_or_else(|| vec![price_down; len]);
            let (d1_ci, d2_ci) = paired_effective_stencil_cis(&bv, &uv, &dv, down_shock, up_shock)?;
            if let Some(target) = target_ci {
                // Convert raw currency-per-decimal-rate CI to 1 bp units (`* 1e-4`)
                // when gating against `mc_target_ci_half_width` (currency units).
                let d1_bp_ci = d1_ci * 1e-4;
                if d1_bp_ci > target {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "effective_duration paired LSMC 95% Student-t CI half-width \
                         ({d1_bp_ci} per bp) exceeds mc_target_ci_half_width ({target})"
                    )));
                }
            }
            (Some(d1_ci), Some(d2_ci))
        }
    };

    Ok(EffectiveDurationResult {
        duration,
        convexity,
        duration_stencil_ci,
        convexity_stencil_ci,
    })
}

/// Effective duration calculator for bonds (registered under `effective_duration`).
pub(crate) struct EffectiveDurationCalculator;

impl MetricCalculator for EffectiveDurationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let res = effective_duration_convexity_cached(context, None)?;
        if let Some(ci) = res.duration_stencil_ci {
            context.insert_computed(
                MetricId::custom("effective_duration_stencil_ci_half_width"),
                ci,
            )?;
        }
        Ok(res.duration)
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
        let res = effective_duration_convexity_cached(context, None)?;
        if let Some(ci) = res.convexity_stencil_ci {
            context.insert_computed(
                MetricId::custom("effective_convexity_stencil_ci_half_width"),
                ci,
            )?;
        }
        Ok(res.convexity)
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
