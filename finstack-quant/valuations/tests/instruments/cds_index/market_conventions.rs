//! CDS Index market conventions tests.
//!
//! Tests cover:
//! - CDX NA IG conventions
//! - CDX NA HY conventions
//! - iTraxx Europe conventions
//! - Standard fixed coupons
//! - Payment frequencies
//! - Day count conventions
//! - Business day conventions

use super::test_utils::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::{
    CdsIndex, CdsIndexParams,
};
use finstack_quant_valuations::market::conventions::CdsConvention;
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

const TEST_NOTIONAL: f64 = 10_000_000.0;
const TEST_RECOVERY: f64 = 0.40;

#[test]
fn test_cdx_na_ig_standard_conventions() {
    // Market Standard: CDX NA IG uses ISDA NA conventions
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_single_curve_index("CDX.NA.IG.42", start, end, TEST_NOTIONAL);

    assert_eq!(idx.convention, CdsConvention::IsdaNa);
    assert_eq!(idx.premium_leg.frequency, Tenor::quarterly());
    assert_eq!(idx.premium_leg.day_count, DayCount::Act360);
    assert_eq!(idx.premium_leg.calendar_id.as_deref(), Some("usny"));
    assert_eq!(idx.premium_leg.coupon_bp, rust_decimal::Decimal::from(100));
    assert_eq!(idx.index_factor, 1.0);
    assert_eq!(idx.protection_leg.recovery_rate, TEST_RECOVERY);
    assert_eq!(idx.protection_leg.settlement_delay, 0);
}

#[test]
fn test_cdx_na_hy_standard_conventions() {
    // Market Standard: CDX NA HY uses ISDA NA conventions
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_hy(39, 1, 500.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX.NA.HY.39"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters");

    assert_eq!(idx.convention, CdsConvention::IsdaNa);
    assert_eq!(idx.premium_leg.frequency, Tenor::quarterly());
    assert_eq!(idx.protection_leg.settlement_delay, 0);
}

