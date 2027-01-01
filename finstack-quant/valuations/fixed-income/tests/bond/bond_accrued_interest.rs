//! Tests for linear cash-coupon quotation and bond settlement entitlement.
//!
//! Note: These tests exercise the core `accrued_interest()` function
//! directly. For metrics-interface tests (via `MetricId::Accrued`), see
//! `metrics/accrued.rs` which validates the integration with the metrics framework.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::accrual::accrued_interest;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_fixed_income::bond::Bond;
use time::Month;

fn make_date(y: i32, m: u8, d: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).unwrap(), d).unwrap()
}

#[test]
fn test_accrued_interest_linear_default() {
    // Standard bond with linear accrual (default)
    let bond = {
        let __issue = make_date(2025, 1, 1);
        let __maturity = make_date(2030, 1, 1);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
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
                .id("LINEAR_TEST".into())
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

    // Default accrual method should be Linear

    // Accrual halfway through first coupon period
    // Period: 2025-01-01 to 2025-07-01 (180 days in 30/360)
    // As of: 2025-04-01 (90 days)
    let as_of = make_date(2025, 4, 1);

    let schedule = bond
        .cashflow_schedule(&MarketContext::new(), as_of)
        .unwrap();
    let accrued = accrued_interest(
        &schedule,
        as_of,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule).expect("entitlement"),
    )
    .unwrap()
    .amount();

    // Expected: 3% coupon * (90/180) = 1.5% of notional = $1.50
    let expected = 1.50;
    assert!(
        (accrued - expected).abs() < 1e-6,
        "Linear accrual: expected {}, got {}",
        expected,
        accrued
    );
}

#[test]
fn test_accrued_interest_ex_coupon_period() {
    // Market standard (e.g. UK gilts): within the ex-coupon window the seller
    // keeps the coupon and accrued interest is NEGATIVE — the buyer is
    // compensated for the remaining stub from settlement to the coupon date.
    let mut bond = {
        let __issue = make_date(2025, 1, 1);
        let __maturity = make_date(2030, 1, 1);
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
                .id("EX_COUPON".into())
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
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            ex_coupon_days: 7,
            settlement_calendar_id: Some("usny".into()),
            ..Default::default()
        },
    );

    // 5 days before coupon (within ex-coupon window)
    let coupon_date = make_date(2025, 7, 1);
    let as_of = coupon_date - time::Duration::days(5);

    let schedule = bond
        .cashflow_schedule(&MarketContext::new(), as_of)
        .unwrap();
    let accrued = accrued_interest(
        &schedule,
        as_of,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule).expect("entitlement"),
    )
    .unwrap()
    .amount();

    assert!(
        accrued < 0.0,
        "Accrued should be negative during ex-coupon period, got {accrued}"
    );
    // Semi-annual coupon = 2.50 per 100; remaining stub is 5 days out of the
    // ~181-day period: accrued ≈ -2.50 × 5/181.
    // Five days of a 181-day USD 2.50 coupon remain after ex date.
    let expected = -0.06906077348066299;
    assert!(
        (accrued - expected).abs() < 0.02,
        "Expected ~{expected}, got {accrued}"
    );
}

#[test]
fn test_accrued_interest_just_before_ex_coupon_window_positive() {
    // One day before the ex-date the bond still trades cum-coupon with nearly
    // a full period of positive accrued interest.
    let mut bond = {
        let __issue = make_date(2025, 1, 1);
        let __maturity = make_date(2030, 1, 1);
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
                .id("CUM_COUPON".into())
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
    bond.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            ex_coupon_days: 7,
            settlement_calendar_id: Some("usny".into()),
            ..Default::default()
        },
    );

    let coupon_date = make_date(2025, 7, 1);
    let as_of = coupon_date - time::Duration::days(8); // one day before ex-date

    let schedule = bond
        .cashflow_schedule(&MarketContext::new(), as_of)
        .unwrap();
    let accrued = accrued_interest(
        &schedule,
        as_of,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule).expect("entitlement"),
    )
    .unwrap()
    .amount();

    assert!(
        accrued > 2.0,
        "Cum-coupon accrued should be close to the full coupon, got {accrued}"
    );
}

