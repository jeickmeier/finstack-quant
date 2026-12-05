//! Builders for interest rate instruments from market quotes.

use crate::build::BuildCtx;
use crate::build::spot_date::resolve_spot_date;
use crate::quotes::Pillar;
use crate::quotes::RateQuote;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::dates::calendar_by_id_strict;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, HolidayCalendar, Tenor, TenorUnit, adjust,
    third_wednesday,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::{
    Instrument, ListedFutureTerms, PayReceive, Position,
};
use finstack_quant_valuations_core::market::conventions::{
    ConventionRegistry, IrFutureReferencePeriod, RateIndexConventions, RateIndexKind,
};
use finstack_quant_valuations_rates::deposit::Deposit;
use finstack_quant_valuations_rates::fra::ForwardRateAgreement;
use finstack_quant_valuations_rates::ir_future::{FutureContractSpecs, InterestRateFuture};
use finstack_quant_valuations_rates::irs::{InterestRateSwap, IrsLegConventions};
use finstack_quant_valuations_rates::{FixedLegSpec, FloatLegSpec};
use rust_decimal::Decimal;

/// Build an interest rate instrument from a [`RateQuote`].
///
/// This function resolves conventions, calculates accrual dates, and constructs a concrete
/// instrument instance based on the quote type. Supported quote types include deposits, FRAs,
/// interest rate futures, and swaps (both term and overnight).
///
/// # Arguments
///
/// * `quote` - The market quote containing rate/price and pillar information
/// * `ctx` - Build context with valuation date, notional, and curve mappings
///
/// # Returns
///
/// `Ok(Box<dyn Instrument>)` with the constructed instrument, or `Err` if:
/// - Convention lookup fails (missing index or future contract)
/// - Calendar resolution fails
/// - Date calculations fail (invalid tenor, business day adjustment)
/// - Instrument construction fails (invalid parameters)
///
/// # See Also
///
/// - [`RateQuote`] for supported quote types
/// - [`BuildCtx`] for build context configuration
#[cfg(test)]
pub(crate) fn build_rate_instrument(
    quote: &RateQuote,
    ctx: &BuildCtx,
) -> Result<Box<dyn Instrument>> {
    build_rate_instrument_with_dates(quote, ctx).map(|(instrument, _)| instrument)
}

/// Build an interest-rate instrument together with its resolved calibration dates in a single pass.
pub(crate) fn build_rate_instrument_with_dates(
    quote: &RateQuote,
    ctx: &BuildCtx,
) -> Result<(Box<dyn Instrument>, Date)> {
    tracing::debug!(quote_id = %quote.id(), "building rate instrument");
    let registry = ConventionRegistry::try_global()?;
    let dates = resolve_rate_quote_dates(quote, ctx, registry)?;
    match dates {
        RateResolvedDates::Deposit { end, .. } => {
            Ok((build_deposit(quote, ctx, registry, dates)?, end))
        }
        RateResolvedDates::Fra { end, .. } => Ok((build_fra(quote, ctx, registry, dates)?, end)),
        RateResolvedDates::Future { period_end, .. } => {
            Ok((build_future(quote, ctx, registry, dates)?, period_end))
        }
        RateResolvedDates::Swap { .. } => {
            let swap = build_swap(quote, ctx, registry, dates)?;
            let (_, pillar) = swap_payment_span(&swap)?;
            Ok((Box::new(swap), pillar))
        }
    }
}

/// Earliest and latest actual cash dates across the swap's two payment schedules.
pub(crate) fn swap_payment_span(swap: &InterestRateSwap) -> Result<(Date, Date)> {
    let fixed = swap
        .fixed_leg
        .schedule_params(swap.adjust_fixed_accrual_dates);
    let float = swap.float_leg.schedule_params(
        swap.float_leg.calendar_or_weekends(),
        Some(swap.float_leg.reset_lag_days),
        swap.adjust_float_accrual_dates,
    );
    let span = |leg| {
        let periods = finstack_quant_cashflows::builder::build_periods(leg)?;
        periods
            .first()
            .zip(periods.last())
            .map(|(first, last)| (first.payment_date, last.payment_date))
            .ok_or_else(|| Error::Validation(format!("Swap {} generated an empty leg", swap.id)))
    };
    let (fixed_first, fixed_last) = span(fixed)?;
    let (float_first, float_last) = span(float)?;
    Ok((fixed_first.min(float_first), fixed_last.max(float_last)))
}

