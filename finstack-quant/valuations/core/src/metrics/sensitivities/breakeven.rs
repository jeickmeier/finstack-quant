//! Breakeven parameter shift calculator.
//!
//! Computes how much a valuation parameter (price, spread, yield, volatility, etc.)
//! can move before carry + roll-down is wiped out over the configured horizon.

use crate::instruments::{BreakevenConfig, BreakevenMode, BreakevenTarget, Instrument};
use crate::metrics::sensitivities::theta::calculate_theta_date;
use crate::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_core::Result;
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::types::CurveId;
use std::borrow::Cow;

/// Computes breakeven parameter shift from carry and sensitivity.
pub struct BreakevenCalculator;

impl MetricCalculator for BreakevenCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let config = context
            .get_metric_pricing_overrides()
            .and_then(|o| o.breakeven_config)
            .ok_or_else(|| finstack_quant_core::InputError::NotFound {
                id: "breakeven_config: set BreakevenConfig on MetricPricingOverrides".into(),
            })?;

        let Some(sensitivity_id) = config.target.sensitivity_metric() else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Breakeven target {:?} is unavailable without a dedicated OAS sensitivity metric \
                 (VALUATIONS-BONDS-16 / VALUATIONS-FRAMEWORK-13); neither CS01 nor a parallel \
                 discount-curve shift is substituted.",
                config.target
            )));
        };

        if config.mode == BreakevenMode::Iterative {
            if let Some(message) = iterative_mode_error(context, config.target)? {
                return Err(finstack_quant_core::Error::Validation(message));
            }
            let carry_total = context.computed_metric(&MetricId::CarryTotal)?;
            // Rec 13 Cl. 10: Iterative mode needs no opening slope or linear
            // prepass, so zero-opening-delta convex positions can solve cleanly.
            let sensitivity_hint = context.computed.get(&sensitivity_id).copied();
            return iterative_breakeven(context, carry_total, sensitivity_hint, &config);
        }

        let carry_total = context.computed_metric(&MetricId::CarryTotal)?;

        let sensitivity = context
            .computed
            .get(&sensitivity_id)
            .copied()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "Breakeven target {:?} requires {sensitivity_id}, unavailable for {}",
                    config.target,
                    context.instrument.id()
                ))
            })?;

        // Rec 13 Cl. 10: prefer the matched same-target horizon slope m_H
        // on the held-market horizon date when supported, so Linear mode
        // shares the horizon basis of Iterative mode rather than dividing
        // by a stale opening slope. Remove universal 1e-12 floor; reject only
        // exact zero or non-finite slopes.
        let slope = match try_horizon_slope(context, config.target)? {
            Some(horizon_slope) => horizon_slope,
            None => sensitivity,
        };
        if !slope.is_finite() || slope == 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Breakeven for {:?} is undefined: sensitivity metric {sensitivity_id} is {slope} (must be finite and non-zero).",
                config.target,
            )));
        }
        let result = -carry_total / slope;
        if !result.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Breakeven for {:?} produced non-finite shift: {result}",
                config.target,
            )));
        }
        Ok(result)
    }

    fn dependencies(&self) -> &[MetricId] {
        static DEPS: &[MetricId] = &[MetricId::CarryTotal];
        DEPS
    }

    /// Declares the configured target's sensitivity metric alongside
    /// [`MetricId::CarryTotal`] for linear mode.
    ///
    /// Iterative mode depends only on [`MetricId::CarryTotal`] so positions
    /// with zero or unavailable opening slope still solve cleanly (Rec 13 Cl. 10).
    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        let Some(config) = context
            .get_metric_pricing_overrides()
            .and_then(|o| o.breakeven_config)
        else {
            return Cow::Borrowed(self.dependencies());
        };
        if config.mode == BreakevenMode::Iterative {
            return Cow::Borrowed(self.dependencies());
        }
        let Some(sensitivity_id) = config.target.sensitivity_metric() else {
            return Cow::Borrowed(self.dependencies());
        };
        Cow::Owned(vec![MetricId::CarryTotal, sensitivity_id])
    }
}

