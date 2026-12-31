//! Tests for CDS Option metrics framework integration.

use super::common::*;
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOptionSpreadModel;
use finstack_quant_valuations::metrics::{MetricContext, MetricId, ShockBasis};
use finstack_quant_valuations::pricer::STANDARD;
use finstack_quant_valuations_test_support::assertions::assert_finite;
use std::sync::Arc;
use time::macros::date;

#[test]
fn test_metrics_registry_delta() {
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 120.0);
    let option = CdsOptionBuilder::new().build(as_of);

    let pv = option.value(&market, as_of).unwrap();
    let mut ctx = MetricContext::new(
        std::sync::Arc::new(option),
        std::sync::Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    ctx.set_recalibration_provider(Some(Arc::new(CachedRecalibrationProvider::default())));
    let registry = STANDARD.metrics();
    let results = registry.compute(&[MetricId::Delta], &mut ctx).unwrap();

    assert!(results.contains_key(&MetricId::Delta));
    let delta = *results.get(&MetricId::Delta).unwrap();
    assert_finite(delta, "Delta from registry");
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn test_metrics_registry_all_greeks() {
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 500.0);
    let option = CdsOptionBuilder::new().build(as_of);

    let metrics = vec![
        MetricId::Delta,
        MetricId::SpreadGamma,
        MetricId::Vega,
        MetricId::Theta,
        MetricId::Cs01,
        MetricId::Dv01,
    ];

    let result = option
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    for metric_id in metrics {
        let value = *result
            .get_measures()
            .get(metric_id.as_str())
            .unwrap_or_else(|| panic!("missing {metric_id:?}"));
        assert_finite(value, &format!("{metric_id:?}"));
    }
}

#[test]
fn cds_option_dv01_reports_the_discount_curves_shock_basis() {
    let as_of = date!(2025 - 01 - 01);
    let option = CdsOptionBuilder::new().build(as_of);
    let market = standard_market(as_of);
    let direct = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.86), (10.0, 0.74)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("direct discount curve");
    for (curves, expected) in [
        (market.clone(), ShockBasis::RateQuote),
        (
            market.insert(direct).expect("replace discount curve"),
            ShockBasis::DirectRate,
        ),
    ] {
        let result = option
            .price_with_metrics(
                &curves,
                as_of,
                &[MetricId::Dv01],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .expect("CDS option rate risk");
        assert_finite(result.get_measures()[&MetricId::Dv01], "DV01");
        let basis = option
            .family()
            .metrics()
            .metric_basis_in_market(&MetricId::Dv01, &option, &curves)
            .expect("registered shock basis");
        assert_eq!(basis.shock, expected);
    }
}

#[test]
fn cdx_parallel_ir_dv01_honors_the_market_default_and_configured_bump() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let mut option = CdsOptionBuilder::new()
        .with_index(1.0)
        .strike_index_factor(1.0)
        .coupon_bp(100.0)
        .strike(100.0)
        .build(as_of);

    let mut dv01 = |model, bump| {
        option.spread_model = model;
        option.metric_pricing_overrides.bump_config.rate_bump_bp = bump;
        option
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Dv01],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .expect("CDX rate risk")
            .get_measures()[&MetricId::Dv01]
    };
    let default = dv01(None, None);
    let market_model = Some(CdsOptionSpreadModel::CdxMarket);
    let wider = dv01(market_model, Some(5.0));
    let dated = dv01(Some(CdsOptionSpreadModel::Dated), Some(5.0));
    assert_eq!(default, dv01(market_model, Some(1.0)));
    assert_eq!(wider, dv01(None, Some(5.0)));
    assert!((default - wider).abs() > 1e-5);
    assert!((dated - wider).abs() > 1e-5);
}

