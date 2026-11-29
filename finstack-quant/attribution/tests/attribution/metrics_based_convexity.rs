//! Integration tests for second-order metrics in attribution.
//!
//! Tests verify that second-order convexity terms (Gamma, Convexity, Volga, etc.)
//! reduce residuals in metrics-based attribution. Market-standard targets:
//! - First-order only (DV01, Theta): < 10%
//! - With second-order (Convexity, Gamma): < 5%

use crate::attribution::attribution_support::TestInstrument;
use finstack_quant_attribution::attribute_pnl_metrics_based;
use finstack_quant_core::config::{FinstackConfig, results_meta};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::results::ValuationResult;
use indexmap::IndexMap;
use std::sync::Arc;
use time::macros::date;

fn build_flat_curve(
    curve_id: &str,
    as_of: finstack_quant_core::dates::Date,
    rate: f64,
) -> DiscountCurve {
    let tenors = [0.0, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0];
    let knots: Vec<(f64, f64)> = tenors.iter().map(|&t| (t, (-rate * t).exp())).collect();

    DiscountCurve::builder(curve_id)
        .base_date(as_of)
        .knots(knots)
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

#[test]
fn test_default_metrics_attribute_long_bond_curve_twist() {
    use finstack_quant_attribution::{AttributionMethod, AttributionSpec};
    use finstack_quant_core::market_data::context::MarketContextState;
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    let as_of = date!(2026 - 10 - 01);
    let bond = Bond::fixed(
        "DEFAULT-METRICS-LONG-BOND",
        Money::from((1_000_000_i64, Currency::USD)),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("decimal coupon rate"),
        date!(2025 - 10 - 01),
        date!(2056 - 09 - 30),
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("long fixed-coupon bond");
    let tenors = [0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 30.0];
    let curve = |rates: &[f64; 9]| {
        let knots: Vec<_> = std::iter::once((0.0, 1.0))
            .chain(
                tenors
                    .iter()
                    .zip(rates)
                    .map(|(&tenor, &rate)| (tenor, (-rate * tenor).exp())),
            )
            .collect();
        DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots(knots)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve")
    };
    let market_t0 = MarketContext::new()
        .try_insert(curve(&[0.03; 9]))
        .expect("insert market curve");
    // Short rates fall and long rates rise, with a zero average knot move.
    // Aggregate DV01 times an average shift misses this long bond's loss.
    let market_t1 = MarketContext::new()
        .try_insert(curve(&[
            0.029, 0.029, 0.029, 0.0295, 0.030, 0.0305, 0.031, 0.031, 0.031,
        ]))
        .expect("insert market curve");
    let opening = bond
        .price_with_metrics(&market_t0, as_of, &[], PricingOptions::default())
        .expect("opening price");
    let closing = bond
        .price_with_metrics(&market_t1, as_of, &[], PricingOptions::default())
        .expect("closing price");
    let actual_pnl = closing.value.checked_sub(opening.value).unwrap().amount();
    assert!(
        actual_pnl < -20_000.0,
        "twist must materially hurt the long bond"
    );

    let attribution = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: MarketContextState::try_from(&market_t0).expect("coherent market snapshot"),
            market_t1: MarketContextState::try_from(&market_t1).expect("coherent market snapshot"),
            options: finstack_quant_attribution::AttributionOptions {
                as_of_t0: as_of,
                as_of_t1: as_of,
                method: AttributionMethod::MetricsBased,
                model_params_t0: None,
                config: None,
                credit_factor_model: None,
                credit_factor_detail_options: Default::default(),
                full_cross_attribution: false,
            },
        },
    }
    .execute()
    .expect("metrics-based attribution with its default metric request")
    .attribution;

    assert!(!attribution.result_invalid);
    assert!((attribution.total_pnl.amount() - actual_pnl).abs() < 1e-6);
    assert_eq!(attribution.carry.amount(), 0.0);
    // The per-tenor DV01s and measured moves behind the rates bucket are
    // exported and rebuild it.
    super::audit_steps::assert_sensitivity_steps_reconcile(&attribution);
    let rates_row = attribution
        .sensitivity_steps
        .iter()
        .find(|step| step.factor == "Rates:USD-OIS")
        .expect("key-rate rates row");
    assert!(
        rates_row
            .buckets
            .iter()
            .any(|bucket| bucket.market_move < 0.0)
            && rates_row
                .buckets
                .iter()
                .any(|bucket| bucket.market_move > 0.0),
        "the twist must be visible per tenor"
    );
    assert_eq!(attribution.credit_curves_pnl.amount(), 0.0);
    let rates_pnl = attribution.rates_curves_pnl.amount();
    assert!(
        rates_pnl < 0.0,
        "defaults must capture negative key-rate P&L"
    );
    assert!(
        (rates_pnl - actual_pnl).abs() < 0.05 * actual_pnl.abs(),
        "default key-rate P&L {rates_pnl} must approximate repriced twist P&L {actual_pnl}"
    );
}