#[test]
fn test_itraxx_europe_standard_conventions() {
    let start = date!(2025 - 03 - 20);
    let end = date!(2030 - 06 - 20);

    let mut idx = CdsIndex::from_preset(
        &CdsIndexParams::itraxx_europe(41, 1, 25.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("iTraxx.Europe.41"),
            notional: Money::new(TEST_NOTIONAL, Currency::EUR).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("EUR-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters");

    assert_eq!(idx.convention, CdsConvention::IsdaEu);
    assert_eq!(idx.premium_leg.calendar_id.as_deref(), Some("target2"));
    assert_eq!(idx.protection_leg.settlement_delay, 0);

    // TARGET closes on Good Friday and Easter Monday. The third business day is Thursday.
    let trade = date!(2025 - 04 - 17);
    idx.settlement = Some(no_events_at(trade));
    assert_spot_settlement(&idx, trade, date!(2025 - 04 - 24));
    let ctx = standard_market_context(trade)
        .insert(flat_discount_curve("EUR-OIS", trade, 0.03))
        .unwrap();
    // Flat-curve EUR reference including the April 24 rebate.
    let npv = idx.value(&ctx, trade).unwrap().amount();
    approx_eq(
        npv,
        schedule_reference("index_eur")["npv"],
        1e-6,
        "iTraxx clean EUR PV",
    );
}

#[test]
fn test_cdx_hy_standard_coupon() {
    // Market Standard: CDX HY standard coupon is 500 bp
    let params = CdsIndexParams::cdx_na_hy(39, 1, 500.0);

    assert_eq!(params.coupon_bp, 500.0);
}

#[test]
fn test_standard_maturity_dates() {
    // Market Standard: CDS indices roll to standard IMM dates (Mar/Jun/Sep/Dec 20)
    // This test verifies we can create indices with standard maturities
    let start = date!(2025 - 03 - 20);

    let maturities = [
        date!(2026 - 03 - 20), // 1Y
        date!(2028 - 03 - 20), // 3Y
        date!(2030 - 03 - 20), // 5Y
        date!(2032 - 03 - 20), // 7Y
        date!(2035 - 03 - 20), // 10Y
    ];

    for (i, end) in maturities.iter().enumerate() {
        let id = format!("CDX-IMM-{}", i);
        let idx = standard_single_curve_index(&id, start, *end, 10_000_000.0);

        assert!(idx.premium_leg.end == *end);
    }
}

#[test]
fn test_index_factor_application() {
    // Market Standard: Index factor < 1.0 for seasoned indices with defaults
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let factor = 0.96; // 4% defaults

    let idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-SEASONED"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_index_factor(factor);

    assert_eq!(idx.index_factor, factor);
}

#[test]
fn test_cdx_vs_itraxx_naming() {
    // Test: CDX and iTraxx naming conventions
    let cdx_ig = CdsIndexParams::cdx_na_ig(42, 1, 100.0);
    let cdx_hy = CdsIndexParams::cdx_na_hy(39, 1, 500.0);
    let itraxx = CdsIndexParams::itraxx_europe(41, 1, 25.0);

    assert_eq!(cdx_ig.index_name, "CDX.NA.IG");
    assert_eq!(cdx_hy.index_name, "CDX.NA.HY");
    assert_eq!(itraxx.index_name, "iTraxx Europe");
}

#[test]
fn test_standard_constituent_count_cdx_ig() {
    // Market Standard: CDX IG has 125 constituents
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_constituents_index("CDX.IG", start, end, 10_000_000.0, 125);

    assert_eq!(idx.constituents.len(), 125);
}

#[test]
fn test_standard_constituent_count_cdx_hy() {
    // Market Standard: CDX HY has 100 constituents
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_constituents_index("CDX.HY", start, end, 10_000_000.0, 100);

    assert_eq!(idx.constituents.len(), 100);
}

#[test]
fn test_equal_weight_convention() {
    // Market Standard: Index constituents are typically equal-weighted
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);

    let idx = standard_constituents_index("CDX-EW", start, end, 10_000_000.0, 125);

    let expected_weight = 0.008;
    for constituent in &idx.constituents {
        relative_eq(
            constituent.weight,
            expected_weight,
            0.001,
            "Equal weight per constituent",
        );
    }
}

#[test]
fn test_pricing_with_standard_conventions() {
    // Test: Pricing works with standard market conventions
    let start = date!(2025 - 03 - 20); // IMM date
    let end = date!(2030 - 03 - 20); // 5Y IMM
    let as_of = start;

    let mut idx = CdsIndex::from_preset(
        &CdsIndexParams::cdx_na_ig(42, 1, 100.0),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX.NA.IG.42"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: TEST_RECOVERY,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters");
    idx.settlement = Some(no_events_at(as_of));

    let ctx = standard_market_context(as_of);
    let result = idx.value(&ctx, as_of);

    assert!(
        result.is_ok(),
        "Standard conventions should price successfully"
    );
}

#[test]
fn test_upfront_affects_dirty_npv_not_leg_pvs() {
    let start = date!(2025 - 03 - 20);
    let end = date!(2030 - 03 - 20);
    let as_of = start;
    let ctx = standard_market_context(as_of);

    let mut idx = standard_single_curve_index("CDX-DIRTY-UPFRONT", start, end, 10_000_000.0);
    let base_npv = idx.value(&ctx, as_of).expect("base index pricing");
    let base_metrics = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ProtectionLegPv, MetricId::PremiumLegPv],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("base metrics");

    let upfront = Money::new(100_000.0, Currency::USD).expect("valid money fixture");
    idx.include_valuation_date_cashflows = true;
    idx.upfront = Some((as_of, upfront));

    let dirty_npv = idx.value(&ctx, as_of).expect("dirty index pricing");
    let dirty_metrics = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ProtectionLegPv, MetricId::PremiumLegPv],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .expect("dirty metrics");

    // Independent 12-point Gauss-Legendre integration per ACT/360 coupon
    // with half-day default accrual and QuantLib 1.43 US Settlement dates.
    // USD amounts include the T+3 accrued rebate only in the net values.
    assert_money_approx_eq(
        base_npv,
        Money::new(-49_214.780_345_91, Currency::USD).unwrap(),
        1e-6,
        "Buyer without upfront",
    );
    assert_money_approx_eq(
        dirty_npv,
        Money::new(-149_214.780_345_91, Currency::USD).unwrap(),
        1e-6,
        "Buyer paying USD 100,000 on the valuation date",
    );
    for metrics in [&base_metrics, &dirty_metrics] {
        assert!(
            (metrics.get_measures()[&MetricId::ProtectionLegPv] - 402_760.279_772_09).abs() < 1e-6
        );
        assert!(
            (metrics.get_measures()[&MetricId::PremiumLegPv] - 452_252.722_179_14).abs() < 1e-6
        );
    }
    assert!(
        (dirty_metrics.get_measures()[&MetricId::ProtectionLegPv]
            - base_metrics.get_measures()[&MetricId::ProtectionLegPv])
            .abs()
            < 1e-8
    );
    assert!(
        (dirty_metrics.get_measures()[&MetricId::PremiumLegPv]
            - base_metrics.get_measures()[&MetricId::PremiumLegPv])
            .abs()
            < 1e-8
    );
}
