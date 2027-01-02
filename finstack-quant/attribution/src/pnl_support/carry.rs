//! Total-return carry decomposition, YTM pull-to-par, and funding-cost repricing.

use crate::{CarryDetail, PnlAttribution, SourceLine};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::{MetricId, collect_period_cash};

/// Raw, repricing-derived inputs for the full-window carry decomposition.
#[derive(Debug, Clone)]
pub(crate) struct TotalReturnCarryInputs {
    /// All period economic cash, including principal; drives total-return addback.
    pub cash_paid: Money,
    /// Coupon, interest and fee receipts, excluding principal.
    pub income_cash_paid: Money,
    /// `accrued(t1) - accrued(t0)` (curve-independent); `None` when the instrument has no `Accrued`.
    pub delta_accrued: Option<Money>,
    /// Value change plus cash with the opening yield held constant; `None`
    /// when the instrument has no yield or its carry metrics fail.
    pub constant_yield_return: Option<Money>,
    /// Repo/funding carry over `[t0, t1)` when the instrument exposes a
    /// funding curve that is present on `market`. Overlay on the reprice
    /// path: not subtracted from `CarryDetail.total` (that total is the
    /// isolated date-roll factor). `None` when no funding curve is configured
    /// or the curve/PV/day-count lookup fails.
    pub funding_cost: Option<Money>,
    /// Diagnostics merged into `meta.notes` by [`apply_total_return_carry`].
    pub warnings: Vec<String>,
    /// Top-level valuation calls made by this helper, including failed attempts.
    pub num_repricings: usize,
}

/// The opening market conditioned to `as_of_t1`: every curve's forwards
/// realized, as theta rolls it. Linear methods measure rate moves from it, so
/// their rates factor and their theta-based carry split the same total.
///
/// # Arguments
///
/// * `opening` - Market at the opening date.
/// * `as_of_t0` - Opening date; a same-day window returns `opening` unchanged.
/// * `as_of_t1` - Closing date the curves are conditioned to.
///
/// # Errors
///
/// Propagates curve conditioning errors.
pub(crate) fn opening_rolled_to(
    opening: &MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
) -> Result<MarketContext> {
    if as_of_t1 <= as_of_t0 {
        return Ok(opening.clone());
    }
    opening.condition_from(as_of_t0, as_of_t1)
}

/// Re-anchor a surface's `expiry_clock` from `as_of_t0` to `as_of_t1` so
/// opening quotes rolled to the horizon satisfy the closing clock check.
///
/// Instruments that hold their own opening source date (`Swaption`) or supply
/// a scalar `implied_volatility` override are left untouched by callers.
pub(crate) fn reanchor_surface_clock(
    surface: &std::sync::Arc<finstack_quant_core::market_data::surfaces::VolSurface>,
    as_of_t0: Date,
    as_of_t1: Date,
) -> Result<std::sync::Arc<finstack_quant_core::market_data::surfaces::VolSurface>> {
    let Some(clock) = surface.expiry_clock() else {
        return Ok(std::sync::Arc::clone(surface));
    };
    if clock.get_reference_date() != as_of_t0 {
        return Ok(std::sync::Arc::clone(surface));
    }
    let next = finstack_quant_core::dates::VolatilityClock::new(
        as_of_t1,
        clock.get_day_count(),
        clock.get_context().clone(),
    )?;
    Ok(std::sync::Arc::new(
        surface.as_ref().clone().with_expiry_clock(next),
    ))
}

/// Whether opening vol-surface clocks may be re-anchored to the horizon date.
///
/// Swaptions track `theta_vol_source_date = Some(as_of)` and validate the
/// surface clock against that opening date directly.
pub(crate) fn should_reanchor_vol_clocks(instrument: &dyn Instrument) -> bool {
    instrument.key() != finstack_quant_valuations::pricer::InstrumentType::Swaption
        && instrument
            .get_instrument_pricing_overrides()
            .is_none_or(|o| o.market_quotes.implied_volatility.is_none())
}