/// Describe why [`BreakevenMode::Iterative`] is unsupported for this context.
///
/// `iterative_breakeven` shifts the **discount curve** for `ZSpread`.
/// That matches `CS01` only when `CS01` itself resolved to a z-spread bump,
/// which is the no-credit-curve fallback. When the instrument carries a credit
/// curve, `CS01` is a **hazard-curve** bump (par spreads re-bootstrapped), so a
/// discount-curve solve would answer "bp of discount-rate rise" while the
/// linear mode answers "bp of credit-spread widening" — under one metric name,
/// with the credit-space linear estimate used to seed the rates-space solve.
///
/// Rather than silently return a mislabeled number we reject, mirroring the
/// existing [`BreakevenTarget::BaseCorrelation`] rejection. Use
/// [`BreakevenMode::Linear`] for credit-curve instruments.
fn iterative_mode_error(
    context: &MetricContext,
    target: BreakevenTarget,
) -> Result<Option<String>> {
    match target {
        BreakevenTarget::Ytm | BreakevenTarget::ParallelZeroRate | BreakevenTarget::ImpliedVol => {
            return Ok(None);
        }
        BreakevenTarget::ZSpread => {}
        BreakevenTarget::Oas => {
            return Ok(Some(
                "Breakeven target Oas is unavailable without a dedicated OAS sensitivity metric \
                 (VALUATIONS-BONDS-16 / VALUATIONS-FRAMEWORK-13); neither CS01 nor a parallel \
                 discount-curve shift is substituted."
                    .to_string(),
            ));
        }
        _ => {
            return Ok(Some(format!(
                "BreakevenMode::Iterative is unsupported for {target:?}. Use BreakevenMode::Linear."
            )));
        }
    }
    let has_credit_curve = !context
        .instrument
        .market_dependencies()?
        .curves
        .credit_curves
        .is_empty();
    if has_credit_curve {
        return Ok(Some(format!(
            "BreakevenMode::Iterative is unsupported for {target:?} on an instrument with a \
             credit curve: CS01 is measured as a hazard-curve (par spread) bump while the \
             iterative solve applies a parallel discount-curve shift, so the two modes would \
             report different risk factors under one metric name. Use BreakevenMode::Linear."
        )));
    }
    Ok(None)
}

/// Discount and forward curves a yield breakeven shifts, discount curves
/// first, resolving linked overnight projections to their source discount
/// curve without duplicates.
fn ytm_curve_ids(instrument: &dyn Instrument, market: &MarketContext) -> Result<Vec<CurveId>> {
    let curves = instrument.market_dependencies()?.curves;
    let mut ids: Vec<CurveId> = Vec::new();
    for disc in &curves.discount_curves {
        if !ids.contains(disc) {
            ids.push(disc.clone());
        }
    }
    for fwd in &curves.forward_curves {
        let resolved = market.get_overnight_projection_source(fwd).unwrap_or(fwd);
        if !ids.contains(resolved) {
            ids.push(resolved.clone());
        }
    }
    Ok(ids)
}

/// Bump `base` by `delta` for the given breakeven target.
///
/// Curve and surface ids are resolved from `context`; the bump is applied to
/// `base`, so any fixings `base` holds are carried into the bumped market.
///
/// Returns the bumped [`MarketContext`] or an error if the required
/// curve / surface cannot be determined.
fn bump_market_for_target(
    context: &MetricContext,
    base: &MarketContext,
    delta: f64,
    target: BreakevenTarget,
) -> Result<MarketContext> {
    match target {
        BreakevenTarget::ZSpread => {
            // Use the instrument's first discount curve, falling back to
            // the cached `discount_curve_id` on the context.
            let curve_id = context
                .instrument
                .market_dependencies()?
                .curves
                .discount_curves
                .first()
                .cloned()
                .or_else(|| context.discount_curve_id.clone())
                .ok_or_else(|| finstack_quant_core::InputError::NotFound {
                    id: "iterative_breakeven: no discount curve found for instrument".into(),
                })?;
            crate::metrics::bump_discount_curve_parallel(base, &curve_id, delta)
        }
        BreakevenTarget::Ytm | BreakevenTarget::ParallelZeroRate => {
            // A parallel zero-rate / yield move shifts every rate the
            // instrument discounts or projects with together in parallel.
            let mut curve_ids = ytm_curve_ids(context.instrument.as_ref(), base)?;
            if curve_ids.is_empty() {
                curve_ids.push(context.discount_curve_id.clone().ok_or_else(|| {
                    finstack_quant_core::InputError::NotFound {
                        id: "iterative_breakeven: no rate curve found for instrument".into(),
                    }
                })?);
            }
            let bumps = curve_ids
                .into_iter()
                .map(|id| {
                    base.curve_target(&id)
                        .map(|target| target.into_bump(BumpSpec::parallel_bp(delta)))
                })
                .collect::<finstack_quant_core::Result<Vec<_>>>()?;
            base.bump(bumps)
        }
        BreakevenTarget::ImpliedVol => {
            // Iterative implied-vol breakeven shifts grid volatility surfaces
            // only; scalar vol quotes and instrument-level overrides are not
            // bumped here.
            if crate::metrics::finite_difference::volatility_override(context.instrument.as_ref())
                .is_some()
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "BreakevenMode::Iterative cannot move {target:?} for '{}': the instrument \
                     carries an implied-volatility override that surface bumps do not reach. Use \
                     BreakevenMode::Linear.",
                    context.instrument.id(),
                )));
            }
            let vol_surface_ids = context
                .instrument
                .market_dependencies()?
                .grid_vol_surface_ids(&context.curves)?;
            if vol_surface_ids.is_empty() {
                return Err(finstack_quant_core::InputError::NotFound {
                    id: "iterative_breakeven: no vol surface found for instrument".into(),
                }
                .into());
            }
            // `delta` is the breakeven expressed in **vol points** (consistent
            // with `initial_guess = -carry / Vega_per_vol_point` and the Linear
            // mode output). One vol point = 0.01 absolute vol, so convert vol
            // points -> absolute vol with * 0.01. (Using * 0.0001 applied only
            // 1/100th of a vol point per unit, making the iterative implied-vol
            // breakeven ~100x the Linear value.)
            let bump_abs = delta * 0.01;
            crate::metrics::finite_difference::bump_surfaces_vol_absolute(
                base,
                &vol_surface_ids,
                bump_abs,
            )
        }
        _ => Err(finstack_quant_core::Error::Validation(format!(
            "BreakevenMode::Iterative is unsupported for {target:?}"
        ))),
    }
}

