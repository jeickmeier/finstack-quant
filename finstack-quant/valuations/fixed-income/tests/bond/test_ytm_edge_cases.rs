//! YTM edge case tests for market standards compliance.
//!
//! Tests cover:
//! - Deep discount bonds
//! - Zero-coupon bonds
//! - Bonds with odd first coupon
//! - EOM bonds with February maturity

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::BondConvention;
use finstack_quant_valuations_fixed_income::bond::{Bond, CashflowSpec};
use time::Month;

use finstack_quant_valuations_test_support::tolerances;

fn create_test_market(base_date: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.90), (5.0, 0.70), (10.0, 0.50)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Deep discount bond YTM test
///
/// Setup: 10-year bond at 50 cents on the dollar with 5% coupon
///
/// Analytical approximation per 100 of par:
///   YTM ≈ [coupon + (par - price) / years] / [(par + price) / 2]
///       ≈ [5 + (100 - 50) / 10] / 75
///       = 13.33%
///
/// Actual YTM will be slightly different due to time value of money effects.
#[test]
fn test_deep_discount_bond_ytm() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2035, Month::January, 1).unwrap();

    let mut bond = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
                .id("DEEP-DISCOUNT".into())
                .notional(Money::new(1_000.0, Currency::USD).expect("valid money fixture"))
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
                .discount_curve_id("USD-OIS".into())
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
    .unwrap();

    let market = create_test_market(issue);

    // Set quoted price at deep discount
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(50.0); // 50 cents on dollar
    let bond_with_quote = bond;

    let result = bond_with_quote
        .price_with_metrics(
            &market,
            issue,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = result.get_measures()[MetricId::Ytm.as_str()];

    // Deep discount bond at 50 cents, 10Y maturity, 5% coupon
    // Expected YTM in range 10-25% based on analytical approximation
    assert!(
        ytm > 0.10 && ytm < 0.25,
        "Deep discount YTM {:.2}% should be in range [10%, 25%]",
        ytm * 100.0
    );
}

