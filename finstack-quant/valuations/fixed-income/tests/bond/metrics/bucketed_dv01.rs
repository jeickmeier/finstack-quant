//! Bucketed DV01 tests for bond instruments.
//!
//! Covers the fix for plain (non-callable) bonds with a `quoted_clean_price_pct`
//! override returning all-zero bucketed DV01 values. The engine must calibrate
//! a Z-spread from the quoted price and reprice the spread-pinned clone through
//! the curve-bump loop so that key-rate buckets are non-zero and reconcile with
//! the aggregate.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_fixed_income::bond::Bond;
use std::sync::Arc;
use time::macros::date;

/// Build a realistic multi-tenor discount curve for bucketed DV01 tests.
fn build_multi_tenor_curve(as_of: finstack_quant_core::dates::Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([
            (0.0, 1.0),
            (0.25, 0.989),
            (0.5, 0.978),
            (1.0, 0.956),
            (2.0, 0.912),
            (3.0, 0.868),
            (5.0, 0.790),
            (7.0, 0.715),
            (10.0, 0.640),
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("multi-tenor discount curve should build")
}

/// A plain fixed-rate 10Y bond (no call/put schedule).
fn build_plain_bond(as_of: finstack_quant_core::dates::Date) -> Bond {
    Bond::fixed(
        "BDKR-PLAIN",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.0425).expect("valid rate fixture"),
        as_of,
        date!(2034 - 03 - 15),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("plain fixed bond should build")
}

/// Test that a quoted-price plain bond produces non-zero bucketed DV01 values
/// that reconcile with the scalar DV01 and bucketed aggregate.
///
/// This is the regression for the bug: `Bond::base_value` short-circuits to
/// the constant quoted dirty price, so the curve-bump loop reprices the same
/// constant and every key-rate bucket is 0. The fix calibrates a Z-spread from
/// the quote and reprices the spread-pinned clone through the bump loop.
#[test]
fn test_plain_bond_quoted_price_bucketed_dv01_nonzero() {
    let as_of = date!(2024 - 03 - 15);
    let mut bond = build_plain_bond(as_of);
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.5);

    let market = MarketContext::new()
        .insert(build_multi_tenor_curve(as_of))
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::ZSpread, MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("quoted-price bond bucketed DV01 should compute");

    // 1. The composite bucketed keys are populated and NOT all zero.
    let nonzero = result
        .measures
        .iter()
        .filter(|(k, v)| k.as_str().starts_with("bucketed_dv01::") && v.abs() > 1e-6)
        .count();
    assert!(
        nonzero >= 4,
        "expected >=4 populated key-rate buckets, got {nonzero}; measures: {:?}",
        result
            .measures
            .iter()
            .filter(|(k, _)| k.as_str().starts_with("bucketed_dv01::"))
            .collect::<Vec<_>>()
    );

    // 2. The bucketed aggregate is non-zero and same sign as scalar DV01.
    let agg = result.measures.get("bucketed_dv01").copied().unwrap();
    let scalar = result.measures.get("dv01").copied().unwrap();
    assert!(
        agg.abs() > 1e-6,
        "bucketed_dv01 aggregate should be non-zero, got {agg}"
    );
    assert!(
        agg.signum() == scalar.signum(),
        "bucketed aggregate sign ({}) should match scalar dv01 sign ({})",
        agg,
        scalar
    );

    // 3. Reconciliation: summed buckets ≈ bucketed aggregate (same model).
    let sum: f64 = result
        .measures
        .iter()
        .filter(|(k, _)| k.as_str().starts_with("bucketed_dv01::"))
        .map(|(_, v)| *v)
        .sum();
    assert!(
        (sum - agg).abs() < (agg.abs() * 0.02 + 1.0),
        "sum of bucketed key-rate DV01 ({sum:.4}) should reconcile with aggregate ({agg:.4})"
    );
}

/// Compare the registered discounting model's fixed schedule against a full
/// rebuild on each up/down move, including the parallel and individual buckets.
#[test]
fn fixed_bond_dv01_matches_full_repricing_in_every_bucket() {
    let as_of = date!(2024 - 03 - 15);
    let bond = build_plain_bond(date!(2022 - 12 - 01));

    let market = MarketContext::new()
        .insert(build_multi_tenor_curve(as_of))
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("no-quote bond bucketed DV01 should compute");

    let nonzero = result
        .measures
        .iter()
        .filter(|(k, v)| k.as_str().starts_with("bucketed_dv01::") && v.abs() > 1e-6)
        .count();
    assert!(
        nonzero >= 4,
        "no-quote path: expected >=4 populated key-rate buckets, got {nonzero}"
    );

    let agg = result.measures.get("bucketed_dv01").copied().unwrap();
    assert!(
        agg.abs() > 1e-6,
        "no-quote bucketed_dv01 aggregate should be non-zero, got {agg}"
    );

    let mut reference = MetricContext::new(
        Arc::new(bond),
        Arc::new(market),
        as_of,
        result.value,
        MetricContext::default_config(),
    );
    let parallel = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined())
        .calculate(&mut reference)
        .expect("full parallel repricing");
    let total = UnifiedDv01Calculator::new(Dv01CalculatorConfig::triangular_key_rate())
        .calculate(&mut reference)
        .expect("full key-rate repricing");
    assert_eq!(result.measures["dv01"], parallel);
    assert_eq!(agg, total);
    assert_eq!(reference.computed.len(), 11);
    for (key, expected) in reference.computed {
        assert_eq!(result.measures[&key], expected, "{key}");
    }
}

#[test]
fn bond_reports_the_selected_scalar_and_bucket_shocks() {
    use finstack_quant_valuations_core::instruments::pricing_overrides::BondRiskBasis;
    use finstack_quant_valuations_core::metrics::ShockBasis;

    let mut bond = build_plain_bond(date!(2024 - 03 - 15));
    let registry = bond.family().metrics();
    let shock = |bond: &Bond, id: &MetricId| registry.metric_basis(id, bond).unwrap().shock;
    let bucket = MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", "5y"]);
    assert_eq!(shock(&bond, &MetricId::Dv01), ShockBasis::DirectRate);
    assert_eq!(shock(&bond, &MetricId::Cs01), ShockBasis::ZSpread);
    bond.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_quoted_clean_price_pct(99.5);
    assert_eq!(shock(&bond, &MetricId::Dv01), ShockBasis::WorkoutYield);
    assert_eq!(shock(&bond, &bucket), ShockBasis::DirectRate);
    bond.metric_pricing_overrides = bond
        .metric_pricing_overrides
        .with_bond_risk_basis(BondRiskBasis::CallableOas);
    // A plain quoted bullet pins Z-spread even with the OAS policy selected.
    assert_eq!(shock(&bond, &MetricId::Dv01), ShockBasis::DirectRate);
    bond.credit_curve_id = Some("ACME-HZD".into());
    assert_eq!(shock(&bond, &MetricId::Dv01), ShockBasis::CallableOas);
    assert_eq!(shock(&bond, &bucket), ShockBasis::CallableOas);
    assert_eq!(shock(&bond, &MetricId::Cs01), ShockBasis::ParSpread);

    let mut callable = Bond::example_callable().unwrap();
    callable.metric_pricing_overrides = callable
        .metric_pricing_overrides
        .with_bond_risk_basis(BondRiskBasis::CallableOas);
    assert_eq!(shock(&callable, &MetricId::Dv01), ShockBasis::CallableOas);
    assert_eq!(
        shock(&callable, &MetricId::Cs01),
        ShockBasis::OptionAdjustedSpread
    );
}
