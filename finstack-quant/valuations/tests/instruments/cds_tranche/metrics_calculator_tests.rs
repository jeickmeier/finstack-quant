//! Metric framework integration tests for CDS Tranche.
//!
//! Tests the integration between CDS Tranche instrument and the metric calculation framework.
//! Validates that all registered metrics can be calculated successfully via price_with_metrics().

use super::helpers::*;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;

// ==================== Individual Metric Calculation Tests ====================

#[test]
fn valuation_value_preserves_selected_pricer() {
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::pricer::{
        InstrumentType, ModelKey, PricerKey, PricerRegistry, PricingError,
    };
    use std::sync::Arc;

    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();
    let ordinary = tranche
        .price_with_metrics(&market, as_of, &[], PricingOptions::default())
        .expect("default contractual-coupon PV");

    // The same model key must fail in a registry that has no tranche pricer.
    let price = |registry| {
        tranche.price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default()
                .with_model(ModelKey::HazardRate)
                .with_registry(registry),
        )
    };
    let missing = price(Arc::new(PricerRegistry::new())).expect_err("missing selected pricer");
    assert!(
        matches!(
            &missing, PricingError::UnknownPricer { key, available_models }
                if *key == PricerKey::new(InstrumentType::CdsTranche, ModelKey::HazardRate)
                    && available_models.is_empty()
        ),
        "{missing:?}"
    );
    let selected =
        price(tranche.family().shared_pricers()).expect("selected contractual-coupon PV");

    // Independent 384-point Legendre integration of the 125-name Gaussian
    // binomial loss distribution at every civil close, daily ACT/360 opening accrual,
    // 25%/30% base correlations, log-linear discounting. Seller USD.
    for result in [&ordinary, &selected] {
        assert!((result.value.amount() + 496_944.541_920_44).abs() < 0.01);
        assert!(!result.get_measures().contains_key("model_upfront"));
    }
    assert_eq!(selected.value, ordinary.value);
}

#[test]
fn test_risky_pv01_metric_via_price_with_metrics() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &[MetricId::RiskyPv01],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok(), "Risky PV01 calculation should succeed");
    let valuation = result.unwrap();
    let spread_dv01 = *valuation
        .get_measures()
        .get("risky_pv01")
        .expect("risky_pv01 should be in measures");
    assert!(spread_dv01.is_finite(), "Risky PV01 should be finite");
    assert!(
        spread_dv01 > 0.0,
        "Risky PV01 is the nonnegative annuity coefficient"
    );
}

#[test]
fn test_correlation_delta_metric_via_price_with_metrics() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Correlation01],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(
        result.is_ok(),
        "Correlation delta calculation should succeed"
    );
    let valuation = result.unwrap();
    let corr_delta = *valuation
        .get_measures()
        .get("correlation01")
        .expect("correlation01 should be in measures");
    assert!(corr_delta.is_finite(), "Correlation delta should be finite");
}

#[ignore = "slow: covered by mise run rust-test --slow"]
#[test]
fn test_cs01_metric_via_price_with_metrics() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = replayable_market_context();
    let as_of = base_date();

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Cs01],
        crate::instruments::test_support::credit::pricing_options(),
    );

    // Assert
    assert!(
        result.is_ok(),
        "CS01 calculation should succeed: {:?}",
        result
    );
    let valuation = result.unwrap();
    let cs01 = *valuation
        .get_measures()
        .get("cs01")
        .expect("cs01 should be in measures");
    assert!(cs01.is_finite(), "CS01 should be finite");
}

#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn test_parallel_cs01_reconciles_with_bucketed_cs01() {
    let tranche = mezzanine_tranche();
    let market = replayable_market_context();
    let as_of = base_date();

    let result = tranche
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Cs01, MetricId::BucketedCs01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    let parallel = *result.get_measures().get("cs01").unwrap();
    let bucket_total = *result.get_measures().get("bucketed_cs01").unwrap();
    // Independent Brent bootstrap of four par quotes for each parallel
    // and single +/-1 bp shock, six-point daily Legendre integration
    // of default legs, ACT/360 hazards and Federal Reserve calendar.
    // Daily binomial claims use 384-point Legendre checked at 256.
    // USD/bp to a cent for solver residuals.
    assert!((parallel + 32_985.029_073_49).abs() < 0.01);
    assert!((bucket_total + 32_984.981_361_47).abs() < 0.01);
    assert_eq!(result.metric_series(&MetricId::BucketedCs01).len(), 4);
    for (label, expected) in [
        ("1y", -91.151_805_22),
        ("37m", -1_259.080_900_52),
        ("61m", -31_600.405_243_44),
        ("122m", -34.343_412_29),
    ] {
        let key = format!("bucketed_cs01::CDX.NA.IG.42::{label}");
        assert!(
            (result.get_measures()[key.as_str()] - expected).abs() < 0.01,
            "{key}"
        );
    }

    let parallel_tol = 1e-4_f64.max(5e-2 * parallel.abs());
    assert!(
        (bucket_total - parallel).abs() <= parallel_tol,
        "Tranche parallel CS01 should reconcile with bucketed CS01 under par-spread rebootstrap: bucketed={bucket_total}, parallel={parallel}, diff={}, tol={parallel_tol}",
        (bucket_total - parallel).abs()
    );
}

