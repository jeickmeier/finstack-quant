//! CDS Index single-curve pricing mode tests.
//!
//! Tests cover:
//! - NPV calculations in single-curve mode
//! - Leg PV calculations (premium and protection)
//! - Par spread computation
//! - Risky PV01 calculation
//! - CS01 approximation
//! - Sign conventions for buy/sell protection
//! - Notional scaling behavior

use super::test_utils::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::{
    CdsIndex, IndexPricing,
};
use finstack_quant_valuations::instruments::credit_derivatives::constants::isda::STANDARD_RECOVERY_SENIOR;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations_test_support::assertions::assert_positive;
use time::macros::date;

#[test]
fn test_single_curve_npv_components() {
    // T+3 skips Thanksgiving and the weekend.
    let start = date!(2025 - 09 - 22);
    let end = date!(2030 - 12 - 20);
    let as_of = date!(2025 - 11 - 26);
    let mut idx = standard_single_curve_index("CDX-COMPONENTS", start, end, 2_750_000.0);
    idx.settlement = Some(no_events_at(as_of));
    assert_spot_settlement(&idx, as_of, date!(2025 - 12 - 02));
    assert_eq!(idx.pricing, IndexPricing::SingleCurve);
    assert!(idx.constituents.is_empty());
    let ctx = standard_market_context(as_of);

    let npv = idx.value(&ctx, as_of).unwrap();
    let pv_prot = metric_value(&idx, &ctx, as_of, MetricId::ProtectionLegPv);
    let pv_prem = metric_value(&idx, &ctx, as_of, MetricId::PremiumLegPv);

    let expected = schedule_reference("index_usd");
    approx_eq(
        pv_prot,
        expected["protection_leg_pv"],
        1e-6,
        "Protection leg PV",
    );
    approx_eq(pv_prem, expected["premium_leg_pv"], 1e-6, "Premium leg PV");
    // Clean USD reference including the December 2 rebate.
    approx_eq(npv.amount(), expected["npv"], 1e-6, "Clean USD PV");
}

#[test]
fn test_single_curve_par_spread() {
    // Test: Par spread calculation
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-PAR", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let par_spread = metric_value(&idx, &ctx, as_of, MetricId::ParSpread);

    assert_positive(par_spread, "Par spread");
    // Flat hazard approximation: spread ≈ hazard × (1 - recovery) × 10,000
    // Flat credit triangle at 1.5% intensity and 40% recovery gives 90 bp.
    // Keep the 15% band for discrete premiums and settlement timing.
    in_range(
        par_spread,
        76.5,
        103.5,
        "Par spread near flat-hazard analytic",
    );
}

