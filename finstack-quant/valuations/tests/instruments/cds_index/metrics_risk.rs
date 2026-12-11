//! CDS Index risk metrics tests.
//!
//! Tests cover:
//! - DV01 (interest rate sensitivity)
//! - CS01 (credit spread sensitivity)
//! - Risky PV01 (premium spread sensitivity)
//! - Bucketed DV01 (term structure sensitivity)
//! - Risk metric scaling with notional
//! - Risk metric sign conventions

use super::test_utils::*;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::constants::isda::STANDARD_RECOVERY_SENIOR;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations_test_support::assertions::assert_positive;
use time::macros::date;

#[test]
fn test_risky_pv01_positive() {
    // Test: Risky PV01 should be positive
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-RPV01", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::RiskyPv01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let rpv01 = *result.measures.get("risky_pv01").unwrap();

    assert_positive(rpv01, "Risky PV01");
    in_range(rpv01, 3_500.0, 5_500.0, "Risky PV01 for $10MM, 5Y");
}

#[test]
fn test_cs01_positive() {
    // Test: CS01 should be positive
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-CS01", start, end, 10_000_000.0);
    let ctx = replayable_standard_market_context(as_of);

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let cs01 = *result.measures.get("cs01").unwrap();

    assert_positive(cs01, "CS01");
}

#[test]
fn test_dv01_calculation() {
    // Test: DV01 (interest rate sensitivity) calculation
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-DV01", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Dv01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let dv01 = *result.measures.get("dv01").unwrap();

    // DV01 = PV(rate+1bp) - PV(base); sign depends on instrument structure
    assert!(dv01.is_finite(), "DV01 should be finite");
}

#[test]
fn dv01_rebootstraps_calibrated_index_hazard_from_unchanged_spreads() {
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump};

    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let idx = standard_single_curve_index("CDX-DV01-REPLAY", start, end, 10_000_000.0);
    let ctx = replayable_standard_market_context(as_of);

    let dv01 = metric(
        &idx,
        &ctx,
        as_of,
        MetricId::Dv01,
        crate::instruments::test_support::credit::pricing_options(),
    );

    let pv_at = |bp: f64| {
        let bumped = ctx
            .bump([MarketBump::DiscountCurve {
                id: "USD-OIS".into(),
                spec: BumpSpec::parallel_bp(bp),
            }])
            .expect("discount bump");
        let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve(
            &bumped, as_of, "HZ-INDEX", "INDEX", "USD-OIS",
        )
        .expect("re-bootstrap on bumped discount");
        idx.value_raw(&bumped.insert(hazard).expect("insert market curve"), as_of)
            .expect("pv")
    };
    let expected = (pv_at(1.0) - pv_at(-1.0)) / 2.0;
    assert!(expected.abs() > 1e-6, "fixture must carry rate risk");
    relative_eq(dv01, expected, 1e-6, "index DV01 with hazard replay");
}

#[test]
fn test_dv01_scales_with_notional() {
    // Test: DV01 scales linearly with notional
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = standard_market_context(as_of);

    let idx_10mm = standard_single_curve_index("CDX-10MM", start, end, 10_000_000.0);
    let idx_20mm = standard_single_curve_index("CDX-20MM", start, end, 20_000_000.0);

    let result_10mm = idx_10mm
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Dv01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let result_20mm = idx_20mm
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Dv01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    let dv01_10mm = *result_10mm.measures.get("dv01").unwrap();
    let dv01_20mm = *result_20mm.measures.get("dv01").unwrap();

    assert_linear_scaling(
        dv01_10mm,
        10_000_000.0,
        dv01_20mm,
        20_000_000.0,
        "DV01",
        0.01,
    );
}