#[test]
fn test_accrued_interest_at_coupon_boundaries() {
    let bond = {
        let __issue = make_date(2025, 1, 1);
        let __maturity = make_date(2030, 1, 1);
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
                .id("BOUNDARY".into())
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

    // Midway through first coupon period (should have accrual)
    let midway = make_date(2025, 4, 1); // 90 days into first 180-day period
    let schedule = bond
        .cashflow_schedule(&MarketContext::new(), midway)
        .unwrap();
    let accrued_midway = accrued_interest(
        &schedule,
        midway,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule).expect("entitlement"),
    )
    .unwrap()
    .amount();

    // Should be positive: 2% × (90/180) = 1% of notional = $1.00
    assert!(
        accrued_midway > 0.99 && accrued_midway < 1.01,
        "Accrued at midway: {}",
        accrued_midway
    );
}

#[test]
fn test_accrued_interest_amortizing_schedule_driven() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;

    // 3-year annual amortizing bond, 5% coupon, 1/3 principal returned each year.
    let issue = make_date(2025, 1, 1);
    let year1 = make_date(2026, 1, 1);
    let year2 = make_date(2027, 1, 1);
    let maturity = make_date(2028, 1, 1);

    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    // StepRemaining schedule encodes remaining outstanding after each date.
    // For a 3-year, 1/3-per-year amortization this means:
    // - After year1: 2/3 notional outstanding
    // - After year2: 1/3 notional outstanding
    // - At maturity: 0 outstanding
    let amort_spec = AmortizationSpec::StepRemaining {
        schedule: vec![
            (
                year1,
                Money::new(666_666.666_666_666_6, Currency::USD).expect("valid money fixture"),
            ),
            (
                year2,
                Money::new(333_333.333_333_333_3, Currency::USD).expect("valid money fixture"),
            ),
            (
                maturity,
                Money::new(0.0, Currency::USD).expect("valid money fixture"),
            ),
        ],
    };
    let base_spec =
        CashflowSpec::fixed(0.05, Tenor::annual(), DayCount::Act365F).expect("finite test coupon");
    let cashflow_spec = CashflowSpec::amortizing(base_spec, amort_spec);

    let bond = Bond::builder()
        .id("AMORT_AI".into())
        .notional(notional)
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(cashflow_spec)
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id("USD-OIS".into())
        .build()
        .unwrap();

    // Simple downward-sloping discount curve; actual level is irrelevant for AI.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (3.0, 0.9)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let curves = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // Midway through last coupon period (year2 to maturity): outstanding notional
    // is 1/3 of original. We verify that accrued interest uses the actual
    // schedule coupon for this period, not `notional * rate` on the original
    // notional.
    let as_of = make_date(2027, 7, 1);

    // Use issue date to retrieve the full schedule (including historical coupon
    // periods) since accrued interest calculation needs the complete period
    // structure. This mirrors the production path which uses
    // `Bond::full_cashflow_schedule` internally.
    let schedule = bond.cashflow_schedule(&curves, issue).unwrap();
    let accrued = accrued_interest(
        &schedule,
        as_of,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule).expect("entitlement"),
    )
    .unwrap()
    .amount();

    assert_eq!(schedule.coupons().count(), 3);
    // ACT/365F through July 1 gives 181 days at 5% on one third of USD 1m.
    // The contractual accrual period ends before the weekend payment roll.
    let expected = 8_264.840_182_648_402;

    assert!(
        (accrued - expected).abs() < 1.0,
        "Amortizing AI should be schedule-driven; expected ~{}, got {}",
        expected,
        accrued
    );
}

#[test]
fn test_bond_deserialization_accepts_call_put_period() {
    let bond = {
        let __issue = make_date(2025, 1, 1);
        let __maturity = make_date(2030, 1, 1);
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
                .id("CALL_PERIOD_DEFAULT_ACCRUAL".into())
                .notional(Money::new(1000.0, Currency::USD).expect("valid money fixture"))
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

    let mut json = serde_json::to_value(&bond).expect("Bond serialization should succeed in test");
    let spec = json
        .as_object_mut()
        .expect("serialized bond should be a JSON object");
    spec.insert(
        "call_put".to_string(),
        serde_json::json!({
            "calls": [{
                "start": "2027-01-01",
                "end": "2028-01-01",
                "price_pct_of_par": 101.0
            }],
            "puts": []
        }),
    );

    let deserialized: Bond =
        serde_json::from_value(json).expect("bond should accept call/put periods");

    let roundtrip =
        serde_json::to_value(&deserialized).expect("Bond serialization should succeed in test");
    let call = &roundtrip["call_put"]["calls"][0];
    assert_eq!(call["start"], "2027-01-01");
    assert_eq!(call["end"], "2028-01-01");
    assert!(call.get("date").is_none());
    assert!(roundtrip.get("accrual_method").is_none());
}