#[test]
fn test_zero_coupon_bond_ytm() {
    // Zero-coupon bond: No coupons, only principal repayment
    let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let mut bond = Bond::builder()
        .id("ZERO-COUPON".into())
        .notional(Money::new(1_000.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(
            CashflowSpec::fixed(0.0, Tenor::annual(), DayCount::Thirty360)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .issue_date(issue)
        .maturity(maturity)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("zero-coupon YTM test bond should build");

    let market = create_test_market(issue);

    // Price at 80 cents on dollar
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(80.0);
    let bond_with_quote = bond;

    let result = bond_with_quote
        .price_with_metrics(
            &market,
            issue,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = result.get_measures()[MetricId::Ytm.as_str()];

    // For 5-year zero priced at 80: YTM = (100/80)^(1/5) - 1 ≈ 4.56%
    // This is a closed-form solution, so use ANALYTICAL tolerance (1e-6)
    let expected_ytm = 0.045_639_552_591_273_17;

    assert!(
        (ytm - expected_ytm).abs() < tolerances::ANALYTICAL,
        "Zero-coupon YTM {:.8} should equal analytical {:.8} within {:.0e}",
        ytm,
        expected_ytm,
        tolerances::ANALYTICAL
    );
}

#[test]
fn test_odd_first_coupon_ytm() {
    // Bond with odd first coupon (short stub)
    // The maturity-anchored schedule creates a short first period from Jan 15
    // to Jul 1, followed by regular semi-annual periods.
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let mut bond = Bond::builder()
        .id("ODD-FIRST".into())
        .notional(Money::new(1_000.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),
                    day_count: DayCount::Thirty360,
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: Some("weekends_only".into()),
                    stub: StubKind::ShortFront,
                    // Short stub at front
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        }))
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .issue_date(issue)
        .maturity(maturity)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("short-front-stub YTM test bond should build");

    let market = create_test_market(issue);

    // Price at par
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(100.0);
    let bond_with_quote = bond;

    let result = bond_with_quote
        .price_with_metrics(
            &market,
            issue,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = result.get_measures()[MetricId::Ytm.as_str()];

    // At par with odd first coupon, YTM ≈ coupon rate.
    // The short stub causes a small deviation due to compounding vs simple interest
    // in the first period, but should be within 1bp (tolerances::NUMERICAL).
    assert!(
        (ytm - 0.05).abs() < tolerances::NUMERICAL,
        "Odd first coupon bond at par: YTM {:.6} should ≈ coupon 0.05 within 1bp",
        ytm
    );
}

#[test]
fn test_eom_february_maturity_ytm() {
    // EOM bond spanning a leap year and retaining February month-end anchors.
    let issue = Date::from_calendar_date(2024, Month::February, 29).unwrap();
    let maturity = Date::from_calendar_date(2029, Month::February, 28).unwrap();

    let mut bond = {
        let __issue = issue;
        let __maturity = maturity;
        let __conv: finstack_quant_valuations_fixed_income::BondConvention =
            BondConvention::UsCorporate;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture");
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
                .id("EOM-FEB".into())
                .notional(Money::new(1_000.0, Currency::USD).expect("valid money fixture"))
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
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: __conv.settlement_days(),
                        settlement_calendar_id: match __conv {
                            finstack_quant_valuations_fixed_income::BondConvention::UsTreasury
                            | finstack_quant_valuations_fixed_income::BondConvention::UsAgency => {
                                Some("ficc_gsd".into())
                            }
                            _ => __conv
                                .calendar_id()
                                .map(Into::into)
                                .or_else(|| Some("weekends_only".into())),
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
    .expect("February EOM YTM test bond should build");

    let CashflowSpec::Fixed(spec) = &bond.cashflow_spec else {
        panic!("February EOM YTM fixture should use fixed cashflows");
    };
    assert!(
        spec.schedule.get_grid() == finstack_quant_core::dates::GridMode::EndOfMonth,
        "February EOM YTM fixture should enable end-of-month rolling"
    );

    let market = create_test_market(issue);
    let leap_coupon = Date::from_calendar_date(2028, Month::February, 29).unwrap();
    let flows = bond
        .get_settlements(&market, issue, issue, true)
        .expect("February EOM cashflows should generate");
    assert!(
        flows.iter().any(|(date, _)| *date == leap_coupon),
        "February EOM schedule should retain the 2028 leap-day coupon"
    );

    // Price slightly above par
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(102.0);
    let bond_with_quote = bond;

    // The first coupon pays Friday 30 August before its Saturday period
    // end. CASHFLOWS-013 rejects a clean conversion in that period.
    let early = bond_with_quote
        .price_with_metrics(
            &market,
            issue,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("unsupported early coupon at issue");
    assert!(
        early
            .to_string()
            .contains("ending by payment on 2024-08-30")
    );

    // The next coupon ends and pays on 28 February 2025. Keep the same
    // premium quote and full leap-day schedule for the supported YTM.
    let trade_date = Date::from_calendar_date(2024, Month::September, 3).unwrap();
    let result = bond_with_quote
        .price_with_metrics(
            &create_test_market(trade_date),
            trade_date,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("supported coupon at settlement");

    let ytm = result.get_measures()[MetricId::Ytm.as_str()];

    // Above par → YTM < coupon
    assert!(
        ytm < 0.04,
        "Premium bond should have YTM < coupon: got {:.4}",
        ytm
    );

    assert!(ytm > 0.02, "YTM should be reasonable: got {:.4}", ytm);
}

#[test]
fn test_long_first_coupon_ytm() {
    // Bond with long first coupon period
    let issue = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    let maturity = Date::from_calendar_date(2030, Month::January, 1).unwrap();

    let mut bond = Bond::builder()
        .id("LONG-FIRST".into())
        .notional(Money::new(1_000.0, Currency::USD).expect("valid money fixture"))
        .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: rust_decimal::Decimal::try_from(0.06).expect("valid"),
            schedule: finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: Tenor::semi_annual(),
                    day_count: DayCount::Act365F,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("weekends_only".into()),
                    stub: StubKind::LongFront,
                    // Long stub at front
                    grid: finstack_quant_core::dates::GridMode::Natural,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )
            .expect("valid schedule conventions"),
        }))
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .issue_date(issue)
        .maturity(maturity)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("long-front-stub YTM test bond should build");

    let market = create_test_market(issue);

    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(98.0); // Slight discount
    let bond_with_quote = bond;

    let result = bond_with_quote
        .price_with_metrics(
            &market,
            issue,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = result.get_measures()[MetricId::Ytm.as_str()];

    // Discount → YTM > coupon
    assert!(
        ytm > 0.06,
        "Discount bond should have YTM > coupon: got {:.4}",
        ytm
    );
}

#[test]
fn test_premium_bond_ytm_solver_convergence() {
    // Test YTM solver with premium bond (price > par)
    let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2028, Month::January, 1).unwrap();

    let mut bond = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.08).expect("valid rate fixture");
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
                .id("PREMIUM".into())
                .notional(Money::new(1_000.0, Currency::USD).expect("valid money fixture"))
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
                .discount_curve_id("USD-OIS".into())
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
    .unwrap();

    let market = create_test_market(issue);

    // Price at premium
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(115.0); // 115 cents on dollar
    let bond_with_quote = bond;

    let result = bond_with_quote
        .price_with_metrics(
            &market,
            issue,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = result.get_measures()[MetricId::Ytm.as_str()];

    // Premium bond → YTM < coupon
    assert!(
        ytm < 0.08,
        "Premium bond should have YTM < coupon: got {:.4}",
        ytm
    );

    // Should still be positive and reasonable
    assert!(
        ytm > 0.0 && ytm < 0.15,
        "YTM should be reasonable: got {:.4}",
        ytm
    );
}

#[test]
fn test_very_long_maturity_bond() {
    // 30-year bond
    let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2055, Month::January, 1).unwrap();

    let mut bond = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.04).expect("valid rate fixture");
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
                .id("LONG-30Y".into())
                .notional(Money::new(1_000.0, Currency::USD).expect("valid money fixture"))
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
                .discount_curve_id("USD-OIS".into())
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
    .unwrap();

    let market = create_test_market(issue);

    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(90.0);
    let bond_with_quote = bond;

    let result = bond_with_quote
        .price_with_metrics(
            &market,
            issue,
            &[MetricId::Ytm, MetricId::DurationMod],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = result.get_measures()[MetricId::Ytm.as_str()];
    let duration = result.get_measures()[MetricId::DurationMod.as_str()];

    // Long maturity discount bond should have high YTM
    assert!(
        ytm > 0.04,
        "30Y discount bond YTM should be > coupon: got {:.4}",
        ytm
    );

    // Duration should be substantial for 30Y bond
    assert!(
        duration > 10.0 && duration < 25.0,
        "30Y bond should have high duration: got {:.2}",
        duration
    );
}

#[test]
fn test_near_maturity_bond_ytm() {
    // Bond very close to maturity (1 month)
    let issue = Date::from_calendar_date(2024, Month::December, 1).unwrap();
    let maturity = Date::from_calendar_date(2025, Month::February, 1).unwrap();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let mut bond = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
                .id("NEAR-MATURITY".into())
                .notional(Money::new(1_000.0, Currency::USD).expect("valid money fixture"))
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
                .discount_curve_id("USD-OIS".into())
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
    .unwrap();

    let market = create_test_market(as_of);

    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.5);
    let bond_with_quote = bond;

    let result = bond_with_quote
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Ytm, MetricId::Accrued],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = result.get_measures()[MetricId::Ytm.as_str()];

    // Near maturity, YTM should still be reasonable
    assert!(
        ytm.is_finite() && ytm > -0.05 && ytm < 0.20,
        "Near maturity YTM should be reasonable: got {:.4}",
        ytm
    );
}