#[test]
fn test_cs01_increases_with_maturity() {
    // Test: CS01 increases with longer maturity
    let start = date!(2025 - 01 - 01);
    let as_of = start;
    let ctx = replayable_standard_market_context(as_of);

    let idx_3y = standard_single_curve_index("CDX-3Y", start, date!(2028 - 01 - 01), 10_000_000.0);
    let idx_5y = standard_single_curve_index("CDX-5Y", start, date!(2030 - 01 - 01), 10_000_000.0);

    let result_3y = idx_3y
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let result_5y = idx_5y
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    let cs01_3y = *result_3y.measures.get("cs01").unwrap();
    let cs01_5y = *result_5y.measures.get("cs01").unwrap();

    assert!(
        cs01_3y < cs01_5y,
        "CS01 should increase with maturity: 3Y={}, 5Y={}",
        cs01_3y,
        cs01_5y
    );
}

#[test]
fn test_standard_cs01_requires_replay_recipe() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-CS01", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);
    let provider =
        finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default();

    let direct_error = idx
        .cs01(&ctx, as_of, &provider)
        .expect_err("standard CS01 requires quote-space replay");
    assert!(direct_error.to_string().contains("calibration recipe"));

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Cs01],
            finstack_quant_valuations::instruments::PricingOptions::default()
                .with_recalibration_provider(std::sync::Arc::new(provider)),
        )
        .expect_err("standard CS01 metric requires quote-space replay");
    assert!(result.to_string().contains("calibration recipe"));
}

#[test]
fn test_risky_pv01_single_vs_constituents() {
    // Test: Risky PV01 consistency across pricing modes
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = multi_constituent_market_context(as_of, 5);

    let idx_single = standard_single_curve_index("CDX-SINGLE", start, end, 10_000_000.0);
    let idx_const = standard_constituents_index("CDX-CONST", start, end, 10_000_000.0, 5);

    let result_single = idx_single
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::RiskyPv01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let result_const = idx_const
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::RiskyPv01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    let rpv01_single = *result_single.measures.get("risky_pv01").unwrap();
    let rpv01_const = *result_const.measures.get("risky_pv01").unwrap();

    relative_eq(rpv01_single, rpv01_const, 0.05, "Risky PV01 parity");
}

#[test]
fn test_cs01_single_vs_constituents() {
    // Test: CS01 consistency across pricing modes
    //
    // Both modes use identical replayable par-spread quotes and recovery.
    // CS01 is computed by bumping those quotes by 1bp, re-bootstrapping the
    // hazard curves, and repricing.
    //
    // With identical curves, both should produce similar results.
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = replayable_multi_constituent_market_context(as_of, 5);

    let idx_single = standard_single_curve_index("CDX-SINGLE", start, end, 10_000_000.0);
    let idx_const = standard_constituents_index("CDX-CONST", start, end, 10_000_000.0, 5);

    let result_single = idx_single
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let result_const = idx_const
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Cs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    let cs01_single = *result_single.measures.get("cs01").unwrap();
    let cs01_const = *result_const.measures.get("cs01").unwrap();

    // 5% tolerance: aggregation of per-constituent CS01 vs single curve
    relative_eq(cs01_single, cs01_const, 0.05, "CS01 parity");
}