/// Test that ValuationResult structure supports storing convexity metrics.
///
/// NOTE: This test verifies structural support for second-order metrics,
/// not that convexity actually reduces attribution residuals. For actual
/// residual reduction testing, see integration tests that run full attribution.
#[test]
fn test_valuation_result_supports_convexity_metric() {
    let t0 = date!(2025 - 01 - 15);

    // Simulate valuation results with first-order metrics only
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let mut measures_first_order = IndexMap::new();
    measures_first_order.insert(MetricId::Theta, -50.0);
    measures_first_order.insert(MetricId::Dv01, -4000.0); // High DV01 for $1M bond

    let val_t0_first = ValuationResult::stamped_with_meta(
        "TEST-BOND",
        t0,
        Money::new(1_050_000.0, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures_first_order.clone());

    // Now add convexity to the first-order metrics
    let mut measures_with_convexity = measures_first_order;
    measures_with_convexity.insert(MetricId::Convexity, 8000.0); // Positive convexity for bonds

    let val_t0_second = ValuationResult::stamped_with_meta(
        "TEST-BOND",
        t0,
        Money::new(1_050_000.0, Currency::USD).expect("valid money fixture"),
        meta,
    )
    .with_measures(measures_with_convexity);

    // Verify the structure supports second-order metrics
    assert!(val_t0_second.measures.contains_key(&MetricId::Convexity));
    assert_eq!(
        val_t0_second
            .measures
            .get(&MetricId::Convexity)
            .copied()
            .unwrap(),
        8000.0
    );

    // Verify first-order doesn't have convexity
    assert!(!val_t0_first.measures.contains_key(&MetricId::Convexity));
}

#[test]
fn test_second_order_metrics_available() {
    // Test that all second-order metric IDs are properly defined
    // Map each metric ID to its expected string name
    let expected_names: [(&MetricId, &str); 7] = [
        (&MetricId::Convexity, "convexity"),
        (&MetricId::IrConvexity, "ir_convexity"),
        (&MetricId::CsGamma, "cs_gamma"),
        (&MetricId::Gamma, "gamma"),
        (&MetricId::Volga, "volga"),
        (&MetricId::Vanna, "vanna"),
        (&MetricId::InflationConvexity, "inflation_convexity"),
    ];

    for (metric_id, expected_name) in expected_names {
        // Verify each metric ID has a valid string representation
        assert!(!metric_id.as_str().is_empty());
        // Verify the metric ID maps to the expected string name
        assert_eq!(
            metric_id.as_str(),
            expected_name,
            "Metric ID {:?} should have name '{}'",
            metric_id,
            expected_name
        );
    }
}

#[test]
fn test_valuation_result_supports_all_second_order_metrics() {
    // Test that ValuationResult can store all second-order metrics
    let as_of = date!(2025 - 01 - 15);
    let value = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let mut measures = IndexMap::new();

    // Add all second-order metrics
    measures.insert(MetricId::Convexity, 5000.0);
    measures.insert(MetricId::IrConvexity, 4800.0);
    measures.insert(MetricId::CsGamma, 50.0);
    measures.insert(MetricId::Gamma, 0.05);
    measures.insert(MetricId::Volga, 2.0);
    measures.insert(MetricId::Vanna, 1.5);
    measures.insert(MetricId::InflationConvexity, 100.0);

    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());
    let val =
        ValuationResult::stamped_with_meta("TEST", as_of, value, meta).with_measures(measures);

    // Verify all metrics are present
    assert_eq!(val.measures.len(), 7);
    assert!(val.measures.contains_key(&MetricId::Convexity));
    assert!(val.measures.contains_key(&MetricId::IrConvexity));
    assert!(val.measures.contains_key(&MetricId::CsGamma));
    assert!(val.measures.contains_key(&MetricId::Gamma));
    assert!(val.measures.contains_key(&MetricId::Volga));
    assert!(val.measures.contains_key(&MetricId::Vanna));
    assert!(val.measures.contains_key(&MetricId::InflationConvexity));
}