#[test]
fn test_single_curve_buy_vs_sell_protection() {
    // Test: Sign conventions for buy vs sell protection
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    // Buy protection (pay fixed)
    let idx_buy = standard_single_curve_index("CDX-BUY", start, end, 10_000_000.0);

    // Sell protection (receive fixed)
    let mut idx_sell = CdsIndex::from_preset(
        &standard_cdx_params(),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-SELL"),
            notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Receive,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: STANDARD_RECOVERY_SENIOR,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters");
    idx_sell.settlement = Some(no_events_at(as_of));

    let ctx = standard_market_context(as_of);

    let npv_buy = idx_buy.value(&ctx, as_of).unwrap();
    let npv_sell = idx_sell.value(&ctx, as_of).unwrap();

    // Same independent flat-market buyer and seller marks as below.
    assert!((npv_buy.amount() + 49_234.146_301_66).abs() < 1e-6);
    assert!((npv_sell.amount() - 49_234.146_301_66).abs() < 1e-6);
}

#[test]
fn test_single_curve_npv_scales_with_notional() {
    // Test: NPV scales linearly with notional
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = standard_market_context(as_of);

    let idx_10mm = standard_single_curve_index("CDX-10MM", start, end, 10_000_000.0);
    let idx_20mm = standard_single_curve_index("CDX-20MM", start, end, 20_000_000.0);

    let npv_10mm = idx_10mm.value(&ctx, as_of).unwrap().amount();
    let npv_20mm = idx_20mm.value(&ctx, as_of).unwrap().amount();

    // Independent 12-point Gauss-Legendre integration per ACT/360 coupon
    // with US Settlement adjusted dates and ACT/365F hazard, buyer USD.
    assert!((npv_10mm + 49_234.146_301_66).abs() < 1e-6);
    assert!((npv_20mm + 98_468.292_603_32).abs() < 1e-6);
}

#[test]
fn test_single_curve_risky_pv01_scales_with_notional() {
    // Test: Risky PV01 scales linearly with notional
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = standard_market_context(as_of);

    let idx_10mm = standard_single_curve_index("CDX-10MM", start, end, 10_000_000.0);
    let idx_20mm = standard_single_curve_index("CDX-20MM", start, end, 20_000_000.0);

    let rpv01_10mm = metric_value(&idx_10mm, &ctx, as_of, MetricId::RiskyPv01);
    let rpv01_20mm = metric_value(&idx_20mm, &ctx, as_of, MetricId::RiskyPv01);

    in_range(rpv01_10mm, 3_500.0, 5_500.0, "Risky PV01 for $10MM, 5Y");
    // Same quadrature for the accrued-rebate-adjusted annuity, USD/bp.
    assert!((rpv01_10mm - 4_519.944_260_737).abs() < 1e-6);
    assert!((rpv01_20mm - 9_039.888_521_475).abs() < 1e-6);
}

#[test]
fn test_single_curve_cs01_scales_with_notional() {
    // Test: par-spread CS01 scales linearly with notional
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = replayable_standard_market_context(as_of);

    let idx_10mm = standard_single_curve_index("CDX-10MM", start, end, 10_000_000.0);
    let idx_20mm = standard_single_curve_index("CDX-20MM", start, end, 20_000_000.0);

    let cs01_10mm = metric_value(&idx_10mm, &ctx, as_of, MetricId::Cs01);
    let cs01_20mm = metric_value(&idx_20mm, &ctx, as_of, MetricId::Cs01);

    assert!(
        cs01_10mm > 100.0,
        "CS01 should be meaningful for $10MM notional, got {cs01_10mm}"
    );
    // Independent secant bootstrap of 99 bp and 101 bp CDS strips.
    // Signed USD/bp, one cent for solver residuals.
    assert!((cs01_10mm - 4_499.873_579_536).abs() < 0.01);
    assert!((cs01_20mm - 8_999.747_159_072).abs() < 0.01);
}

#[test]
fn test_single_curve_par_spread_independent_of_notional() {
    // Test: Par spread should be independent of notional
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = standard_market_context(as_of);

    let idx_1mm = standard_single_curve_index("CDX-1MM", start, end, 1_000_000.0);
    let idx_100mm = standard_single_curve_index("CDX-100MM", start, end, 100_000_000.0);

    let par_1mm = metric_value(&idx_1mm, &ctx, as_of, MetricId::ParSpread);
    let par_100mm = metric_value(&idx_100mm, &ctx, as_of, MetricId::ParSpread);

    relative_eq(
        par_1mm,
        par_100mm,
        0.001,
        "Par spread should be notional-independent",
    );
}

#[test]
fn test_single_curve_maturity_impact() {
    // Test: Longer maturity increases protection value
    let start = date!(2025 - 01 - 01);
    let as_of = start;
    let ctx = standard_market_context(as_of);

    let idx_3y = standard_single_curve_index("CDX-3Y", start, date!(2028 - 01 - 01), 10_000_000.0);
    let idx_5y = standard_single_curve_index("CDX-5Y", start, date!(2030 - 01 - 01), 10_000_000.0);
    let idx_10y =
        standard_single_curve_index("CDX-10Y", start, date!(2035 - 01 - 01), 10_000_000.0);

    let prot_3y = metric_value(&idx_3y, &ctx, as_of, MetricId::ProtectionLegPv);
    let prot_5y = metric_value(&idx_5y, &ctx, as_of, MetricId::ProtectionLegPv);
    let prot_10y = metric_value(&idx_10y, &ctx, as_of, MetricId::ProtectionLegPv);

    assert!(
        prot_3y < prot_5y && prot_5y < prot_10y,
        "Protection PV should increase with maturity: 3Y={}, 5Y={}, 10Y={}",
        prot_3y,
        prot_5y,
        prot_10y
    );
}

#[test]
fn test_single_curve_risky_pv01_maturity_impact() {
    // Test: Longer maturity increases risky PV01
    let start = date!(2025 - 01 - 01);
    let as_of = start;
    let ctx = standard_market_context(as_of);

    let idx_3y = standard_single_curve_index("CDX-3Y", start, date!(2028 - 01 - 01), 10_000_000.0);
    let idx_5y = standard_single_curve_index("CDX-5Y", start, date!(2030 - 01 - 01), 10_000_000.0);

    let rpv01_3y = metric_value(&idx_3y, &ctx, as_of, MetricId::RiskyPv01);
    let rpv01_5y = metric_value(&idx_5y, &ctx, as_of, MetricId::RiskyPv01);

    assert!(
        rpv01_3y < rpv01_5y,
        "Risky PV01 should increase with maturity: 3Y={}, 5Y={}",
        rpv01_3y,
        rpv01_5y
    );
}

#[test]
fn test_delayed_single_curve_synthetic_cds_pricing_equivalence() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = standard_market_context(as_of);

    let mut idx = standard_single_curve_index("CDX-EQUIV", start, end, 10_000_000.0);
    idx.protection_leg.settlement_delay = 3;
    let synthetic_cds = idx
        .to_synthetic_cds()
        .expect("valid to_synthetic_cds fixture");

    let idx_npv = idx.value(&ctx, as_of).unwrap();
    let cds_npv = synthetic_cds.value(&ctx, as_of).unwrap();

    assert_money_approx_eq(
        idx_npv,
        cds_npv,
        1e-6,
        "Index and synthetic CDS NPV should match",
    );
}

#[test]
fn test_single_curve_upfront_payment() {
    // Test: Upfront payment affects NPV
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = standard_market_context(as_of);

    let mut idx = standard_single_curve_index("CDX-UPFRONT", start, end, 10_000_000.0);
    let npv_no_upfront = idx.value(&ctx, as_of).unwrap();

    // Add upfront payment
    let upfront = Money::new(100_000.0, Currency::USD).expect("valid money fixture");
    idx.include_valuation_date_cashflows = true;
    idx.upfront = Some((as_of, upfront));

    let npv_with_upfront = idx.value(&ctx, as_of).unwrap();
    // Independent 12-point Gauss-Legendre integration per ACT/360 coupon,
    // ACT/365F survival and QuantLib 1.43 US Settlement adjusted dates.
    // Signed USD for the buyer, including the T+3 rebate, to a microdollar.
    assert_money_approx_eq(
        npv_no_upfront,
        Money::new(-49_234.146_301_66, Currency::USD).unwrap(),
        1e-6,
        "Buyer without upfront",
    );
    assert_money_approx_eq(
        npv_with_upfront,
        Money::new(-149_234.146_301_66, Currency::USD).unwrap(),
        1e-6,
        "Buyer with USD 100,000 paid on the valuation date",
    );
}