/// Keep the opening curves, realize their projected resets through the closing
/// cutoff, and condition every curve to `as_of_t1` (forwards realized, credit
/// indices re-bound). Every T₁-dated reprice of T₀ data — carry, the T₀
/// families Parallel restores, Waterfall's running market — reads this
/// market, so instruments that price only on curves based at the valuation
/// date (CDS tranches) work, and the opening state is the same for all others.
pub(crate) fn frozen_market_at_horizon(
    instrument: &dyn Instrument,
    opening: &MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
) -> Result<MarketContext> {
    if as_of_t0 == as_of_t1 {
        return Ok(opening.clone());
    }
    let observations = instrument.projected_fixing_observations(opening, as_of_t0, as_of_t1)?;
    let mut rolled = finstack_quant_cashflows::fixings::roll_valuation_fixings(
        opening,
        &observations,
        as_of_t0,
        as_of_t1,
    )?
    .condition_from(as_of_t0, as_of_t1)?;
    // Conditioning curves leaves volatility clocks unchanged. Re-anchor an
    // opening-origin surface clock onto `as_of_t1` when pricing reads a
    // surface directly, matching `valuations::metrics::sensitivities::theta::rolled_value`.
    if should_reanchor_vol_clocks(instrument) {
        let ids = instrument.market_dependencies()?.unique_vol_surface_ids();
        let updates: Vec<_> = rolled
            .surfaces_iter()
            .filter_map(|(id, surface)| {
                if !ids.contains(id) {
                    return None;
                }
                let clock = surface.expiry_clock()?;
                if clock.get_reference_date() != as_of_t0 {
                    return None;
                }
                Some(std::sync::Arc::clone(surface))
            })
            .collect();
        for surface in updates {
            let reanchored = reanchor_surface_clock(&surface, as_of_t0, as_of_t1)?;
            rolled.insert_surface_mut(reanchored.as_ref().clone());
        }
    }
    Ok(rolled)
}

/// Gather the repricing-based pieces of the carry decomposition over `[as_of_t0, as_of_t1]`,
/// pricing on `market` (the market on which `theta` was computed: `market_t0` for the parallel
/// path, the accumulated market for the waterfall path). Accrued and YTM share one T₀
/// `price_with_metrics` call; an instrument with a yield also prices its carry metrics, whose
/// constant-yield return separates aging from curve-shape effects.
pub(crate) fn total_return_carry_inputs(
    instrument: &dyn Instrument,
    market: &MarketContext,
    horizon_market: &MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
    currency: Currency,
) -> Result<TotalReturnCarryInputs> {
    let mut warnings = Vec::new();
    let mut num_repricings = 0;

    let restated = instrument.recorded_at(as_of_t0);
    let opening = restated.as_deref().unwrap_or(instrument);

    let cash = collect_period_cash(opening, market, as_of_t0, as_of_t1, currency)?;

    num_repricings += 1;
    let t0_metrics = opening
        .price_with_metrics(
            market,
            as_of_t0,
            &[MetricId::Accrued, MetricId::Ytm],
            PricingOptions::default(),
        )
        .ok();
    let metric = |result: Option<&finstack_quant_valuations::results::ValuationResult>,
                  id: MetricId|
     -> Option<f64> {
        result
            .and_then(|r| r.get_measures().get(id.as_str()).copied())
            .filter(|v| v.is_finite())
    };
    let mut accrued_t0 = metric(t0_metrics.as_ref(), MetricId::Accrued);
    let ytm = metric(t0_metrics.as_ref(), MetricId::Ytm);
    // Near maturity the quote-date YTM may be unavailable while accrued
    // interest remains valid. Recover accrued independently so the coupon
    // partition does not discard it with the failed yield calculation.
    if t0_metrics.is_none() {
        num_repricings += 1;
        accrued_t0 = opening
            .price_with_metrics(
                market,
                as_of_t0,
                &[MetricId::Accrued],
                PricingOptions::default(),
            )
            .ok()
            .and_then(|result| metric(Some(&result), MetricId::Accrued));
    }
    num_repricings += 1;
    let accrued_t1 = instrument
        .price_with_metrics(
            horizon_market,
            as_of_t1,
            &[MetricId::Accrued],
            PricingOptions::default(),
        )
        .ok()
        .and_then(|result| metric(Some(&result), MetricId::Accrued));
    let delta_accrued = match (accrued_t0, accrued_t1) {
        (Some(a0), Some(a1)) => Some(Money::new(a1 - a0, currency)?),
        _ => None,
    };

    let constant_yield = ytm.map(|_| {
        num_repricings += 1;
        constant_yield_return(opening, market, as_of_t0, as_of_t1)
    });
    let constant_yield_return = match constant_yield {
        Some(Ok(amount)) => Some(Money::from_model_value(amount, currency)?),
        None => {
            warnings.push(
                "carry pull-to-par unavailable: the instrument reports no yield; roll_down \
                 contains the unpartitioned price-carry residual"
                    .into(),
            );
            None
        }
        Some(Err(error)) => {
            warnings.push(format!(
                "carry pull-to-par unavailable: {error}; roll_down contains the unpartitioned \
                 price-carry residual"
            ));
            None
        }
    };
    let funding_cost = reprice_funding_cost(
        opening,
        market,
        as_of_t0,
        as_of_t1,
        currency,
        &mut warnings,
        &mut num_repricings,
    );
    Ok(TotalReturnCarryInputs {
        cash_paid: cash.total,
        income_cash_paid: cash.income,
        delta_accrued,
        constant_yield_return,
        funding_cost,
        warnings,
        num_repricings,
    })
}