#[test]
fn test_bucketed_cs01_requires_replay_recipe() {
    // Manually built curves have no replay recipe.
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-BKT-SC", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let error = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect_err("standard CDS index CS01 requires quote-space replay");
    assert!(error.to_string().contains("calibration recipe"));
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn bucketed_cs01_quote_single_curve_uses_each_off_grid_replay_quote_once() {
    let as_of = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let source = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", as_of, 0.03))
        .expect("insert market curve");
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve_with_pillars(
        &source,
        as_of,
        "HZ-INDEX",
        "INDEX",
        "USD-OIS",
        &[
            (365, 80.0),
            (3 * 365, 100.0),
            (4 * 365, 115.0),
            (5 * 365, 125.0),
            (10 * 365, 140.0),
        ],
    )
    .expect("off-grid index hazard calibration");
    use finstack_quant_valuations::recalibration::RecalibrationProvider;
    let replay_buckets =
        finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default()
            .hazard_spread_risk_buckets(&hazard)
            .expect("replayable index hazard buckets");
    let expected_count = hazard
        .hazard_calibration()
        .expect("replayable index hazard")
        .spread_risk_inputs()
        .len();
    assert_eq!(replay_buckets.len(), expected_count);
    let four_year_date = as_of + time::Duration::days(4 * 365);
    let four_year_label = replay_buckets
        .iter()
        .find(|bucket| bucket.pillar_date == four_year_date)
        .expect("off-grid 4 * 365-day index pillar must exist")
        .get_metric_label(&replay_buckets);
    assert_eq!(four_year_label, "49m");
    let market = source.insert(hazard).expect("insert market curve");
    let index = standard_single_curve_index("CDX-QUOTE-OFFGRID", as_of, end, 10_000_000.0);

    let result = index
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("single-curve quote-space bucketed CS01");
    let prefix = "bucketed_cs01::HZ-INDEX::";
    let buckets: Vec<_> = result
        .measures
        .iter()
        .filter(|(key, _)| key.as_str().starts_with(prefix))
        .collect();
    let bucket_sum: f64 = buckets.iter().map(|(_, value)| **value).sum();

    assert_eq!(
        buckets.len(),
        expected_count,
        "each index replay quote must appear once: {buckets:?}"
    );
    for replay_bucket in &replay_buckets {
        let expected_key = format!(
            "bucketed_cs01::HZ-INDEX::{}",
            replay_bucket.get_metric_label(&replay_buckets)
        );
        assert!(
            buckets.iter().any(|(key, _)| key.as_str() == expected_key),
            "missing index replay bucket {expected_key}: {buckets:?}"
        );
    }
    assert!(
        buckets
            .iter()
            .any(|(key, _)| key.as_str() == "bucketed_cs01::HZ-INDEX::49m"),
        "off-grid 4 * 365-day (49m Act/360) index quote must be represented: {buckets:?}"
    );
    relative_eq(
        bucket_sum,
        result.measures[MetricId::Cs01.as_str()],
        0.02,
        "single-curve quote buckets vs parallel CS01",
    );
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn bucketed_cs01_quote_constituents_use_each_off_grid_replay_quote_once() {
    let as_of = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let source = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", as_of, 0.03))
        .expect("insert market curve");
    let hz1 = crate::instruments::test_support::credit::calibrated_hazard_curve_with_pillars(
        &source,
        as_of,
        "HZ1",
        "NAME1",
        "USD-OIS",
        &[
            (365, 80.0),
            (3 * 365, 100.0),
            (4 * 365, 115.0),
            (5 * 365, 125.0),
            (10 * 365, 140.0),
        ],
    )
    .expect("first off-grid constituent hazard calibration");
    let hz2 = crate::instruments::test_support::credit::calibrated_hazard_curve_with_pillars(
        &source,
        as_of,
        "HZ2",
        "NAME2",
        "USD-OIS",
        &[
            (365, 90.0),
            (3 * 365, 105.0),
            (4 * 365, 118.0),
            (5 * 365, 130.0),
            (10 * 365, 145.0),
        ],
    )
    .expect("second off-grid constituent hazard calibration");
    use finstack_quant_valuations::recalibration::RecalibrationProvider;
    let provider =
        finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default();
    let hz1_replay_buckets = provider
        .hazard_spread_risk_buckets(&hz1)
        .expect("first constituent replay buckets");
    let hz2_replay_buckets = provider
        .hazard_spread_risk_buckets(&hz2)
        .expect("second constituent replay buckets");
    let expected_per_curve = hz1
        .hazard_calibration()
        .expect("replayable constituent hazard")
        .spread_risk_inputs()
        .len();
    assert_eq!(hz1_replay_buckets.len(), expected_per_curve);
    assert_eq!(hz2_replay_buckets.len(), expected_per_curve);
    let four_year_date = as_of + time::Duration::days(4 * 365);
    assert_eq!(
        hz1_replay_buckets
            .iter()
            .find(|bucket| bucket.pillar_date == four_year_date)
            .expect("HZ1 4 * 365-day replay pillar")
            .get_metric_label(&hz1_replay_buckets),
        "49m"
    );
    assert_eq!(
        hz2_replay_buckets
            .iter()
            .find(|bucket| bucket.pillar_date == four_year_date)
            .expect("HZ2 4 * 365-day replay pillar")
            .get_metric_label(&hz2_replay_buckets),
        "49m"
    );
    let market = source
        .insert(hz1)
        .expect("insert market curve")
        .insert(hz2)
        .expect("insert market curve")
        .insert(flat_hazard_curve(
            "HZ-INDEX",
            as_of,
            STANDARD_RECOVERY_SENIOR,
            STANDARD_HAZARD_RATE,
        ))
        .expect("insert market curve");
    let index = standard_constituents_index("CDX-CONSTITUENT-OFFGRID", as_of, end, 10_000_000.0, 2);

    let result = index
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("constituent quote-space bucketed CS01");
    let curve_buckets = |curve_id: &str| {
        let prefix = format!("bucketed_cs01::{curve_id}::");
        result
            .measures
            .iter()
            .filter(|(key, _)| key.as_str().starts_with(&prefix))
            .collect::<Vec<_>>()
    };
    let hz1_buckets = curve_buckets("HZ1");
    let hz2_buckets = curve_buckets("HZ2");
    let bucket_sum: f64 = hz1_buckets
        .iter()
        .chain(&hz2_buckets)
        .map(|(_, value)| **value)
        .sum();

    assert_eq!(hz1_buckets.len(), expected_per_curve);
    assert_eq!(hz2_buckets.len(), expected_per_curve);
    for replay_bucket in &hz1_replay_buckets {
        let expected_key = format!(
            "bucketed_cs01::HZ1::{}",
            replay_bucket.get_metric_label(&hz1_replay_buckets)
        );
        assert!(
            hz1_buckets
                .iter()
                .any(|(key, _)| key.as_str() == expected_key),
            "missing HZ1 replay bucket {expected_key}: {hz1_buckets:?}"
        );
    }
    for replay_bucket in &hz2_replay_buckets {
        let expected_key = format!(
            "bucketed_cs01::HZ2::{}",
            replay_bucket.get_metric_label(&hz2_replay_buckets)
        );
        assert!(
            hz2_buckets
                .iter()
                .any(|(key, _)| key.as_str() == expected_key),
            "missing HZ2 replay bucket {expected_key}: {hz2_buckets:?}"
        );
    }
    assert!(
        hz1_buckets
            .iter()
            .any(|(key, _)| key.as_str() == "bucketed_cs01::HZ1::49m")
    );
    assert!(
        hz2_buckets
            .iter()
            .any(|(key, _)| key.as_str() == "bucketed_cs01::HZ2::49m")
    );
    relative_eq(
        bucket_sum,
        result.measures[MetricId::Cs01.as_str()],
        0.02,
        "constituent quote buckets vs parallel CS01",
    );
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn test_bucketed_cs01_reconciles_to_parallel_constituents() {
    // In `Constituents` mode, the bucketed calculator bumps each constituent's
    // replayable quote set one tenor at a time and reprices end-to-end.
    // Expensive under parallel CI load (N curves × tenors × central-diff reprices).
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = replayable_multi_constituent_market_context(as_of, 5);

    let idx = standard_constituents_index("CDX-BKT-CONST", start, end, 10_000_000.0, 5);

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    let cs01 = *result.measures.get("cs01").expect("cs01 present");
    let bucketed = *result
        .measures
        .get("bucketed_cs01")
        .expect("bucketed_cs01 present");
    assert!(
        cs01.is_finite() && bucketed.is_finite(),
        "CS01 metrics must be finite (cs01={cs01}, bucketed={bucketed})"
    );
    relative_eq(
        bucketed,
        cs01,
        0.02,
        "BucketedCs01 total vs parallel Cs01 (constituents)",
    );

    let series_sum: f64 = result
        .measures
        .iter()
        .filter(|(k, _)| k.as_str().starts_with("bucketed_cs01::"))
        .map(|(_, v)| *v)
        .sum();
    relative_eq(
        series_sum,
        cs01,
        0.02,
        "per-tenor series vs parallel Cs01 (constituents)",
    );
}

#[test]
fn test_all_risk_metrics_together() {
    // Test: All risk metrics computed together
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-ALL-RISK", start, end, 10_000_000.0);
    let ctx = replayable_standard_market_context(as_of);

    let metrics = vec![MetricId::RiskyPv01, MetricId::Cs01, MetricId::Dv01];

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &metrics,
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    assert!(result.measures.contains_key("risky_pv01"));
    assert!(result.measures.contains_key("cs01"));
    assert!(result.measures.contains_key("dv01"));
}

#[test]
fn test_dv01_reasonable_magnitude() {
    // Test: DV01 has reasonable magnitude
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-DV01", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Dv01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let dv01 = *result.measures.get("dv01").unwrap();

    // DV01 computed via bump-and-reprice; magnitude should be meaningful but not a simple closed-form
    assert!(dv01.is_finite(), "DV01 should be finite");
    // DV01 can be small for credit instruments where protection leg dominates premium leg
    assert!(
        dv01.abs() > 1.0,
        "DV01 magnitude should be non-trivial for $10MM notional"
    );
}

#[test]
fn test_risk_metrics_finite() {
    // Test: All risk metrics are finite
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-FINITE", start, end, 10_000_000.0);
    let ctx = replayable_standard_market_context(as_of);

    let metrics = vec![MetricId::RiskyPv01, MetricId::Cs01, MetricId::Dv01];

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &metrics,
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    for (name, value) in &result.measures {
        assert!(
            value.is_finite(),
            "Risk metric '{}' is not finite: {}",
            name,
            value
        );
    }
}

// Recovery01 is the PV sensitivity to a +1% recovery-rate bump. These tests
// guard against it silently regressing to zero/NaN or losing linearity in
// notional.

#[test]
fn test_recovery01_finite_and_nonzero() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = replayable_standard_market_context(as_of);
    let idx = standard_single_curve_index("CDX-REC01", start, end, 10_000_000.0);

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let recovery01 = *result.measures.get("recovery01").unwrap();

    assert!(
        recovery01.is_finite(),
        "Recovery01 should be finite, got {}",
        recovery01
    );
    assert!(
        recovery01.abs() > 0.0,
        "Recovery01 should be non-zero for a live index, got {}",
        recovery01
    );
}

#[test]
fn test_recovery01_scales_with_notional() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let ctx = replayable_standard_market_context(as_of);

    let idx_10mm = standard_single_curve_index("CDX-REC01-10", start, end, 10_000_000.0);
    let idx_20mm = standard_single_curve_index("CDX-REC01-20", start, end, 20_000_000.0);

    let rec01_10mm = *idx_10mm
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap()
        .measures
        .get("recovery01")
        .unwrap();
    let rec01_20mm = *idx_20mm
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap()
        .measures
        .get("recovery01")
        .unwrap();

    assert_linear_scaling(
        rec01_10mm,
        10_000_000.0,
        rec01_20mm,
        20_000_000.0,
        "Recovery01",
        0.05,
    );
}

#[test]
fn test_recovery01_requires_replay_recipe() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let idx = standard_single_curve_index("CDX-REC01-HAND", start, end, 10_000_000.0);
    let error = idx
        .price_with_metrics(
            &standard_market_context(start),
            start,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect_err("a hand-built curve has no quotes to hold");
    assert!(error.to_string().contains("calibration recipe"), "{error}");
}

// Mode dispatch: every metric follows `pricing`, not `constituents.is_empty()`.

fn metric(
    idx: &finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndex,
    ctx: &MarketContext,
    as_of: time::Date,
    id: MetricId,
    options: finstack_quant_valuations::instruments::PricingOptions,
) -> f64 {
    idx.price_with_metrics(ctx, as_of, std::slice::from_ref(&id), options)
        .unwrap_or_else(|err| panic!("{id:?}: {err}"))
        .measures[&id]
}

#[test]
fn single_curve_metrics_ignore_attached_constituents() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    // Constituent curves deliberately differ from the index curve, and carry
    // no quotes: a single-curve index must never read them.
    let mut ctx = replayable_standard_market_context(as_of);
    for i in 1..=5 {
        ctx = ctx
            .insert(flat_hazard_curve(
                &format!("HZ{i}"),
                as_of,
                STANDARD_RECOVERY_SENIOR,
                0.03,
            ))
            .expect("insert market curve");
    }
    let plain = standard_single_curve_index("CDX-MODE", start, end, 10_000_000.0);
    let mut attached = plain.clone();
    attached.constituents = equal_weight_constituents(5);
    assert_eq!(
        attached.pricing,
        finstack_quant_valuations::instruments::credit_derivatives::cds_index::IndexPricing::SingleCurve
    );

    for id in [
        MetricId::Recovery01,
        MetricId::ExpectedLoss,
        MetricId::JumpToDefault,
    ] {
        let options = crate::instruments::test_support::credit::pricing_options;
        let expected = metric(&plain, &ctx, as_of, id.clone(), options());
        let actual = metric(&attached, &ctx, as_of, id.clone(), options());
        assert!(expected.abs() > 0.0, "{id:?} fixture must be non-zero");
        relative_eq(actual, expected, 1e-12, &format!("{id:?} follows pricing"));
    }
}

