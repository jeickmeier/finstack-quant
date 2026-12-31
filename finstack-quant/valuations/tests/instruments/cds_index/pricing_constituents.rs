//! CDS Index constituents pricing mode tests.
//!
//! Tests cover:
//! - NPV aggregation across constituents
//! - Weight-based notional allocation
//! - Index factor application
//! - Par spread aggregation methods
//! - Risky PV01 aggregation
//! - CS01 aggregation
//! - Weight validation and normalization

use super::test_utils::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::CreditParams;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::{
    CdsIndex, CdsIndexConstituent, IndexPricing,
};
use finstack_quant_valuations::instruments::credit_derivatives::constants::isda::STANDARD_RECOVERY_SENIOR;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations_test_support::assertions::assert_positive;
use time::macros::date;

const TEST_NOTIONAL: f64 = 10_000_000.0;

#[test]
fn test_constituents_npv_components() {
    let start = date!(2025 - 03 - 20);
    let end = date!(2030 - 03 - 20);
    let as_of = date!(2025 - 04 - 10);
    let mut idx = standard_constituents_index("CDX-COMP", start, end, TEST_NOTIONAL, 5);
    idx.settlement = Some(no_events_at(as_of));
    let ctx = multi_constituent_market_context(as_of, 5);
    assert_spot_settlement(&idx, as_of, date!(2025 - 04 - 15));

    let npv = idx.value(&ctx, as_of).unwrap();
    let pv_prot = metric_value(&idx, &ctx, as_of, MetricId::ProtectionLegPv);
    let pv_prem = metric_value(&idx, &ctx, as_of, MetricId::PremiumLegPv);

    assert_positive(pv_prot, "Protection leg PV");
    assert_positive(pv_prem, "Premium leg PV");
    // Every constituent has the same curve as the synthetic index.
    let single = idx.to_synthetic_cds().unwrap();
    assert_money_approx_eq(
        npv,
        single.value(&ctx, as_of).unwrap(),
        1e-6,
        "Five identical names",
    );
}