#[test]
fn test_par_spread_metric_via_price_with_metrics() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &[MetricId::ParSpread],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok(), "Par spread calculation should succeed");
    let valuation = result.unwrap();
    let par_spread = *valuation
        .get_measures()
        .get("par_spread")
        .expect("par_spread should be in measures");
    assert_finite_non_negative(par_spread, "Par spread");
}

#[test]
fn test_expected_loss_metric_via_price_with_metrics() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &[MetricId::ExpectedLoss],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok(), "Expected loss calculation should succeed");
    let valuation = result.unwrap();
    let el = *valuation
        .get_measures()
        .get("expected_loss")
        .expect("expected_loss should be in measures");
    assert_finite_non_negative(el, "Expected loss");
}

#[test]
fn test_jump_to_default_metric_via_price_with_metrics() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &[MetricId::JumpToDefault],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok(), "Jump-to-default calculation should succeed");
    let valuation = result.unwrap();
    let jtd = *valuation
        .get_measures()
        .get("jump_to_default")
        .expect("jump_to_default should be in measures");
    // The 3-7% protection seller loses subordination on a default.
    assert!(jtd < 0.0, "Jump-to-default: {jtd}");
}

#[test]
fn test_dv01_metric_via_price_with_metrics() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Dv01],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok(), "DV01 calculation should succeed");
    let valuation = result.unwrap();
    let dv01 = *valuation
        .get_measures()
        .get("dv01")
        .expect("dv01 should be in measures");
    // DV01 = PV(rate+1bp) - PV(base); sign depends on instrument structure
    assert!(dv01.is_finite(), "DV01 should be finite");
}

#[test]
fn test_dv01_rebootstraps_calibrated_index_hazard_from_unchanged_spreads() {
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
        Dv01CalculatorConfig, UnifiedDv01Calculator,
    };
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;

    let tranche = mezzanine_tranche();
    let market = replayable_market_context();
    let as_of = base_date();
    let result = tranche
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("DV01 with replay");
    let dv01 = result.metric(MetricId::Dv01).expect("tranche rate risk");
    assert!(dv01.abs() > 1e-6, "fixture must carry rate risk");

    // Keep every hazard node and remove only the calibration recipe.
    // This makes a direct discount shock valid for the identical opening PV.
    let curve = market.get_hazard("CDX.NA.IG.42").expect("index hazard");
    assert!(curve.hazard_calibration().is_some());
    let unquoted = curve
        .to_builder_with_id(curve.id().clone())
        .hazard_calibration_opt(None)
        .build()
        .expect("hazard without quotes");
    let frozen_market = market.clone().insert(unquoted).expect("rebind index");
    let frozen = tranche
        .price_with_metrics(&frozen_market, as_of, &[MetricId::Dv01], Default::default())
        .expect("frozen hazard");
    assert_eq!(frozen.value, result.value);
    let frozen = frozen.metric(MetricId::Dv01).expect("frozen DV01");
    let mut context = MetricContext::new(
        Arc::new(tranche),
        Arc::new(market),
        as_of,
        result.value,
        MetricContext::default_config(),
    );
    let direct = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_discount_only())
        .calculate(&mut context)
        .expect("pure discount risk");
    assert!((direct - frozen).abs() <= 1e-6 * direct.abs());
    assert!(
        (dv01 - frozen).abs() > 1e-6 * dv01.abs(),
        "rate-driven hazard replay must be distinguishable from pure discount risk"
    );
}

#[test]
fn test_theta_metric_via_price_with_metrics() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Theta],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(
        result.is_ok(),
        "Theta calculation should succeed: {result:?}"
    );
    let valuation = result.unwrap();
    let theta = *valuation
        .get_measures()
        .get("theta")
        .expect("theta should be in measures");
    assert!(theta.is_finite(), "Theta should be finite");
}

#[test]
fn test_bucketed_dv01_metric_via_price_with_metrics() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &[MetricId::BucketedDv01],
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok(), "Bucketed DV01 calculation should succeed");
    let valuation = result.unwrap();
    let bucketed_dv01 = *valuation
        .get_measures()
        .get("bucketed_dv01")
        .expect("bucketed_dv01 should be in measures");
    assert!(bucketed_dv01.is_finite(), "Bucketed DV01 should be finite");
}

// ==================== Multiple Metrics Calculation Tests ====================

