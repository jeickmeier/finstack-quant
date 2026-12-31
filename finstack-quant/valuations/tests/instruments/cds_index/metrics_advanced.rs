//! CDS Index advanced metrics tests.
//!
//! Tests cover:
//! - Jump to default and default payout
//! - Expected Loss
//! - Theta (time decay)
//! - Bucketed DV01 (term structure sensitivity)

use super::test_utils::*;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndexSettlement;
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

#[test]
fn test_default_payout_scales_with_notional() {
    // Test: The payment on one default scales linearly with notional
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
            &[MetricId::DefaultPayout],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_20mm = idx_20mm
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::DefaultPayout],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let payout_10mm = *result_10mm.get_measures().get("default_payout").unwrap();
    let payout_20mm = *result_20mm.get_measures().get("default_payout").unwrap();

    // CDX NA IG original 125-name pool, 40% recovery, gross USD per name.
    assert!((payout_10mm - 48_000.0).abs() < 1e-6);
    assert!((payout_20mm - 96_000.0).abs() < 1e-6);
}

#[test]
fn test_expected_loss_scales_with_notional() {
    // Test: Expected loss scales linearly with notional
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
            &[MetricId::ExpectedLoss],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_20mm = idx_20mm
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ExpectedLoss],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let el_10mm = *result_10mm.get_measures().get("expected_loss").unwrap();
    let el_20mm = *result_20mm.get_measures().get("expected_loss").unwrap();

    // Undiscounted USD from exponential survival over 1,826 ACT/365F
    // days at 1.5% intensity, 40% recovery, evaluated offline.
    assert!((el_10mm - 433_767.835_996_088).abs() < 1e-6);
    assert!((el_20mm - 867_535.671_992_177).abs() < 1e-6);
}

#[test]
fn test_expected_loss_increases_with_maturity() {
    // Test: Expected loss increases with longer maturity
    let start = date!(2025 - 01 - 01);
    let as_of = start;
    let ctx = standard_market_context(as_of);

    let idx_3y = standard_single_curve_index("CDX-3Y", start, date!(2028 - 01 - 01), 10_000_000.0);
    let idx_5y = standard_single_curve_index("CDX-5Y", start, date!(2030 - 01 - 01), 10_000_000.0);

    let result_3y = idx_3y
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ExpectedLoss],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_5y = idx_5y
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ExpectedLoss],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let el_3y = *result_3y.get_measures().get("expected_loss").unwrap();
    let el_5y = *result_5y.get_measures().get("expected_loss").unwrap();

    assert!(
        el_3y < el_5y,
        "Expected loss should increase with maturity: 3Y={}, 5Y={}",
        el_3y,
        el_5y
    );
}

#[test]
fn test_theta_calculation() {
    // Test: Theta (time decay) calculation
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-THETA", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let theta = result.get_metric("theta").expect("CDX theta");
    assert_eq!(result.metric(MetricId::ThetaPeriodDays), Some(1.0));

    // Independent 44-digit Decimal integration over adjusted quarterly
    // coupons, using QuantLib 1.43 US settlement dates and half-day accrual
    // on default. One-day USD carry from Jan 1 to Jan 2 at continuous 3%
    // ACT/360 and 1.5% ACT/365F hazard. USD 1e-8 covers daily roundoff.
    assert!(
        (theta - 24.933_110_624_198_726).abs() < 1e-8,
        "one-day CDX theta {theta}"
    );
}

#[test]
fn test_bucketed_dv01_calculation() {
    // Test: Bucketed DV01 calculation
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-BUCKETED", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::BucketedDv01, MetricId::Dv01],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let total = result
        .get_metric("bucketed_dv01")
        .expect("CDX bucketed DV01");
    // Independent 12-point Gauss-Legendre integrals split at the
    // ACT/360 key-rate pillars for triangular +/-1 bp zero-rate shifts.
    // USD/bp. The piecewise ISDA default interpolation differs from
    // continuous quadrature within each pillar by less than USD 0.00002.
    let targets = [
        ("3m", -0.042_437_278),
        ("6m", 0.220_694_459),
        ("1y", 0.951_846_197),
        ("2y", 2.121_841_254),
        ("3y", 4.938_047_093),
        ("5y", 9.416_561_900),
        ("7y", 0.205_836_674),
        ("10y", 0.0),
        ("15y", 0.0),
        ("20y", 0.0),
        ("30y", 0.0),
    ];
    assert_eq!(
        result.metric_series(&MetricId::BucketedDv01).len(),
        targets.len()
    );
    for (tenor, expected) in targets {
        let key = format!("bucketed_dv01::USD-OIS::{tenor}");
        assert!(
            (result.get_measures()[key.as_str()] - expected).abs() < 2e-5,
            "{key}"
        );
    }
    assert!((total - 17.812_390_298).abs() < 1e-8);

    let parallel = result.metric(MetricId::Dv01).expect("parallel CDX DV01");
    // Same offline coupon integrals at 2.99% and 3.01%, holding the
    // hazard fixed. Allow USD 1e-6 per bp for numerical differencing.
    assert!(
        (parallel - 17.812_390_430_012).abs() < 1e-6,
        "CDX DV01 {parallel}"
    );
    relative_eq(total, parallel, 1e-3, "bucketed vs parallel CDX DV01");
}