#[test]
fn test_implied_vol_is_standalone_only() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let target_vol = 0.30;
    let mut option = CdsOptionBuilder::new().implied_vol(target_vol).build(as_of);

    let pv = option.value(&market, as_of).unwrap();
    option
        .instrument_pricing_overrides
        .market_quotes
        .quoted_premium = Some(pv.amount());
    let iv = option
        .implied_vol(&market, as_of, pv, usd_cent(), None)
        .unwrap();
    relative_eq(
        iv,
        target_vol,
        1e-6,
        "Implied vol from standalone inversion",
    );
    let mut ctx = MetricContext::new(
        std::sync::Arc::new(option),
        std::sync::Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    assert!(
        STANDARD
            .metrics()
            .compute(&[MetricId::ImpliedVol], &mut ctx)
            .is_err()
    );
}

#[test]
fn test_spread_hedge_and_cs01_propagate_replay_errors() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let option = CdsOptionBuilder::new().build(as_of);

    let pv = option.value(&market, as_of).unwrap();
    let mut ctx = MetricContext::new(
        std::sync::Arc::new(option),
        std::sync::Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    ctx.set_recalibration_provider(Some(Arc::new(CachedRecalibrationProvider::default())));
    let registry = STANDARD.metrics();
    for metrics in [
        &[MetricId::Delta][..],
        &[MetricId::SpreadGamma],
        &[MetricId::Delta, MetricId::Cs01],
    ] {
        let error = registry
            .compute(metrics, &mut ctx)
            .expect_err("CDS option hedge and CS01 require quote replay");
        assert!(
            error.to_string().contains("calibration recipe"),
            "{metrics:?}: {error}"
        );
    }
}

#[test]
fn test_cds_option_cs01_requires_replay_recipe() {
    // A directly-specified hazard curve has no CDS par-spread replay recipe.
    let as_of = date!(2025 - 01 - 01);
    let discount = flat_discount("USD-OIS", as_of, 0.03);
    let hazard = HazardCurve::builder("HZ-SN")
        .base_date(as_of)
        .recovery_rate(0.4)
        .knots([(1.0, 0.02), (5.0, 0.02), (10.0, 0.02)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve");
    let option = CdsOptionBuilder::new().build(as_of);

    let pv = option.value(&market, as_of).unwrap();
    let mut ctx = MetricContext::new(
        std::sync::Arc::new(option),
        std::sync::Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    let registry = STANDARD.metrics();
    let error = registry
        .compute(&[MetricId::Cs01], &mut ctx)
        .expect_err("standard CDS option CS01 requires quote-space replay");
    assert!(error.to_string().contains("calibration recipe"));
}

#[test]
fn test_bucketed_cs01_requires_replay_recipe() {
    // The standard fixture has no replay recipe.
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let option = CdsOptionBuilder::new().build(as_of);

    let error = option
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect_err("standard CDS option CS01 metrics require quote-space replay");
    assert!(error.to_string().contains("calibration recipe"));
}

#[test]
fn test_metrics_near_expiry() {
    // Test metrics for near-expiry option
    let as_of = date!(2025 - 01 - 01);
    let market = replayable_market(as_of, 120.0);
    let option = CdsOptionBuilder::new()
        .expiry_months(1) // Very short time to expiry
        .cds_maturity_months(13)
        .build(as_of);

    let pv = option.value(&market, as_of).unwrap();
    let mut ctx = MetricContext::new(
        std::sync::Arc::new(option),
        std::sync::Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    ctx.set_recalibration_provider(Some(Arc::new(CachedRecalibrationProvider::default())));
    let registry = STANDARD.metrics();
    let results = registry
        .compute(&[MetricId::Delta, MetricId::Vega], &mut ctx)
        .unwrap();

    // Near-expiry options should still have computable greeks
    let delta = *results.get(&MetricId::Delta).unwrap();
    let vega = *results.get(&MetricId::Vega).unwrap();

    assert_finite(delta, "Near-expiry delta");
    assert_finite(vega, "Near-expiry vega");
}

#[test]
fn rate_buckets_reconcile_with_hazard_replay() {
    let as_of = date!(2025 - 01 - 01);
    let instrument = CdsOptionBuilder::new().build(as_of);
    let market = super::common::replayable_market(as_of, 500.0);
    crate::instruments::test_support::credit::assert_rate_bucket_reconciliation(
        &instrument,
        &market,
        as_of,
    );
}
