//! Time roll-forward adapter with carry/theta calculations.
//!
//! Implements the `OperationSpec::TimeRollForward` variant by advancing the
//! valuation date, recomputing time-dependent instrument metrics, and returning
//! a structured report of the resulting P&L decomposition.

use crate::TimeRollMode;
use crate::engine::{ExecutionContext, RollForwardReport};
use crate::error::Result;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, HolidayCalendar, Tenor, WEEKENDS_ONLY,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::pricer::{Family, PricingError};
use indexmap::IndexMap;
use indexmap::map::Entry;
use std::sync::{Arc, Mutex};

/// Resolve the canonical forward-roll target before projecting fixings.
pub(crate) fn resolve_roll_dates(
    old_date: Date,
    period_str: &str,
    mode: TimeRollMode,
    calendar: Option<&dyn HolidayCalendar>,
) -> Result<(Date, i64)> {
    use crate::error::Error;

    let tenor = Tenor::parse(period_str).map_err(|e| Error::InvalidPeriod(e.to_string()))?;
    let (new_date, day_shift) = match mode {
        TimeRollMode::CalendarDays => {
            let target = tenor.add_to_date(old_date, None, BusinessDayConvention::Unadjusted)?;
            let days = (target - old_date).whole_days();
            (target, days)
        }
        TimeRollMode::BusinessDays => {
            // `Tenor::add_to_date` discards the business-day convention entirely
            // when no calendar is supplied, which would silently degrade this
            // mode into an exact copy of `CalendarDays` and land horizons on
            // weekends. Fall back to core's `WEEKENDS_ONLY`, the documented
            // calendar for APIs whose calendar identifier is optional, so the
            // mode always performs a real adjustment. Callers wanting holiday
            // awareness supply `calendar`.
            let calendar: &dyn HolidayCalendar = calendar.unwrap_or(&WEEKENDS_ONLY);
            let target = tenor.add_to_date(
                old_date,
                Some(calendar),
                BusinessDayConvention::ModifiedFollowing,
            )?;
            let days = (target - old_date).whole_days();
            (target, days)
        }
    };

    // Guard against backward rolls. Market data roll-forward, carry accrual,
    // and horizon attribution are all defined for forward time; a negative
    // period (e.g. "-1M") would silently corrupt the pipeline. Reject here
    // so the error is produced at the source of the bad period string.
    if day_shift < 0 {
        return Err(Error::InvalidPeriod(format!(
            "TimeRollForward period '{period_str}' produced a backward shift ({day_shift} days); \
             only forward rolls are supported"
        )));
    }
    Ok((new_date, day_shift))
}