#[test]
fn test_constituents_par_spread() {
    // Test: Par spread calculation with constituents
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_constituents_index("CDX-PAR", start, end, 10_000_000.0, 5);
    let ctx = multi_constituent_market_context(as_of, 5);

    let par_spread = metric_value(&idx, &ctx, as_of, MetricId::ParSpread);

    assert_positive(par_spread, "Par spread");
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
fn test_constituents_unequal_weights() {
    // Test: Support for unequal constituent weights
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let constituents = vec![
        CdsIndexConstituent::active(CreditParams::new("N1", 0.40, "HZ1"), 0.50), // Large
        CdsIndexConstituent::active(CreditParams::new("N2", 0.40, "HZ2"), 0.30),
        CdsIndexConstituent::active(CreditParams::new("N3", 0.40, "HZ3"), 0.20), // Small
    ];

    let mut idx = CdsIndex::from_preset(
        &standard_cdx_params(),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-UNEQUAL"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: STANDARD_RECOVERY_SENIOR,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_constituents(constituents);
    idx.settlement = Some(no_events_at(as_of));

    let ctx = multi_constituent_market_context(as_of, 3);
    let result = idx.value(&ctx, as_of);

    assert!(result.is_ok(), "Unequal weights should be supported");
}

#[test]
fn test_constituents_reject_unexplained_factor_reduction() {
    // All five names are alive. No event explains a 5% reduction (CREDIT-14).
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let factor = 0.95; // 95% surviving
    let constituents = equal_weight_constituents(5);

    let mut idx = CdsIndex::from_preset(
        &standard_cdx_params(),
        finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams {
            id: finstack_quant_core::types::InstrumentId::new("CDX-FACTOR"),
            notional: Money::new(TEST_NOTIONAL, Currency::USD).expect("valid money fixture"),
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start,
            end,
            recovery_rate: STANDARD_RECOVERY_SENIOR,
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            credit_curve_id: finstack_quant_core::types::CurveId::new("HZ-INDEX"),
        },
    )
    .expect("valid test parameters")
    .with_index_factor(factor)
    .with_constituents(constituents);
    idx.settlement = Some(no_events_at(as_of));

    assert_eq!(idx.index_factor, factor);

    let ctx = multi_constituent_market_context(as_of, 5);
    let error = idx
        .value(&ctx, as_of)
        .expect_err("factor conflicts with the roster");
    assert!(error.to_string().contains("index_factor"));
}

#[test]
fn test_constituents_npv_scales_with_notional() {
    // Test: NPV scales linearly with notional in constituents mode
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = multi_constituent_market_context(as_of, 5);

    let idx_10mm = standard_constituents_index("CDX-10MM", start, end, 10_000_000.0, 5);
    let idx_20mm = standard_constituents_index("CDX-20MM", start, end, 20_000_000.0, 5);

    let npv_10mm = idx_10mm.value(&ctx, as_of).unwrap().amount();
    let npv_20mm = idx_20mm.value(&ctx, as_of).unwrap().amount();

    // Independent 12-point Gauss-Legendre integration per ACT/360 coupon
    // with US Settlement adjusted dates and ACT/365F hazard, buyer USD.
    assert!((npv_10mm + 49_234.146_301_66).abs() < 1e-6);
    assert!((npv_20mm + 98_468.292_603_32).abs() < 1e-6);
}

#[test]
fn test_constituents_risky_pv01_scales_with_notional() {
    // Test: Risky PV01 scales linearly with notional
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = multi_constituent_market_context(as_of, 5);

    let idx_10mm = standard_constituents_index("CDX-10MM", start, end, 10_000_000.0, 5);
    let idx_20mm = standard_constituents_index("CDX-20MM", start, end, 20_000_000.0, 5);

    let rpv01_10mm = metric_value(&idx_10mm, &ctx, as_of, MetricId::RiskyPv01);
    let rpv01_20mm = metric_value(&idx_20mm, &ctx, as_of, MetricId::RiskyPv01);

    in_range(rpv01_10mm, 3_500.0, 5_500.0, "Risky PV01 magnitude");
    // Same quadrature for the accrued-rebate-adjusted annuity, USD/bp.
    assert!((rpv01_10mm - 4_519.944_260_737).abs() < 1e-6);
    assert!((rpv01_20mm - 9_039.888_521_475).abs() < 1e-6);
}

#[test]
fn test_constituents_cs01_scales_with_notional() {
    // Test: par-spread CS01 scales linearly with notional
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = replayable_multi_constituent_market_context(as_of, 5);

    let idx_10mm = standard_constituents_index("CDX-10MM", start, end, 10_000_000.0, 5);
    let idx_20mm = standard_constituents_index("CDX-20MM", start, end, 20_000_000.0, 5);

    let cs01_10mm = metric_value(&idx_10mm, &ctx, as_of, MetricId::Cs01);
    let cs01_20mm = metric_value(&idx_20mm, &ctx, as_of, MetricId::Cs01);

    assert_positive(cs01_10mm, "CS01");
    // Independent secant bootstrap of 99 bp and 101 bp CDS strips.
    // Signed USD/bp, one cent for solver residuals.
    assert!((cs01_10mm - 4_499.873_579_536).abs() < 0.01);
    assert!((cs01_20mm - 8_999.747_159_072).abs() < 0.01);
}

#[test]
fn test_constituents_par_spread_independent_of_notional() {
    // Test: Par spread independent of notional
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = multi_constituent_market_context(as_of, 5);

    let idx_1mm = standard_constituents_index("CDX-1MM", start, end, 1_000_000.0, 5);
    let idx_100mm = standard_constituents_index("CDX-100MM", start, end, 100_000_000.0, 5);

    let par_1mm = metric_value(&idx_1mm, &ctx, as_of, MetricId::ParSpread);
    let par_100mm = metric_value(&idx_100mm, &ctx, as_of, MetricId::ParSpread);

    relative_eq(par_1mm, par_100mm, 0.001, "Par spread notional-independent");
}

#[test]
fn test_constituents_different_counts() {
    // Test: Various constituent counts work correctly
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    for count in [3, 5, 10, 25, 125] {
        let id = format!("CDX-N{}", count);
        let idx = standard_constituents_index(&id, start, end, 10_000_000.0, count);
        let ctx = multi_constituent_market_context(as_of, count);

        assert_eq!(idx.pricing, IndexPricing::Constituents, "{id}");
        assert_eq!(idx.constituents.len(), count, "{id}");
        // Identical credit curves retain the single-name USD value for
        // every pool size (independent ACT/360 quadrature above).
        let npv = idx.value(&ctx, as_of).expect("constituent pricing");
        assert!(
            (npv.amount() + 49_234.146_301_66).abs() < 1e-6,
            "{id} value {npv:?}"
        );
    }
}

#[test]
fn test_constituents_single_constituent() {
    // Test: Single constituent case works (edge case)
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_constituents_index("CDX-SINGLE", start, end, 10_000_000.0, 1);
    let ctx = multi_constituent_market_context(as_of, 1);

    let result = idx.value(&ctx, as_of);
    assert!(result.is_ok());

    assert_eq!(idx.constituents.len(), 1);
    relative_eq(
        idx.constituents[0].weight,
        1.0,
        0.001,
        "Single constituent weight",
    );
}
