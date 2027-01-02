//! Waterfall P&L attribution methodology.
//!
//! Sequential factor application approach where factors are applied one-by-one
//! in a specified order. Each factor's P&L is computed after applying all
//! previous factors.
//!
//! # Algorithm
//!
//! 1. Start with PV at T₀
//! 2. For each factor in `factor_order`:
//!    - Apply that factor's T₁ state while keeping remaining factors at T₀
//!    - Reprice and record delta
//!    - Keep that factor at T₁ for remaining steps
//!   3. Final PV should equal T₁ PV (residual ≈ 0 by construction)
//!
//! # Default Order
//!
//! If no order specified:
//! 1. Carry
//! 2. RatesCurves
//! 3. CreditCurves
//! 4. InflationCurves
//! 5. Correlations
//! 6. Fx
//! 7. Volatility
//! 8. ModelParameters
//! 9. MarketScalars
//!
//! # Notes
//!
//! - Order matters! Different orders produce different factor attributions
//! - Residual is minimal by construction (should be within numeric precision)
//! - Recommended for risk reporting where sum must equal total

use crate::AttributionRequest;
use crate::credit_cascade::{CreditCascade, build_credit_factor_attribution, plan_credit_cascade};
use crate::factors::*;
use crate::pnl_support::*;
use crate::{AttributionFactor, AttributionMethod, ExecutionPolicy, PnlAttribution, WaterfallStep};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::recalibration::RecalibrationProvider;
use std::sync::Arc;

/// Default waterfall order for factor attribution.
///
/// # Doctrine
///
/// The first factor is **always** [`AttributionFactor::Carry`]. The waterfall
/// path enforces this at the entry point (see
/// [`crate::attribute_pnl`]) so the date-roll P&L — "price today's
/// position with yesterday's market" — is the foundational first step of every
/// attribution, before any factor-level market move is layered in. Any
/// user-supplied factor order that does not start with `Carry` will be rejected
/// with an `Error::Validation`.
///
/// # Returns
///
/// Vector of attribution factors in recommended sequential order.
pub fn default_waterfall_order() -> Vec<AttributionFactor> {
    vec![
        AttributionFactor::Carry,
        AttributionFactor::RatesCurves,
        AttributionFactor::CreditCurves,
        AttributionFactor::InflationCurves,
        AttributionFactor::Correlations,
        AttributionFactor::Fx,
        AttributionFactor::Volatility,
        AttributionFactor::ModelParameters,
        AttributionFactor::MarketScalars,
    ]
}