/// Apply a time roll-forward operation.
///
/// The function advances the valuation date by the requested period and computes
/// carry for each instrument (if a portfolio is supplied): one amount per
/// instrument in its PV currency, `PV_rolled(t1) - PV(t0) + period cash`, the
/// valuations theta over the same window (see `calculate_instrument_pnl` for
/// the rolled value, the cap at the last payment and the one fixing-rule
/// difference from theta). `t1` is valued on the market after
/// [`MarketContext::condition`](finstack_quant_core::market_data::context::MarketContext::condition)
/// (discount, forward, parametric, and hazard curves condition onto `new_date`). It is not a frozen-knot lookup of the
/// unrolled market at a shifted `as_of`. Before rolling curves, raw coupon
/// observations whose publication date is not yet published at `old_date` and
/// becomes released by `new_date` (`publication < old_date || (publication ==
/// old_date && published)` false on opening, true at `new_date`) are
/// materialized from the canonical pre-roll schedules. Existing exact-date
/// observations retain priority. A missing or conflicting required projection
/// returns an error atomically.
/// A nonzero roll of a calibrated hazard curve replays its calibration recipe
/// on the rolled market through `provider`.
/// A business-day adjustment that returns the starting date is a no-op.
///
/// # Arguments
/// - `ctx`: Execution context providing the mutable valuation date, market data,
///   and optional instruments.
/// - `period_str`: Period string such as `"1D"`, `"1W"`, `"1M"`, or `"1Y"`.
/// - `mode`: Roll interpretation (business-day aware vs calendar days).
/// - `hazard_rolls`: `(hazard, discount)` curve-id pairs whose hazard curve is
///   replayed on the rolled market in addition to every calibrated hazard curve
///   already in the market.
/// - `provider`: Quote-recalibration service used for the hazard replay.
///
/// # Returns
/// [`RollForwardReport`] summarising the new date and P&L breakdown.
///
/// # Errors
/// - [`Error::InvalidPeriod`](crate::error::Error::InvalidPeriod) if the period
///   string cannot be parsed.
/// - Propagates any errors encountered while revaluing instruments.
/// - Returns a core validation error if the target exceeds the supported date range.
/// - Propagates recalibration failures for a nonzero calibrated-hazard roll.
///
/// # References
///
/// - Day-count and business-day conventions: `docs/REFERENCES.md#isda-2006-definitions`
/// - Period notation: `docs/REFERENCES.md#iso-8601`
///
pub(crate) fn apply_time_roll_forward(
    ctx: &mut ExecutionContext,
    period_str: &str,
    mode: TimeRollMode,
    hazard_rolls: &[(
        finstack_quant_core::types::CurveId,
        finstack_quant_core::types::CurveId,
    )],
    provider: &dyn finstack_quant_valuations::recalibration::RecalibrationProvider,
    pricing_options: &PricingOptions,
    extra_fixing_instrument: Option<&dyn Instrument>,
) -> Result<RollForwardReport> {
    let old_date = ctx.as_of;
    let (new_date, day_shift) = resolve_roll_dates(old_date, period_str, mode, ctx.calendar)?;
    if day_shift == 0 {
        return Ok(RollForwardReport {
            old_date,
            new_date,
            days: 0,
            instrument_carry: Vec::new(),
            total_carry: IndexMap::new(),
            failed_instruments: Vec::new(),
        });
    }

    let mut hazard_rolls = hazard_rolls.to_vec();
    for (id, storage) in ctx.market.iter_curves() {
        let finstack_quant_core::market_data::context::CurveStorage::Hazard(hazard) = storage
        else {
            continue;
        };
        if hazard.hazard_calibration().is_none() {
            continue;
        }
        if hazard_rolls.iter().any(|(existing, _)| existing == id) {
            continue;
        }
        let discount_id = provider.get_hazard_discount_curve_id(hazard)?;
        crate::adapters::curves::resolve_discount_curve_id(ctx.market, Some(&discount_id), id)?;
        hazard_rolls.push((id.clone(), discount_id));
    }

    // Condition curves onto `new_date` (`discount`, `forward`, `parametric`, and
    // `hazard` condition onto `new_date`, while `inflation`, `price`, and `basis_spread`
    // remain frozen per CORE-MARKET-20). Carry evaluates on the pre-reanchored market
    // (holding opening vol coordinates); dated volatility clocks anchored on `old_date`
    // re-anchor onto `new_date` when committing `ctx.market`. FX spot and fixings stay static.
    let mut pre_roll_observations = Vec::new();
    let project_into = |instrument: &dyn Instrument, out: &mut Vec<_>| -> Result<()> {
        let obs = instrument.projected_fixing_observations(ctx.market, old_date)?;
        out.extend(obs);
        Ok(())
    };
    if let Some(instrument) = extra_fixing_instrument {
        project_into(instrument, &mut pre_roll_observations)?;
    }
    if let Some(instruments) = ctx.instruments.as_ref() {
        for instrument in instruments.iter() {
            project_into(instrument.as_ref(), &mut pre_roll_observations)?;
        }
    }
    let projected_market = finstack_quant_cashflows::fixings::materialize_fixings(
        ctx.market,
        &pre_roll_observations,
        old_date,
        new_date,
    )?;
    let mut rolled_market = projected_market.condition_from(old_date, new_date)?;
    replay_hazard_rolls(provider, ctx.market, &mut rolled_market, &hazard_rolls)?;

    // Carry uses PV(t0) and period cash on the pre-roll market, and the
    // theta rolled value on the rolled market.
    let (instrument_carry, total_carry, failed_instruments) =
        if let Some(instruments) = ctx.instruments.as_ref() {
            let markets = RollMarkets {
                opening: ctx.market,
                projected: &projected_market,
                rolled: &rolled_market,
                hazard_rolls: &hazard_rolls,
                provider,
                pricing_options,
                capped_cache: Mutex::new(FxHashMap::default()),
            };
            calculate_instrument_pnl(instruments, &markets, old_date, new_date)
        } else {
            (Vec::new(), IndexMap::new(), Vec::new())
        };

    reanchor_volatility_clocks(&mut rolled_market, old_date, new_date)?;
    *ctx.market = rolled_market;
    ctx.as_of = new_date;

    Ok(RollForwardReport {
        old_date,
        new_date,
        days: day_shift,
        instrument_carry,
        total_carry,
        failed_instruments,
    })
}