/// Resolved date set for an interest-rate market quote.
#[derive(Debug, Clone, Copy)]
pub(crate) enum RateResolvedDates {
    /// Deposit accrual dates.
    Deposit {
        /// Accrual start date.
        start: Date,
        /// Accrual end date.
        end: Date,
    },
    /// FRA accrual and fixing dates.
    Fra {
        /// Fixing date.
        fixing: Date,
        /// Accrual start date.
        start: Date,
        /// Accrual end date.
        end: Date,
    },
    /// Interest-rate future dates.
    Future {
        /// Adjusted contract expiry.
        expiry: Date,
        /// Underlying period start.
        period_start: Date,
        /// Underlying period end.
        period_end: Date,
        /// Underlying rate fixing date.
        fixing: Date,
    },
    /// Swap accrual dates plus calibration pillar date.
    Swap {
        /// Swap start date.
        start: Date,
        /// End that anchors the legs' regular grid: the adjusted maturity, or
        /// for an end-of-month swap the calendar month-end the schedule then
        /// adjusts.
        end: Date,
        /// Whether the contractual coupon grid preserves month end.
        end_of_month: bool,
    },
}

fn resolve_pillar_date(
    pillar: &Pillar,
    base_date: Date,
    cal: &dyn finstack_quant_core::dates::HolidayCalendar,
    business_day_convention: BusinessDayConvention,
) -> Result<Date> {
    match pillar {
        Pillar::Tenor(t) => t.add_to_date(base_date, Some(cal), business_day_convention),
        Pillar::Date(d) => adjust(*d, business_day_convention, cal),
    }
}