#[test]
fn test_convexity_formula_correctness() {
    // Verify the mathematical correctness of the convexity term calculation.
    //
    // The implementation in metrics_based.rs dispatches per MetricId
    // :
    //
    //   `Convexity` (bond producer, STREET convexity = (∂²P/∂y²)/P/100,
    //   Bloomberg YAS convention):
    //     Convexity P&L = ½ × P₀ × Convexity × 100 × (Δy)²
    //
    //   `IrConvexity` (IRS producer, raw dollar second derivative ∂²PV/∂r²):
    //     Convexity P&L = ½ × IrConvexity × (Δy)²   (no P₀ factor)
    //
    // The shift must be converted from bp to decimal (divide by 10,000).

    let p0: f64 = 1_000_000.0; // $1M bond price
    let convexity: f64 = 0.8; // Typical street convexity for a 5-year bond
    let shift_bp: f64 = 50.0; // 50bp shift
    let shift_decimal: f64 = shift_bp / 10_000.0; // 0.005

    // Street convexity term matching the implementation formula.
    let convexity_pnl: f64 = 0.5 * p0 * convexity * 100.0 * shift_decimal * shift_decimal;

    // With $1M, street convexity 0.8, 50bp shift:
    // 0.5 * 1,000,000 * 0.8 * 100 * 0.005 * 0.005 = 1,000
    assert!((convexity_pnl - 1000.0).abs() < 0.01);

    // For smaller shifts (1bp), convexity effect is minimal
    let small_shift_bp: f64 = 1.0;
    let small_shift_decimal: f64 = small_shift_bp / 10_000.0; // 0.0001
    let small_convexity_pnl: f64 =
        0.5 * p0 * convexity * 100.0 * small_shift_decimal * small_shift_decimal;

    // 0.5 * 1,000,000 * 0.8 * 100 * 0.0001 * 0.0001 = 0.4
    assert!((small_convexity_pnl - 0.4).abs() < 0.01);

    // Convexity effect scales with (Δr)²
    // 50bp shift is 50x larger than 1bp, so convexity P&L is 50² = 2500x larger
    let ratio: f64 = convexity_pnl / small_convexity_pnl;
    assert!((ratio - 2500.0).abs() < 1.0);

    // IrConvexity is a dollar second derivative: the equivalent dollar gamma
    // for the same economics is d²PV/dr² = P₀ × C_street × 100, and the
    // consumer applies it WITHOUT the P₀ factor.
    let ir_convexity: f64 = p0 * convexity * 100.0;
    let ir_convexity_pnl: f64 = 0.5 * ir_convexity * shift_decimal * shift_decimal;
    assert!((ir_convexity_pnl - convexity_pnl).abs() < 1e-9);
}

fn measure_discount_curve_shift_bp(
    curve_id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> f64 {
    use finstack_quant_core::market_data::diff::{
        RateDiffScale, ZeroRateDiffParams, zero_rate_difference,
    };

    const TENORS: [f64; 9] = [0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 30.0];
    let c0 = market_t0.get_discount(curve_id).expect("discount t0");
    let c1 = market_t1.get_discount(curve_id).expect("discount t1");
    let shifts: Vec<f64> = TENORS
        .iter()
        .map(|&t| {
            zero_rate_difference(ZeroRateDiffParams {
                d0_anchor: 1.0,
                d0_maturity: c0.df(t).expect("df t0"),
                d1_anchor: 1.0,
                d1_maturity: c1.df(t).expect("df t1"),
                alpha: t,
                scale: RateDiffScale::BasisPoints,
            })
            .expect("zero rate diff")
        })
        .collect();
    finstack_quant_core::math::stats::mean(&shifts)
        .expect("finite shift mean")
        .expect("non-empty shifts")
}

#[test]
fn test_metrics_based_convexity_reduces_residual() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);

    let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, 0.04);
    let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, 0.05); // ~100bp shift
    let market_t0 = MarketContext::new()
        .try_insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .try_insert(curve_t1)
        .expect("insert market curve");

    // Measure the actual shift from the curves (may differ slightly from 100bp
    // due to interpolation artifacts and tenor sampling)
    let measured_shift_bp = measure_discount_curve_shift_bp("USD-OIS", &market_t0, &market_t1);

    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new(
            "METRICS-CONVEXITY",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        )
        .with_discount_curves(&["USD-OIS"]),
    );

    let p0 = 1_000_000.0;
    let shift_decimal = measured_shift_bp / 10_000.0;
    let dv01 = -4_500.0; // $ per bp
    let convexity = 0.8; // street convexity (per-100, Bloomberg YAS), bond producer convention

    // Compute expected P&L using the actual measured shift for self-consistency.
    // Street convexity term: ½ × P₀ × C × 100 × (Δy)².
    let expected_convexity_pnl = 0.5 * p0 * convexity * 100.0 * shift_decimal * shift_decimal;
    let total_pnl = dv01 * measured_shift_bp + expected_convexity_pnl;

    let mut measures_first = IndexMap::new();
    measures_first.insert(MetricId::Theta, 0.0);
    measures_first.insert(MetricId::Dv01, dv01);

    let mut measures_second = measures_first.clone();
    measures_second.insert(MetricId::Convexity, convexity);

    let meta = results_meta(&FinstackConfig::default());
    let val_t0_first = ValuationResult::stamped_with_meta(
        "METRICS-CONVEXITY",
        as_of_t0,
        Money::new(p0, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures_first.clone());

    let val_t1_first = ValuationResult::stamped_with_meta(
        "METRICS-CONVEXITY",
        as_of_t1,
        Money::new(p0 + total_pnl, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures_first);

    let val_t0_second = ValuationResult::stamped_with_meta(
        "METRICS-CONVEXITY",
        as_of_t0,
        Money::new(p0, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures_second.clone());

    let val_t1_second = ValuationResult::stamped_with_meta(
        "METRICS-CONVEXITY",
        as_of_t1,
        Money::new(p0 + total_pnl, Currency::USD).expect("valid money fixture"),
        meta,
    )
    .with_measures(measures_second);

    let attr_first = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0_first,
        &val_t1_first,
        as_of_t0,
        as_of_t1,
    )
    .unwrap();

    let attr_second = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0_second,
        &val_t1_second,
        as_of_t0,
        as_of_t1,
    )
    .unwrap();

    // Aggregate DV01 × average move, plus the convexity term on its own row.
    super::audit_steps::assert_sensitivity_steps_reconcile(&attr_first);
    super::audit_steps::assert_sensitivity_steps_reconcile(&attr_second);
    let labels: Vec<&str> = attr_second
        .sensitivity_steps
        .iter()
        .map(|step| step.factor.as_str())
        .collect();
    assert_eq!(labels, ["Rates", "RatesConvexity"]);

    let residual_first = attr_first.residual.amount().abs();
    let residual_second = attr_second.residual.amount().abs();

    // Without convexity metric, the residual should approximate the convexity P&L
    // (the second-order effect that wasn't captured by first-order DV01)
    assert!(
        (residual_first - expected_convexity_pnl).abs() < 1.0,
        "Without convexity, residual should match convexity P&L, expected {:.2}, got {:.2}",
        expected_convexity_pnl,
        residual_first
    );

    // With convexity metric, the residual should be near zero
    assert!(
        residual_second < 1.0,
        "With convexity, residual should be near zero, got {:.2}",
        residual_second
    );

    // Including convexity should always reduce the residual
    assert!(
        residual_second < residual_first,
        "Convexity should reduce residual, first={:.2}, second={:.2}",
        residual_first,
        residual_second
    );
}