/// Perform waterfall P&L attribution for an instrument.
///
/// Factors are applied sequentially in the specified order. Each factor's
/// P&L is computed after applying all previous factors at T₁.
///
/// # Arguments
///
/// * `request` - Instrument, T₀ and T₁ markets and dates, configuration and
///   the optional overrides on [`AttributionRequest`]; `strict_validation`
///   propagates factor failures instead of recording soft warnings.
/// * `factor_order` - Ordered list of factors to apply, beginning with
///   [`AttributionFactor::Carry`].
///
/// # Returns
///
/// Complete P&L attribution with factor decomposition.
///
/// # Errors
///
/// Returns error if:
/// - Pricing fails at any step
/// - Currency conversion fails
/// - Factor order is empty
/// - (If strict_validation) Model parameter modification/repricing fails
///
/// # Examples
///
/// ```
/// use finstack_quant_attribution::{AttributionMethod, AttributionRequest, attribute_pnl};
/// use finstack_quant_valuations::instruments::{Instrument, fixed_income::bond::Bond};
/// use finstack_quant_core::{config::FinstackConfig, currency::Currency, dates::DayCount,
///     market_data::{context::MarketContext, term_structures::DiscountCurve},
///     math::Compounding, money::Money};
/// use std::sync::Arc;
/// use time::macros::date;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let start = date!(2025-01-15);
/// let end = date!(2025-01-16);
/// let instrument: Arc<dyn Instrument> = Arc::new(Bond::zero_coupon(
///     "USD-ZERO", Money::from((1_000_000_i64, Currency::USD)), date!(2024-01-15),
///     date!(2026-01-16), Compounding::Continuous, "USD-OIS",
/// )?);
/// let opening = MarketContext::new()
///     .insert(DiscountCurve::flat("USD-OIS", start, 0.0, DayCount::Act365F)?)?;
/// let closing = MarketContext::new().insert(DiscountCurve::builder("USD-OIS")
///     .base_date(end).day_count(DayCount::Act365F)
///     .knots([(0.0, 1.0), (1.0, 0.98)])
///     .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
///     .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend).build()?)?;
/// let config = FinstackConfig::default();
/// let request = AttributionRequest::new(&instrument, &opening, &closing, start, end, &config);
/// let pnl = attribute_pnl(&AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()), &request)?;
/// assert!((pnl.total_pnl.amount() + 20_000.0).abs() < 1e-6);
/// assert!((pnl.rates_curves_pnl.amount() + 20_000.0).abs() < 1e-6);
/// assert!(pnl.residual.amount().abs() < 1e-6);
/// # Ok(())
/// # }
/// ```
///
/// # Credit-factor cascade
///
/// When `credit_factor_model` is `Some(_)` and the order contains
/// [`AttributionFactor::CreditCurves`], the single credit step is replaced by
/// the per-issuer hierarchy cascade (`generic → level_0 → … → level_{L-1} →
/// adder → curve_shape`). Each step bumps the instrument's hazard curves by
/// the issuer's `β·ΔF` (or `Δadder`), reprices, and captures step-level credit
/// P&L; the final curve-shape step snaps the running hazard curves to T1, so
/// the aggregate `credit_curves_pnl` matches the no-model single-step result
/// byte-identically. A cascade that cannot be planned or repriced falls back
/// to the single credit step with a note.
///
/// The reconciliation invariant
/// `generic_pnl + Σ levels.total + adder_pnl_total + curve_shape_pnl ≡ credit_curves_pnl`
/// holds at 1e-8 by construction.
///
/// See `credit_cascade::plan_credit_cascade` for the multi-curve issuer averaging caveat.
///
/// # Performance
///
/// When a `CreditFactorModel` is supplied with `L` hierarchy levels, the credit
/// cascade performs `L + 3` repricings (generic, one per level, adder and
/// curve shape) in place of the single-step credit reprice without a model. For
/// typical L = 1–3 and portfolios of thousands of instruments this is
/// acceptable; consider `MetricsBased` or `Taylor` for cost-sensitive use cases
/// (they remain linear, no reprice).
#[tracing::instrument(skip_all, fields(instrument_id = %request.instrument.id(), method = "waterfall"))]
pub(crate) fn attribute_pnl_waterfall(
    request: &AttributionRequest<'_>,
    factor_order: Vec<AttributionFactor>,
) -> Result<PnlAttribution> {
    let AttributionRequest {
        instrument,
        market_t0,
        market_t1,
        strict_validation,
        credit_factor_model,
        credit_factor_detail_options,
        ..
    } = *request;
    validate_waterfall_order(&factor_order)?;

    let (instrument_t0, val_t0, val_t1) = endpoint_values(request)?;
    let dependencies = attribution_dependencies(instrument_t0.as_ref(), market_t0)?;
    let window = HorizonWindow::for_request(request, instrument_t0.as_ref(), &dependencies);
    let mut attribution = seed_attribution(
        request,
        val_t0,
        val_t1,
        AttributionMethod::Waterfall(factor_order.clone()),
        ExecutionPolicy::Serial,
    )?;
    // Waterfall factor P&Ls are path-dependent; stamp the executed order.
    attribution.meta.notes.push(format!(
        "waterfall order: {}",
        factor_order
            .iter()
            .map(|factor| format!("{factor:?}"))
            .collect::<Vec<_>>()
            .join(" -> ")
    ));

    // Plan a credit cascade if a model was supplied. Use the canonical single
    // CreditCurves step when planning yields None (no issuer tag, no hazard
    // dependencies, etc.).
    // The detail is supplementary: a cascade that cannot be planned falls
    // back to the single credit step with a note, as the linear methods do.
    let mut cascade: Option<CreditCascade> = match credit_factor_model {
        Some(model) => {
            match plan_credit_cascade(
                model,
                instrument,
                market_t0,
                market_t1,
                &mut attribution.meta.notes,
            ) {
                Ok(cascade) => cascade,
                Err(e) => {
                    attribution
                        .meta
                        .notes
                        .push(format!("credit_factor_detail computation failed: {e}"));
                    None
                }
            }
        }
        None => None,
    };
    let mut credit_step_pnls: Vec<finstack_quant_core::money::Money> = Vec::new();

    // Build hybrid market: start with all T₀, progressively apply T₁
    let frozen = window.frozen_market(instrument_t0.as_ref())?;
    let local_provider = CachedRecalibrationProvider::default();
    let recalibration_provider: &dyn RecalibrationProvider =
        request.recalibration.unwrap_or(&local_provider);
    let mut ctx = WaterfallContext {
        target_instrument: instrument,
        current_instrument: instrument_t0,
        window,
        current_market: frozen,
        opening_families: MarketRestoreFlags::all(),
        current_val: val_t0,
        market_t1,
        strict_validation,
        notes: Vec::new(),
        num_repricings: 2, // T₀ and T₁ repricings already performed
        factor_use: InstrumentFactorUse::of(instrument.as_ref(), market_t0),
        recalibration_provider,
    };

    // The carry step's projected cash and instrument, for the realized-cash
    // booking after every factor.
    let mut projected_cash = None;
    for (step_index, factor) in factor_order.iter().cloned().enumerate() {
        // The running value before and after each step is the audit trail of
        // the waterfall: `step_pnl == pv_after − pv_before` by construction.
        let pv_before = ctx.current_val;
        let cascade_step = cascade
            .as_ref()
            .filter(|_| matches!(factor, AttributionFactor::CreditCurves));
        let mut cascade_failed = false;
        let factor_pnl = match cascade_step {
            Some(c) => {
                // Transactional: a failed cascade step leaves the running
                // state as it was and the single credit step runs instead.
                let saved = (
                    ctx.current_market.clone(),
                    ctx.current_val,
                    ctx.num_repricings,
                );
                match ctx.apply_credit_cascade(c, &mut credit_step_pnls) {
                    Ok(pnl) => pnl,
                    Err(e) => {
                        (ctx.current_market, ctx.current_val, ctx.num_repricings) = saved;
                        credit_step_pnls.clear();
                        cascade_failed = true;
                        attribution
                            .meta
                            .notes
                            .push(format!("credit_factor_detail computation failed: {e}"));
                        ctx.apply_factor(&factor)?
                    }
                }
            }
            None => ctx.apply_factor(&factor)?,
        };
        if cascade_failed {
            cascade = None;
        }
        attribution.waterfall_steps.push(WaterfallStep {
            step_index,
            factor: factor.clone(),
            pv_before,
            pv_after: ctx.current_val,
            step_pnl: factor_pnl,
        });
        if matches!(factor, AttributionFactor::CreditCurves) && cascade.is_some() {
            attribution.credit_curves_pnl = factor_pnl;
            continue;
        }

        match factor {
            AttributionFactor::Carry => {
                let (cash, repricings) = apply_window_carry(
                    &mut attribution,
                    factor_pnl,
                    request,
                    ctx.current_instrument.as_ref(),
                    &ctx.current_market,
                )?;
                projected_cash = Some((cash, Arc::clone(&ctx.current_instrument)));
                ctx.num_repricings += repricings;
            }
            factor => {
                *attribution.factor_pnl_mut(&factor) = factor_pnl;
                if factor == AttributionFactor::Fx {
                    stamp_fx_policy(
                        &mut attribution,
                        factor_pnl.currency(),
                        "Waterfall FX attribution with full translation",
                    );
                }
                if factor == AttributionFactor::ModelParameters
                    && factor_pnl.amount().abs() < 1e-10
                    && ctx.notes.is_empty()
                {
                    attribution
                        .meta
                        .notes
                        .push("Model parameters attribution returned zero".to_string());
                }
            }
        }
    }

    attribution.meta.notes.append(&mut ctx.notes);

    // Populate credit_factor_detail when the cascade ran.
    if let (Some(c), Some(model)) = (&cascade, credit_factor_model)
        && !credit_step_pnls.is_empty()
    {
        let detail = build_credit_factor_attribution(
            model,
            c,
            credit_factor_detail_options,
            &credit_step_pnls,
        )?;
        attribution.credit_factor_detail = Some(detail);
    }

    // After every factor: cash the window paid beyond its opening projection. A
    // factor the order leaves out keeps its part in the residual.
    if let Some((cash, carry_instrument)) = projected_cash {
        book_realized_period_cash(
            &mut attribution,
            carry_instrument.as_ref(),
            &window,
            cash,
            |factor| factor_order.contains(factor),
        )?;
    }

    finalize_attribution(
        &mut attribution,
        instrument.id(),
        "waterfall",
        ctx.num_repricings,
        0.01,
        0.001, // Waterfall should have very small residual
    );

    Ok(attribution)
}

