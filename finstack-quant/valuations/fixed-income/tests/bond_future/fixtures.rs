//! Bond, contract and market fixtures shared by the bond-future tests.

use crate::fi::BondConvention;
use crate::fi::bond::Bond;
use crate::fi::bond_future::{BondFuture, DeliverableBond};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{ListedFutureTerms, Position};
use time::macros::date;

/// USD 100,000 of a Treasury on market conventions: ACT/ACT ICMA semiannual
/// coupons on the Fed calendar and T+1 settlement.
pub(super) fn treasury(id: &str, coupon: f64, issue: Date, maturity: Date) -> Bond {
    {
        let __issue = issue;
        let __maturity = maturity;
        let __conv: finstack_quant_valuations_fixed_income::BondConvention =
            BondConvention::UsTreasury;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(coupon).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: __conv.frequency(),
                    day_count: __conv.day_count(),
                    business_day_convention: __conv.business_day_convention(),
                    calendar_id: Some(
                        __conv
                            .calendar_id()
                            .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                            .into(),
                    ),
                    stub: __conv.stub_convention(),
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id((id).into())
                .notional(Money::from((100_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(__conv.quote_compounding())
                .discount_curve_id("USD-TREASURY".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: __conv.settlement_days(),
                        settlement_calendar_id: match __conv {
                            finstack_quant_valuations_fixed_income::BondConvention::UsTreasury
                            | finstack_quant_valuations_fixed_income::BondConvention::UsAgency => {
                                Some("ficc_gsd".into())
                            }
                            _ => None,
                        },
                        ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                        ex_coupon_after_record: __conv
                            == finstack_quant_valuations_fixed_income::BondConvention::UkGilt,
                        ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                    },
                )
                .build()
        })
    }
    .expect("Treasury fixture")
}

/// Flat continuously compounded ACT/365F curve given by its one-year and
/// thirty-year discount factors.
pub(super) fn flat_curve(id: &str, base: Date, df_1y: f64, df_30y: f64) -> DiscountCurve {
    DiscountCurve::builder(CurveId::new(id))
        .base_date(base)
        .knots(vec![(0.0, 1.0), (1.0, df_1y), (30.0, df_30y)])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat curve")
}

/// Helper to create a simple market context with a flat discount curve
pub(super) fn create_test_market(rate: f64) -> MarketContext {
    let base_date = date!(2025 - 01 - 15);
    let compounding = finstack_quant_core::math::Compounding::SEMI_ANNUAL;
    let df_1y = compounding
        .df_from_rate(rate, 1.0)
        .expect("1Y discount factor");
    let df_5y = compounding
        .df_from_rate(rate, 5.0)
        .expect("5Y discount factor");
    let df_10y = compounding
        .df_from_rate(rate, 10.0)
        .expect("10Y discount factor");

    let curve = DiscountCurve::builder(CurveId::new("USD-TREASURY"))
        .base_date(base_date)
        .knots(vec![
            (0.0, 1.0),     // Today
            (1.0, df_1y),   // 1 year
            (5.0, df_5y),   // 5 years
            (10.0, df_10y), // 10 years
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Failed to build discount curve");

    // insert_discount consumes self and returns Self (builder pattern)
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Helper to create a test bond with fixed semi-annual coupons
pub(super) fn create_test_bond(
    notional: f64,
    coupon_rate: f64,
    issue: Date,
    maturity: Date,
) -> Bond {
    {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(coupon_rate)
                .expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("TEST_BOND".into())
                .notional(Money::new(notional, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-TREASURY".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("Test bond creation should succeed")
}

/// March 2025 contract on `basket`, one-day-after-expiry delivery start.
pub(super) fn create_test_bond_future(
    contracts: f64,
    entry_price: f64,
    position: Position,
    basket: Vec<DeliverableBond>,
) -> BondFuture {
    BondFuture::builder()
        .id(InstrumentId::new("TYH5"))
        .terms(
            ListedFutureTerms::new(
                contracts,
                1_000.0,
                Currency::USD,
                entry_price,
                date!(2025 - 03 - 20),
                date!(2025 - 03 - 31),
                position,
            )
            .expect("terms"),
        )
        .delivery_start(date!(2025 - 03 - 21))
        .repo_day_count(DayCount::Act360)
        .deliverable_basket(basket)
        .discount_curve_id(CurveId::new("USD-TREASURY"))
        .repo_curve_id(CurveId::new("USD-TREASURY"))
        .attributes(finstack_quant_core::types::Attributes::new())
        .build()
        .expect("Failed to build test bond future")
}