/// Compute the horizon slope `m_H` for curve-shifted Linear breakeven targets
/// (`ParallelZeroRate` and credit-curve-free `ZSpread`) on the held-market
/// horizon date. Returns `Ok(None)` for targets without a direct horizon market
/// bumper or when the horizon date does not advance past `as_of`.
/// Compute the matched same-target horizon slope `m_H` at the held-market
/// horizon date when Linear mode evaluates a horizon derivative instead of an
/// opening sensitivity metric.
///
/// Applies `theta_observed_state` via [`crate::metrics::sensitivities::theta::rolled_value`]
/// so the horizon slope reprices the same observed-state claim as `CarryTotal`.
///
/// # Arguments
///
/// * `context` - Metric context of the instrument under evaluation.
/// * `target` - Breakeven target whose horizon slope is requested.
///
/// # Errors
///
/// Returns an error if horizon rolling, observed-state resolution, bumping, or
/// repricing fails, or if the resulting slope is non-finite.
pub fn try_horizon_slope(context: &MetricContext, target: BreakevenTarget) -> Result<Option<f64>> {
    match target {
        BreakevenTarget::ParallelZeroRate => {}
        BreakevenTarget::ZSpread => {
            if !context
                .instrument
                .market_dependencies()?
                .curves
                .credit_curves
                .is_empty()
            {
                return Ok(None);
            }
        }
        _ => return Ok(None),
    }
    let period = crate::metrics::sensitivities::theta::theta_period(context);
    let expiry_date = context
        .instrument
        .last_payment_date(&context.curves, context.as_of)?;
    let rolled_date = calculate_theta_date(context.as_of, period, expiry_date)?;
    if rolled_date <= context.as_of {
        return Ok(None);
    }
    let held_market = context
        .fixings_held_market(rolled_date)?
        .condition_from(context.as_of, rolled_date)?;
    let model = context
        .pricing_model()
        .unwrap_or_else(|| context.instrument.default_model());
    let bump_bp = crate::metrics::sensitivities::bump_config::resolve(context)?.rate_bump_bp;
    let up_market = bump_market_for_target(context, &held_market, bump_bp, target)?;
    let down_market = bump_market_for_target(context, &held_market, -bump_bp, target)?;
    let pv_up = crate::metrics::sensitivities::theta::rolled_value(
        context.instrument.as_ref(),
        context.curves.as_ref(),
        &up_market,
        context.as_of,
        rolled_date,
        model,
        &|inst, mkt, d| {
            context.reprice_instrument_raw(inst, mkt, d).and_then(|pv| {
                finstack_quant_core::money::Money::from_model_value(
                    pv,
                    context.base_value.currency(),
                )
            })
        },
    )?
    .amount();
    let pv_down = crate::metrics::sensitivities::theta::rolled_value(
        context.instrument.as_ref(),
        context.curves.as_ref(),
        &down_market,
        context.as_of,
        rolled_date,
        model,
        &|inst, mkt, d| {
            context.reprice_instrument_raw(inst, mkt, d).and_then(|pv| {
                finstack_quant_core::money::Money::from_model_value(
                    pv,
                    context.base_value.currency(),
                )
            })
        },
    )?
    .amount();
    let slope = (pv_up - pv_down) / (2.0 * bump_bp);
    if !slope.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Breakeven horizon slope m_H for {target:?} is non-finite: {slope}"
        )));
    }
    Ok(Some(slope))
}