pub(crate) fn validate_waterfall_order(factor_order: &[AttributionFactor]) -> Result<()> {
    if factor_order.is_empty() {
        return Err(Error::Validation(
            "Waterfall attribution requires non-empty factor_order".to_string(),
        ));
    }
    // Doctrine: the date-roll Carry — pricing today's position with yesterday's
    // market — is the foundational first step of every attribution. Reject any
    // ordering that does not start with `Carry` so the doctrine is enforced
    // rather than convention-only. (See `default_waterfall_order` doc.)
    if factor_order[0] != AttributionFactor::Carry {
        return Err(Error::Validation(format!(
            "Waterfall attribution requires factor_order[0] == AttributionFactor::Carry \
             (yesterday's market rolled forward is always the first step); got {:?}",
            factor_order[0]
        )));
    }
    // Reject duplicate factors: factor P&L is recorded by assignment, so a
    // repeated factor would find the market already rolled, measure ~0, and
    // silently overwrite the genuine first-pass P&L (the real move would leak
    // into the residual); a repeated Carry would additionally double-count
    // period economic cash into `total_pnl` via `apply_total_return_carry`.
    {
        let mut seen = std::collections::HashSet::new();
        for factor in factor_order {
            if !seen.insert(factor) {
                return Err(Error::Validation(format!(
                    "Waterfall attribution factor_order contains duplicate factor {factor:?}; \
                     each factor may appear at most once"
                )));
            }
        }
    }

    Ok(())
}