/// Negative YTM test for extreme premium bonds
///
/// This scenario occurred in European government bonds (2019-2020)
/// when investors accepted negative yields for safety.
///
/// Setup: 2-year bond with 0.5% coupon trading at 103 (extreme premium)
/// Expected: YTM < 0 (negative yield)
#[test]
fn test_negative_ytm_extreme_premium() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let maturity = Date::from_calendar_date(2027, Month::January, 1).unwrap();

    let mut bond = {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.005).expect("valid rate fixture");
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
                .id("NEG-YTM".into())
                .notional(Money::new(100.0, Currency::USD).expect("valid money fixture"))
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
                .discount_curve_id("USD-OIS".into())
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
    .unwrap();

    let market = create_test_market(issue);

    // Price at 103 (extreme premium for 0.5% coupon)
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(103.0);

    let result = bond
        .price_with_metrics(
            &market,
            issue,
            &[MetricId::Ytm],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let ytm = result.get_measures()[MetricId::Ytm.as_str()];

    // Premium bond with coupon < price depreciation should have negative YTM
    // 2Y bond at 103 with 0.5% coupon: YTM ≈ 0.5% - 1.5%/year ≈ -1%
    assert!(
        ytm < 0.0,
        "Extreme premium bond should have negative YTM, got {:.4}%",
        ytm * 100.0
    );
    assert!(
        ytm > -0.05,
        "Negative YTM should be reasonable (> -5%), got {:.4}%",
        ytm * 100.0
    );
}