/// End-to-end pin of the `IrConvexity` (dollar second derivative) consumer
/// dispatch: the metric is applied as ½ × d²PV/dr² × (Δy)² with NO P₀
/// factor. Before the B4 fix the consumer multiplied by P₀, overstating swap
/// convexity P&L by ~the instrument PV (and zeroing it for par swaps).
#[test]
fn test_metrics_based_ir_convexity_uses_dollar_convention() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);

    let market_t0 = MarketContext::new()
        .try_insert(build_flat_curve("USD-OIS", as_of_t0, 0.04))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .try_insert(build_flat_curve("USD-OIS", as_of_t1, 0.05))
        .expect("insert market curve");

    let measured_shift_bp = measure_discount_curve_shift_bp("USD-OIS", &market_t0, &market_t1);

    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new(
            "METRICS-IRCONVEXITY",
            Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        )
        .with_discount_curves(&["USD-OIS"]),
    );

    // Near-par swap: tiny PV, real dollar gamma. The old P₀-scaled formula
    // would shrink the convexity term by ~1000x here.
    let p0 = 1_000.0;
    let shift_decimal = measured_shift_bp / 10_000.0;
    let dv01 = -4_500.0; // $ per bp
    let ir_convexity = 80_000_000.0; // d²PV/dr² in dollars per decimal²

    let expected_convexity_pnl = 0.5 * ir_convexity * shift_decimal * shift_decimal;
    let total_pnl = dv01 * measured_shift_bp + expected_convexity_pnl;

    let mut measures = IndexMap::new();
    measures.insert(MetricId::Theta, 0.0);
    measures.insert(MetricId::Dv01, dv01);
    measures.insert(MetricId::IrConvexity, ir_convexity);

    let meta = results_meta(&FinstackConfig::default());
    let val_t0 = ValuationResult::stamped_with_meta(
        "METRICS-IRCONVEXITY",
        as_of_t0,
        Money::new(p0, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures.clone());
    let val_t1 = ValuationResult::stamped_with_meta(
        "METRICS-IRCONVEXITY",
        as_of_t1,
        Money::new(p0 + total_pnl, Currency::USD).expect("valid money fixture"),
        meta,
    )
    .with_measures(measures);

    let attr = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .unwrap();

    assert!(
        attr.residual.amount().abs() < 1.0,
        "IrConvexity dollar convention should reconcile to ~zero residual, got {:.2}",
        attr.residual.amount()
    );
}