struct WaterfallContext<'a> {
    target_instrument: &'a Arc<dyn Instrument>,
    current_instrument: Arc<dyn Instrument>,
    factor_use: InstrumentFactorUse,
    window: HorizonWindow<'a>,
    current_market: MarketContext,
    /// Families the running market still carries in their opening state.
    opening_families: MarketRestoreFlags,
    current_val: Money,
    market_t1: &'a MarketContext,
    strict_validation: bool,
    /// Soft factor failures recorded when `strict_validation` is off.
    notes: Vec<String>,
    num_repricings: usize,
    recalibration_provider: &'a dyn RecalibrationProvider,
}

impl<'a> WaterfallContext<'a> {
    /// Apply the credit cascade as a sequence of per-step bumps replacing the
    /// single CreditCurves step. Returns the *aggregate* credit P&L (sum of
    /// all step P&Ls); per-step amounts are appended to `step_pnls` in order.
    fn apply_credit_cascade(
        &mut self,
        cascade: &CreditCascade,
        step_pnls: &mut Vec<Money>,
    ) -> Result<Money> {
        let _span = tracing::info_span!("waterfall_credit_cascade").entered();
        let base_currency = self.current_val.currency();
        let mut total = Money::from((0_i64, base_currency));

        // Credit base: the running market *before* the credit cascade, whose
        // credit curves are still T0. The marginal step P&L
        // `val(cumᵏ) − val(cumᵏ⁻¹)` telescopes to
        // `val(T1 credit) − val(T0 credit) ≡ credit_curves_pnl`.
        let credit_base = self.current_market.clone();

        // The opening quotes replayed on the running (closing-rate) curves,
        // with no spread move: the spread steps start here, and the replay's
        // own effect joins the curve-shape step below.
        let base_val = self.current_val;
        let replay_market = cascade.replay_base_market(
            self.window.opening,
            &credit_base,
            self.recalibration_provider,
        )?;
        let replay_val = self.value_at_horizon(
            self.current_instrument.as_ref(),
            &replay_market,
            self.opening_families,
        )?;
        self.num_repricings += 1;
        let replay_effect = compute_pnl(
            base_val,
            replay_val,
            base_currency,
            &replay_market,
            self.window.as_of_t1,
        )?;
        self.record_reprice(replay_val, replay_effect)?;
        total = total.checked_add(replay_effect)?;
        let first_step = step_pnls.len();

        for (idx, (step, cumulative_bp)) in
            cascade.steps_with_cumulative_bp().into_iter().enumerate()
        {
            let prev_val = self.current_val;
            let new_market = cascade.step_market(
                step,
                cumulative_bp,
                self.window.opening,
                &credit_base,
                self.market_t1,
                self.recalibration_provider,
            )?;
            let new_val = self.value_at_horizon(
                self.current_instrument.as_ref(),
                &new_market,
                self.opening_families,
            )?;
            self.num_repricings += 1;
            let step_pnl = compute_pnl(
                prev_val,
                new_val,
                base_currency,
                &new_market,
                self.window.as_of_t1,
            )?;
            step_pnls.push(step_pnl);
            total = total.checked_add(step_pnl).map_err(|_| {
                finstack_quant_core::Error::Validation(
                    "Currency mismatch summing credit cascade steps".to_string(),
                )
            })?;
            self.current_market = new_market;
            self.record_reprice(new_val, step_pnl)?;
            tracing::trace!(
                cascade_step = idx,
                step_label = %step.label,
                delta_bp = step.delta_bp,
                step_pnl = step_pnl.amount(),
                "applied credit cascade step"
            );
        }
        if let Some(shape) = cascade
            .curve_shape_index()
            .and_then(|index| step_pnls.get_mut(first_step + index))
        {
            *shape = shape.checked_add(replay_effect)?;
        }
        Ok(total)
    }

