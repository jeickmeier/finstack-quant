//! Five-year North American CDS with a 100 bp coupon and 40% recovery.
//!
//! Independent numerical integration over quarterly periods gives
//! USD 457,192.08 protection and 4.62275990 years of clean risky annuity.
//! Inputs are 166.7 bp hazard, linear discount factors from 2% continuous
//! zero rates, USNY Following coupons, ACT/360 with inclusive maturity,
//! half-day default accrual and a one-day rebate at T+3. References are
//! rounded to a cent and 0.001 bp, respectively.

use crate::instruments::test_support::credit as credit_support;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;
use time::Month;

const NOTIONAL: f64 = 10_000_000.0;
const SPREAD_BP: f64 = 100.0;

// Flat hazard rate consistent with 100bp spread and 40% recovery:
// spread ≈ hazard_rate × (1 - recovery)
// hazard_rate = spread / (1 - recovery) = 0.01 / 0.6 = 0.01667
const HAZARD_RATE: f64 = 0.01667;

/// Build a flat discount curve.
fn flat_discount_curve(as_of: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[
            (0.0, rate),
            (1.0, rate),
            (2.0, rate),
            (3.0, rate),
            (5.0, rate),
            (7.0, rate),
            (10.0, rate),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        InterpStyle::Linear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("discount curve should build")
}

/// Build a flat hazard (credit) curve from constant hazard rate.
///
/// The HazardCurve builder takes (time, hazard_rate) pairs as knots.
fn flat_hazard_curve(as_of: Date, hazard_rate: f64) -> HazardCurve {
    HazardCurve::builder("CDS-CREDIT")
        .base_date(as_of)
        .knots(vec![
            (1.0, hazard_rate),
            (3.0, hazard_rate),
            (5.0, hazard_rate),
            (10.0, hazard_rate),
        ])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve should build")
}

fn test_market(as_of: Date) -> MarketContext {
    MarketContext::new()
        .insert(flat_discount_curve(as_of, 0.02))
        .expect("insert market curve")
        .insert(flat_hazard_curve(as_of, HAZARD_RATE))
        .expect("insert market curve")
}

/// Create a 5Y CDS (buy protection).
fn create_5y_cds_buy(
    as_of: Date,
) -> finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap {
    let start = as_of;
    let maturity = Date::from_calendar_date(2030, Month::March, 20).expect("valid maturity");

    credit_support::cds_buy_protection(
        "CDS-QLPARITY-5Y-BUY",
        Money::new(NOTIONAL, Currency::USD).expect("valid money fixture"),
        SPREAD_BP,
        start,
        maturity,
        "USD-OIS",
        "CDS-CREDIT",
    )
    .expect("CDS construction should succeed")
}

/// Create a 5Y CDS (sell protection).
fn create_5y_cds_sell(
    as_of: Date,
) -> finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap {
    let start = as_of;
    let maturity = Date::from_calendar_date(2030, Month::March, 20).expect("valid maturity");

    credit_support::cds_sell_protection(
        "CDS-QLPARITY-5Y-SELL",
        Money::new(NOTIONAL, Currency::USD).expect("valid money fixture"),
        SPREAD_BP,
        start,
        maturity,
        "USD-OIS",
        "CDS-CREDIT",
    )
    .expect("CDS construction should succeed")
}

/// The clean par spread includes adjusted coupons and accrual on default.
#[test]
fn test_cds_par_spread_consistency() {
    let as_of = Date::from_calendar_date(2025, Month::March, 20).expect("valid IMM date");
    let market = test_market(as_of);
    let cds = create_5y_cds_buy(as_of);

    let metrics = vec![MetricId::ParSpread];
    let result = cds
        .price_with_metrics(&market, as_of, &metrics, credit_support::pricing_options())
        .expect("pricing with metrics should succeed");

    let par_spread_bp = result.get_measures()[&MetricId::ParSpread];
    assert!((par_spread_bp - 98.900).abs() < 0.0005, "{par_spread_bp}");
}

/// The 100 bp contract trades slightly above par spread.
#[test]
fn test_cds_pv_near_zero_at_par() {
    let as_of = Date::from_calendar_date(2025, Month::March, 20).expect("valid IMM date");
    let market = test_market(as_of);
    let cds = create_5y_cds_buy(as_of);

    let pv = cds.value(&market, as_of).expect("pricing should succeed");

    assert_eq!(pv.currency(), Currency::USD);
    assert!((pv.amount() - (-5_083.91)).abs() < 0.005, "{pv:?}");
}

/// Test: Buy protection + sell protection should cancel out.
///
/// A long and short CDS at the same spread should have opposite PVs.
#[test]
fn test_cds_buy_sell_symmetry() {
    let as_of = Date::from_calendar_date(2025, Month::March, 20).expect("valid IMM date");
    let market = test_market(as_of);

    let cds_buy = create_5y_cds_buy(as_of);
    let cds_sell = create_5y_cds_sell(as_of);

    let pv_buy = cds_buy.value(&market, as_of).expect("buy pricing").amount();
    let pv_sell = cds_sell
        .value(&market, as_of)
        .expect("sell pricing")
        .amount();

    assert!((pv_buy - (-5_083.91)).abs() < 0.005, "buyer {pv_buy}");
    assert!((pv_sell - 5_083.91).abs() < 0.005, "seller {pv_sell}");
}

/// Test: CS01 should be approximately risky_annuity × 1bp.
///
/// CS01 measures the PV change for a 1bp change in credit spread.
/// Spread widening benefits a protection buyer, giving positive CS01.
#[test]
fn test_cds_cs01_vs_risky_annuity() {
    let as_of = Date::from_calendar_date(2025, Month::March, 20).expect("valid IMM date");
    let source = test_market(as_of);
    let hazard = credit_support::calibrated_hazard_curve(
        &source,
        as_of,
        "CDS-CREDIT",
        "CDS-PARITY-ENTITY",
        "USD-OIS",
    )
    .expect("hazard calibration should succeed");
    let market = source.insert(hazard).expect("insert market curve");
    let cds = create_5y_cds_buy(as_of);

    let metrics = [MetricId::Cs01, MetricId::RiskyAnnuity, MetricId::RiskyPv01];
    let result = cds
        .price_with_metrics(&market, as_of, &metrics, credit_support::pricing_options())
        .expect("pricing with metrics should succeed");

    let cs01 = result.get_measures()[&MetricId::Cs01];
    let risky_annuity = result.get_measures()[&MetricId::RiskyAnnuity];
    let risky_pv01 = result.get_measures()[&MetricId::RiskyPv01];
    // Offline flat-hazard quarterly benchmark: 5Y, 2% continuous discount,
    // 166.67 bp hazard and ACT/360 coupons. Allow 5% for the exact calendar,
    // par-curve calibration, accrual on default and finite spread shock.
    assert!((risky_annuity - 4.61).abs() < 0.23, "{risky_annuity}");
    assert!((risky_pv01 - 4_610.0).abs() < 230.0, "{risky_pv01}");
    assert!((cs01 - 4_610.0).abs() < 230.0, "{cs01}");
    assert!((cs01 - risky_pv01).abs() < 230.0, "{cs01} vs {risky_pv01}");
}

/// Test: CDS value bounds.
///
/// Protection buyer PV should be bounded:
/// - Upper bound: notional × (1 - recovery) (max protection payout, undiscounted)
/// - Lower bound: -(spread × risky_annuity × notional) (max premium payment, undiscounted)
#[test]
fn test_cds_value_bounds() {
    let as_of = Date::from_calendar_date(2025, Month::March, 20).expect("valid IMM date");
    let market = test_market(as_of);
    let cds = create_5y_cds_buy(as_of);

    let pv = cds.value(&market, as_of).expect("pricing").amount();

    // USD 10m protection at 40% recovery caps the contingent payment
    // at USD 6m. The USD 500k five-year premium budget includes an extra
    // USD 10k for ACT/360 accrual and payment-date adjustments.
    assert!(pv > -510_000.0, "CDS PV below premium bound: {pv}");
    assert!(pv < 6_000_000.0, "CDS PV above protection bound: {pv}");
}