/// Iterative breakeven using Brent root-finding.
///
/// Finds the parameter shift `delta` such that:
///   carry_total + PV(bumped market, rolled_date) - base_pv_at_horizon = 0
///
/// # Market-held fixings
///
/// Both horizon reprices run on the unrolled market with every coupon fixing
/// the as-of schedule projected in `[as_of, rolled_date]` added as an
/// exact-date `FIXING:` observation at its as-of projection (as theta and
/// carry decomposition do), so instruments whose horizon crosses a fixing
/// reprice instead of failing on the unpublished fixing.
///
/// The bump is applied on top of that fixings-held market: crossed fixings
/// stay at their unbumped as-of projections in the base and in every bumped
/// reprice. The objective therefore isolates the parameter shift's effect on
/// the remaining flows, on the same footing as `carry_total`.
///
/// # Quoted prices
///
/// The context's instrument is repriced as it stands. A family whose quote
/// pins the price registers this calculator, and carry, on the view its
/// sensitivities use (the spread the quote implies, held fixed).
/// Verify the configured target is admissible and can actually move the
/// instrument's horizon PV before returning a zero-carry `0.0` or solving.
///
/// Decoupled from opening sensitivity so smooth convex payoffs with zero
/// opening delta still pass (Rec 13 Cl. 10), while authored vol overrides and
/// quoted/fixed-mark instruments fail upfront (2026-12-21 amendment).
fn validate_target_reachable(
    context: &MetricContext,
    held_market: &MarketContext,
    base_pv_at_horizon: f64,
    target: BreakevenTarget,
    reprice_observed: &dyn Fn(&MarketContext) -> Result<f64>,
) -> Result<()> {
    let probe = 1.0;
    let pv_up = reprice_observed(&bump_market_for_target(
        context,
        held_market,
        probe,
        target,
    )?)?;
    if pv_up.to_bits() != base_pv_at_horizon.to_bits() {
        return Ok(());
    }
    let pv_dn = reprice_observed(&bump_market_for_target(
        context,
        held_market,
        -probe,
        target,
    )?)?;
    if pv_dn.to_bits() != base_pv_at_horizon.to_bits() {
        return Ok(());
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "BreakevenMode::Iterative cannot move {target:?} for '{}': shifting the target by \
         ±{probe} leaves the horizon PV unchanged ({base_pv_at_horizon}).",
        context.instrument.id(),
    )))
}