    fn apply_factor(&mut self, factor: &AttributionFactor) -> Result<Money> {
        let _span = tracing::info_span!("waterfall_factor", factor = ?factor).entered();
        let prev_val = self.current_val;
        let base_currency = prev_val.currency();

        if !self.factor_use.uses_attribution_factor(factor) {
            return Ok(Money::from((0_i64, base_currency)));
        }

        if matches!(factor, AttributionFactor::ModelParameters) {
            return self.apply_model_params(prev_val, base_currency, factor);
        }

        // Carry only changes the date, so it reprices the running market as is.
        let (new_market, opening_families) = match MarketRestoreFlags::for_factor(factor) {
            Some(flags) => (
                Some(self.restore_t1_family(flags)?),
                self.opening_families.without(flags),
            ),
            None => (None, self.opening_families),
        };
        let market = new_market.as_ref().unwrap_or(&self.current_market);
        let new_val =
            self.value_at_horizon(self.current_instrument.as_ref(), market, opening_families)?;
        self.num_repricings += 1;

        let factor_pnl = if matches!(factor, AttributionFactor::Fx) {
            compute_pnl_with_fx(
                prev_val,
                new_val,
                base_currency,
                &self.current_market,
                market,
                self.window.as_of_t0,
                self.window.as_of_t1,
            )?
        } else {
            compute_pnl(
                prev_val,
                new_val,
                base_currency,
                market,
                self.window.as_of_t1,
            )?
        };

        self.opening_families = opening_families;
        if let Some(new_market) = new_market {
            self.current_market = new_market;
        }
        self.record_reprice(new_val, factor_pnl)?;
        Ok(factor_pnl)
    }

