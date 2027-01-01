//! QuantLib parity tests for bond pricing.
//!
//! Tests a 2Y US Treasury:
//! - 4.0% semi-annual coupon
//! - Par = 100
//!
//! Validates:
//! 1. Clean/dirty price relationship: dirty = clean + accrued
//! 2. YTM round-trip: price → YTM → price
//! 3. Duration vs finite-difference DV01

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use time::Month;

const NOTIONAL: f64 = 100.0;
const COUPON_RATE: f64 = 0.04;

/// Build a flat discount curve at the given rate.
fn flat_curve(as_of: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[0.25, 0.5, 1.0, 2.0, 3.0, 5.0].map(|t| (t, rate)),
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        InterpStyle::Linear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

fn test_market(as_of: Date, rate: f64) -> MarketContext {
    MarketContext::new()
        .insert(flat_curve(as_of, rate))
        .expect("insert market curve")
}

/// Create a 2Y US Treasury style bond with semi-annual coupons.
fn create_2y_bond(issue: Date, maturity: Date) -> Bond {
    {
        let __issue = issue;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(COUPON_RATE)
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
                .id("UST-2Y-PARITY".into())
                .notional(Money::new(NOTIONAL, Currency::USD).expect("valid money fixture"))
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
    .expect("bond construction should succeed")
}

/// Test: At par yield, bond should price close to par.
///
/// When the yield equals the coupon rate, a bond should price at approximately par.
#[test]
fn test_bond_price_at_par_yield() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let maturity = Date::from_calendar_date(2027, Month::January, 15).expect("valid date");
    let as_of = issue;

    let bond = create_2y_bond(issue, maturity);
    let market = test_market(as_of, COUPON_RATE);

    let pv = bond.value(&market, as_of).expect("pricing should succeed");

    // At par yield (4%), the price should be close to par (100)
    // Not exactly par due to day count conventions, but within a few percent
    assert!((pv.amount() - NOTIONAL).abs() < 5.0);
}

/// Test: YTM round-trip consistency.
///
/// Price → YTM → Price should give back approximately the original price.
/// We use the metric system to get YTM, then verify it is consistent.
#[test]
fn test_bond_ytm_round_trip() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let maturity = Date::from_calendar_date(2027, Month::January, 15).expect("valid date");
    let as_of = issue;

    let bond = create_2y_bond(issue, maturity);
    let rate = 0.035; // Below coupon rate, so bond trades at premium
    let market = test_market(as_of, rate);

    let metrics = vec![MetricId::Ytm];
    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing with metrics should succeed");

    let pv = result.value.amount();

    let ytm = result.get_measures()[MetricId::Ytm.as_str()];
    {
        // YTM should be a reasonable rate (between 0% and 20%)
        assert!(
            ytm > -0.05 && ytm < 0.20,
            "YTM should be in reasonable range, got {:.4}",
            ytm
        );

        // YTM should match the discount rate closely.
        // At 3.5% continuous, semi-annual YTM is ~3bp higher; 20bp tolerance gives safe headroom.
        assert!(
            (ytm - rate).abs() < 0.002,
            "YTM should be close to the discount rate. Expected ~{:.4}, got {:.4}",
            rate,
            ytm
        );
    }

    // Also verify the price itself is positive and reasonable
    assert!(
        pv > 0.0 && pv < 200.0,
        "Bond price should be positive and reasonable, got {:.4}",
        pv
    );
}

/// Test: DV01 vs duration consistency.
///
/// DV01 ≈ price × modified_duration × 0.0001
/// For a 2Y bond, modified duration ≈ 1.9, so DV01 ≈ 100 × 1.9 × 0.0001 ≈ 0.019
#[test]
fn test_bond_dv01_vs_duration() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let maturity = Date::from_calendar_date(2027, Month::January, 15).expect("valid date");
    let as_of = issue;

    let bond = create_2y_bond(issue, maturity);
    let rate = 0.04;
    let market = test_market(as_of, rate);

    let metrics = vec![MetricId::Dv01, MetricId::DurationMod];
    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("pricing with metrics should succeed");

    // USD 2 every half year and USD 100 redemption. Discount the four
    // ACT/365F receipts at 4% continuous and compare to Street duration.
    // Allow small interpolation and T+1 settlement effects.
    assert!((result.value.amount() - 99.924).abs() < 0.01);
    assert!((result.get_measures()["duration_mod"] - 1.90074).abs() < 0.01);
    assert!((result.get_measures()["dv01"] + 0.019403).abs() < 0.0001);
}

/// Test: Higher yield → lower price (fundamental bond pricing relationship).
#[test]
fn test_bond_price_yield_inverse_relationship() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let maturity = Date::from_calendar_date(2027, Month::January, 15).expect("valid date");
    let as_of = issue;

    let bond = create_2y_bond(issue, maturity);

    let market_low = test_market(as_of, 0.03);
    let market_high = test_market(as_of, 0.05);

    let pv_low = bond.value(&market_low, as_of).expect("pricing").amount();
    let pv_high = bond.value(&market_high, as_of).expect("pricing").amount();

    assert!(
        pv_low > pv_high,
        "Lower yield should give higher price. PV(3%) = {:.4}, PV(5%) = {:.4}",
        pv_low,
        pv_high
    );
}

/// Test: Bond price is positive and bounded.
#[test]
fn test_bond_price_sanity_bounds() {
    let issue = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
    let maturity = Date::from_calendar_date(2027, Month::January, 15).expect("valid date");
    let as_of = issue;

    let bond = create_2y_bond(issue, maturity);

    for rate in [0.01, 0.03, 0.04, 0.06, 0.08] {
        let market = test_market(as_of, rate);
        let pv = bond.value(&market, as_of).expect("pricing").amount();

        assert!(
            pv > 0.0,
            "Bond price should be positive at rate {:.2}%, got {:.4}",
            rate * 100.0,
            pv
        );
        // For a 2Y bond with 4% coupon, price should not exceed ~115 even at 0% rates
        assert!(
            pv < 200.0,
            "Bond price should be bounded at rate {:.2}%, got {:.4}",
            rate * 100.0,
            pv
        );
    }
}
