//! Tests for CDS upfront payment support.
//!
//! Verifies that upfront payments are correctly included in NPV calculations,
//! respecting pay/receive direction and discounting.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use time::macros::date;

// Independent 44-digit Decimal integration of exponential survival
// and discount over each adjusted quarterly ACT/360 coupon. QuantLib
// 1.43 US settlement dates, half-day default accrual, inclusive maturity,
// and the one-day rebate on Jan 4. USD 10m, 100 bp, 2% ACT/365F hazard,
// 40% recovery and continuous 5% ACT/360 discount. USD 1e-6 covers
// rounding in the daily integration.
const BUYER_PV: f64 = 81_180.063_219_555_06;
const SELLER_PV: f64 = -81_180.063_219_555_06;

/// Build flat discount curve for testing
fn build_discount_curve(rate: f64, base_date: Date, id: &str) -> DiscountCurve {
    DiscountCurve::flat(id, base_date, rate, DayCount::Act360).expect("flat discount curve")
}

/// Build flat hazard curve for testing
fn build_hazard_curve(hazard_rate: f64, recovery: f64, base_date: Date, id: &str) -> HazardCurve {
    HazardCurve::builder(id)
        .base_date(base_date)
        .recovery_rate(recovery)
        .knots([(1.0, hazard_rate), (5.0, hazard_rate), (10.0, hazard_rate)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap()
}

#[test]
fn test_upfront_payment_buyer_payfast() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.02, 0.40, as_of, "CORP");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    // Creates a CDS (Buy Protection)
    let mut cds = crate::instruments::test_support::credit::cds_buy_protection(
        "UPFRONT_BUYER",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    // Calculate base NPV (without upfront)
    let base_npv = cds.value_raw(&market, as_of).unwrap();

    // Add Upfront Payment: 500k USD paid by Buyer (me)
    let upfront_amount = 500_000.0;
    cds.include_valuation_date_cashflows = true;
    cds.upfront = Some((
        as_of,
        Money::new(upfront_amount, Currency::USD).expect("valid money fixture"),
    ));

    let npv_with_upfront = cds.value_raw(&market, as_of).unwrap();

    assert!((base_npv - BUYER_PV).abs() < 1e-6, "buyer {base_npv}");
    assert!(
        (npv_with_upfront + 418_819.936_780_444_9).abs() < 1e-6,
        "buyer with upfront {npv_with_upfront}"
    );
}

#[test]
fn test_upfront_payment_seller_receivefast() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.02, 0.40, as_of, "CORP");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    // Creates a CDS (Sell Protection)
    let mut cds = crate::instruments::test_support::credit::cds_sell_protection(
        "UPFRONT_SELLER",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    // Calculate base NPV (without upfront)
    let base_npv = cds.value_raw(&market, as_of).unwrap();

    // Add Upfront Payment: 500k USD paid by Buyer (to ME, the Seller)
    let upfront_amount = 500_000.0;
    cds.include_valuation_date_cashflows = true;
    cds.upfront = Some((
        as_of,
        Money::new(upfront_amount, Currency::USD).expect("valid money fixture"),
    ));

    let npv_with_upfront = cds.value_raw(&market, as_of).unwrap();

    assert!((base_npv - SELLER_PV).abs() < 1e-6, "seller {base_npv}");
    assert!(
        (npv_with_upfront - 418_819.936_780_444_9).abs() < 1e-6,
        "seller with upfront {npv_with_upfront}"
    );
}

#[test]
fn test_upfront_payment_discounted() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    // Upfront payment 1 year in the future
    let payment_date = date!(2025 - 01 - 01);

    let rate = 0.05;
    let disc = build_discount_curve(rate, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.02, 0.40, as_of, "CORP");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let mut cds = crate::instruments::test_support::credit::cds_buy_protection(
        "UPFRONT_DISCOUNTED",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let base_npv = cds.value_raw(&market, as_of).unwrap();

    let upfront_amount = 100_000.0;
    cds.upfront = Some((
        payment_date,
        Money::new(upfront_amount, Currency::USD).expect("valid money fixture"),
    ));

    let npv_with_upfront = cds.value_raw(&market, as_of).unwrap();

    // USD 100k settles after 366 days, a present cost of USD 95,043.706351.
    assert!((base_npv - BUYER_PV).abs() < 1e-6, "base {base_npv}");
    assert!(
        (npv_with_upfront + 13_863.643_131_434_652).abs() < 1e-6,
        "discounted upfront {npv_with_upfront}"
    );
}

#[test]
fn test_upfront_payment_past_is_ignored() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    // Upfront payment in the past
    let payment_date = date!(2023 - 12 - 31);

    let disc = build_discount_curve(0.05, as_of, "USD_OIS");
    let hazard = build_hazard_curve(0.02, 0.40, as_of, "CORP");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");

    let mut cds = crate::instruments::test_support::credit::cds_buy_protection(
        "UPFRONT_PAST",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        100.0,
        as_of,
        end,
        "USD_OIS",
        "CORP",
    )
    .expect("CDS construction should succeed");

    let base_npv = cds.value_raw(&market, as_of).unwrap();

    let upfront_amount = 1_000_000.0;
    cds.upfront = Some((
        payment_date,
        Money::new(upfront_amount, Currency::USD).expect("valid money fixture"),
    ));

    let npv_with_upfront = cds.value_raw(&market, as_of).unwrap();

    assert!((base_npv - BUYER_PV).abs() < 1e-6);
    assert!(
        (npv_with_upfront - BUYER_PV).abs() < 1e-6,
        "settled upfront {npv_with_upfront}"
    );
}