fn matches_fra_tenor(
    start_pillar: &Pillar,
    end_pillar: &Pillar,
    start: Date,
    end: Date,
    tenor: Tenor,
    business_day_convention: BusinessDayConvention,
    calendar: &dyn HolidayCalendar,
) -> Result<bool> {
    // A quoted 3x6, for example, has two offsets from the same spot anchor.
    // Rolling three months from an already clamped February date can lose it.
    if let (Pillar::Tenor(first), Pillar::Tenor(last)) = (start_pillar, end_pillar)
        && let (Some(first_month), Some(last_month), Some(index_months)) =
            (first.months(), last.months(), tenor.months())
    {
        return Ok(last_month.checked_sub(first_month) == Some(index_months));
    }

    // An explicit date may already have been adjusted. Check the unadjusted
    // anchors that actually roll to that start, including a month-end roll.
    let mut previous = start.add_business_days(-1, calendar)?;
    let next = start.add_business_days(1, calendar)?;
    while let Some(anchor) = previous.next_day()
        && anchor < next
    {
        previous = anchor;
        if adjust(anchor, business_day_convention, calendar)? != start {
            continue;
        }
        let maturity = tenor.add_to_date(anchor, None, BusinessDayConvention::Unadjusted)?;
        if adjust(maturity, business_day_convention, calendar)? == end
            || (tenor.months().is_some()
                && anchor == anchor.end_of_month()
                && adjust(maturity.end_of_month(), business_day_convention, calendar)? == end)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Resolve rate quote dates without requiring callers to inspect the boxed instrument.
fn resolve_rate_quote_dates(
    quote: &RateQuote,
    ctx: &BuildCtx,
    registry: &ConventionRegistry,
) -> Result<RateResolvedDates> {
    match quote {
        RateQuote::Deposit { index, pillar, .. } => {
            let conv = registry.require_rate_index(index)?;
            let spot = resolve_spot_date(
                ctx.as_of(),
                &conv.market_calendar_id,
                conv.market_settlement_days,
                conv.market_business_day_convention,
            )?;
            let cal = calendar_by_id_strict(&conv.market_calendar_id)?;
            let end = resolve_pillar_date(pillar, spot, cal, conv.market_business_day_convention)?;
            Ok(RateResolvedDates::Deposit { start: spot, end })
        }
        RateQuote::Fra {
            id,
            index,
            start: start_pillar,
            end: end_pillar,
            ..
        } => {
            let conv = registry.require_rate_index(index)?;
            let spot = resolve_spot_date(
                ctx.as_of(),
                &conv.market_calendar_id,
                conv.market_settlement_days,
                conv.market_business_day_convention,
            )?;
            let cal = calendar_by_id_strict(&conv.market_calendar_id)?;
            let start =
                resolve_pillar_date(start_pillar, spot, cal, conv.market_business_day_convention)?;
            let end =
                resolve_pillar_date(end_pillar, spot, cal, conv.market_business_day_convention)?;
            let tenor = conv
                .tenor
                .filter(|_| conv.kind == RateIndexKind::Term)
                .ok_or_else(|| {
                    Error::Validation(format!("FRA {id} requires a term fixing benchmark"))
                })?;
            if !matches_fra_tenor(
                start_pillar,
                end_pillar,
                start,
                end,
                tenor,
                conv.market_business_day_convention,
                cal,
            )? {
                return Err(Error::Validation(format!(
                    "FRA {id} accrual {start} to {end} does not match the {tenor} tenor of {index}"
                )));
            }
            let fixing = resolve_fixing_date(start, conv)?;
            Ok(RateResolvedDates::Fra { fixing, start, end })
        }
        RateQuote::Futures {
            contract, expiry, ..
        } => {
            let fut_conv = registry.require_ir_future(contract)?;
            let idx_conv = registry.require_rate_index(&fut_conv.index_id)?;
            let cal = calendar_by_id_strict(&fut_conv.calendar_id)?;
            let business_day_convention = idx_conv.market_business_day_convention;
            let expiry = adjust(*expiry, business_day_convention, cal)?;
            let (period_start, period_end) = match fut_conv.reference_period {
                IrFutureReferencePeriod::ForwardStarting => {
                    let period_start_unadj =
                        expiry.add_business_days(fut_conv.settlement_days, cal)?;
                    let period_start = adjust(period_start_unadj, business_day_convention, cal)?;
                    let delivery_tenor = finstack_quant_core::dates::Tenor::new(
                        fut_conv.delivery_months as u32,
                        TenorUnit::Months,
                    )?;
                    let period_end = delivery_tenor.add_to_date(
                        period_start,
                        Some(cal),
                        business_day_convention,
                    )?;
                    (period_start, period_end)
                }
                IrFutureReferencePeriod::ImmQuarterInArrears => {
                    let period_end = third_wednesday(expiry.month(), expiry.year())?;
                    let expected_expiry = period_end.add_business_days(-1, cal)?;
                    if expiry != expected_expiry {
                        return Err(Error::Validation(format!(
                            "IR future {contract} expiry {expiry} must be the business day before ending IMM date {period_end}"
                        )));
                    }
                    let start_month_anchor =
                        period_end.add_months(-(fut_conv.delivery_months as i32))?;
                    let period_start =
                        third_wednesday(start_month_anchor.month(), start_month_anchor.year())?;
                    (period_start, period_end)
                }
                IrFutureReferencePeriod::CalendarMonthInArrears => {
                    let period_start = Date::from_calendar_date(expiry.year(), expiry.month(), 1)
                        .map_err(|err| Error::Validation(err.to_string()))?;
                    let period_end = period_start.add_months(1)?;
                    let expected_expiry = period_end.add_business_days(-1, cal)?;
                    if expiry != expected_expiry {
                        return Err(Error::Validation(format!(
                            "IR future {contract} expiry {expiry} must be the last business day of its reference month ({expected_expiry})"
                        )));
                    }
                    (period_start, period_end)
                }
                IrFutureReferencePeriod::BusinessMonthInArrears => {
                    let calendar_start = Date::from_calendar_date(expiry.year(), expiry.month(), 1)
                        .map_err(|err| Error::Validation(err.to_string()))?;
                    let calendar_end = calendar_start.add_months(1)?;
                    let expected_expiry = calendar_end.add_business_days(-1, cal)?;
                    if expiry != expected_expiry {
                        return Err(Error::Validation(format!(
                            "IR future {contract} expiry {expiry} must be the last business day of its reference month ({expected_expiry})"
                        )));
                    }
                    (
                        adjust(calendar_start, BusinessDayConvention::Following, cal)?,
                        adjust(calendar_end, BusinessDayConvention::Following, cal)?,
                    )
                }
            };
            let fixing = if fut_conv.compounding == FloatingLegCompounding::Simple {
                resolve_fixing_date(period_start, idx_conv)?
            } else {
                period_end - time::Duration::days(1)
            };
            Ok(RateResolvedDates::Future {
                expiry,
                period_start,
                period_end,
                fixing,
            })
        }
        RateQuote::Swap { index, pillar, .. } => {
            let conv = registry.require_rate_index(index)?;
            let start = resolve_spot_date(
                ctx.as_of(),
                &conv.market_calendar_id,
                conv.market_settlement_days,
                conv.market_business_day_convention,
            )?;
            let cal = calendar_by_id_strict(&conv.market_calendar_id)?;
            let end_of_month = matches!(pillar, Pillar::Tenor(t)
                if matches!(t.unit(), TenorUnit::Months | TenorUnit::Years))
                && conv.swap_end_of_month
                && start.add_business_days(1, cal)?.month() != start.month();
            // Keep the contractual anchor for the backward coupon grid. Each leg
            // adjusts its payment and accrual dates after generating the schedule.
            let unadjusted_end = match pillar {
                Pillar::Tenor(tenor) => {
                    tenor.add_to_date(start, None, BusinessDayConvention::Unadjusted)?
                }
                Pillar::Date(date) => *date,
            };
            let end = if end_of_month {
                unadjusted_end.end_of_month()
            } else {
                unadjusted_end
            };
            Ok(RateResolvedDates::Swap {
                start,
                end,
                end_of_month,
            })
        }
    }
}

fn build_deposit(
    quote: &RateQuote,
    ctx: &BuildCtx,
    registry: &ConventionRegistry,
    dates: RateResolvedDates,
) -> Result<Box<dyn Instrument>> {
    let RateQuote::Deposit {
        id, index, rate, ..
    } = quote
    else {
        return Err(Error::Validation(
            "build_deposit called with non-deposit rate quote".to_string(),
        ));
    };

    let conv = registry.require_rate_index(index)?;
    let RateResolvedDates::Deposit { start, end } = dates else {
        return Err(Error::Validation(
            "resolved non-deposit dates for deposit quote".to_string(),
        ));
    };

    let deposit = Deposit::builder()
        .id(InstrumentId::new(id.as_str()))
        .notional(Money::new(ctx.notional(), conv.currency)?)
        .start_date(start)
        .maturity(end)
        .day_count(conv.day_count)
        .fixed_rate_opt(Some(finstack_quant_core::decimal::f64_to_decimal(*rate)?))
        .discount_curve_id(CurveId::new(ctx.require_curve_id("discount")?.to_string()))
        .business_day_convention(conv.market_business_day_convention)
        .calendar_id_opt(Some(conv.market_calendar_id.clone().into()))
        .attributes(Default::default())
        .build()?;

    Ok(Box::new(deposit))
}

fn build_fra(
    quote: &RateQuote,
    ctx: &BuildCtx,
    registry: &ConventionRegistry,
    dates: RateResolvedDates,
) -> Result<Box<dyn Instrument>> {
    let RateQuote::Fra {
        id, index, rate, ..
    } = quote
    else {
        return Err(Error::Validation(
            "build_fra called with non-FRA rate quote".to_string(),
        ));
    };

    let conv = registry.require_rate_index(index)?;
    let RateResolvedDates::Fra {
        fixing,
        start: start_date,
        end: end_date,
    } = dates
    else {
        return Err(Error::Validation(
            "resolved non-FRA dates for FRA quote".to_string(),
        ));
    };

    let fra = ForwardRateAgreement::builder()
        .id(InstrumentId::new(id.as_str()))
        .notional(Money::new(ctx.notional(), conv.currency)?)
        .fixing_date(fixing)
        .start_date(start_date)
        .maturity(end_date)
        .fixed_rate(finstack_quant_core::decimal::f64_to_decimal(*rate)?)
        .day_count(conv.day_count)
        .reset_lag_days(conv.default_reset_lag_days)
        .discount_curve_id(CurveId::new(ctx.require_curve_id("discount")?.to_string()))
        .forward_curve_id(CurveId::new(ctx.require_curve_id("forward")?.to_string()))
        .side(PayReceive::Receive)
        .fixing_calendar_id_opt(Some(conv.fixing_calendar_id.clone().into()))
        .fixing_business_day_convention_opt(Some(conv.market_business_day_convention))
        .attributes(Default::default())
        .build()?;

    Ok(Box::new(fra))
}

fn build_future(
    quote: &RateQuote,
    ctx: &BuildCtx,
    registry: &ConventionRegistry,
    dates: RateResolvedDates,
) -> Result<Box<dyn Instrument>> {
    let RateQuote::Futures {
        id,
        contract,
        price,
        convexity_adjustment,
        ..
    } = quote
    else {
        return Err(Error::Validation(
            "build_future called with non-future rate quote".to_string(),
        ));
    };

    let fut_conv = registry.require_ir_future(contract)?;
    let idx_conv = registry.require_rate_index(&fut_conv.index_id)?;
    let RateResolvedDates::Future {
        expiry: expiry_date,
        period_start,
        period_end,
        fixing,
    } = dates
    else {
        return Err(Error::Validation(
            "resolved non-future dates for futures quote".to_string(),
        ));
    };

    let contract_specs = FutureContractSpecs {
        face_value: fut_conv.face_value,
        tick_size: fut_conv.tick_size,
        delivery_months: fut_conv.delivery_months,
        convexity_adjustment: Some(*convexity_adjustment),
    };
    // Term-rate contracts stop carrying value after the last trading day;
    // in-arrears overnight contracts settle at the reference-period end.
    let settlement_date = match fut_conv.compounding {
        FloatingLegCompounding::Simple => expiry_date,
        _ => period_end,
    };
    let terms = ListedFutureTerms::new(
        ctx.notional() / fut_conv.face_value,
        fut_conv.tick_value / fut_conv.tick_size,
        idx_conv.currency,
        *price,
        expiry_date,
        settlement_date,
        Position::Long,
    )?;

    let future = InterestRateFuture::builder()
        .id(InstrumentId::new(id.as_str()))
        .terms(terms)
        .fixing_date(fixing)
        .period_start(period_start)
        .period_end(period_end)
        .day_count(idx_conv.day_count)
        .contract_specs(contract_specs)
        .discount_curve_id(CurveId::new(ctx.require_curve_id("discount")?.to_string()))
        .forward_curve_id(CurveId::new(ctx.require_curve_id("forward")?.to_string()))
        .compounding(fut_conv.compounding)
        .index_id_opt(Some(fut_conv.index_id.clone()))
        .fixing_calendar_id_opt(Some(idx_conv.fixing_calendar_id.clone().into()))
        .attributes(Default::default())
        .build()?;

    Ok(Box::new(future))
}

fn build_swap(
    quote: &RateQuote,
    ctx: &BuildCtx,
    registry: &ConventionRegistry,
    dates: RateResolvedDates,
) -> Result<InterestRateSwap> {
    let RateQuote::Swap {
        id,
        index,
        rate,
        spread_decimal,
        ..
    } = quote
    else {
        return Err(Error::Validation(
            "build_swap called with non-swap rate quote".to_string(),
        ));
    };

    let conv = registry.require_rate_index(index)?;
    let RateResolvedDates::Swap {
        start,
        end,
        end_of_month,
    } = dates
    else {
        return Err(Error::Validation(
            "resolved non-swap dates for swap quote".to_string(),
        ));
    };

    let leg_conv = IrsLegConventions {
        fixed_frequency: conv.default_fixed_leg_frequency,
        float_frequency: conv.default_payment_frequency,
        fixed_day_count: conv.default_fixed_leg_day_count,
        float_day_count: conv.day_count,
        business_day_convention: conv.market_business_day_convention,
        payment_calendar_id: Some(conv.market_calendar_id.clone().into()),
        fixing_calendar_id: Some(conv.fixing_calendar_id.clone().into()),
        stub: conv.swap_stub,
        reset_lag_days: conv.default_reset_lag_days,
        payment_lag_days: conv.default_payment_lag_days,
    };

    let rate_decimal = finstack_quant_core::decimal::f64_to_decimal(*rate)?;
    let compounding = match conv.kind {
        RateIndexKind::Term => FloatingLegCompounding::Simple,
        RateIndexKind::OvernightRfr => match ctx.ois_compounding_override() {
            // Step-level override takes precedence over the per-index registry
            // default. This lets a calibration step match a vendor-specific
            // convention (e.g. Bloomberg SWPM SOFR uses CompoundedWithRateCutoff)
            // without changing the global registry.
            Some(override_compounding) => *override_compounding,
            None => conv.ois_compounding.ok_or_else(|| {
                Error::Validation(
                    "Overnight RFR index conventions must specify `ois_compounding`".to_string(),
                )
            })?,
        },
    };

    if matches!(conv.kind, RateIndexKind::OvernightRfr)
        && matches!(compounding, FloatingLegCompounding::Simple)
    {
        return Err(Error::Validation(
            "OIS swap requires compounded-in-arrears floating compounding".to_string(),
        ));
    }

    let discount_id = ctx.require_curve_id("discount")?.to_string();
    let forward_id = ctx.require_curve_id("forward")?.to_string();
    let fixed = FixedLegSpec {
        discount_curve_id: CurveId::new(discount_id.clone()),
        rate: rate_decimal,
        frequency: leg_conv.fixed_frequency,
        day_count: leg_conv.fixed_day_count,
        business_day_convention: leg_conv.business_day_convention,
        calendar_id: leg_conv.payment_calendar_id.clone(),
        stub: leg_conv.stub,
        start,
        end,

        payment_lag_days: leg_conv.payment_lag_days,
        end_of_month,
    };

    let float = FloatLegSpec {
        discount_curve_id: CurveId::new(discount_id),
        index_id: index.clone(),
        forward_curve_id: CurveId::new(forward_id),
        spread_bp: Decimal::ZERO,
        frequency: leg_conv.float_frequency,
        day_count: leg_conv.float_day_count,
        business_day_convention: leg_conv.business_day_convention,
        calendar_id: leg_conv.payment_calendar_id,
        stub: leg_conv.stub,
        reset_lag_days: leg_conv.reset_lag_days,
        fixing_calendar_id: leg_conv.fixing_calendar_id,
        start,
        end,
        compounding,
        payment_lag_days: leg_conv.payment_lag_days,
        end_of_month,
    };

    let mut swap = InterestRateSwap::builder()
        .id(InstrumentId::new(id.as_str()))
        .notional(Money::new(ctx.notional(), conv.currency)?)
        .side(PayReceive::Pay)
        .adjust_fixed_accrual_dates(true)
        .adjust_float_accrual_dates(true)
        .fixed_leg(fixed)
        .float_leg(float)
        .build()?;

    apply_swap_spread(&mut swap, spread_decimal)?;
    Ok(swap)
}

fn apply_swap_spread(swap: &mut InterestRateSwap, spread_decimal: &Option<f64>) -> Result<()> {
    let Some(spread_decimal) = spread_decimal else {
        return Ok(());
    };

    // `spread_decimal` is in decimal format (e.g. 0.0010 for 10bp).
    let spread_bp_f64 = *spread_decimal * 10_000.0;
    swap.float_leg.spread_bp = finstack_quant_core::decimal::f64_to_decimal(spread_bp_f64)?;
    Ok(())
}

fn resolve_fixing_date(start: Date, conv: &RateIndexConventions) -> Result<Date> {
    let cal = calendar_by_id_strict(&conv.fixing_calendar_id)?;
    let lag = conv.default_reset_lag_days;

    start.add_business_days(-lag, cal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quotes::{Pillar, QuoteId};
    use finstack_quant_core::FxHashMap;
    use finstack_quant_core::types::IndexId;

    fn usd_build_ctx() -> BuildCtx {
        let as_of = Date::from_calendar_date(2024, time::Month::January, 2)
            .expect("valid USD rate build date");
        let mut curve_ids = FxHashMap::default();
        curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
        curve_ids.insert("forward".to_string(), "USD-SOFR".to_string());
        BuildCtx::new(as_of, 1_000_000.0, curve_ids)
    }

    /// Test that spread_decimal is correctly converted to basis points
    #[test]
    fn test_swap_spread_decimal_conversion() -> Result<()> {
        let ctx = usd_build_ctx();

        // Create a swap quote with spread_decimal = 0.0010 (10bp)
        let quote = RateQuote::Swap {
            id: QuoteId::new("USD-SOFR-OIS-SWAP-5Y"),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    5,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor fixture"),
            ),
            rate: 0.0450,
            spread_decimal: Some(0.0010), // 10bp in decimal
        };

        let instrument = build_rate_instrument(&quote, &ctx)?;

        // Downcast to InterestRateSwap to access spread_bp
        use finstack_quant_valuations_rates::irs::InterestRateSwap;
        let swap = instrument
            .as_any()
            .downcast_ref::<InterestRateSwap>()
            .expect("Expected InterestRateSwap");

        // Verify spread_decimal (0.0010) was converted to spread_bp (10.0)
        assert_eq!(
            swap.float_leg.spread_bp,
            rust_decimal::Decimal::try_from(10.0).expect("valid"),
            "Expected spread_decimal of 0.0010 to convert to 10.0 basis points"
        );

        Ok(())
    }

    /// Test that swap with no spread works correctly
    #[test]
    fn test_swap_no_spread() -> Result<()> {
        let ctx = usd_build_ctx();

        let quote = RateQuote::Swap {
            id: QuoteId::new("USD-SOFR-OIS-SWAP-5Y"),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    5,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor fixture"),
            ),
            rate: 0.0450,
            spread_decimal: None,
        };

        let instrument = build_rate_instrument(&quote, &ctx)?;

        // Should build successfully
        use finstack_quant_valuations_rates::irs::InterestRateSwap;
        let swap = instrument
            .as_any()
            .downcast_ref::<InterestRateSwap>()
            .expect("Expected InterestRateSwap");

        // Default spread_bp should be 0.0
        assert_eq!(
            swap.float_leg.spread_bp,
            rust_decimal::Decimal::ZERO,
            "Expected default spread_bp to be 0.0"
        );

        Ok(())
    }

    /// Test spread conversion with various values
    #[test]
    fn test_swap_spread_various_values() -> Result<()> {
        let test_cases = vec![
            (0.0001, 1.0),    // 1bp
            (0.0010, 10.0),   // 10bp
            (0.0050, 50.0),   // 50bp
            (0.0100, 100.0),  // 100bp (1%)
            (-0.0010, -10.0), // -10bp (negative spread)
        ];

        for (spread_decimal, expected_bp) in test_cases {
            let ctx = usd_build_ctx();

            let quote = RateQuote::Swap {
                id: QuoteId::new("USD-SOFR-OIS-SWAP-5Y"),
                index: IndexId::new("USD-SOFR-OIS"),
                pillar: Pillar::Tenor(
                    finstack_quant_core::dates::Tenor::new(
                        5,
                        finstack_quant_core::dates::TenorUnit::Years,
                    )
                    .expect("valid tenor fixture"),
                ),
                rate: 0.0450,
                spread_decimal: Some(spread_decimal),
            };

            let instrument = build_rate_instrument(&quote, &ctx)?;

            use finstack_quant_valuations_rates::irs::InterestRateSwap;
            let swap = instrument
                .as_any()
                .downcast_ref::<InterestRateSwap>()
                .expect("Expected InterestRateSwap");

            assert_eq!(
                swap.float_leg.spread_bp,
                rust_decimal::Decimal::try_from(expected_bp).expect("valid"),
                "spread_decimal {} should convert to {} basis points",
                spread_decimal,
                expected_bp
            );
        }

        Ok(())
    }

    /// Test that NaN spread_decimal produces an error
    #[test]
    fn test_swap_spread_nan_returns_error() {
        let ctx = usd_build_ctx();

        let quote = RateQuote::Swap {
            id: QuoteId::new("USD-SOFR-OIS-SWAP-5Y"),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    5,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor fixture"),
            ),
            rate: 0.0450,
            spread_decimal: Some(f64::NAN),
        };

        let result = build_rate_instrument(&quote, &ctx);
        assert!(result.is_err(), "NaN spread_decimal should return an error");

        // Verify error message contains expected text
        let err = result.err().expect("should be error");
        let err_str = err.to_string();
        assert!(
            err_str.contains("Non-finite") || err_str.contains("NaN"),
            "Error should mention non-finite value: {}",
            err_str
        );
    }

    /// Test that infinity spread_decimal produces an error
    #[test]
    fn test_swap_spread_infinity_returns_error() {
        let ctx = usd_build_ctx();

        // Test positive infinity
        let quote = RateQuote::Swap {
            id: QuoteId::new("USD-SOFR-OIS-SWAP-5Y"),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    5,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor fixture"),
            ),
            rate: 0.0450,
            spread_decimal: Some(f64::INFINITY),
        };

        let result = build_rate_instrument(&quote, &ctx);
        assert!(
            result.is_err(),
            "Positive infinity spread_decimal should return an error"
        );

        // Test negative infinity
        let quote_neg = RateQuote::Swap {
            id: QuoteId::new("USD-SOFR-OIS-SWAP-5Y"),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    5,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor fixture"),
            ),
            rate: 0.0450,
            spread_decimal: Some(f64::NEG_INFINITY),
        };

        let result_neg = build_rate_instrument(&quote_neg, &ctx);
        assert!(
            result_neg.is_err(),
            "Negative infinity spread_decimal should return an error"
        );
    }

    /// Regression test: verify that reset_lag_days uses positive T-minus semantics.
    /// With reset_lag_days = 2, the fixing date should be 2 business days BEFORE accrual start.
    #[test]
    fn test_fixing_date_is_t_minus_2() -> Result<()> {
        let ctx = usd_build_ctx();

        // Build an FRA with USD-SOFR-3M index (which has reset_lag_days = 2 in conventions)
        let quote = RateQuote::Fra {
            id: QuoteId::new("USD-SOFR-FRA-3x6"),
            index: IndexId::new("USD-SOFR-3M"),
            start: Pillar::Tenor("3M".parse().expect("valid 3M FRA start tenor")),
            end: Pillar::Tenor("6M".parse().expect("valid 6M FRA end tenor")),
            rate: 0.05,
        };

        let instrument = build_rate_instrument(&quote, &ctx)?;

        use finstack_quant_valuations_rates::fra::ForwardRateAgreement;
        let fra = instrument
            .as_any()
            .downcast_ref::<ForwardRateAgreement>()
            .expect("Expected ForwardRateAgreement");

        // If fixing_date is provided, it should be BEFORE the start date (T-2 semantics)
        if let Some(fixing_date) = fra.fixing_date {
            assert!(
                fixing_date < fra.start_date,
                "Fixing date {} should be before start date {} (T-minus semantics)",
                fixing_date,
                fra.start_date
            );

            // Verify it's approximately 2 business days before (exact depends on calendar)
            let days_diff = (fra.start_date - fixing_date).whole_days();
            assert!(
                (2..=4).contains(&days_diff),
                "Fixing date should be ~2 business days before start, got {} calendar days",
                days_diff
            );
        }

        Ok(())
    }

    #[test]
    fn test_swap_defaults_to_short_front_stub() -> Result<()> {
        let ctx = usd_build_ctx();

        let quote = RateQuote::Swap {
            id: QuoteId::new("USD-SOFR-OIS-SWAP-5Y"),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    5,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor fixture"),
            ),
            rate: 0.0450,
            spread_decimal: None,
        };

        let instrument = build_rate_instrument(&quote, &ctx)?;
        use finstack_quant_valuations_rates::irs::InterestRateSwap;
        let swap = instrument
            .as_any()
            .downcast_ref::<InterestRateSwap>()
            .expect("Expected InterestRateSwap");

        assert_eq!(
            swap.fixed_leg.stub,
            finstack_quant_core::dates::StubKind::ShortFront
        );
        assert_eq!(
            swap.float_leg.stub,
            finstack_quant_core::dates::StubKind::ShortFront
        );

        Ok(())
    }

    #[test]
    fn test_swap_enables_eom_when_start_is_month_end() -> Result<()> {
        let as_of = Date::from_calendar_date(2024, time::Month::January, 31)
            .expect("valid month-end swap build date");
        let mut curve_ids = FxHashMap::default();
        curve_ids.insert("discount".to_string(), "GBP-SONIA-OIS".to_string());
        curve_ids.insert("forward".to_string(), "GBP-SONIA-OIS".to_string());
        let ctx = BuildCtx::new(as_of, 1_000_000.0, curve_ids);

        let quote = RateQuote::Swap {
            id: QuoteId::new("GBP-SONIA-OIS-SWAP-2Y"),
            index: IndexId::new("GBP-SONIA-OIS"),
            pillar: Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    2,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor fixture"),
            ),
            rate: 0.04,
            spread_decimal: None,
        };

        let instrument = build_rate_instrument(&quote, &ctx)?;
        use finstack_quant_valuations_rates::irs::InterestRateSwap;
        let swap = instrument
            .as_any()
            .downcast_ref::<InterestRateSwap>()
            .expect("Expected InterestRateSwap");

        assert!(
            swap.fixed_leg.start.month() == time::Month::January
                && swap.fixed_leg.start.day() == 31
        );
        assert!(swap.fixed_leg.end_of_month);
        assert!(swap.float_leg.end_of_month);

        Ok(())
    }

    #[test]
    fn eom_swap_anchors_on_month_end_when_maturity_is_not_a_business_day() -> Result<()> {
        // Spot from 2025-01-29 is the month-end 2025-01-31; one year later is a
        // Saturday that adjusts to 2026-01-30, which an end-of-month grid
        // cannot anchor on.
        let as_of = Date::from_calendar_date(2025, time::Month::January, 29)
            .expect("valid swap build date");
        let mut curve_ids = FxHashMap::default();
        curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
        curve_ids.insert("forward".to_string(), "USD-OIS".to_string());
        let ctx = BuildCtx::new(as_of, 1_000_000.0, curve_ids);
        let quote = RateQuote::Swap {
            id: QuoteId::new("USD-OIS-SWAP-1Y"),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    1,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor fixture"),
            ),
            rate: 0.04,
            spread_decimal: None,
        };
        let instrument = build_rate_instrument(&quote, &ctx)?;
        use finstack_quant_valuations_rates::irs::InterestRateSwap;
        let swap = instrument
            .as_any()
            .downcast_ref::<InterestRateSwap>()
            .expect("Expected InterestRateSwap");
        let month_end =
            Date::from_calendar_date(2026, time::Month::January, 31).expect("valid month-end");
        assert!(swap.fixed_leg.end_of_month);
        assert_eq!(swap.fixed_leg.end, month_end);
        assert_eq!(swap.float_leg.end, month_end);
        let leg = &swap.fixed_leg;
        let periods = finstack_quant_cashflows::builder::build_periods(
            finstack_quant_cashflows::builder::BuildPeriodsParams {
                start: leg.start,
                end: leg.end,
                frequency: leg.frequency,
                stub: leg.stub,
                business_day_convention: leg.business_day_convention,
                calendar_id: leg.calendar_id.as_deref().expect("leg calendar"),
                end_of_month: leg.end_of_month,
                day_count: leg.day_count,
                payment_lag_days: leg.payment_lag_days,
                reset_lag_days: None,
                adjust_accrual_dates: false,
                roll_rule: finstack_quant_cashflows::builder::RollRule::None,
            },
        )?;
        let last = periods.last().expect("one period");
        assert_eq!(last.unadjusted_end, month_end);
        Ok(())
    }
}