    fn apply_model_params(
        &mut self,
        prev_val: Money,
        base_currency: Currency,
        factor: &AttributionFactor,
    ) -> Result<Money> {
        match self.value_at_horizon(
            self.target_instrument.as_ref(),
            &self.current_market,
            self.opening_families,
        ) {
            Ok(new_val) => {
                self.num_repricings += 1;
                let factor_pnl = compute_pnl(
                    prev_val,
                    new_val,
                    base_currency,
                    &self.current_market,
                    self.window.as_of_t1,
                )?;
                self.current_instrument = Arc::clone(self.target_instrument);
                self.record_reprice(new_val, factor_pnl)?;
                Ok(factor_pnl)
            }
            Err(e) => {
                if self.strict_validation {
                    return Err(e);
                }
                self.notes.push(format!(
                    "Model parameters attribution failed: {e}; its P&L stays in residual"
                ));
                tracing::warn!(
                    error = %e,
                    factor = ?factor,
                    instrument_id = %self.target_instrument.id(),
                    "Waterfall attribution: repricing with T₁ model parameters failed, returning zero P&L"
                );
                Ok(Money::from((0_i64, base_currency)))
            }
        }
    }

    fn value_at_horizon(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        opening_families: MarketRestoreFlags,
    ) -> Result<Money> {
        self.window.value(instrument, market, opening_families)
    }

    /// The running market with one family advanced to its T₁ state.
    fn restore_t1_family(&self, flags: MarketRestoreFlags) -> Result<MarketContext> {
        let dependencies = crate::pnl_support::attribution_dependencies(
            self.current_instrument.as_ref(),
            self.market_t1,
        )?;
        let family_t1 =
            MarketSnapshot::extract_with_dependencies(self.market_t1, flags, &dependencies);
        MarketSnapshot::restore_market(&self.current_market, &family_t1, flags)
    }

    /// Retain the actual native after-mark. A rounded difference added back
    /// to a large opening amount can lose digits of a much smaller closing
    /// mark. Only a currency change requires the translated increment.
    fn record_reprice(&mut self, mark: Money, delta: Money) -> Result<()> {
        if mark.currency() == self.current_val.currency() {
            self.current_val = mark;
            Ok(())
        } else {
            self.update_current_value(self.current_val, delta)
        }
    }