/// Return type of [`calculate_instrument_pnl`]: `(per-instrument carry,
/// total carry by currency, failed instruments with reason)`.
type InstrumentPnlResult = (
    Vec<(String, Money)>,
    IndexMap<Currency, Money>,
    Vec<(String, String)>,
);

/// Carry outcome for one instrument.
enum InstrumentPnlRow {
    Carry(String, Money),
    Failed(String, String),
}

/// Re-anchor a volatility clock onto `new_date` when it is anchored on `old_date`.
fn roll_clock(
    clock: &finstack_quant_core::dates::VolatilityClock,
    old_date: Date,
    new_date: Date,
) -> Result<Option<finstack_quant_core::dates::VolatilityClock>> {
    if clock.get_reference_date() != old_date {
        return Ok(None);
    }
    Ok(Some(finstack_quant_core::dates::VolatilityClock::new(
        new_date,
        clock.get_day_count(),
        clock.get_context().clone(),
    )?))
}

/// Re-anchor dated volatility clocks anchored on `old_date` onto `new_date`.
fn reanchor_volatility_clocks(
    market: &mut MarketContext,
    old_date: Date,
    new_date: Date,
) -> Result<()> {
    let mut updated_surfaces = Vec::new();
    for (_, surface) in market.surfaces_iter() {
        if let Some(clock) = surface.expiry_clock()
            && let Some(rolled_clock) = roll_clock(clock, old_date, new_date)?
        {
            updated_surfaces.push(surface.as_ref().clone().with_expiry_clock(rolled_clock));
        }
    }
    for surface in updated_surfaces {
        market.insert_surface_mut(surface);
    }

    let mut updated_cubes = Vec::new();
    for (_, cube) in market.vol_cubes_iter() {
        if let Some(clock) = cube.expiry_clock()
            && let Some(rolled_clock) = roll_clock(clock, old_date, new_date)?
        {
            updated_cubes.push(cube.as_ref().clone().with_expiry_clock(rolled_clock));
        }
    }
    for cube in updated_cubes {
        market.insert_vol_cube_mut(cube);
    }

    let mut updated_fx = Vec::new();
    for (_, surface) in market.fx_delta_vol_surfaces_iter() {
        if let Some(clock) = surface.expiry_clock()
            && let Some(rolled_clock) = roll_clock(clock, old_date, new_date)?
        {
            updated_fx.push(surface.as_ref().clone().with_expiry_clock(rolled_clock));
        }
    }
    for surface in updated_fx {
        market.insert_fx_delta_vol_surface_mut(surface);
    }

    Ok(())
}

/// Replay calibrated hazard curves onto `target_market` using quotes from `source_market`.
fn replay_hazard_rolls(
    provider: &dyn finstack_quant_valuations::recalibration::RecalibrationProvider,
    source_market: &MarketContext,
    target_market: &mut MarketContext,
    hazard_rolls: &[(
        finstack_quant_core::types::CurveId,
        finstack_quant_core::types::CurveId,
    )],
) -> Result<()> {
    use finstack_quant_valuations::recalibration::{
        HazardRecalibrationAction, HazardRecalibrationRequest,
    };
    let source_arc = Arc::new(source_market.clone());
    for (hazard_id, discount_id) in hazard_rolls {
        let rebuilt = provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
            hazard: source_market.get_hazard(hazard_id)?,
            source_market: Arc::clone(&source_arc),
            target_market: Arc::new(target_market.clone()),
            discount_curve_id: discount_id.clone(),
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::TimeRollReplay,
        })?;
        target_market.insert_mut(rebuilt.as_ref().clone())?;
    }
    Ok(())
}