#[ignore = "slow: covered by mise run rust-test --slow"]
#[test]
fn test_calculate_multiple_metrics_simultaneously() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = replayable_market_context();
    let as_of = base_date();

    let metrics = vec![
        MetricId::Cs01,
        MetricId::ParSpread,
        MetricId::ExpectedLoss,
        MetricId::JumpToDefault,
    ];

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &metrics,
        crate::instruments::test_support::credit::pricing_options(),
    );

    // Assert
    assert!(
        result.is_ok(),
        "Multiple metrics calculation should succeed: {:?}",
        result
    );
    let valuation = result.unwrap();

    assert!(valuation.value.amount().is_finite(), "PV should be finite");
    assert!(
        valuation.get_measures().len() >= metrics.len(),
        "Should have at least all requested metrics (got {}, expected >= {})",
        valuation.get_measures().len(),
        metrics.len()
    );

    assert!(valuation.get_measures().get("cs01").is_some());
    assert!(valuation.get_measures().get("par_spread").is_some());
    assert!(valuation.get_measures().get("expected_loss").is_some());
    assert!(valuation.get_measures().get("jump_to_default").is_some());
}

#[ignore = "slow: covered by mise run rust-test --slow"]
#[test]
fn test_all_standard_metrics_calculable() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = replayable_market_context();
    let as_of = base_date();

    let all_metrics = vec![
        MetricId::RiskyPv01,
        MetricId::Correlation01,
        MetricId::Cs01,
        MetricId::ParSpread,
        MetricId::ExpectedLoss,
        MetricId::JumpToDefault,
        MetricId::Dv01,
        MetricId::Theta,
    ];

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &all_metrics,
        crate::instruments::test_support::credit::pricing_options(),
    );

    // Assert
    assert!(
        result.is_ok(),
        "All metrics calculation should succeed: {:?}",
        result
    );
    let valuation = result.unwrap();

    for metric in all_metrics {
        let key = metric.as_str();
        let metric_value = valuation.get_measures().get(key).unwrap_or_else(|| {
            panic!(
                "requested metric {key} missing: {:?}",
                valuation.get_measures()
            )
        });
        assert!(
            metric_value.is_finite(),
            "metric {key} should be finite, got {metric_value}"
        );
    }
}

// ==================== Edge Case: Missing Market Data ====================

#[test]
fn test_metrics_with_missing_credit_index() {
    // Arrange
    let tranche = mezzanine_tranche();

    // Create market without credit index
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(standard_discount_curve())
        .expect("insert market curve");

    let as_of = base_date();

    // Missing credit index data must not be reported as zero-valued metrics.
    let requested = vec![
        MetricId::RiskyPv01,
        MetricId::ExpectedLoss,
        MetricId::JumpToDefault,
    ];

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &requested,
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    let tranche_id = tranche.id.to_string();
    let assert_identities = |message: &str| {
        assert!(
            message.contains("CDX.NA.IG.42"),
            "missing index identity: {message}"
        );
        assert!(
            message.contains(&tranche_id),
            "missing tranche identity: {message}"
        );
    };
    let err = result.expect_err("missing credit index must reject metric pricing");
    assert_eq!(err.kind(), finstack_quant_core::ErrorKind::NotFound);
    assert_identities(&err.to_string());

    // Base pricing can fail before any calculator runs. Supply the base PV
    // from the complete market and exercise each calculator independently.
    use finstack_quant_valuations::metrics::MetricContext;
    use finstack_quant_valuations::pricer::STANDARD;
    use std::sync::Arc;

    let pv = tranche.value(&replayable_market_context(), as_of).unwrap();
    let mut ctx = MetricContext::new(
        Arc::new(tranche),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    for metric in requested {
        let error = STANDARD
            .metrics()
            .compute(std::slice::from_ref(&metric), &mut ctx)
            .expect_err("a missing index must fail even without repricing");
        let finstack_quant_core::Error::MetricCalculationFailed { metric_id, cause } = error else {
            panic!("unexpected error for {metric}: {error}");
        };
        assert_eq!(metric_id, metric.as_str());
        assert_eq!(cause.kind(), finstack_quant_core::ErrorKind::NotFound);
        assert_identities(&cause.to_string());
    }
}

// ==================== Metric Calculation Order Independence ====================

#[ignore = "slow: covered by mise run rust-test --slow"]
#[test]
fn test_metrics_order_independence() {
    // Arrange
    let tranche = mezzanine_tranche();
    let market = replayable_market_context();
    let as_of = base_date();

    let metrics_order_1 = vec![MetricId::Cs01, MetricId::ParSpread, MetricId::ExpectedLoss];
    let metrics_order_2 = vec![MetricId::ExpectedLoss, MetricId::Cs01, MetricId::ParSpread];

    // Act
    let result_1 = tranche
        .price_with_metrics(
            &market,
            as_of,
            &metrics_order_1,
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();
    let result_2 = tranche
        .price_with_metrics(
            &market,
            as_of,
            &metrics_order_2,
            crate::instruments::test_support::credit::pricing_options(),
        )
        .unwrap();

    // Assert: Results should be consistent regardless of order
    let cs01_1 = *result_1.get_measures().get("cs01").unwrap();
    let cs01_2 = *result_2.get_measures().get("cs01").unwrap();
    relative_eq(cs01_1, cs01_2, 1e-6, "CS01 should be order-independent");

    let par_1 = *result_1.get_measures().get("par_spread").unwrap();
    let par_2 = *result_2.get_measures().get("par_spread").unwrap();
    relative_eq(par_1, par_2, 1e-6, "Par spread should be order-independent");

    let el_1 = *result_1.get_measures().get("expected_loss").unwrap();
    let el_2 = *result_2.get_measures().get("expected_loss").unwrap();
    relative_eq(
        el_1,
        el_2,
        1e-6,
        "Expected loss should be order-independent",
    );
}

// ==================== Instrument Trait Integration ====================

#[ignore = "slow: covered by mise run rust-test --slow"]
#[test]
fn test_price_with_metrics_returns_pv_and_metrics() {
    // Arrange
    let tranche: Box<dyn Instrument> = Box::new(mezzanine_tranche());
    let market = replayable_market_context();
    let as_of = base_date();

    let metrics = vec![MetricId::Cs01, MetricId::ParSpread];

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &metrics,
        crate::instruments::test_support::credit::pricing_options(),
    );

    // Assert
    assert!(
        result.is_ok(),
        "price_with_metrics should succeed: {:?}",
        result
    );
    let valuation = result.unwrap();

    assert!(valuation.value.amount().is_finite(), "PV should be finite");
    assert!(
        valuation.get_measures().len() >= metrics.len(),
        "Should have at least all requested metrics (got {}, expected >= {})",
        valuation.get_measures().len(),
        metrics.len()
    );
}

#[test]
fn test_equity_tranche_metrics() {
    // Arrange
    let tranche = equity_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    let metrics = vec![MetricId::ParSpread, MetricId::ExpectedLoss];

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &metrics,
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok());
    let valuation = result.unwrap();

    let par_spread = *valuation.get_measures().get("par_spread").unwrap();
    let expected_loss = *valuation.get_measures().get("expected_loss").unwrap();

    assert_finite_non_negative(par_spread, "Equity par spread");
    assert_finite_non_negative(expected_loss, "Equity expected loss");
}