/// Clone of `instrument` whose theta and carry metrics cover the whole window.
///
/// # Errors
///
/// Returns a validation error when the window exceeds the tenor range.
pub(crate) fn with_window_theta(
    instrument: &dyn Instrument,
    as_of_t0: Date,
    as_of_t1: Date,
) -> Result<Box<dyn Instrument>> {
    let mut instrument = instrument.clone_box();
    let window_days = (as_of_t1 - as_of_t0).whole_days();
    // A zero-day window has no carry, so the horizon is only set for a real one.
    if window_days > 0
        && let Some(overrides) = instrument.get_metric_pricing_overrides_mut()
    {
        let days = u32::try_from(window_days).map_err(|_| {
            finstack_quant_core::Error::Validation(format!(
                "attribution window of {window_days} days exceeds the theta horizon range"
            ))
        })?;
        overrides.theta_period = Some(Tenor::new(days, TenorUnit::Days)?);
    }
    Ok(instrument)
}

/// Return over the window with the opening yield held constant, before cash is
/// taken out: `PV_0 × (1/DF_y − 1)`, less the yield that cash paid inside the
/// window no longer earns. The carry metrics measure it on the instrument's
/// own yield clock, so attribution and metrics split carry alike.
fn constant_yield_return(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
) -> Result<f64> {
    let windowed = with_window_theta(instrument, as_of_t0, as_of_t1)?;
    let parts = [MetricId::PullToPar, MetricId::CouponIncome];
    let result =
        windowed.price_with_metrics(market, as_of_t0, &parts, PricingOptions::default())?;
    parts.iter().try_fold(0.0, |total, id| {
        let part = result.get_measures().get(id.as_str()).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!("the pricer reported no {id}"))
        })?;
        Ok(total + part)
    })
}

/// Repo/funding cost of carrying `PV(t0)` from `as_of_t0` to `as_of_t1`
/// on the instrument's funding curve, when one is configured and present.
///
/// Accrual is `PV × (1 / DF(t0, t1) − 1)`, using the funding curve's
/// date-to-date discount ratio — the same formula as the valuations `FundingCost` metric.
/// This is a financing overlay: the waterfall/parallel date-roll factor
/// (`theta + cash`) stays all-in price carry.
pub(super) fn reprice_funding_cost(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of_t0: Date,
    as_of_t1: Date,
    currency: Currency,
    warnings: &mut Vec<String>,
    num_repricings: &mut usize,
) -> Option<Money> {
    let curve_id = instrument.repo_curve_id()?;
    if as_of_t1 <= as_of_t0 {
        return Some(Money::from((0_i64, currency)));
    }
    let funding_curve = match market.get_discount(curve_id.as_str()) {
        Ok(curve) => curve,
        Err(e) => {
            warnings.push(format!(
                "funding_cost omitted: funding curve '{curve_id}' unavailable ({e})"
            ));
            return None;
        }
    };
    *num_repricings += 1;
    let pv = match instrument.value(market, as_of_t0) {
        Ok(value) if value.amount().is_finite() => value.amount(),
        Ok(_) => {
            warnings.push("funding_cost omitted: T0 PV is non-finite".to_string());
            return None;
        }
        Err(e) => {
            warnings.push(format!("funding_cost omitted: T0 PV unavailable ({e})"));
            return None;
        }
    };
    let horizon_df = match funding_curve.df_between_dates(as_of_t0, as_of_t1) {
        Ok(value) if value.is_finite() && value > 0.0 => value,
        Ok(_) => {
            warnings.push("funding_cost omitted: invalid horizon discount factor".to_string());
            return None;
        }
        Err(e) => {
            warnings.push(format!(
                "funding_cost omitted: horizon discount factor unavailable ({e})"
            ));
            return None;
        }
    };
    let acc = match finstack_quant_core::math::proportional_change(horizon_df, 1.0) {
        Ok(val) => val,
        Err(e) => {
            warnings.push(format!("funding_cost omitted: {e}"));
            return None;
        }
    };
    let cost = pv * acc;
    if cost.is_finite() {
        match Money::new(cost, currency) {
            Ok(amount) => Some(amount),
            Err(error) => {
                warnings.push(format!("funding_cost omitted: {error}"));
                None
            }
        }
    } else {
        warnings.push("funding_cost omitted: non-finite funding accrual".to_string());
        None
    }
}