/// Markets one roll values instruments on.
struct RollMarkets<'a> {
    /// Unrolled market at `old_date`: PV(t0), observation state and period cash.
    opening: &'a MarketContext,
    /// Opening market with the crossed coupon fixings materialized, before
    /// its curves are conditioned. Conditioned onto an instrument's last
    /// payment date when that falls inside the roll.
    projected: &'a MarketContext,
    /// Fully rolled market at `new_date`.
    rolled: &'a MarketContext,
    /// Hazard/discount pairs replayed on capped-expiry markets.
    hazard_rolls: &'a [(
        finstack_quant_core::types::CurveId,
        finstack_quant_core::types::CurveId,
    )],
    /// Quote-recalibration service used for capped-expiry hazard replay.
    provider: &'a dyn finstack_quant_valuations::recalibration::RecalibrationProvider,
    /// Pricing options carrying the engine configuration and recalibration provider.
    pricing_options: &'a PricingOptions,
    /// Conditioned markets for capped expiry dates shared across instruments.
    capped_cache: Mutex<FxHashMap<Date, Arc<MarketContext>>>,
}

impl RollMarkets<'_> {
    fn capped_market(
        &self,
        old_date: Date,
        end: Date,
    ) -> std::result::Result<Arc<MarketContext>, String> {
        {
            let cache = self
                .capped_cache
                .lock()
                .map_err(|_| "capped market cache poisoned".to_string())?;
            if let Some(cached) = cache.get(&end) {
                return Ok(Arc::clone(cached));
            }
        }
        let mut capped = self
            .projected
            .condition_from(old_date, end)
            .map_err(|err| format!("market roll to last payment failed: {err}"))?;
        replay_hazard_rolls(self.provider, self.opening, &mut capped, self.hazard_rolls)
            .map_err(|err| format!("hazard replay to last payment failed: {err}"))?;
        let mut cache = self
            .capped_cache
            .lock()
            .map_err(|_| "capped market cache poisoned".to_string())?;
        Ok(Arc::clone(
            cache.entry(end).or_insert_with(|| Arc::new(capped)),
        ))
    }
}

fn price_for_carry(
    instrument: &dyn Instrument,
    market: &MarketContext,
    as_of: Date,
    pricing_options: &PricingOptions,
) -> finstack_quant_core::Result<Money> {
    match instrument.price_with_metrics(market, as_of, &[], pricing_options.clone()) {
        Ok(result) => Ok(result.value),
        Err(PricingError::UnknownPricer { .. })
            if pricing_options.registry.is_none()
                && std::ptr::eq(instrument.family(), Family::unregistered()) =>
        {
            instrument.value(market, as_of)
        }
        Err(err) => Err(err.into()),
    }
}

fn one_instrument_pnl(
    instrument: &dyn Instrument,
    markets: &RollMarkets<'_>,
    old_date: Date,
    new_date: Date,
) -> InstrumentPnlRow {
    let inst_id = instrument.id().to_string();
    match instrument_carry(instrument, markets, old_date, new_date) {
        Ok(carry) => InstrumentPnlRow::Carry(inst_id, carry),
        Err(reason) => InstrumentPnlRow::Failed(inst_id, reason),
    }
}

/// `PV(end) - PV(t0) + period cash`, in the PV currency, where `end` is
/// `new_date` capped at the instrument's last payment date.
fn instrument_carry(
    instrument: &dyn Instrument,
    markets: &RollMarkets<'_>,
    old_date: Date,
    new_date: Date,
) -> std::result::Result<Money, String> {
    let pv_old = price_for_carry(
        instrument,
        markets.opening,
        old_date,
        markets.pricing_options,
    )
    .map_err(|err| format!("t0 valuation failed: {err}"))?;
    let end = match instrument
        .last_payment_date(markets.opening, old_date)
        .map_err(|err| format!("last payment date failed: {err}"))?
    {
        Some(last) if last < new_date => last,
        _ => new_date,
    };
    if end <= old_date {
        // Nothing is left to roll, as in theta.
        return Money::new(0.0, pv_old.currency()).map_err(|err| err.to_string());
    }
    let capped_arc;
    let rolled = if end < new_date {
        capped_arc = markets.capped_market(old_date, end)?;
        &*capped_arc
    } else {
        markets.rolled
    };
    let price = |priced: &dyn Instrument, market: &MarketContext, as_of: Date| {
        price_for_carry(priced, market, as_of, markets.pricing_options)
    };
    let pv_new = finstack_quant_valuations::metrics::sensitivities::theta::rolled_value(
        instrument,
        markets.opening,
        rolled,
        old_date,
        end,
        instrument.default_model(),
        &price,
    )
    .map_err(|err| format!("t1 valuation failed: {err}"))?;
    let cash = finstack_quant_valuations::metrics::collect_period_cash(
        instrument,
        markets.opening,
        old_date,
        end,
        pv_old.currency(),
    )
    .map_err(|err| format!("period cash failed: {err}"))?;
    pv_new
        .checked_sub(pv_old)
        .and_then(|move_| move_.checked_add(cash.total))
        .map_err(|err| format!("carry aggregation failed: {err}"))
}