#[test]
fn test_senior_tranche_metrics() {
    // Arrange
    let tranche = senior_tranche();
    let market = standard_market_context();
    let as_of = base_date();

    let metrics = vec![MetricId::ParSpread, MetricId::ExpectedLoss];

    // Act
    let result = tranche.price_with_metrics(
        &market,
        as_of,
        &metrics,
        finstack_quant_valuations::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok());
    let valuation = result.unwrap();

    let par_spread = *valuation.get_measures().get("par_spread").unwrap();
    let expected_loss = *valuation.get_measures().get("expected_loss").unwrap();

    assert_finite_non_negative(par_spread, "Senior par spread");
    assert_finite_non_negative(expected_loss, "Senior expected loss");
}

// ==================== Metrics Scaling Tests ====================

#[test]
fn test_metrics_scale_with_notional() {
    // Arrange
    let market = standard_market_context();
    let as_of = base_date();

    // One default of 125 names is a 0.48% loss: it reaches the 0-3% equity
    // tranche and not the 3-7% one.
    let mut tranche_10mm = equity_tranche();
    tranche_10mm.notional = finstack_quant_core::money::Money::new(
        10_000_000.0,
        finstack_quant_core::currency::Currency::USD,
    )
    .expect("valid money fixture");

    let mut tranche_20mm = equity_tranche();
    tranche_20mm.notional = finstack_quant_core::money::Money::new(
        20_000_000.0,
        finstack_quant_core::currency::Currency::USD,
    )
    .expect("valid money fixture");

    let metrics = vec![MetricId::ExpectedLoss, MetricId::DefaultPayout];

    // Act
    let result_10 = tranche_10mm
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();
    let result_20 = tranche_20mm
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert: Dollar metrics should scale with notional
    let el_10 = *result_10.get_measures().get("expected_loss").unwrap();
    let el_20 = *result_20.get_measures().get("expected_loss").unwrap();
    // Independent 125-name conditional binomial, 256-point Gauss-Legendre integration.
    approx_eq(el_10, 6_987_417.174_82, 0.01, "USD 10m el");
    approx_eq(el_20, 13_974_834.349_639, 0.01, "USD 20m el");

    let payout_10 = *result_10.get_measures().get("default_payout").unwrap();
    let payout_20 = *result_20.get_measures().get("default_payout").unwrap();
    // Single 48 bp pool loss in the 0-3% equity tranche, paid by the seller.
    approx_eq(payout_10, -1_600_000.0, 1e-8, "USD 10m payout");
    approx_eq(payout_20, -3_200_000.0, 1e-8, "USD 20m payout");
}

