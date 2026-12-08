//! Time roll-forward adapter with carry/theta calculations.
//!
//! Implements the `OperationSpec::TimeRollForward` variant by advancing the
//! valuation date, recomputing time-dependent instrument metrics, and returning
//! a structured report of the resulting P&L decomposition.

use crate::TimeRollMode;
use crate::engine::{ExecutionContext, RollForwardReport};
use crate::error::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, HolidayCalendar, Tenor, WEEKENDS_ONLY,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use indexmap::IndexMap;
use indexmap::map::Entry;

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
        TimeRollMode::Approximate => {
            let days = tenor.to_days_approx();
            let new_date = old_date.add_days(days)?;
            (new_date, days)
        }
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
/// observations crossed in `[t0, t1]` on advancing rolls are materialized from the canonical
/// pre-roll schedules. Existing exact-date observations retain priority. A
/// missing or conflicting required projection returns an error atomically.
/// A nonzero roll of a calibrated hazard curve replays its calibration recipe
/// on the rolled market through `provider`.
/// A business-day adjustment that returns the starting date is a no-op.
///
/// # Arguments
/// - `ctx`: Execution context providing the mutable valuation date, market data,
///   and optional instruments.
/// - `period_str`: Period string such as `"1D"`, `"1W"`, `"1M"`, or `"1Y"`.
/// - `mode`: Roll interpretation (business-day aware vs approximate days).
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
) -> Result<RollForwardReport> {
    use crate::error::Error;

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
        let Some(recipe) = hazard.hazard_calibration() else {
            continue;
        };
        if hazard_rolls.iter().any(|(existing, _)| existing == id) {
            continue;
        }
        let discount_id = recipe.hazard_params()["discount_curve_id"]
            .as_str()
            .ok_or_else(|| {
                Error::Validation(format!(
                    "Hazard calibration recipe for '{id}' has no discount_curve_id"
                ))
            })?;
        ctx.market.get_discount(discount_id)?;
        hazard_rolls.push((
            id.clone(),
            finstack_quant_core::types::CurveId::from(discount_id),
        ));
    }

    // Condition curves onto `new_date` (`discount`, `forward`, `parametric`, and
    // `hazard` condition onto `new_date`, while `inflation`, `price`, and `basis_spread`
    // remain frozen per CORE-MARKET-20). Vol surfaces, FX spot, and fixings stay static.
    let schedules = ctx.instruments.as_ref().map_or_else(
        || Ok(Vec::new()),
        |instruments| {
            instruments
                .iter()
                .map(|instrument| {
                    instrument
                        .cashflow_schedule(ctx.market, old_date)
                        .map_err(|error| {
                            Error::Validation(format!(
                                "pre-roll fixing projection for '{}' failed: {error}",
                                instrument.id()
                            ))
                        })
                })
                .collect::<Result<Vec<_>>>()
        },
    )?;
    let projected_market = finstack_quant_cashflows::fixings::materialize_fixings(
        ctx.market, &schedules, old_date, new_date,
    )?;
    let mut rolled_market = projected_market.condition(new_date)?;
    for (hazard_id, discount_id) in &hazard_rolls {
        use finstack_quant_valuations::recalibration::{
            HazardRecalibrationAction, HazardRecalibrationRequest,
        };
        let rebuilt = provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
            hazard: ctx.market.get_hazard(hazard_id)?,
            source_market: std::sync::Arc::new(ctx.market.clone()),
            target_market: std::sync::Arc::new(rolled_market.clone()),
            discount_curve_id: discount_id.clone(),
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::TimeRollReplay,
        })?;
        rolled_market.insert_mut(rebuilt.as_ref().clone())?;
    }

    // Carry uses PV(t0) and period cash on the pre-roll market, and the
    // theta rolled value on the rolled market.
    let (instrument_carry, total_carry, failed_instruments) =
        if let Some(instruments) = ctx.instruments.as_ref() {
            let markets = RollMarkets {
                opening: ctx.market,
                projected: &projected_market,
                rolled: &rolled_market,
            };
            calculate_instrument_pnl(instruments, &markets, old_date, new_date)
        } else {
            (Vec::new(), IndexMap::new(), Vec::new())
        };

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
    let pv_old = instrument
        .value(markets.opening, old_date)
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
    let capped;
    let rolled = if end < new_date {
        capped = markets
            .projected
            .condition(end)
            .map_err(|err| format!("market roll to last payment failed: {err}"))?;
        &capped
    } else {
        markets.rolled
    };
    let price =
        |priced: &dyn Instrument, market: &MarketContext, as_of: Date| priced.value(market, as_of);
    let pv_new = finstack_quant_valuations::metrics::rolled_value(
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
///   [`rolled_value`](finstack_quant_valuations::metrics::rolled_value): the
///   instrument with the observation state theta holds over the roll (the
///   opening spot, the opening volatility of an equity option or swaption),
///   valued on the rolled market. A capped instrument is valued on the
///   fixings-projected market conditioned onto `end`, without the hazard
///   replay.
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
mod tests {
    use super::*;

    fn roll(
        ctx: &mut ExecutionContext,
        period: &str,
        mode: TimeRollMode,
    ) -> Result<RollForwardReport> {
        let provider =
            finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default();
        apply_time_roll_forward(ctx, period, mode, &[], &provider)
    }
    use crate::TimeRollMode;
    use crate::engine::ExecutionContext;
    use finstack_quant_core::dates::{Date, DateExt, DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_statements::types::FinancialModelSpec;
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations::metrics::MetricId;
    use time::Month;
    use time::macros::date;

    #[derive(Clone)]
    struct MissingCashflows(Attributes);

    impl finstack_quant_cashflows::CashflowScheduleSource for MissingCashflows {
        fn raw_cashflow_schedule(
            &self,
            _: &MarketContext,
            _: Date,
        ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule>
        {
            Err(finstack_quant_core::Error::Validation(
                "missing fixing for coupon".into(),
            ))
        }
    }

    impl Instrument for MissingCashflows {
        fn includes_valuation_date_cashflows(&self) -> bool {
            true
        }
        fn id(&self) -> &str {
            "missing-cashflows"
        }
        fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
            finstack_quant_valuations::pricer::InstrumentType::Bond
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn attributes(&self) -> &Attributes {
            &self.0
        }
        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.0
        }
        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
        fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
            Money::new(100.0, Currency::USD)
        }
        fn market_dependencies(
            &self,
        ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
        {
            Ok(Default::default())
        }
    }

    #[test]
    fn fixing_projection_failure_leaves_market_and_date_unchanged() {
        use finstack_quant_core::market_data::{
            context::MarketContextState, scalars::ScalarTimeSeries,
        };

        let origin = date!(2025 - 01 - 01);
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(origin)
            .knots([(0.0, 1.0), (1.0, 0.98)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let mut market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR",
                    vec![(origin, 0.035)],
                    Some(Currency::USD),
                    finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                    finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
                )
                .unwrap(),
            );
        let before = serde_json::to_value(
            MarketContextState::try_from(&market).expect("coherent market snapshot"),
        )
        .unwrap();
        let mut instruments: Vec<Box<dyn Instrument>> =
            vec![Box::new(MissingCashflows(Attributes::new()))];
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: Some(&mut instruments),
            rate_bindings: None,
            calendar: None,
            as_of: origin,
        };
        let error = roll(&mut ctx, "1M", TimeRollMode::CalendarDays)
            .expect_err("fixing projection must fail before committing the roll");
        assert!(matches!(error, crate::Error::Validation(_)));
        let message = error.to_string();
        for detail in [
            "pre-roll fixing projection",
            "missing-cashflows",
            "missing fixing for coupon",
        ] {
            assert!(message.contains(detail), "{message}");
        }
        assert_eq!(ctx.as_of, origin);
        assert_eq!(
            serde_json::to_value(
                MarketContextState::try_from(&*ctx.market).expect("coherent market snapshot")
            )
            .unwrap(),
            before
        );
    }

    #[test]
    fn cashflow_failure_excludes_instrument_from_carry() {
        let market = MarketContext::new();
        let instruments: Vec<Box<dyn Instrument>> =
            vec![Box::new(MissingCashflows(Attributes::new()))];
        let markets = RollMarkets {
            opening: &market,
            projected: &market,
            rolled: &market,
        };
        let (instrument_carry, total_carry, failed_instruments) = calculate_instrument_pnl(
            &instruments,
            &markets,
            date!(2025 - 01 - 01),
            date!(2025 - 02 - 01),
        );
        assert!(instrument_carry.is_empty());
        assert!(total_carry.is_empty());
        assert_eq!(failed_instruments.len(), 1);
        assert_eq!(failed_instruments[0].0, "missing-cashflows");
        assert!(
            failed_instruments[0].1.starts_with("period cash failed:"),
            "{}",
            failed_instruments[0].1
        );
        assert!(
            failed_instruments[0]
                .1
                .contains("missing fixing for coupon")
        );
    }

    #[test]
    fn roll_forward_report_keeps_only_live_fields() {
        let report = RollForwardReport {
            old_date: date!(2025 - 01 - 01),
            new_date: date!(2025 - 02 - 01),
            days: 31,
            instrument_carry: Vec::new(),
            total_carry: IndexMap::new(),
            failed_instruments: Vec::new(),
        };

        assert_eq!(report.days, 31);
    }

    #[test]
    fn apply_time_roll_forward_reports_bond_carry() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid base date");
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid discount curve");

        let mut market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(
            Bond::builder()
                .id("BOND1".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(base_date)
                .maturity(base_date + time::Duration::days(730))
                .cashflow_spec(
                    CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Thirty360)
                        .expect("finite test coupon"),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                    std::num::NonZeroU32::MIN,
                ))
                .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
                .credit_curve_id_opt(None)
                .instrument_pricing_overrides(InstrumentPricingOverrides::default())
                .attributes(Attributes::new())
                .build()
                .expect("valid bond"),
        )];

        let pv_base = instruments
            .first()
            .expect("bond instrument")
            .as_ref()
            .value(&market, base_date)
            .expect("pv at base as_of before roll")
            .amount();

        // 2025-01-01 + 1M lands on Saturday 2025-02-01; ModifiedFollowing under
        // the weekends-only fallback carries it to Monday 2025-02-03.
        let expected_date = base_date + time::Duration::days(33);
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: Some(&mut instruments),
            rate_bindings: None,
            calendar: None,
            as_of: base_date,
        };

        let report = roll(&mut ctx, "1M", TimeRollMode::BusinessDays).expect("time roll succeeds");
        assert_eq!(ctx.as_of, expected_date);
        assert_eq!(report.new_date, expected_date);
        assert_eq!(report.days, 33);
        assert!(
            !report.instrument_carry.is_empty(),
            "expected instrument carry to be populated"
        );

        let bond_carry = report
            .instrument_carry
            .iter()
            .find(|(id, _)| id == "BOND1")
            .expect("BOND1 should have carry entry");
        assert_eq!(
            bond_carry.1.currency(),
            Currency::USD,
            "bond carry is in the bond's PV currency"
        );
        assert!(
            report.total_carry.get(&Currency::USD).is_some(),
            "total carry should have USD entry"
        );

        let rolled = instruments
            .first()
            .expect("bond instrument")
            .as_ref()
            .price_with_metrics(
                &market,
                report.new_date,
                &[MetricId::Theta],
                PricingOptions::default(),
            )
            .expect("metrics at rolled as_of");
        assert!(rolled.value.amount().is_finite());
        assert_ne!(rolled.value.amount(), pv_base);
        let theta = *rolled
            .measures
            .get("theta")
            .expect("theta at rolled horizon");
        assert!(theta.is_finite());
    }

    /// Realized-forward theta: carry uses PV on the rolled market at t1,
    /// not a frozen-knot lookup of the unrolled curve at a shifted as_of.
    #[test]
    fn apply_time_roll_forward_carry_uses_rolled_market_theta() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid base date");
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid discount curve");

        let mut market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(
            Bond::builder()
                .id("BOND1".into())
                .notional(Money::from((100_i64, Currency::USD)))
                .issue_date(base_date)
                .maturity(base_date + time::Duration::days(730))
                .cashflow_spec(
                    CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Thirty360)
                        .expect("finite test coupon"),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                    std::num::NonZeroU32::MIN,
                ))
                .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
                .credit_curve_id_opt(None)
                .instrument_pricing_overrides(InstrumentPricingOverrides::default())
                .attributes(Attributes::new())
                .build()
                .expect("valid bond"),
        )];

        let instrument = instruments.first().expect("bond instrument").as_ref();
        let pv_old = instrument
            .value(&market, base_date)
            .expect("pv at t0 on unrolled market");

        // 2025-01-01 + 1M calendar is 2025-02-01 (31 days, unadjusted).
        let new_date = base_date + time::Duration::days(31);
        let cf_sum = finstack_quant_valuations::metrics::collect_period_cash(
            instrument,
            &market,
            base_date,
            new_date,
            Currency::USD,
        )
        .expect("period cash")
        .total;

        let rolled = market
            .condition(new_date)
            .expect("condition market for expected t1");
        let pv_new = instrument
            .value(&rolled, new_date)
            .expect("pv at t1 on rolled market");
        let expected = pv_new
            .checked_sub(pv_old)
            .and_then(|diff| diff.checked_add(cf_sum))
            .expect("pv diff");
        let expected_carry = expected.amount();

        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: Some(&mut instruments),
            rate_bindings: None,
            calendar: None,
            as_of: base_date,
        };

        let report = roll(&mut ctx, "1M", TimeRollMode::CalendarDays).expect("time roll succeeds");
        assert_eq!(ctx.as_of, new_date);
        assert_eq!(report.days, 31);

        let actual = report
            .total_carry
            .get(&Currency::USD)
            .expect("USD carry")
            .amount();
        assert!(
            (actual - expected_carry).abs() < 1e-10,
            "total_carry[USD] should equal value(rolled, t1) - value(old, t0) + period cash: \
             actual={actual} expected={expected_carry}"
        );
    }

    /// Roll a bare context and return `(new_date, days)` for the given mode.
    fn roll_dates(base_date: Date, period: &str, mode: TimeRollMode) -> (Date, i64) {
        let mut market = MarketContext::new();
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of: base_date,
        };
        let report = roll(&mut ctx, period, mode).expect("time roll succeeds");
        (report.new_date, report.days)
    }

    #[test]
    fn time_roll_rejects_out_of_range_dates_without_mutating_context() {
        use finstack_quant_core::market_data::context::MarketContextState;

        for mode in [
            TimeRollMode::Approximate,
            TimeRollMode::CalendarDays,
            TimeRollMode::BusinessDays,
        ] {
            let mut market = MarketContext::new();
            let before = serde_json::to_value(
                MarketContextState::try_from(&market).expect("coherent market snapshot"),
            )
            .expect("market snapshot");
            let mut ctx = ExecutionContext {
                market: &mut market,
                model: None,
                instruments: None,
                rate_bindings: None,
                calendar: None,
                as_of: Date::MAX,
            };

            let error = roll(&mut ctx, "1D", mode).expect_err("out-of-range roll returns an error");
            assert!(matches!(error, crate::error::Error::Core(_)), "{error}");
            assert_eq!(ctx.as_of, Date::MAX);
            assert_eq!(
                serde_json::to_value(
                    MarketContextState::try_from(&*ctx.market).expect("coherent market snapshot")
                )
                .expect("unchanged market snapshot"),
                before
            );
        }
    }

    #[test]
    fn approximate_mode_preserves_core_month_rounding() {
        let base_date = date!(2025 - 01 - 01);
        assert_eq!(
            roll_dates(base_date, "6M", TimeRollMode::Approximate).1,
            183
        );
        assert_eq!(
            roll_dates(base_date, "12M", TimeRollMode::Approximate).1,
            365
        );
    }

    /// `BusinessDays` must not silently degrade into `CalendarDays`.
    ///
    /// `Tenor::add_to_date` discards the business-day convention when no
    /// calendar is supplied, which previously made the two modes bit-identical
    /// and landed horizons on weekends. The weekends-only fallback keeps them
    /// distinct whenever the unadjusted target is not a business day.
    #[test]
    fn business_days_mode_differs_from_calendar_days_on_weekend_targets() {
        // Wed 2025-01-01 + 1M = Sat 2025-02-01.
        let base_date = date!(2025 - 01 - 01);

        let (cal_date, cal_days) = roll_dates(base_date, "1M", TimeRollMode::CalendarDays);
        assert_eq!(
            cal_date,
            date!(2025 - 02 - 01),
            "calendar mode is unadjusted"
        );
        assert_eq!(cal_days, 31);
        assert!(cal_date.is_weekend(), "test premise: target is a weekend");

        let (bus_date, bus_days) = roll_dates(base_date, "1M", TimeRollMode::BusinessDays);
        assert_eq!(
            bus_date,
            date!(2025 - 02 - 03),
            "ModifiedFollowing should carry Saturday to Monday"
        );
        assert_eq!(bus_days, 33);

        assert_ne!(
            cal_date, bus_date,
            "BusinessDays must not be an alias for CalendarDays"
        );
    }

    /// ModifiedFollowing must roll *back* rather than cross a month boundary.
    #[test]
    fn business_days_mode_honours_modified_following_month_end() {
        // Fri 2025-04-25 + 1W = Fri 2025-05-02 (a business day, unchanged).
        let (plain, _) = roll_dates(date!(2025 - 04 - 25), "1W", TimeRollMode::BusinessDays);
        assert_eq!(plain, date!(2025 - 05 - 02));

        // Mon 2025-03-31 + 2M = Sat 2025-05-31, the last day of May. Plain
        // Following would cross into June, so ModifiedFollowing must step back
        // to Friday 2025-05-30.
        let (month_end, days) = roll_dates(date!(2025 - 03 - 31), "2M", TimeRollMode::BusinessDays);
        assert_eq!(
            month_end,
            date!(2025 - 05 - 30),
            "ModifiedFollowing must not cross the month boundary"
        );
        assert_eq!(days, 60);
    }

    /// When the unadjusted target is already a business day, the two
    /// calendar-resolving modes must agree exactly.
    #[test]
    fn business_and_calendar_modes_agree_on_business_day_targets() {
        // Wed 2025-01-15 + 3M = Tue 2025-04-15, already a business day.
        let base_date = date!(2025 - 01 - 15);
        let calendar = roll_dates(base_date, "3M", TimeRollMode::CalendarDays);
        let business = roll_dates(base_date, "3M", TimeRollMode::BusinessDays);
        assert_eq!(calendar, business);
        assert_eq!(calendar.0, date!(2025 - 04 - 15));
    }

    /// Realized-forward roll semantics : after
    /// `TimeRollForward`, the rolled discount curve satisfies
    /// `DF_rolled(T - dt) = DF_old(T) / DF_old(dt)`, so the booked carry
    /// equals the PV move and the post-roll market state is consistent.
    #[test]
    fn apply_time_roll_forward_realizes_discount_forwards() {
        use finstack_quant_core::dates::DayCountContext;

        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid base date");
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots(vec![(0.0, 1.0), (1.0, 0.98), (2.0, 0.955), (5.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid discount curve");
        let old_curve = curve.clone();

        let mut market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: Some(&mut model),
            instruments: None,
            rate_bindings: None,
            calendar: None,
            as_of: base_date,
        };

        let report = roll(&mut ctx, "1M", TimeRollMode::CalendarDays).expect("time roll succeeds");

        let rolled_curve = market.get_discount("USD-OIS").expect("rolled curve");
        let dt = old_curve
            .day_count()
            .year_fraction(base_date, report.new_date, DayCountContext::default())
            .expect("year fraction");
        let df_dt = old_curve.df(dt).expect("df");

        for t_old in [1.0_f64, 2.0, 5.0] {
            let expected = old_curve.df(t_old).expect("df") / df_dt;
            let actual = rolled_curve.df(t_old - dt).expect("df");
            assert!(
                (actual - expected).abs() < 1e-12,
                "DF_rolled({}) should equal DF_old({t_old})/DF_old(dt): {actual} vs {expected}",
                t_old - dt
            );
        }
    }
}