/// Add `money` into the per-currency `totals`, inserting a new entry for an
/// unseen currency.
fn add_by_currency(totals: &mut IndexMap<Currency, Money>, money: Money) -> Result<()> {
    match totals.entry(money.currency()) {
        Entry::Occupied(mut entry) => {
            let sum = entry.get().checked_add(money)?;
            entry.insert(sum);
        }
        Entry::Vacant(entry) => {
            entry.insert(money);
        }
    }
    Ok(())
}

fn fold_instrument_pnl_rows(rows: Vec<InstrumentPnlRow>) -> InstrumentPnlResult {
    let mut instrument_carry = Vec::new();
    let mut total_carry: IndexMap<Currency, Money> = IndexMap::new();
    let mut failed_instruments = Vec::new();
    for row in rows {
        match row {
            InstrumentPnlRow::Failed(id, reason) => failed_instruments.push((id, reason)),
            InstrumentPnlRow::Carry(id, carry) => match add_by_currency(&mut total_carry, carry) {
                Ok(()) => instrument_carry.push((id, carry)),
                Err(err) => {
                    failed_instruments.push((id, format!("carry aggregation failed: {err}")))
                }
            },
        }
    }
    (instrument_carry, total_carry, failed_instruments)
}

/// Carry of each instrument over the roll.
///
/// Carry is the valuations theta over the same window, in the instrument's
/// PV currency:
///
/// ```text
/// carry = PV_rolled(end) - PV(old_date) + period cash (old_date, end)
/// ```
///
/// - `end` is `new_date`, or the instrument's last payment date when that
///   falls inside the roll (an option expiring in the window is valued at
///   expiry). An instrument with nothing left to pay at `old_date` carries 0.
/// - `PV_rolled(end)` comes from
///   [`rolled_value`](finstack_quant_valuations::metrics::sensitivities::theta::rolled_value): the
///   instrument with the observation state theta holds over the roll (the
///   opening spot, the opening volatility of an equity option or swaption),
///   valued on the rolled market. A capped instrument is valued on the
///   fixings-projected market conditioned onto `end` with calibrated hazard
///   curves replayed.
/// - Period cash is
///   [`collect_period_cash`](finstack_quant_valuations::metrics::collect_period_cash)
///   on the opening market: the instrument's same-day settlement rule sets
///   both window ends, a bond coupon counts on its ex-date, and each flow is
///   converted into the PV currency at its payment-date FX rate.
///
/// Theta itself differs in one input. The roll materializes crossed coupon
/// fixings with `materialize_fixings`, where an observation already in the
/// input series wins; theta projects them with `project_fixings`, which
/// keeps the opening projection even when the series holds the later
/// release. For an instrument whose crossed fixing is already published,
/// carry here and theta can differ by that fixing's effect.
///
/// # Failure handling
///
/// If a valuation or the period cash fails, the instrument is recorded in
/// the `failed_instruments` slot with the error message and excluded from
/// `instrument_carry` and `total_carry`.
fn calculate_instrument_pnl(
    instruments: &[Box<dyn Instrument>],
    markets: &RollMarkets<'_>,
    old_date: Date,
    new_date: Date,
) -> InstrumentPnlResult {
    // Rows come back in input order on every target, so the serial fold below
    // produces identical totals whether or not the map ran in parallel.
    let rows = finstack_quant_core::parallel::try_map_ordered(instruments, |instrument| {
        Ok::<_, std::convert::Infallible>(one_instrument_pnl(
            instrument.as_ref(),
            markets,
            old_date,
            new_date,
        ))
    });
    match rows {
        Ok(rows) => fold_instrument_pnl_rows(rows),
        Err(never) => match never {},
    }
}

#[cfg(test)]
#[path = "tests/time_roll.rs"]
mod tests;