/// `Recovery01` (PV sensitivity to a +1% recovery-rate bump) is registered for
/// CDS tranches but was previously unexercised. The bump is *spread-preserving*:
/// the hazard curve is recalibrated to hold par spreads (higher recovery ⇒
/// higher implied hazard, since spread ≈ hazard·(1−R)), so the net tranche
/// sensitivity is non-trivial — we assert it is finite and materially non-zero
/// for a default-exposed mezzanine tranche.
#[test]
fn test_recovery01_metric_via_price_with_metrics() {
    let tranche = mezzanine_tranche();
    let market = replayable_market_context();
    let as_of = base_date();

    let result = tranche
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect("Recovery01 calculation should succeed");

    let error = tranche
        .price_with_metrics(
            &standard_market_context(),
            as_of,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .expect_err("a hand-built index curve has no quotes to hold");
    assert!(error.to_string().contains("calibration recipe"), "{error}");

    let recovery01 = *result
        .get_measures()
        .get("recovery01")
        .expect("recovery01 should be in measures");

    assert!(
        recovery01.is_finite(),
        "Recovery01 should be finite, got {recovery01}"
    );
    assert!(
        recovery01.abs() > 1.0,
        "Recovery01 should be materially non-zero for a default-exposed tranche, got {recovery01}"
    );
}

mod production_credit_audit {
    use super::*;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn dispersed_market() -> MarketContext {
        let mut market = replayable_market_context();
        let original = market.get_credit_index("CDX.NA.IG.42").expect("index");
        let mut issuers = BTreeMap::new();
        for (id, spread) in [("ISSUER-A", 150.0), ("ISSUER-B", 500.0)] {
            let hazard = Arc::new(
                crate::instruments::test_support::credit::calibrated_hazard_curve_with_pillars(
                    &market,
                    base_date(),
                    id,
                    id,
                    "USD-OIS",
                    &[(5 * 365, spread)],
                )
                .expect("issuer calibration"),
            );
            market = market
                .insert(Arc::clone(&hazard))
                .expect("insert market curve");
            issuers.insert(id.to_owned(), hazard);
        }
        let correlation = BaseCorrelationCurve::builder("FLAT-BC")
            .knots([(3.0, 0.3), (100.0, 0.3)])
            .build()
            .expect("correlation");
        let index = gaussian_index(STANDARD_MATURITY)
            .index_credit_curve(Arc::clone(original.index_credit_curve()))
            .base_correlation_curve(Arc::new(correlation))
            .equal_weighted(issuers, 0.4)
            .build()
            .expect("index");
        market
            .insert(Arc::clone(index.base_correlation_curve()))
            .expect("insert market curve")
            .insert_credit_index("CDX.NA.IG.42", index)
            .expect("dispersed credit index dependencies should exist")
    }

    #[test]
    fn tranche_cs01_rebootstraps_consumed_issuer_quotes() {
        let mut tranche = mezzanine_tranche();
        tranche.attach_pct = 0.0;
        tranche.detach_pct = 100.0;
        let market = dispersed_market();
        let result = tranche
            .price_with_metrics(
                &market,
                base_date(),
                &[MetricId::Cs01, MetricId::BucketedCs01],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .expect("metrics");
        // Regression pin (1 bp central spread shock with recalibrated 5Y ISDA NA issuer hazard curves):
        // total = -4_268.465_485, ISSUER-A = -2_415.244_063, ISSUER-B = -1_853.221_422.
        let cs01 = *result.get_measures().get("cs01").expect("CS01");
        assert!(
            (cs01 - (-4_268.465_485)).abs() < 1.0,
            "total dispersed CS01 mismatch: {cs01}"
        );
        let bucketed = result.get_measures()["bucketed_cs01"];
        assert!((bucketed - cs01).abs() < 1e-4 * cs01.abs());
        // Each issuer has exactly one par quote. Its bucket and parallel
        // routes must publish the same risk on that issuer's own key.
        let buckets = result.metric_series(&MetricId::BucketedCs01);
        // With daily loss increments the named pool has exactly two
        // active quote sources. The stored index no longer supplies timing.
        assert_eq!(buckets.len(), 2);
        assert!(buckets.iter().all(|(key, _)| key[0] != "CDX.NA.IG.42"));
        assert!(!result.get_measures().contains_key("cs01::CDX.NA.IG.42"));
        for (id, expected_component) in [("ISSUER-A", -2_415.244_063), ("ISSUER-B", -1_853.221_422)]
        {
            let component = result
                .metric(MetricId::composite(&MetricId::Cs01, &[id]))
                .expect("issuer CS01");
            assert!(
                (component - expected_component).abs() < 1.0,
                "{id} CS01 mismatch: {component} vs {expected_component}"
            );
            let prefix = format!("bucketed_cs01::{id}::");
            let &bucket = result
                .get_measures()
                .iter()
                .find(|(key, _)| key.as_str().starts_with(&prefix))
                .map(|(_, value)| value)
                .expect("issuer quote bucket");
            assert!((component - bucket).abs() < 1e-4 * component.abs());
        }
    }

    /// Each tuple names an issuer and specifies its par spread in basis
    /// points and its recovery as a fraction of principal.
    fn issuer_recovery_market(issuers_and_quotes: [(&str, f64, f64); 2]) -> MarketContext {
        use crate::instruments::test_support::credit::{
            CalibratedHazardSpec, calibrated_hazard_curve_from_spec,
        };
        let mut market = replayable_market_context();
        let original = market.get_credit_index("CDX.NA.IG.42").expect("index");
        let mut issuers = BTreeMap::new();
        let mut recoveries = BTreeMap::new();
        for (id, spread, recovery) in issuers_and_quotes {
            let hazard = Arc::new(
                calibrated_hazard_curve_from_spec(CalibratedHazardSpec {
                    source_market: &market,
                    base_date: base_date(),
                    curve_id: id,
                    entity: id,
                    discount_curve_id: "USD-OIS",
                    pillars: &[(base_date() + time::Duration::days(5 * 365), spread)],
                    recovery_rate: recovery,
                    cds_valuation_convention: None,
                    quote_doc_clause:
                        finstack_quant_valuations::market::conventions::ids::CdsDocClause::IsdaNa,
                    doc_clause: None,
                })
                .expect("issuer calibration"),
            );
            market = market
                .insert(Arc::clone(&hazard))
                .expect("insert market curve");
            issuers.insert(id.to_owned(), hazard);
            recoveries.insert(id.to_owned(), recovery);
        }
        let correlation = BaseCorrelationCurve::builder("FLAT-BC")
            .knots([(3.0, 0.3), (100.0, 0.3)])
            .build()
            .expect("correlation");
        // The inactive index curve has no quotes. Both CS01 and Recovery01
        // must replay only the active member sources.
        let index_curve = finstack_quant_core::market_data::term_structures::HazardCurve::builder(
            original.index_credit_curve().id().as_str(),
        )
        .base_date(base_date())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(5.0, 0.02)])
        .build()
        .expect("index curve");
        let index = gaussian_index(STANDARD_MATURITY)
            .index_credit_curve(Arc::new(index_curve))
            .base_correlation_curve(Arc::new(correlation))
            .named(issuers.into_iter().map(|(id, curve)| {
                let recovery_rate = recoveries[&id];
                (
                    id,
                    finstack_quant_core::market_data::term_structures::CreditMember {
                        curve,
                        weight: 0.5,
                        recovery_rate,
                    },
                )
            }))
            .build()
            .expect("index");
        market
            .insert(Arc::clone(index.index_credit_curve()))
            .expect("insert market curve")
            .insert(Arc::clone(index.base_correlation_curve()))
            .expect("insert market curve")
            .insert_credit_index("CDX.NA.IG.42", index)
            .expect("dispersed credit index dependencies should exist")
    }

    #[test]
    fn tranche_recovery01_moves_each_issuer_recovery_and_recalibrates_its_curve() {
        let tranche = mezzanine_tranche();
        let risk = |inputs| {
            tranche
                .price_with_metrics(
                    &issuer_recovery_market(inputs),
                    base_date(),
                    &[MetricId::Recovery01],
                    crate::instruments::test_support::credit::pricing_options(),
                )
                .expect("recovery01 on constituent curves")
        };

        // Equal notionals make a simultaneous exchange of spread and
        // recovery a pure relabeling. The individual risks must follow
        // their quoted economics and the aggregate must be invariant.
        // Regression pin (central +/-0.01 recovery bump with quote-preserving hazard recalibration):
        // total = -39_813.781_779, ISSUER-A = -11_383.662_298, ISSUER-B = -28_431.841_429.
        let result = risk([("ISSUER-A", 150.0, 0.4), ("ISSUER-B", 500.0, 0.25)]);
        let swapped = risk([("ISSUER-A", 500.0, 0.25), ("ISSUER-B", 150.0, 0.4)]);
        let get = |key: &str| {
            *result
                .get_measures()
                .get(key)
                .unwrap_or_else(|| panic!("{key}"))
        };
        let total = get("recovery01");
        assert!(
            (total - (-39_813.781_779)).abs() < 10.0,
            "total Recovery01 mismatch: {total}"
        );
        assert!((total - swapped.get_measures()["recovery01"]).abs() < 1e-6 * total.abs());
        assert!((get("recovery01::ISSUER-A") - get("recovery01::ISSUER-B")).abs() > 1e-6);
        for (key, other, expected_part) in [
            (
                "recovery01::ISSUER-A",
                "recovery01::ISSUER-B",
                -11_383.662_298,
            ),
            (
                "recovery01::ISSUER-B",
                "recovery01::ISSUER-A",
                -28_431.841_429,
            ),
        ] {
            let part = get(key);
            assert!(
                (part - expected_part).abs() < 10.0,
                "{key} mismatch: {part} vs {expected_part}"
            );
            assert!((part - swapped.get_measures()[other]).abs() < 1e-6 * part.abs().max(1e-9));
        }
        // Independently recalibrated 5Y ISDA NA hazards, daily opening
        // ACT/360 coupons and a 384-point Gaussian factor integration of
        // the two-name first-loss event at 30% correlation. The joint
        // recovery shock includes cross effects absent from single shocks.
        approx_eq(total, -39_812.276_050_946_79, 10.0, "joint recovery");
        approx_eq(
            get("recovery01::ISSUER-A"),
            -11_383.469_004_457_584,
            10.0,
            "A recovery",
        );
        approx_eq(
            get("recovery01::ISSUER-B"),
            -28_430.528_570_339_2,
            10.0,
            "B recovery",
        );
    }

    #[test]
    fn active_issuer_cs01_does_not_require_index_quotes() {
        let mut tranche = mezzanine_tranche();
        tranche.attach_pct = 0.0;
        tranche.detach_pct = 100.0;
        let market = issuer_recovery_market([("ISSUER-A", 150.0, 0.4), ("ISSUER-B", 500.0, 0.4)]);
        let result = tranche
            .price_with_metrics(
                &market,
                base_date(),
                &[MetricId::Cs01, MetricId::BucketedCs01],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .expect("named risk without index replay");
        // Independent 5Y par roots at +/-1 bp with daily six-point
        // Gauss-Legendre CDS integration and T+3 rebate. A full-capital
        // tranche has marginal-only daily loss and opening premium.
        let measures = result.get_measures();
        approx_eq(
            measures["cs01"],
            -4_267.985_759_944_539,
            1.0,
            "joint issuer CS01",
        );
        approx_eq(
            measures["cs01::ISSUER-A"],
            -2_414.894_025_867_339,
            1.0,
            "A CS01",
        );
        approx_eq(
            measures["cs01::ISSUER-B"],
            -1_853.091_734_077_548_6,
            1.0,
            "B CS01",
        );
        assert_eq!(result.metric_series(&MetricId::BucketedCs01).len(), 2);
        assert!(!measures.contains_key("cs01::CDX.NA.IG.42"));
    }

    fn two_name_market(hazard: f64, rho: f64) -> MarketContext {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
        let discount = DiscountCurve::flat("USD-OIS", base_date(), 0.0, DayCount::Act365F)
            .expect("zero rates");
        let curve = Arc::new(
            HazardCurve::builder("CDX.NA.IG.42")
                .base_date(base_date())
                .recovery_rate(0.4)
                .knots([(1.0, hazard)])
                .day_count(DayCount::Act365F)
                .build()
                .expect("flat hazard"),
        );
        let correlation = Arc::new(
            BaseCorrelationCurve::builder("FLAT-BC")
                .knots([(25.0, rho), (100.0, rho)])
                .build()
                .expect("flat base correlation"),
        );
        let index = gaussian_index(time::macros::date!(2026 - 01 - 01))
            .homogeneous(2, 0.4)
            .index_credit_curve(Arc::clone(&curve))
            .base_correlation_curve(Arc::clone(&correlation))
            .build()
            .expect("two-name index");
        MarketContext::new()
            .insert(discount)
            .expect("discount")
            .insert(curve)
            .expect("hazard")
            .insert(correlation)
            .expect("base correlation")
            .insert_credit_index("CDX.NA.IG.42", index)
            .expect("index")
    }

    #[test]
    fn direct_correlation_risk_uses_full_one_sided_steps_at_both_bounds() {
        let mut tranche = mezzanine_tranche();
        tranche.attach_pct = 0.0;
        tranche.detach_pct = 25.0;
        tranche.maturity = time::macros::date!(2026 - 01 - 01);
        tranche.coupon_bp = 0.0;
        // Two equal 50% marginal default probabilities. A single default wipes
        // the layer. Gaussian joint survival is 1/4 + asin(rho)/(2*pi).
        // USD 10m seller, one percentage point up at zero or down at one,
        // 2 x USD 0.10 allowance for the normalized 1e-8 endpoint controls.
        for (rho, expected) in [(0.0, 15_915.759_579_365_355), (1.0, 225_267.068_222_060_62)] {
            let market = two_name_market(std::f64::consts::LN_2, rho);
            let result = tranche
                .price_with_metrics(
                    &market,
                    base_date(),
                    &[MetricId::Correlation01, MetricId::BucketedCorrelation01],
                    finstack_quant_valuations::instruments::PricingOptions::default(),
                )
                .expect("admissible one-sided shocks");
            let measures = result.get_measures();
            for key in [
                "correlation01",
                "bucketed_correlation01",
                "bucketed_correlation01::FLAT-BC::25",
            ] {
                approx_eq(measures[key], expected, 0.2, key);
            }
            assert_eq!(measures["bucketed_correlation01::FLAT-BC::100"], 0.0);
            // Numerical allowances are diagnostics and have their own
            // namespace. The inactive knot cannot determine a direction.
            assert!(measures["tranche_allowance::lower::correlation01"] > 0.0);
            assert!(measures["tranche_allowance::upper::correlation01"] > 0.0);
            assert_eq!(
                measures["tranche_allowance::unresolved::correlation01"],
                0.0
            );
            let inactive = MetricId::composite(
                &MetricId::custom("tranche_allowance"),
                &["unresolved", "bucketed_correlation01::FLAT-BC::100"],
            );
            assert_eq!(result.metric(inactive), Some(1.0));
            assert_eq!(
                result.metric_series(&MetricId::BucketedCorrelation01).len(),
                2
            );
        }
    }

    #[test]
    fn risky_pv01_and_par_observe_the_elected_basis() {
        use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::TrancheQuoteBasis;
        let mut tranche = mezzanine_tranche();
        tranche.maturity = time::macros::date!(2026 - 01 - 01);
        let market = two_name_market(0.0, 0.3);
        // At zero rates and no defaults, 378 ACT/360 days in dirty
        // premium include 13 elapsed days through valuation close.
        for (basis, expected) in [
            (TrancheQuoteBasis::Dirty, 1_050.0),
            (
                TrancheQuoteBasis::Clean {
                    settlement: base_date(),
                },
                1_013.888_888_888_888_9,
            ),
        ] {
            tranche.settlement.quote = basis;
            let result = tranche
                .price_with_metrics(
                    &market,
                    base_date(),
                    &[MetricId::RiskyPv01, MetricId::ParSpread],
                    finstack_quant_valuations::instruments::PricingOptions::default(),
                )
                .expect("residual quote");
            approx_eq(
                result.get_measures()["risky_pv01"],
                expected,
                1e-9,
                "premium per bp",
            );
            assert_eq!(result.get_measures()["par_spread"], 0.0);
            assert_eq!(
                result.get_measures()["tranche_allowance::lower::par_spread"],
                0.0
            );
            assert!(result.get_measures()["tranche_allowance::upper::par_spread"] > 0.0);
            assert_eq!(
                result.get_measures()["tranche_allowance::unresolved::risky_pv01"],
                0.0
            );
        }
    }

    #[test]
    fn recovery_replay_rejects_an_inconsistent_cash_recovery() {
        let market = issuer_recovery_market([("ISSUER-A", 150.0, 0.4), ("ISSUER-B", 500.0, 0.25)]);
        let index = market.get_credit_index("CDX.NA.IG.42").expect("named pool");
        let mut members = index.members().expect("members").clone();
        members.get_mut("ISSUER-B").expect("issuer B").recovery_rate = 0.26;
        let mismatched = gaussian_index(STANDARD_MATURITY)
            .index_credit_curve(Arc::clone(index.index_credit_curve()))
            .base_correlation_curve(Arc::clone(index.base_correlation_curve()))
            .named(members)
            .build()
            .expect("contractual recovery");
        let market = market
            .insert_credit_index("CDX.NA.IG.42", mismatched)
            .expect("index");
        let error = mezzanine_tranche()
            .price_with_metrics(
                &market,
                base_date(),
                &[MetricId::Recovery01],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .expect_err("a quote-preserving recovery experiment requires matched base recoveries");
        assert!(error.to_string().contains("bootstrap recovery"), "{error}");
    }

    #[test]
    fn tranche_recovery01_needs_quotes_on_every_issuer_curve() {
        let mut market =
            issuer_recovery_market([("ISSUER-A", 150.0, 0.4), ("ISSUER-B", 500.0, 0.25)]);
        let quoted = market.get_hazard("ISSUER-B").expect("issuer curve");
        let hand_built =
            finstack_quant_core::market_data::term_structures::HazardCurve::builder("ISSUER-B")
                .base_date(base_date())
                .day_count(quoted.day_count())
                .recovery_rate(0.25)
                .knots([(5.0, 0.07)])
                .build()
                .expect("hand-built issuer curve");
        market = market.insert(hand_built).expect("replace issuer curve");
        let error = mezzanine_tranche()
            .price_with_metrics(
                &market,
                base_date(),
                &[MetricId::Recovery01],
                crate::instruments::test_support::credit::pricing_options(),
            )
            .expect_err("an issuer curve with no quotes cannot hold them");
        assert!(error.to_string().contains("calibration recipe"), "{error}");
    }
}

#[test]
fn rate_buckets_reconcile_with_hazard_replay() {
    let as_of = base_date();
    let instrument = mezzanine_tranche();
    let market = replayable_market_context();
    crate::instruments::test_support::credit::assert_rate_bucket_reconciliation(
        &instrument,
        &market,
        as_of,
    );
}
