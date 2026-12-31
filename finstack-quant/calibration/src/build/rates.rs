//! Builders for interest rate instruments from market quotes.

use crate::build::RatesBuildCtx;
use crate::build::spot_date::resolve_spot_date;
use crate::quotes::{Pillar, QuoteId};
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::dates::calendar_by_id_strict;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, HolidayCalendar, Tenor, TenorUnit, adjust,
    third_wednesday,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{IndexId, InstrumentId};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::{ListedFutureTerms, PayReceive, Position};
use finstack_quant_valuations_core::market::conventions::ids::IrFutureContractId;
use finstack_quant_valuations_core::market::conventions::{
    ConventionRegistry, IrFutureConventions, IrFutureReferencePeriod, RateIndexConventions,
    RateIndexKind,
};
use finstack_quant_valuations_rates::deposit::Deposit;
use finstack_quant_valuations_rates::fra::ForwardRateAgreement;
use finstack_quant_valuations_rates::ir_future::{FutureContractSpecs, InterestRateFuture};
use finstack_quant_valuations_rates::irs::{ConventionSwapParams, InterestRateSwap};

/// Earliest and latest actual cash dates across the swap's two payment schedules.
pub(crate) fn swap_payment_span(swap: &InterestRateSwap) -> Result<(Date, Date)> {
    let fixed = swap
        .fixed_leg
        .schedule_params(swap.adjust_fixed_accrual_dates);
    let float = swap.float_leg.schedule_params(
        swap.float_leg.calendar_or_weekends(),
        Some(swap.float_leg.reset_lag_days),
        swap.adjust_float_accrual_dates,
    )?;
    let span = |leg| {
        let periods = finstack_quant_cashflows::builder::build_periods(leg)?;
        periods
            .first()
            .zip(periods.last())
            .map(|(first, last)| (first.get_payment_date(), last.get_payment_date()))
            .ok_or_else(|| Error::Validation(format!("Swap {} generated an empty leg", swap.id)))
    };
    let (fixed_first, fixed_last) = span(fixed)?;
    let (float_first, float_last) = span(float)?;
    Ok((fixed_first.min(float_first), fixed_last.max(float_last)))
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

fn resolve_index_spot(ctx: &RatesBuildCtx, conv: &RateIndexConventions) -> Result<Date> {
    resolve_spot_date(
        ctx.as_of,
        &conv.market_calendar_id,
        conv.market_settlement_days,
        conv.market_business_day_convention,
    )
}

fn resolve_fixing_date(start: Date, conv: &RateIndexConventions) -> Result<Date> {
    let cal = calendar_by_id_strict(&conv.fixing_calendar_id)?;
    let lag = conv.default_reset_lag_days;

    start.add_business_days(-lag, cal)
}

/// Build a deposit from spot to its pillar.
pub(crate) fn build_deposit(
    id: &QuoteId,
    index: &IndexId,
    pillar: &Pillar,
    rate: f64,
    ctx: &RatesBuildCtx,
) -> Result<Deposit> {
    let conv = ConventionRegistry::try_global()?.require_rate_index(index)?;
    let calendar = calendar_by_id_strict(&conv.market_calendar_id)?;
    let start = resolve_index_spot(ctx, conv)?;
    let end = resolve_pillar_date(pillar, start, calendar, conv.market_business_day_convention)?;
    Deposit::builder()
        .id(InstrumentId::new(id.as_str()))
        .notional(Money::new(ctx.notional, conv.currency)?)
        .start_date(start)
        .maturity(end)
        .day_count(conv.day_count)
        .fixed_rate_opt(Some(finstack_quant_core::decimal::f64_to_decimal(rate)?))
        .discount_curve_id(ctx.discount_curve_id.clone())
        .business_day_convention(conv.market_business_day_convention)
        .calendar_id_opt(Some(conv.market_calendar_id.clone().into()))
        .attributes(Default::default())
        .build()
}

/// Build an FRA between two pillars that span one tenor of its term index.
pub(crate) fn build_fra(
    id: &QuoteId,
    index: &IndexId,
    (start_pillar, end_pillar): (&Pillar, &Pillar),
    rate: f64,
    ctx: &RatesBuildCtx,
) -> Result<ForwardRateAgreement> {
    let conv = ConventionRegistry::try_global()?.require_rate_index(index)?;
    let calendar = calendar_by_id_strict(&conv.market_calendar_id)?;
    let business_day_convention = conv.market_business_day_convention;
    let spot = resolve_index_spot(ctx, conv)?;
    let start = resolve_pillar_date(start_pillar, spot, calendar, business_day_convention)?;
    let end = resolve_pillar_date(end_pillar, spot, calendar, business_day_convention)?;
    let tenor = conv
        .tenor
        .filter(|_| conv.kind == RateIndexKind::Term)
        .ok_or_else(|| Error::Validation(format!("FRA {id} requires a term fixing benchmark")))?;
    if !matches_fra_tenor(
        start_pillar,
        end_pillar,
        start,
        end,
        tenor,
        business_day_convention,
        calendar,
    )? {
        return Err(Error::Validation(format!(
            "FRA {id} accrual {start} to {end} does not match the {tenor} tenor of {index}"
        )));
    }
    ForwardRateAgreement::builder()
        .id(InstrumentId::new(id.as_str()))
        .notional(Money::new(ctx.notional, conv.currency)?)
        .fixing_date(resolve_fixing_date(start, conv)?)
        .start_date(start)
        .maturity(end)
        .fixed_rate(finstack_quant_core::decimal::f64_to_decimal(rate)?)
        .day_count(conv.day_count)
        .reset_lag_days(conv.default_reset_lag_days)
        .discount_curve_id(ctx.discount_curve_id.clone())
        .forward_curve_id(ctx.forward_curve_id.clone())
        .side(PayReceive::Receive)
        .fixing_calendar_id_opt(Some(conv.fixing_calendar_id.clone().into()))
        .fixing_business_day_convention_opt(Some(business_day_convention))
        .attributes(Default::default())
        .build()
}

/// Reference period of a future whose adjusted last trading day is `expiry`.
fn future_reference_period(
    contract: &IrFutureContractId,
    fut_conv: &IrFutureConventions,
    expiry: Date,
    business_day_convention: BusinessDayConvention,
    cal: &dyn HolidayCalendar,
) -> Result<(Date, Date)> {
    match fut_conv.reference_period {
        IrFutureReferencePeriod::ForwardStarting => {
            let period_start_unadj = expiry.add_business_days(fut_conv.settlement_days, cal)?;
            let period_start = adjust(period_start_unadj, business_day_convention, cal)?;
            let delivery_tenor = finstack_quant_core::dates::Tenor::new(
                fut_conv.delivery_months as u32,
                TenorUnit::Months,
            )?;
            let period_end =
                delivery_tenor.add_to_date(period_start, Some(cal), business_day_convention)?;
            Ok((period_start, period_end))
        }
        IrFutureReferencePeriod::ImmQuarterInArrears => {
            let period_end = third_wednesday(expiry.month(), expiry.year())?;
            let expected_expiry = period_end.add_business_days(-1, cal)?;
            if expiry != expected_expiry {
                return Err(Error::Validation(format!(
                    "IR future {contract} expiry {expiry} must be the business day before ending IMM date {period_end}"
                )));
            }
            let start_month_anchor = period_end.add_months(-(fut_conv.delivery_months as i32))?;
            let period_start =
                third_wednesday(start_month_anchor.month(), start_month_anchor.year())?;
            Ok((period_start, period_end))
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
            Ok((period_start, period_end))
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
            Ok((
                adjust(calendar_start, BusinessDayConvention::Following, cal)?,
                adjust(calendar_end, BusinessDayConvention::Following, cal)?,
            ))
        }
    }
}

/// Build an interest-rate future from its contract and last trading day.
pub(crate) fn build_future(
    id: &QuoteId,
    contract: &IrFutureContractId,
    expiry: Date,
    price: f64,
    convexity_adjustment: f64,
    ctx: &RatesBuildCtx,
) -> Result<InterestRateFuture> {
    let registry = ConventionRegistry::try_global()?;
    let fut_conv = registry.require_ir_future(contract)?;
    let conv = registry.require_rate_index(&fut_conv.index_id)?;
    let calendar = calendar_by_id_strict(&fut_conv.calendar_id)?;
    let business_day_convention = conv.market_business_day_convention;
    let expiry = adjust(expiry, business_day_convention, calendar)?;
    let (period_start, period_end) = future_reference_period(
        contract,
        fut_conv,
        expiry,
        business_day_convention,
        calendar,
    )?;
    // Term-rate contracts stop carrying value after the last trading day;
    // in-arrears overnight contracts settle at the reference-period end.
    let (fixing, settlement_date) = match fut_conv.compounding {
        FloatingLegCompounding::Simple => (resolve_fixing_date(period_start, conv)?, expiry),
        _ => (period_end - time::Duration::days(1), period_end),
    };
    let terms = ListedFutureTerms::new(
        ctx.notional / fut_conv.face_value,
        fut_conv.tick_value / fut_conv.tick_size,
        conv.currency,
        price,
        expiry,
        settlement_date,
        Position::Long,
    )?;
    InterestRateFuture::builder()
        .id(InstrumentId::new(id.as_str()))
        .terms(terms)
        .fixing_date(fixing)
        .period_start(period_start)
        .period_end(period_end)
        .day_count(conv.day_count)
        .contract_specs(FutureContractSpecs {
            face_value: fut_conv.face_value,
            tick_size: fut_conv.tick_size,
            delivery_months: fut_conv.delivery_months,
            convexity_adjustment: Some(convexity_adjustment),
        })
        .discount_curve_id(ctx.discount_curve_id.clone())
        .forward_curve_id(ctx.forward_curve_id.clone())
        .compounding(fut_conv.compounding)
        .index_id_opt(Some(fut_conv.index_id.clone()))
        .fixing_calendar_id_opt(Some(conv.fixing_calendar_id.clone().into()))
        .attributes(Default::default())
        .build()
}

/// Build a spot-starting pay-fixed swap. `spread_decimal` is a decimal rate on
/// the floating leg (0.0010 for 10 bp).
pub(crate) fn build_swap(
    id: &QuoteId,
    index: &IndexId,
    pillar: &Pillar,
    rate: f64,
    spread_decimal: Option<f64>,
    ctx: &RatesBuildCtx,
) -> Result<InterestRateSwap> {
    let conv = ConventionRegistry::try_global()?.require_rate_index(index)?;
    let start = resolve_index_spot(ctx, conv)?;
    // Keep the contractual anchor for the backward coupon grid. Each leg
    // adjusts its payment and accrual dates after generating the schedule.
    let end = match pillar {
        Pillar::Tenor(tenor) => {
            let end = tenor.add_to_date(start, None, BusinessDayConvention::Unadjusted)?;
            if tenor.months().is_some() && conv.rolls_at_month_end(start)? {
                end.end_of_month()
            } else {
                end
            }
        }
        Pillar::Date(date) => *date,
    };
    let mut swap = InterestRateSwap::from_conventions(ConventionSwapParams {
        id: InstrumentId::new(id.as_str()),
        notional: Money::new(ctx.notional, conv.currency)?,
        side: PayReceive::Pay,
        fixed_rate: rate,
        start_date: start,
        maturity: end,
        index_id: index.clone(),
        discount_curve_id: ctx.discount_curve_id.clone(),
        forward_curve_id: ctx.forward_curve_id.clone(),
    })?;
    if conv.kind == RateIndexKind::OvernightRfr
        && let Some(compounding) = ctx.ois_compounding_override
    {
        swap.float_leg.compounding = compounding;
    }
    if let Some(spread) = spread_decimal {
        swap.float_leg.spread_bp = finstack_quant_core::decimal::f64_to_decimal(spread * 10_000.0)?;
    }
    swap.validate()?;
    Ok(swap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::prepared::build_rate_instrument;
    use crate::quotes::RateQuote;
    use finstack_quant_core::types::IndexId;

    fn usd_build_ctx() -> RatesBuildCtx {
        let as_of = Date::from_calendar_date(2024, time::Month::January, 2)
            .expect("valid USD rate build date");
        RatesBuildCtx::new(as_of, 1_000_000.0, "USD-OIS", "USD-SOFR")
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

    /// A swap without a spread defaults to zero spread and short front stubs.
    #[test]
    fn test_swap_no_spread() -> Result<()> {
        use finstack_quant_core::dates::StubKind;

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

        assert_eq!(swap.fixed_leg.stub, StubKind::ShortFront);
        assert_eq!(swap.float_leg.stub, StubKind::ShortFront);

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

        // Jan 2 trade, USNY spot Jan 4, three calendar months to Apr 4.
        assert_eq!(fra.start_date, time::macros::date!(2024 - 04 - 04));
        assert_eq!(fra.fixing_date, Some(time::macros::date!(2024 - 04 - 02)));

        Ok(())
    }

    #[test]
    fn test_swap_enables_eom_when_start_is_month_end() -> Result<()> {
        let as_of = Date::from_calendar_date(2024, time::Month::January, 31)
            .expect("valid month-end swap build date");
        let ctx = RatesBuildCtx::new(as_of, 1_000_000.0, "GBP-SONIA-OIS", "GBP-SONIA-OIS");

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
        let ctx = RatesBuildCtx::new(as_of, 1_000_000.0, "USD-OIS", "USD-OIS");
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
                calendar_id: Some(leg.calendar_id.as_deref().expect("leg calendar")),
                grid: if leg.end_of_month {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                day_count: leg.day_count,
                payment_lag_days: leg.payment_lag_days,
                end_is_termination_date: Some(true),
                fixing_calendar_id: None,
                reset_lag_days: None,
                adjust_accrual_dates: false,
            },
        )?;
        let last = periods.last().expect("one period");
        assert_eq!(last.get_unadjusted_end(), month_end);
        Ok(())
    }
}