#[test]
fn test_all_advanced_metrics_together() {
    // Test: All advanced metrics computed together
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-ALL-ADV", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let metrics = vec![
        MetricId::JumpToDefault,
        MetricId::ExpectedLoss,
        MetricId::Theta,
    ];

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    assert!(result.get_measures().contains_key("jump_to_default"));
    assert!(result.get_measures().contains_key("expected_loss"));
    assert!(result.get_measures().contains_key("theta"));
}

#[test]
fn test_expected_loss_reasonable_magnitude() {
    // Test: Expected loss has reasonable magnitude
    // EL = Notional × PD × LGD
    // For 1.5% hazard over 5Y: PD ≈ 7%, LGD ≈ 60% → EL ≈ 4.2% of notional
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-EL", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ExpectedLoss],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let el = *result.get_measures().get("expected_loss").unwrap();

    in_range(el, 100_000.0, 1_000_000.0, "Expected loss magnitude");
}

#[test]
fn test_expected_loss_constituents_vs_single() {
    // Test: Expected loss consistency across modes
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
            &[MetricId::ExpectedLoss],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_const = idx_const
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::ExpectedLoss],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    let el_single = *result_single.get_measures().get("expected_loss").unwrap();
    let el_const = *result_const.get_measures().get("expected_loss").unwrap();

    // Expected loss should be identical (<0.1%) - both modes use the same
    // hazard rates, recovery, and integration methodology
    relative_eq(el_single, el_const, 0.001, "Expected loss cross-mode");
}

#[test]
fn test_advanced_metrics_finite() {
    // Test: All advanced metrics are finite
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-FINITE", start, end, 10_000_000.0);
    let ctx = standard_market_context(as_of);

    let metrics = vec![MetricId::JumpToDefault, MetricId::ExpectedLoss];

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    for (name, value) in result.get_measures() {
        assert!(
            value.is_finite(),
            "Advanced metric '{}' is not finite: {}",
            name,
            value
        );
    }
}

#[test]
fn test_default_payout_uses_the_constituent_count_of_the_series() {
    // The series has 97 names, not the 125 of its preset.
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let idx = standard_single_curve_index("CDX-HY-OFFSERIES", start, end, 10_000_000.0)
        .with_num_constituents(97);
    let ctx = standard_market_context(as_of);

    let result = idx
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::DefaultPayout],
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let payout = *result.get_measures().get("default_payout").unwrap();

    // 10,000,000 / 97 at 40% recovery.
    let expected_97 = 61_855.670_103_092_79;
    relative_eq(payout, expected_97, 1e-10, "payout of one of 97 names");
}

#[test]
fn test_default_of_one_name_is_independent_of_index_factor() {
    // Markit index mechanics: a trade of `Notional` (original-notional
    // quotation) on a series with factor f has current notional f·Notional
    // spread over f·N_orig surviving names, so each surviving name carries
    // its original notional Notional/N_orig, whatever the factor.
    let start = date!(2025 - 01 - 01);
    let end = date!(2030 - 01 - 01);
    let as_of = start;

    let measures_at_factor = |factor: f64| -> [f64; 2] {
        let mut idx = standard_single_curve_index("CDX-JTD-FACTOR", start, end, 10_000_000.0)
            .with_index_factor(factor);
        idx.settlement = Some(CdsIndexSettlement {
            as_of,
            events: vec![],
            earned: vec![],
        });
        let ctx = standard_market_context(as_of);
        let result = idx
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::DefaultPayout, MetricId::JumpToDefault],
                finstack_quant_valuations::instruments::PricingOptions::default(),
            )
            .unwrap();
        ["default_payout", "jump_to_default"].map(|key| result.get_measures()[key])
    };

    let [payout_seasoned, jump_seasoned] = measures_at_factor(0.92);
    let [payout_fresh, jump_fresh] = measures_at_factor(1.0);
    // 0.60 × 10,000,000 / 125.
    relative_eq(payout_seasoned, 48_000.0, 1e-10, "seasoned payout");
    relative_eq(payout_fresh, 48_000.0, 1e-10, "fresh payout");
    relative_eq(jump_seasoned, jump_fresh, 1e-10, "jump at either factor");
}