#[test]
fn recovery01_skips_defaulted_constituents_without_curves() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    // HZ5 belongs to the defaulted name and is legitimately absent.
    let ctx = replayable_multi_constituent_market_context(as_of, 4);
    let mut idx = standard_constituents_index("CDX-DEFAULTED", start, end, 10_000_000.0, 5);
    idx.constituents[4].defaulted = true;
    idx.index_factor = 0.8;

    let recovery01 = metric(
        &idx,
        &ctx,
        as_of,
        MetricId::Recovery01,
        crate::instruments::test_support::credit::pricing_options(),
    );
    assert!(
        recovery01.is_finite() && recovery01.abs() > 0.0,
        "Recovery01 {recovery01}"
    );
}

#[test]
fn parallel_cs01_uses_the_configured_credit_spread_bump() {
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::recalibration::QuoteBump;

    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;
    let bump_bp = 50.0;
    let ctx = replayable_standard_market_context(as_of);
    let idx = standard_single_curve_index("CDX-BUMP", start, end, 10_000_000.0);

    let mut config = finstack_quant_core::config::FinstackConfig::default();
    config
        .extensions
        .insert(
            "valuations.sensitivities.v1",
            serde_json::json!({ "credit_spread_bump_bp": bump_bp }),
        )
        .expect("valid sensitivity configuration");
    let cs01 = metric(
        &idx,
        &ctx,
        as_of,
        MetricId::Cs01,
        crate::instruments::test_support::credit::pricing_options().with_config(&config),
    );

    let hazard = ctx.get_hazard("HZ-INDEX").expect("index hazard");
    let discount_id = CurveId::new("USD-OIS");
    let pv_at = |bp: f64| {
        let bumped = finstack_quant_calibration::recalibration::bump_hazard_spreads(
            &hazard,
            &ctx,
            &QuoteBump::ParallelBp(bp),
            &discount_id,
            None,
            None,
        )
        .expect("re-bootstrap");
        idx.value(
            &ctx.clone().insert(bumped).expect("insert market curve"),
            as_of,
        )
        .expect("pv")
        .amount()
    };
    let expected = (pv_at(bump_bp) - pv_at(-bump_bp)) / (2.0 * bump_bp);
    relative_eq(cs01, expected, 1e-9, "parallel CS01 at the configured bump");
}

#[test]
fn rate_buckets_reconcile_with_hazard_replay() {
    let as_of = date!(2025 - 01 - 01);
    let instrument = standard_single_curve_index(
        "CDX-DV01-BUCKETS",
        as_of,
        date!(2030 - 01 - 01),
        10_000_000.0,
    );
    let market = replayable_standard_market_context(as_of);
    crate::instruments::test_support::credit::assert_rate_bucket_reconciliation(
        &instrument,
        &market,
        as_of,
    );
}