/// A simulated horizon elects only the gross holder reprice. Neither
/// quote accrual nor funding nor a flat-yield partition is part of it.
pub(crate) fn apply_simulated_carry(
    attribution: &mut PnlAttribution,
    price_change: Money,
    cash: Money,
) -> Result<()> {
    attribution.total_pnl = attribution.total_pnl.checked_add(cash)?;
    attribution.carry = price_change.checked_add(cash)?;
    attribution.carry_detail = Some(CarryDetail {
        total: attribution.carry,
        coupon_income: None,
        pull_to_par: None,
        roll_down: None,
        funding_cost: None,
    });
    Ok(())
}

/// Book the date step and return projected cash and additional repricings.
pub(crate) fn apply_window_carry(
    attribution: &mut PnlAttribution,
    theta: Money,
    request: &crate::AttributionRequest<'_>,
    instrument: &dyn Instrument,
    horizon_market: &MarketContext,
) -> Result<(Money, usize)> {
    if let Some(cash) = request.settlement {
        apply_simulated_carry(attribution, theta, cash.total)?;
        return Ok((cash.total, 0));
    }
    let inputs = total_return_carry_inputs(
        instrument,
        request.market_t0,
        horizon_market,
        request.as_of_t0,
        request.as_of_t1,
        theta.currency(),
    )?;
    let cash = inputs.cash_paid;
    let repricings = apply_total_return_carry(attribution, theta, inputs)?;
    Ok((cash, repricings))
}

/// Assemble the carry total + the fully-labeled detail partition.
///
/// `carry_total = theta + cash_paid` (the isolated date-roll factor);
/// `total_pnl += cash_paid`. The price-carry detail:
/// `coupon_income = Δaccrued + income_cash`,
/// `pull_to_par = constant_yield_return − coupon_income`,
/// `roll_down = carry_total − constant_yield_return`, which sum to `carry_total`. Without a yield
/// (non-bonds), `pull_to_par = None` and the whole price-carry residual goes to `roll_down`.
///
/// `funding_cost` is populated when the instrument exposes a funding/repo
/// curve that is present on the carry market. It is a financing overlay and
/// is **not** subtracted from `total`: the waterfall/parallel factor is
/// all-in price carry. Economic carry net of financing is `total − funding`.
/// The metrics path adds funding back to the net `CarryTotal` metric to
/// preserve the same gross carry basis.
///
/// Merges `inputs.warnings` into `meta.notes` and returns the valuation calls
/// the inputs cost, for the caller's repricing count.
pub(crate) fn apply_total_return_carry(
    attribution: &mut PnlAttribution,
    theta: Money,
    inputs: TotalReturnCarryInputs,
) -> Result<usize> {
    attribution.meta.notes.extend(inputs.warnings);
    attribution.carry = theta.checked_add(inputs.cash_paid)?;
    if inputs.cash_paid.amount().abs() > 0.0 {
        attribution.total_pnl = attribution.total_pnl.checked_add(inputs.cash_paid)?;
    }

    let coupon_income = match inputs.delta_accrued {
        Some(da) => da.checked_add(inputs.income_cash_paid)?,
        None => inputs.income_cash_paid,
    };
    let (pull_to_par, roll_down) = match inputs.constant_yield_return {
        Some(constant_yield) => (
            Some(constant_yield.checked_sub(coupon_income)?),
            attribution.carry.checked_sub(constant_yield)?,
        ),
        None => (None, attribution.carry.checked_sub(coupon_income)?),
    };

    attribution.carry_detail = Some(CarryDetail {
        total: attribution.carry,
        coupon_income: Some(SourceLine::scalar(coupon_income)),
        pull_to_par,
        roll_down: Some(SourceLine::scalar(roll_down)),
        funding_cost: inputs.funding_cost,
    });
    Ok(inputs.num_repricings)
}
