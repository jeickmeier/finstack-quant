//! Tests for rounding policy stamping and display in attribution.

use crate::attribution_support::{eur_forward, forward_market};
use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, PnlAttribution, attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use time::macros::date;

#[test]
fn parallel_stamps_configured_rounding_context() {
    let as_of_t0 = date!(2025 - 01 - 01);
    let as_of_t1 = date!(2025 - 01 - 02);

    let instrument = eur_forward();
    let market_t0 = forward_market(as_of_t0, 1.10);
    let market_t1 = forward_market(as_of_t1, 1.15);

    let mut config = FinstackConfig::default();
    config = config
        .with_output_scale(Currency::USD, 4)
        .expect("valid decimal scale");
    config = config
        .with_rounding_mode(Some(finstack_quant_core::config::RoundingMode::Bankers))
        .unwrap()
        .with_ingest_scale(Currency::USD, 4)
        .expect("valid decimal scale");

    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Parallel,
            ..AttributionRequest::new(
                &instrument,
                &market_t0,
                &market_t1,
                as_of_t0,
                as_of_t1,
                &config,
            )
        },
    )
    .expect("Attribution should succeed");

    assert!((attribution.total_pnl.amount() - 50_000.0).abs() < 1e-6);
    let rounding = attribution.meta.rounding;
    assert_eq!(
        rounding.get_output_scale(Currency::USD),
        4,
        "Output scale for USD should reflect configured rounding"
    );
    assert_eq!(
        serde_json::to_value(&rounding).expect("rounding serializes")["ingest_scale_by_currency"]["USD"],
        serde_json::json!(4),
        "Ingest scale for USD should reflect configured rounding"
    );
}

#[test]
fn explain_includes_nonzero_components() {
    // Build attribution with explicit rounding context and ensure explain() runs without
    // falling back to default rounding.
    let as_of_t0 = date!(2025 - 01 - 01);
    let as_of_t1 = date!(2025 - 01 - 02);
    let rounding = finstack_quant_core::config::RoundingContext::from(&FinstackConfig::default());

    let mut attr = PnlAttribution::new(
        Money::new(1000.0, Currency::USD).expect("valid money fixture"),
        "EXPLAIN",
        as_of_t0,
        as_of_t1,
        AttributionMethod::Parallel,
    );
    attr.meta.rounding = rounding;

    // Set non-zero components to exercise formatting paths
    attr.carry = Money::new(10.0, Currency::USD).expect("valid money fixture");
    attr.fx_translation_pnl = Money::from((7_i64, Currency::USD));
    attr.fx_pnl = Money::new(5.0, Currency::USD).expect("valid money fixture");
    attr.compute_residual()
        .expect("Residual computation should succeed");

    let explanation = attr.explain(false);
    assert!(explanation.contains("FX Translation"));
    assert!(
        explanation.contains("Total P&L"),
        "Explain output should be produced using the stamped rounding context"
    );
}

/// Attribution retains request settings separately from producer metadata.
#[test]
fn all_methods_stamp_configured_rounding_context() {
    use finstack_quant_attribution::{
        TaylorAttributionConfig, attribute_pnl_metrics_based, default_waterfall_order,
    };
    use finstack_quant_valuations::instruments::PricingOptions;

    let as_of_t0 = date!(2025 - 01 - 01);
    let as_of_t1 = date!(2025 - 01 - 02);
    let instrument = eur_forward();
    let opening = forward_market(as_of_t0, 1.10);
    let closing = forward_market(as_of_t1, 1.15);

    let mut config = FinstackConfig::default();
    config = config
        .with_output_scale(Currency::USD, 4)
        .expect("valid decimal scale");
    config = config
        .with_rounding_mode(Some(finstack_quant_core::config::RoundingMode::Bankers))
        .unwrap()
        .with_ingest_scale(Currency::USD, 4)
        .expect("valid decimal scale");

    let assert_stamp = |attr: &PnlAttribution, method: &str| {
        // EUR 1m purchased forward, spot moves 1.10 to 1.15 at zero rates.
        assert!((attr.total_pnl.amount() - 50_000.0).abs() < 1e-6);
        assert_eq!(
            attr.meta.rounding.get_output_scale(Currency::USD),
            4,
            "{method}: output scale must reflect the configured rounding"
        );
        assert_eq!(
            serde_json::to_value(&attr.meta.rounding).expect("rounding serializes")["ingest_scale_by_currency"]
                ["USD"],
            serde_json::json!(4),
            "{method}: ingest scale must reflect the configured rounding"
        );
    };

    let waterfall = attribute_pnl(
        &AttributionMethod::Waterfall(default_waterfall_order()),
        &AttributionRequest::new(&instrument, &opening, &closing, as_of_t0, as_of_t1, &config),
    )
    .expect("waterfall attribution should succeed");
    assert_stamp(&waterfall, "waterfall");

    let taylor = attribute_pnl(
        &AttributionMethod::Taylor(TaylorAttributionConfig::default()),
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(&instrument, &opening, &closing, as_of_t0, as_of_t1, &config)
        },
    )
    .expect("taylor attribution should succeed");
    let default_rounding =
        finstack_quant_core::config::RoundingContext::from(&FinstackConfig::default());
    assert_stamp(&taylor, "taylor");

    let val_t0 = instrument
        .price_with_metrics(&opening, as_of_t0, &[], PricingOptions::default())
        .expect("t0 valuation");
    let val_t1 = instrument
        .price_with_metrics(&closing, as_of_t1, &[], PricingOptions::default())
        .expect("t1 valuation");
    let metrics_based = attribute_pnl_metrics_based(
        &instrument,
        &opening,
        &closing,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");
    assert!((metrics_based.total_pnl.amount() - 50_000.0).abs() < 1e-6);
    assert_eq!(
        metrics_based.meta.rounding, default_rounding,
        "metrics-based must stamp the default rounding context"
    );
}

#[test]
fn subcent_cash_retains_its_percentage_at_both_display_scales() {
    for scale in [2, 3] {
        let config = FinstackConfig::default()
            .with_output_scale(Currency::USD, scale)
            .unwrap();
        let mut attr = PnlAttribution::new(
            Money::from_decimal_str("0.004", Currency::USD).unwrap(),
            "SMALL",
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 02),
            AttributionMethod::Parallel,
        );
        attr.meta.rounding = finstack_quant_core::config::RoundingContext::from(&config);
        attr.carry = Money::from_decimal_str("0.001", Currency::USD).unwrap();
        attr.compute_residual().unwrap();
        assert_eq!(attr.pct_of_total(0.001), Some(25.0));
        assert_eq!(attr.meta.residual_pct, Some(75.0));
        assert!(attr.explain(false).contains("25.0%"));
    }
}