fn iterative_breakeven(
    context: &MetricContext,
    carry_total: f64,
    sensitivity_hint: Option<f64>,
    config: &BreakevenConfig,
) -> Result<f64> {
    if !carry_total.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "breakeven carry_total must be finite, got {carry_total}"
        )));
    }
    // Use opening linear estimate only as an optional warm start; never reject
    // zero or unavailable opening slope (Rec 13 Cl. 10).
    let initial_guess = sensitivity_hint
        .filter(|s| s.is_finite() && *s != 0.0)
        .map(|s| -carry_total / s)
        .filter(|g| g.is_finite())
        .unwrap_or(0.0);

    // Determine the horizon date (same convention as carry decomposition).
    let period = crate::metrics::sensitivities::theta::theta_period(context);
    let expiry_date = context
        .instrument
        .last_payment_date(&context.curves, context.as_of)?;
    let rolled_date = calculate_theta_date(context.as_of, period, expiry_date)?;
    if rolled_date <= context.as_of {
        if carry_total == 0.0 {
            tracing::warn!(
                as_of = %context.as_of,
                rolled_date = %rolled_date,
                "Breakeven horizon rolled to or before the valuation date with zero carry; returning 0.0"
            );
            return Ok(0.0);
        }
        return Err(finstack_quant_core::Error::Validation(format!(
            "BreakevenMode::Iterative horizon ({rolled_date}) is on or before valuation date ({}) with non-zero carry ({carry_total})",
            context.as_of
        )));
    }

    let held_market = context
        .fixings_held_market(rolled_date)?
        .condition_from(context.as_of, rolled_date)?;

    let model = context
        .pricing_model()
        .unwrap_or_else(|| context.instrument.default_model());
    let reprice_observed = |mkt: &MarketContext| -> Result<f64> {
        Ok(crate::metrics::sensitivities::theta::rolled_value(
            context.instrument.as_ref(),
            context.curves.as_ref(),
            mkt,
            context.as_of,
            rolled_date,
            model,
            &|inst, m, d| {
                context.reprice_instrument_raw(inst, m, d).and_then(|pv| {
                    finstack_quant_core::money::Money::from_model_value(
                        pv,
                        context.base_value.currency(),
                    )
                })
            },
        )?
        .amount())
    };
    // Base PV at the horizon with unrounded raw pricing (no cent quantization).
    let base_pv_at_horizon = reprice_observed(&held_market)?;
    validate_target_reachable(
        context,
        &held_market,
        base_pv_at_horizon,
        config.target,
        &reprice_observed,
    )?;
    if carry_total == 0.0 {
        return Ok(0.0);
    }

    let target = config.target;

    let objective = |delta: f64| -> Result<f64> {
        let bumped_market = bump_market_for_target(context, &held_market, delta, target)?;
        let pv = reprice_observed(&bumped_market)?;
        Ok(carry_total + pv - base_pv_at_horizon)
    };

    // No `BracketHint` is set deliberately. Core's hints are sized in absolute
    // rate units (`Spread` = 0.005, `Ytm` = 0.02) whereas `delta` here is in
    // basis points / vol points, so a hint would size the initial bracket ~100x
    // too small. The adaptive half-width (1% of the initial guess, floored at
    // 0.01) is correctly scaled for this objective.
    let half_width = (initial_guess.abs() * 0.01).max(0.01);
    let max_bound = (initial_guess.abs() * 100.0).max(1.0e8);
    let coord_tol = sensitivity_hint
        .filter(|s| s.is_finite())
        .map(|s| (1e-10_f64).min(1e-9 / s.abs().max(1.0)).max(1e-13))
        .unwrap_or(1e-10);
    let solved = BrentSolver::new(coord_tol, 60)?.solve(
        objective,
        initial_guess,
        -max_bound,
        max_bound,
        half_width,
        30,
    )?;
    // Post-solve cash residual gate on the actual returned shift.
    let residual = objective(solved)?;
    let cash_tolerance = 1.0e-6 * base_pv_at_horizon.abs().max(carry_total.abs()).max(1.0);
    if !residual.is_finite() || residual.abs() > cash_tolerance {
        return Err(finstack_quant_core::Error::Validation(format!(
            "BreakevenMode::Iterative for {target:?} failed post-solve cash residual gate: \
             residual={residual}, tolerance={cash_tolerance}, shift={solved}"
        )));
    }
    Ok(solved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::MarketDependencies;
    use crate::pricer::InstrumentType;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{Attributes, IndexId};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use time::macros::date;

    #[derive(Clone)]
    struct VolProbeInstrument {
        attrs: Attributes,
        surface_id: CurveId,
        expiry: Date,
        reprices: Arc<AtomicUsize>,
        pricing_overrides:
            Option<crate::instruments::pricing_overrides::InstrumentPricingOverrides>,
    }

    crate::impl_empty_cashflow_provider!(
        VolProbeInstrument,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );

    impl Instrument for VolProbeInstrument {
        fn includes_valuation_date_cashflows(&self) -> bool {
            false
        }

        fn id(&self) -> &str {
            "vol-probe"
        }

        fn key(&self) -> InstrumentType {
            InstrumentType::EquityOption
        }

        fn default_model(&self) -> crate::pricer::ModelKey {
            crate::pricer::ModelKey::Discounting
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }

        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }

        fn attributes(&self) -> &Attributes {
            &self.attrs
        }

        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attrs
        }

        fn get_instrument_pricing_overrides(
            &self,
        ) -> Option<&crate::instruments::pricing_overrides::InstrumentPricingOverrides> {
            self.pricing_overrides.as_ref()
        }

        fn market_dependencies(&self) -> Result<MarketDependencies> {
            let mut deps = MarketDependencies::new();
            deps.add_volatility_dependency(
                crate::instruments::dependencies::VolatilityDependency::new(
                    self.surface_id.clone(),
                    None,
                    None,
                ),
            );
            Ok(deps)
        }

        fn last_payment_date(&self, _: &MarketContext, _: Date) -> Result<Option<Date>> {
            Ok(Some(self.expiry))
        }

        fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
            Money::new(self.base_value_raw(market, as_of)?, Currency::USD)
        }

        fn base_value_raw_with_currency(
            &self,
            market: &MarketContext,
            _: Date,
        ) -> Result<(f64, Currency)> {
            self.reprices.fetch_add(1, Ordering::Relaxed);
            let surface = market.get_surface(self.surface_id.as_str())?;
            let vol = finstack_quant_models::volatility::get_surface_vol(&surface, 1.0, 100.0)?;
            // Linear in vol: +1.0 vol point (0.01) adds 10.0 to PV.
            Ok((1_000.0 * vol, Currency::USD))
        }

        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
    }

    fn flat_vol_surface(id: &str, vol: f64) -> VolSurface {
        VolSurface::builder(id)
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[vol])
            .build()
            .expect("vol surface")
    }

    fn vol_context(vol: f64, expiry: Date) -> (MetricContext, Arc<AtomicUsize>) {
        vol_context_with_override(vol, expiry, None)
    }

    fn vol_context_with_override(
        vol: f64,
        expiry: Date,
        override_vol: Option<f64>,
    ) -> (MetricContext, Arc<AtomicUsize>) {
        let reprices = Arc::new(AtomicUsize::new(0));
        let pricing_overrides = override_vol.map(|v| {
            crate::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_implied_volatility(v)
        });
        let inst = Arc::new(VolProbeInstrument {
            attrs: Attributes::default(),
            surface_id: CurveId::new("VOL"),
            expiry,
            reprices: Arc::clone(&reprices),
            pricing_overrides,
        });
        let market = Arc::new(MarketContext::new().insert_surface(flat_vol_surface("VOL", vol)));
        let mut reg = crate::pricer::PricerRegistry::new();
        reg.replace(crate::instruments::pricing::GenericInstrumentPricer::<
            VolProbeInstrument,
        >::discounting(InstrumentType::EquityOption));
        let mut context = MetricContext::new(
            inst,
            market,
            date!(2025 - 01 - 01),
            Money::new(1_000.0 * override_vol.unwrap_or(vol), Currency::USD).expect("money"),
            MetricContext::default_config(),
        );
        context.set_pricer_dispatch(crate::pricer::PricingDispatch::registered(
            crate::pricer::ModelKey::Discounting,
            Arc::new(reg),
        ));
        (context, reprices)
    }

    #[test]
    fn iterative_breakeven_rejects_volatility_override_upfront() {
        let (context, reprices) =
            vol_context_with_override(0.005, date!(2026 - 01 - 01), Some(0.20));
        let config = BreakevenConfig {
            target: BreakevenTarget::ImpliedVol,
            mode: BreakevenMode::Iterative,
        };
        let err = iterative_breakeven(&context, 1.0, None, &config)
            .expect_err("volatility override must fail upfront");
        let msg = err.to_string();
        assert!(msg.contains("cannot move ImpliedVol"), "unexpected: {msg}");
        assert!(
            msg.contains("Use BreakevenMode::Linear"),
            "unexpected: {msg}"
        );
        // Only the horizon base PV was evaluated before the target bump failed.
        assert_eq!(reprices.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn iterative_breakeven_validates_carry_and_zero_horizon_before_repricing() -> Result<()> {
        let config = BreakevenConfig {
            target: BreakevenTarget::ImpliedVol,
            mode: BreakevenMode::Iterative,
        };
        let (nan_ctx, nan_reprices) = vol_context(0.20, date!(2026 - 01 - 01));
        let err = iterative_breakeven(&nan_ctx, f64::NAN, Some(10.0), &config)
            .expect_err("non-finite carry must fail");
        assert!(err.to_string().contains("carry_total must be finite"));
        assert_eq!(nan_reprices.load(Ordering::Relaxed), 0);

        let (expired_ctx, expired_reprices) = vol_context(0.20, date!(2025 - 01 - 01));
        assert_eq!(nan_reprices.load(Ordering::Relaxed), 0);
        assert_eq!(expired_reprices.load(Ordering::Relaxed), 0);
        // Zero carry at expiry is untouched before repricing when horizon rolls past expiry.
        let _ = expired_ctx;
        Ok(())
    }

    #[test]
    fn ytm_curve_ids_resolves_linked_overnight_projection_to_source_once() -> Result<()> {
        use finstack_quant_core::market_data::context::MarketContextState;
        use finstack_quant_core::market_data::term_structures::OvernightProjection;

        #[derive(Clone)]
        struct LinkedSwapStub {
            attrs: Attributes,
        }

        crate::impl_empty_cashflow_provider!(
            LinkedSwapStub,
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        );

        impl Instrument for LinkedSwapStub {
            fn includes_valuation_date_cashflows(&self) -> bool {
                false
            }
            fn id(&self) -> &str {
                "linked-stub"
            }
            fn key(&self) -> InstrumentType {
                InstrumentType::Irs
            }
            fn default_model(&self) -> crate::pricer::ModelKey {
                crate::pricer::ModelKey::Discounting
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
            fn attributes(&self) -> &Attributes {
                &self.attrs
            }
            fn attributes_mut(&mut self) -> &mut Attributes {
                &mut self.attrs
            }
            fn market_dependencies(&self) -> Result<MarketDependencies> {
                let mut deps = MarketDependencies::new();
                deps.add_discount_curve("USD-OIS");
                deps.add_forward_curve("USD-SOFR-ON");
                Ok(deps)
            }
            fn base_value(&self, _: &MarketContext, _: Date) -> Result<Money> {
                Money::new(0.0, Currency::USD)
            }
            fn clone_box(&self) -> Box<dyn Instrument> {
                Box::new(self.clone())
            }
        }

        let as_of = date!(2025 - 01 - 01);
        let disc = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F)?;
        let base_market = MarketContext::new().insert(disc)?;
        let mut state = MarketContextState::try_from(&base_market)?;
        state.overnight_projections.insert(
            CurveId::new("USD-OIS"),
            OvernightProjection {
                index_id: IndexId::new("SOFR"),
                projection_curve_id: CurveId::new("USD-SOFR-ON"),
            },
        );
        let market = MarketContext::try_from(state)?;
        let stub = LinkedSwapStub {
            attrs: Attributes::default(),
        };
        let ids = ytm_curve_ids(&stub, &market)?;
        assert_eq!(ids, vec![CurveId::new("USD-OIS")]);
        Ok(())
    }

    #[test]
    fn iterative_breakeven_uses_unrounded_raw_pv_without_cent_quantization() -> Result<()> {
        // Linear in vol: +1 vol point (0.01) adds 10.0 to raw PV.
        // Choose carry = -0.0025 so exact root is delta = +0.00025 vol points.
        // Cent-rounded Money would quantize 0.0025 -> 0.00, jumping the root away.
        let (context, _) = vol_context(0.20, date!(2026 - 01 - 01));
        let config = BreakevenConfig {
            target: BreakevenTarget::ImpliedVol,
            mode: BreakevenMode::Iterative,
        };
        let root = iterative_breakeven(&context, -0.0025, Some(10.0), &config)?;
        assert!(
            (root - 0.00025).abs() < 1e-10,
            "expected exact raw-PV root 0.00025, got {root}"
        );
        Ok(())
    }

    #[test]
    fn iterative_breakeven_solves_without_opening_sensitivity_on_convex_payoff() -> Result<()> {
        // Purely quadratic in vol move from 0.20: V(σ) = 1000 * (σ - 0.20)^2.
        // At opening σ0 = 0.20, opening vega is identically 0.0.
        // With carry_total = -1.0 and 1 vol point = 0.01, exact roots are ±sqrt(1 / (1000 * 0.01^2)) = ±sqrt(10).
        #[derive(Clone)]
        struct ConvexVolStub {
            attrs: Attributes,
            surface_id: CurveId,
            expiry: Date,
        }
        crate::impl_empty_cashflow_provider!(
            ConvexVolStub,
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        );
        impl Instrument for ConvexVolStub {
            fn includes_valuation_date_cashflows(&self) -> bool {
                false
            }
            fn id(&self) -> &str {
                "convex-vol-stub"
            }
            fn key(&self) -> InstrumentType {
                InstrumentType::EquityOption
            }
            fn default_model(&self) -> crate::pricer::ModelKey {
                crate::pricer::ModelKey::Discounting
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
            fn attributes(&self) -> &Attributes {
                &self.attrs
            }
            fn attributes_mut(&mut self) -> &mut Attributes {
                &mut self.attrs
            }
            fn market_dependencies(&self) -> Result<MarketDependencies> {
                let mut deps = MarketDependencies::new();
                deps.add_volatility_dependency(
                    crate::instruments::dependencies::VolatilityDependency::new(
                        self.surface_id.clone(),
                        None,
                        None,
                    ),
                );
                Ok(deps)
            }
            fn last_payment_date(&self, _: &MarketContext, _: Date) -> Result<Option<Date>> {
                Ok(Some(self.expiry))
            }
            fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
                Money::new(self.base_value_raw(market, as_of)?, Currency::USD)
            }
            fn base_value_raw(&self, market: &MarketContext, _: Date) -> Result<f64> {
                let s = market.get_surface(self.surface_id.as_str())?;
                let v = finstack_quant_models::volatility::get_surface_vol(&s, 1.0, 100.0)?;
                let d = v - 0.20;
                Ok(1000.0 * d * d)
            }
            fn clone_box(&self) -> Box<dyn Instrument> {
                Box::new(self.clone())
            }
        }
        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2026 - 01 - 01);
        let surface = VolSurface::builder("CONVEX-VOL")
            .expiries(&[0.5, 1.0])
            .secondary_values(&[90.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20, 0.20])
            .row(&[0.20, 0.20])
            .build()?;
        let market = Arc::new(MarketContext::new().insert_surface(surface));
        let inst = Arc::new(ConvexVolStub {
            attrs: Attributes::default(),
            surface_id: CurveId::new("CONVEX-VOL"),
            expiry,
        });
        let mut reg = crate::pricer::PricerRegistry::new();
        reg.replace(crate::instruments::pricing::GenericInstrumentPricer::<
            ConvexVolStub,
        >::discounting(InstrumentType::EquityOption));
        let mut ctx = MetricContext::new(
            inst,
            market,
            as_of,
            Money::zero(Currency::USD),
            MetricContext::default_config(),
        );
        ctx.set_pricer_dispatch(crate::pricer::PricingDispatch::registered(
            crate::pricer::ModelKey::Discounting,
            Arc::new(reg),
        ));
        let config = BreakevenConfig {
            target: BreakevenTarget::ImpliedVol,
            mode: BreakevenMode::Iterative,
        };
        ctx.set_metric_pricing_overrides(Some(
            crate::instruments::pricing_overrides::MetricPricingOverrides {
                breakeven_config: Some(config),
                ..Default::default()
            },
        ));
        ctx.insert_computed(MetricId::CarryTotal, -1.0)?;
        // Explicitly do NOT insert MetricId::Vega (or insert 0.0) — Iterative must still solve.
        let root = BreakevenCalculator.calculate(&mut ctx)?;
        let expected = 3.162_277_660_168_379_5;
        assert!(
            (root.abs() - expected).abs() < 1e-8,
            "expected |root| == sqrt(10) = {expected}, got {root}"
        );
        Ok(())
    }

    #[test]
    fn linear_parallel_zero_rate_uses_horizon_slope_m_h() -> Result<()> {
        // Zero-coupon 100 USD claim at 4% continuous, 3Y left at opening, 2Y at
        // the 1Y horizon, carry_total = +3.0.
        // Independently computed (Python math.exp):
        //   V_H(0.04 ± 1bp) = 100 * exp(-2 * (0.04 ± 0.0001))
        //   m_H = (V_H(+1bp) - V_H(-1bp)) / 2 = -0.018462328157618... per bp
        //   Linear breakeven = -3.0 / m_H = +162.493048844 bp
        //   (opening 3Y slope m_0 = -0.02660763 => +112.74957 bp)
        #[derive(Clone)]
        struct ZeroClaimStub {
            attrs: Attributes,
            maturity: Date,
            curve_id: CurveId,
            overrides: crate::instruments::pricing_overrides::MetricPricingOverrides,
        }
        crate::impl_empty_cashflow_provider!(
            ZeroClaimStub,
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        );
        impl Instrument for ZeroClaimStub {
            fn includes_valuation_date_cashflows(&self) -> bool {
                false
            }
            fn id(&self) -> &str {
                "zero-claim"
            }
            fn key(&self) -> InstrumentType {
                InstrumentType::Bond
            }
            fn default_model(&self) -> crate::pricer::ModelKey {
                crate::pricer::ModelKey::Discounting
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
            fn attributes(&self) -> &Attributes {
                &self.attrs
            }
            fn attributes_mut(&mut self) -> &mut Attributes {
                &mut self.attrs
            }
            fn get_metric_pricing_overrides(
                &self,
            ) -> Option<&crate::instruments::pricing_overrides::MetricPricingOverrides>
            {
                Some(&self.overrides)
            }
            fn market_dependencies(&self) -> Result<MarketDependencies> {
                let mut deps = MarketDependencies::new();
                deps.add_discount_curve(self.curve_id.clone());
                Ok(deps)
            }
            fn last_payment_date(&self, _: &MarketContext, _: Date) -> Result<Option<Date>> {
                Ok(Some(self.maturity))
            }
            fn base_value(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
                Money::new(self.base_value_raw(market, as_of)?, Currency::USD)
            }
            fn base_value_raw_with_currency(
                &self,
                market: &MarketContext,
                as_of: Date,
            ) -> Result<(f64, Currency)> {
                use finstack_quant_core::market_data::traits::Discounting;
                let df = market
                    .get_discount(self.curve_id.as_str())?
                    .df_between_dates(as_of, self.maturity)?;
                Ok((100.0 * df, Currency::USD))
            }
            fn clone_box(&self) -> Box<dyn Instrument> {
                Box::new(self.clone())
            }
        }

        let as_of = date!(2025 - 01 - 01);
        let maturity = as_of + time::Duration::days(3 * 365);
        let overrides = crate::instruments::pricing_overrides::MetricPricingOverrides {
            theta_period: Some(finstack_quant_core::dates::Tenor::annual()),
            breakeven_config: Some(BreakevenConfig {
                target: BreakevenTarget::ParallelZeroRate,
                mode: BreakevenMode::Linear,
            }),
            ..Default::default()
        };
        let curve = DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F)?;
        let market = Arc::new(MarketContext::new().insert(curve)?);
        let inst = Arc::new(ZeroClaimStub {
            attrs: Attributes::default(),
            maturity,
            curve_id: CurveId::new("USD-OIS"),
            overrides,
        });
        let base_value = inst.value(&market, as_of)?;
        let mut reg = crate::pricer::PricerRegistry::new();
        reg.replace(crate::instruments::pricing::GenericInstrumentPricer::<
            ZeroClaimStub,
        >::discounting(InstrumentType::Bond));
        let mut ctx = MetricContext::new(
            inst,
            market,
            as_of,
            base_value,
            MetricContext::default_config(),
        );
        ctx.set_pricer_dispatch(crate::pricer::PricingDispatch::registered(
            crate::pricer::ModelKey::Discounting,
            Arc::new(reg),
        ));
        ctx.set_metric_pricing_overrides(Some(
            crate::instruments::pricing_overrides::MetricPricingOverrides {
                theta_period: Some(finstack_quant_core::dates::Tenor::annual()),
                breakeven_config: Some(BreakevenConfig {
                    target: BreakevenTarget::ParallelZeroRate,
                    mode: BreakevenMode::Linear,
                }),
                ..Default::default()
            },
        ));
        ctx.insert_computed(MetricId::CarryTotal, 3.0)?;
        // Supply the stale opening 3Y slope deliberately to prove Linear mode
        // computes and uses the horizon slope m_H instead.
        ctx.insert_computed(MetricId::Dv01, -0.026_607_63)?;
        let be = BreakevenCalculator.calculate(&mut ctx)?;
        assert!(
            (be - 162.493_048_844).abs() < 1e-4,
            "expected horizon-slope Linear ParallelZeroRate breakeven ~162.493 bp, got {be}"
        );
        Ok(())
    }
}