    /// Add a factor's P&L delta using `Money`'s decimal arithmetic.
    ///
    /// Accumulation is exact within the decimal precision envelope; a currency
    /// mismatch returns a validation error.
    fn update_current_value(&mut self, prev_val: Money, delta: Money) -> Result<()> {
        self.current_val = prev_val
            .checked_add(delta)
            .map_err(|_| Error::Validation("Currency mismatch in waterfall".to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::TestInstrument;
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use time::macros::date;

    #[test]
    fn test_default_waterfall_order() {
        let order = default_waterfall_order();
        assert_eq!(order.len(), 9);
        assert_eq!(order[0], AttributionFactor::Carry);
        assert_eq!(order[1], AttributionFactor::RatesCurves);
    }

    #[test]
    fn test_waterfall_requires_order() {
        let as_of_t0 = date!(2025 - 01 - 15);
        let as_of_t1 = date!(2025 - 01 - 16);

        let instrument: Arc<dyn finstack_quant_valuations::instruments::Instrument> = Arc::new(
            TestInstrument::new("TEST-001", Money::from((1000_i64, Currency::USD))),
        );

        let market_t0 = MarketContext::new();
        let market_t1 = MarketContext::new();
        let config = FinstackConfig::default();

        // Empty order should fail
        let result = crate::attribute_pnl(
            &AttributionMethod::Waterfall(vec![]),
            &crate::AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            ),
        );

        assert!(result.is_err());
    }

    /// Confirm that Money's Decimal-backed arithmetic does not drift over
    /// many small same-currency adds, even at large notional. A Kahan/Neumaier
    /// accumulator turned out to be redundant because `Money::checked_add` is
    /// exact within the Decimal envelope — this test pins that invariant so a
    /// future Decimal→f64 substitution would be caught.
    #[test]
    fn waterfall_money_decimal_accumulator_is_exact_at_large_notional() {
        use finstack_quant_core::market_data::context::MarketContext;
        let market = MarketContext::new();
        let instrument: Arc<dyn finstack_quant_valuations::instruments::Instrument> = Arc::new(
            TestInstrument::new("TEST-DEC", Money::from((0_i64, Currency::USD))),
        );
        let deps = finstack_quant_valuations::instruments::MarketDependencies::new();
        let mut ctx = WaterfallContext {
            target_instrument: &instrument,
            current_instrument: Arc::clone(&instrument),
            factor_use: InstrumentFactorUse::of(instrument.as_ref(), &market),
            window: HorizonWindow::new(
                instrument.as_ref(),
                &deps,
                (&market, &market),
                (date!(2025 - 01 - 15), date!(2025 - 01 - 16)),
                false,
            ),
            current_market: market.clone(),
            opening_families: MarketRestoreFlags::all(),
            current_val: Money::new(1.0e9, Currency::USD).expect("valid money fixture"),
            market_t1: &market,
            strict_validation: true,
            notes: Vec::new(),
            num_repricings: 0,
            recalibration_provider: &CachedRecalibrationProvider::default(),
        };

        // Apply 30 increments of 0.1; ideal answer is exactly 1_000_000_003.
        for _ in 0..30 {
            let prev = ctx.current_val;
            ctx.update_current_value(
                prev,
                Money::new(0.1, Currency::USD).expect("valid money fixture"),
            )
            .expect("same-currency add must succeed");
        }

        // Decimal arithmetic is exact for these inputs; the only rounding
        // step is the final Decimal → f64 conversion, bounded by ~1 ULP at
        // 1e9 (≈ 1.2e-7). Allow 1e-6 to absorb that single rounding.
        let got = ctx.current_val.amount();
        assert!(
            (got - 1_000_000_003.0).abs() < 1e-6,
            "Money/Decimal accumulator unexpectedly drifted: got {got}, want 1_000_000_003"
        );
    }

    /// Audit rec #7: currency mismatch must still surface as a hard error —
    /// the waterfall accumulator must never silently coerce currencies.
    #[test]
    fn waterfall_currency_mismatch_still_errors() {
        use finstack_quant_core::market_data::context::MarketContext;
        let market = MarketContext::new();
        let instrument: Arc<dyn finstack_quant_valuations::instruments::Instrument> = Arc::new(
            TestInstrument::new("TEST-CCY", Money::from((0_i64, Currency::USD))),
        );
        let deps = finstack_quant_valuations::instruments::MarketDependencies::new();
        let mut ctx = WaterfallContext {
            target_instrument: &instrument,
            current_instrument: Arc::clone(&instrument),
            factor_use: InstrumentFactorUse::of(instrument.as_ref(), &market),
            window: HorizonWindow::new(
                instrument.as_ref(),
                &deps,
                (&market, &market),
                (date!(2025 - 01 - 15), date!(2025 - 01 - 16)),
                false,
            ),
            current_market: market.clone(),
            opening_families: MarketRestoreFlags::all(),
            current_val: Money::from((100_i64, Currency::USD)),
            market_t1: &market,
            strict_validation: true,
            notes: Vec::new(),
            num_repricings: 0,
            recalibration_provider: &CachedRecalibrationProvider::default(),
        };

        let result =
            ctx.update_current_value(ctx.current_val, Money::from((10_i64, Currency::EUR)));
        assert!(result.is_err(), "mixed-currency add must fail");
    }
}
