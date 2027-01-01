//! Integration tests for second-order metrics in attribution.
//!
//! Tests verify that second-order convexity terms (Gamma, Convexity, Volga, etc.)
//! reduce residuals in metrics-based attribution. Market-standard targets:
//! - First-order only (DV01, Theta): < 10%
//! - With second-order (Convexity, Gamma): < 5%

use crate::attribution_support::TestInstrument;
use finstack_quant_attribution::attribute_pnl_metrics_based;
use finstack_quant_core::config::results_meta;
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
    let knots: Vec<(f64, f64)> = tenors
        .iter()
        .map(|&t| {
            (
                t,
                finstack_quant_core::cashflow::flat_discount_factor(rate, t)
                    .expect("valid continuous zero quote"),
            )
        })
        .collect();

    DiscountCurve::builder(curve_id)
        .base_date(as_of)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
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

    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;

    let as_of = date!(2026 - 10 - 01);
    let bond = {
    let __issue = date!(2025 - 10 - 01);
    let __maturity = date!(2056 - 09 - 30);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("decimal coupon rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("DEFAULT-METRICS-LONG-BOND".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("long fixed-coupon bond");
    let tenors = [0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 30.0];
    let curve = |rates: &[f64; 9]| {
        let knots: Vec<_> = std::iter::once((0.0, 1.0))
            .chain(tenors.iter().zip(rates).map(|(&tenor, &rate)| {
                (
                    tenor,
                    finstack_quant_core::cashflow::flat_discount_factor(rate, tenor)
                        .expect("valid continuous zero quote"),
                )
            }))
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
        .insert(curve(&[0.03; 9]))
        .expect("insert market curve");
    // Short rates fall and long rates rise, with a zero average knot move.
    // Aggregate DV01 times an average shift misses this long bond's loss.
    let market_t1 = MarketContext::new()
        .insert(curve(&[
            0.029, 0.029, 0.029, 0.0295, 0.030, 0.0305, 0.031, 0.031, 0.031,
        ]))
        .expect("insert market curve");
    let opening = bond
        .price_with_metrics(&market_t0, as_of, &[], PricingOptions::default())
        .expect("opening price");
    let closing = bond
        .price_with_metrics(&market_t1, as_of, &[], PricingOptions::default())
        .expect("closing price");
    // QuantLib 1.43 ConvexMonotoneInterpolation on discrete forwards,
    // pure Hagan-West, 96-point Gauss-Legendre integration and modified
    // following US settlement dates. Allow one cent for quadrature.
    let actual_pnl = -24_022.35040473;
    assert!(
        (opening.value.amount() - 1_387_902.34412185).abs() < 0.01,
        "{:?} {:?}",
        opening.value,
        closing.value
    );
    assert!((closing.value.amount() - 1_363_879.99371712).abs() < 0.01);
    let attribution = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: MarketContextState::try_from(&market_t0).expect("coherent market snapshot"),
            market_t1: MarketContextState::try_from(&market_t1).expect("coherent market snapshot"),
            options: finstack_quant_attribution::AttributionOptions::new(
                as_of,
                as_of,
                AttributionMethod::MetricsBased,
            ),
        },
    }
    .execute()
    .expect("metrics-based attribution with its default metric request")
    .attribution;

    assert!(!attribution.result_invalid);
    assert!((attribution.total_pnl.amount() - actual_pnl).abs() < 0.01);
    assert_eq!(attribution.carry.amount(), 0.0);
    // The per-tenor DV01s and measured moves behind the rates bucket are
    // exported and rebuild it.
    super::audit_steps::assert_sensitivity_structure(&attribution);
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
    let meta = finstack_quant_core::config::results_meta();

    let mut measures_first_order = IndexMap::new();
    measures_first_order.insert(MetricId::Theta, -50.0);
    measures_first_order.insert(MetricId::Dv01, -4000.0); // High DV01 for $1M bond

    let val_t0_first = ValuationResult::stamped_with_meta(
        "TEST-BOND",
        t0,
        Money::new(1_050_000.0, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures_first_order.clone())
    .expect("finite measures");

    // Now add convexity to the first-order metrics
    let mut measures_with_convexity = measures_first_order;
    measures_with_convexity.insert(MetricId::Convexity, 8000.0); // Positive convexity for bonds

    let val_t0_second = ValuationResult::stamped_with_meta(
        "TEST-BOND",
        t0,
        Money::new(1_050_000.0, Currency::USD).expect("valid money fixture"),
        meta,
    )
    .with_measures(measures_with_convexity)
    .expect("finite measures");

    // Verify the structure supports second-order metrics
    assert!(
        val_t0_second
            .get_measures()
            .contains_key(&MetricId::Convexity)
    );
    assert_eq!(
        val_t0_second
            .get_measures()
            .get(&MetricId::Convexity)
            .copied()
            .unwrap(),
        8000.0
    );

    // Verify first-order doesn't have convexity
    assert!(
        !val_t0_first
            .get_measures()
            .contains_key(&MetricId::Convexity)
    );
}

#[test]
fn test_second_order_metrics_available() {
    // Test that all second-order metric IDs are properly defined
    // Map each metric ID to its expected string name
    let expected_names: [(&MetricId, &str); 7] = [
        (&MetricId::Convexity, "convexity"),
        (&MetricId::IrConvexity, "ir_convexity"),
        (&MetricId::SpreadGamma, "spread_gamma"),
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
    measures.insert(MetricId::SpreadGamma, 50.0);
    measures.insert(MetricId::Gamma, 0.05);
    measures.insert(MetricId::Volga, 2.0);
    measures.insert(MetricId::Vanna, 1.5);
    measures.insert(MetricId::InflationConvexity, 100.0);

    let meta = finstack_quant_core::config::results_meta();
    let val = ValuationResult::stamped_with_meta("TEST", as_of, value, meta)
        .with_measures(measures)
        .expect("finite measures");

    // Verify all metrics are present
    assert_eq!(val.get_measures().len(), 7);
    assert!(val.get_measures().contains_key(&MetricId::Convexity));
    assert!(val.get_measures().contains_key(&MetricId::IrConvexity));
    assert!(val.get_measures().contains_key(&MetricId::SpreadGamma));
    assert!(val.get_measures().contains_key(&MetricId::Gamma));
    assert!(val.get_measures().contains_key(&MetricId::Volga));
    assert!(val.get_measures().contains_key(&MetricId::Vanna));
    assert!(
        val.get_measures()
            .contains_key(&MetricId::InflationConvexity)
    );
}

#[test]
fn test_convexity_formula_correctness() {
    // Independent USD quadratic table. Street convexity of 0.8 per 100
    // on a million and dollar convexity of 80m imply identical exposures.
    let as_of = date!(2025 - 01 - 15);
    let instrument: Arc<dyn Instrument> = Arc::new(
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::zero_coupon(
            "CONVEX",
            Money::from((1_000_000_i64, Currency::USD)),
            date!(2024 - 01 - 15),
            date!(2030 - 01 - 15),
            finstack_quant_core::math::Compounding::Continuous,
            "USD-OIS",
        )
        .unwrap(),
    );
    let opening = MarketContext::new()
        .insert(build_flat_curve("USD-OIS", as_of, 0.04))
        .unwrap();
    for (rate, target) in [(0.045, 1_000.0), (0.0401, 0.4)] {
        let closing = MarketContext::new()
            .insert(build_flat_curve("USD-OIS", as_of, rate))
            .unwrap();
        for (metric, value) in [
            (MetricId::Convexity, 80.0),
            (MetricId::IrConvexity, 80_000_000.0),
        ] {
            let before = ValuationResult::stamped(
                "CONVEX",
                as_of,
                Money::from((1_000_000_i64, Currency::USD)),
            )
            .with_measures(IndexMap::from([(MetricId::Dv01, 0.0), (metric, value)]))
            .expect("finite measures");
            let after = ValuationResult::stamped(
                "CONVEX",
                as_of,
                Money::from((1_005_000_i64, Currency::USD)),
            );
            let attr = attribute_pnl_metrics_based(
                &instrument,
                &opening,
                &closing,
                &before,
                &after,
                as_of,
                as_of,
            )
            .unwrap();
            assert!(
                (attr.rates_curves_pnl.amount() - target).abs() < 1e-6,
                "{:?}",
                attr.sensitivity_steps
            );
        }
    }
}

#[test]
fn test_metrics_based_convexity_reduces_residual() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);

    let curve_t0 = build_flat_curve("USD-OIS", as_of_t0, 0.04);
    let curve_t1 = build_flat_curve("USD-OIS", as_of_t1, 0.05); // ~100bp shift
    let market_t0 = MarketContext::new()
        .insert(curve_t0)
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve_t1)
        .expect("insert market curve");

    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new(
            "METRICS-CONVEXITY",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        )
        .with_discount_curves(&["USD-OIS"]),
    );

    let p0 = 1_000_000.0;
    let dv01 = -4_500.0; // $ per bp
    let convexity = 80.0; // unscaled relative convexity (1/P) d²P/dy²

    // 100 bp move, USD -450k delta with +4k convexity on the 1m mark.
    let expected_convexity_pnl = 4_000.0;
    let mut measures_first = IndexMap::new();
    measures_first.insert(MetricId::Theta, 0.0);
    measures_first.insert(MetricId::Dv01, dv01);

    let mut measures_second = measures_first.clone();
    measures_second.insert(MetricId::Convexity, convexity);

    let meta = results_meta();
    let val_t0_first = ValuationResult::stamped_with_meta(
        "METRICS-CONVEXITY",
        as_of_t0,
        Money::new(p0, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures_first.clone())
    .expect("finite measures");

    let val_t1_first = ValuationResult::stamped_with_meta(
        "METRICS-CONVEXITY",
        as_of_t1,
        Money::new(554_000.0, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures_first)
    .expect("finite measures");

    let val_t0_second = ValuationResult::stamped_with_meta(
        "METRICS-CONVEXITY",
        as_of_t0,
        Money::new(p0, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures_second.clone())
    .expect("finite measures");

    let val_t1_second = ValuationResult::stamped_with_meta(
        "METRICS-CONVEXITY",
        as_of_t1,
        Money::new(554_000.0, Currency::USD).expect("valid money fixture"),
        meta,
    )
    .with_measures(measures_second)
    .expect("finite measures");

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
    super::audit_steps::assert_sensitivity_structure(&attr_first);
    super::audit_steps::assert_sensitivity_structure(&attr_second);
    let labels: Vec<&str> = attr_second
        .sensitivity_steps
        .iter()
        .map(|step| step.factor.as_str())
        .collect();
    assert_eq!(labels, ["Rates", "RatesConvexity"]);

    assert!((attr_first.rates_curves_pnl.amount() + 450_000.0).abs() < 1e-5);
    assert!((attr_second.rates_curves_pnl.amount() + 446_000.0).abs() < 1e-5);
    assert!((attr_second.sensitivity_steps[1].gamma_pnl.unwrap().amount() - 4_000.0).abs() < 1e-5);
    let residual_first = attr_first.residual.amount();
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
        .insert(build_flat_curve("USD-OIS", as_of_t0, 0.04))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(build_flat_curve("USD-OIS", as_of_t1, 0.05))
        .expect("insert market curve");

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
    let dv01 = -4_500.0; // $ per bp
    let ir_convexity = 80_000_000.0; // d²PV/dr² in dollars per decimal²

    let mut measures = IndexMap::new();
    measures.insert(MetricId::Theta, 0.0);
    measures.insert(MetricId::Dv01, dv01);
    measures.insert(MetricId::IrConvexity, ir_convexity);

    let meta = results_meta();
    let val_t0 = ValuationResult::stamped_with_meta(
        "METRICS-IRCONVEXITY",
        as_of_t0,
        Money::new(p0, Currency::USD).expect("valid money fixture"),
        meta.clone(),
    )
    .with_measures(measures.clone())
    .expect("finite measures");
    let val_t1 = ValuationResult::stamped_with_meta(
        "METRICS-IRCONVEXITY",
        as_of_t1,
        Money::new(-445_000.0, Currency::USD).expect("valid money fixture"),
        meta,
    )
    .with_measures(measures)
    .expect("finite measures");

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

    assert!((attr.rates_curves_pnl.amount() + 446_000.0).abs() < 1e-5);
    assert!(
        attr.residual.amount().abs() < 1.0,
        "IrConvexity dollar convention should reconcile to ~zero residual, got {:.2}",
        attr.residual.amount()
    );
}
