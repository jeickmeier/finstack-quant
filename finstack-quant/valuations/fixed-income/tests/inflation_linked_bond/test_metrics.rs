//! Metrics integration tests for Inflation-Linked Bonds
//!
//! Tests cover:
//! - Metric calculator registration
//! - MetricId enumeration
//! - price_with_metrics functionality
//! - Metric calculation via framework
//! - Multiple metrics in single call

use super::common::*;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;

#[test]
fn test_price_with_metrics_real_yield() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::RealYield],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    assert!(
        result.value.amount() > 0.0,
        "TIPS present value must be positive"
    );
    assert!(
        result
            .get_measures()
            .contains_key(MetricId::RealYield.as_str())
    );
    let real_yield = result.get_measures()[MetricId::RealYield.as_str()];
    assert!(real_yield.is_finite());
    assert!(real_yield > -1.0 && real_yield < 1.0); // Reasonable range
}

#[test]
fn test_price_with_metrics_dv01() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    assert!(result.get_measures().contains_key(MetricId::Dv01.as_str()));
    let dv01 = result.get_measures()[MetricId::Dv01.as_str()];
    // DV01 = PV(bumped) - PV(base); when real rates rise, PV falls, so DV01 is negative
    assert!(dv01 <= 0.0);
}

#[test]
fn test_price_with_metrics_theta() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Theta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    assert!(result.get_measures().contains_key(MetricId::Theta.as_str()));
    let theta = result.get_measures()[MetricId::Theta.as_str()];
    assert!(theta.is_finite());
}

#[test]
fn test_price_with_multiple_metrics() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    let metrics = [
        MetricId::RealYield,
        MetricId::IndexRatio,
        MetricId::RealDuration,
        MetricId::BreakevenInflation,
        MetricId::Dv01,
        MetricId::Theta,
    ];

    // Act
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert - all requested metrics should be present
    for metric in &metrics {
        assert!(
            result.get_measures().contains_key(metric.as_str()),
            "Missing metric: {:?}",
            metric
        );
        let value = result.get_measures()[metric.as_str()];
        assert!(value.is_finite(), "Non-finite metric: {:?}", metric);
    }
}

#[test]
fn test_price_with_no_metrics() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert - should still return base value, but no metrics
    assert!(result.value.amount() > 0.0);
    assert!(result.get_measures().is_empty());
}

#[test]
fn test_metrics_consistency_with_direct_calls() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act - calculate via metrics framework
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::RealDuration],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let duration_via_framework = result.get_measures()[MetricId::RealDuration.as_str()];
    assert!(
        duration_via_framework > 0.0,
        "expected positive duration, got {duration_via_framework}"
    );

    // Calculate via direct method
    let duration_direct = ilb.real_duration(as_of).unwrap();
    assert!(
        duration_direct > 0.0,
        "expected positive direct duration, got {duration_direct}"
    );

    // Assert - should be identical
    relative_eq(
        duration_via_framework,
        duration_direct,
        EPSILON,
        "duration consistency",
    );
}

#[test]
fn test_metrics_real_yield_consistency() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0); // Ensure quoted price is set
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act - calculate via metrics framework
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::RealYield],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let yield_via_framework = result.get_measures()[MetricId::RealYield.as_str()];

    // Calculate via direct method
    let clean_price = ilb
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct
        .unwrap();
    let yield_direct = ilb.real_yield(clean_price, as_of).unwrap();

    // Assert - should be identical since both call the same real_yield method
    relative_eq(
        yield_via_framework,
        yield_direct,
        EPSILON, // Both use the same calculation path
        "real yield consistency",
    );
}

#[test]
fn test_metrics_index_ratio_consistency() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act - calculate via metrics framework
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::IndexRatio],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let ratio_via_framework = result.get_measures()[MetricId::IndexRatio.as_str()];
    assert!(
        ratio_via_framework > 0.0,
        "expected positive index ratio, got {ratio_via_framework}"
    );

    // Calculate via direct method (observed anchors use issue legal rounding per Rec 05 §5)
    let ratio_direct = ilb.rounded_index_ratio_from_market(as_of, &ctx).unwrap();

    // Assert - should be identical
    relative_eq(
        ratio_via_framework,
        ratio_direct,
        EPSILON,
        "index ratio consistency",
    );

    // Without an explicit index_ratio_reference_date, IndexRatio must error (Rec 05 §5).
    let mut missing_ref = sample_tips();
    missing_ref.index_ratio_reference_date = None;
    assert!(
        missing_ref
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::IndexRatio],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .is_err()
    );
}

#[test]
fn test_price_with_metrics_uk_gilt() {
    // Arrange
    let ilb = sample_uk_linker();
    let (ctx, _) = uk_market_context();
    let as_of = d(2025, 1, 2);

    let metrics = [
        MetricId::RealYield,
        MetricId::RealDuration,
        MetricId::IndexRatio,
    ];

    // Act
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    for metric in &metrics {
        assert!(result.get_measures().contains_key(metric.as_str()));
        let value = result.get_measures()[metric.as_str()];
        assert!(value.is_finite());
    }
}

#[test]
fn test_metric_ids_have_str_representation() {
    // Arrange & Act & Assert
    assert!(!MetricId::RealYield.as_str().is_empty());
    assert!(!MetricId::IndexRatio.as_str().is_empty());
    assert!(!MetricId::RealDuration.as_str().is_empty());
    assert!(!MetricId::BreakevenInflation.as_str().is_empty());
    assert!(!MetricId::Dv01.as_str().is_empty());
    assert!(!MetricId::Theta.as_str().is_empty());
}

#[test]
fn test_bucketed_dv01_metric() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert
    assert!(
        result
            .get_measures()
            .contains_key(MetricId::BucketedDv01.as_str())
    );
    // Note: BucketedDv01 might return 0.0 or aggregate value depending on implementation
    let bucketed = result.get_measures()[MetricId::BucketedDv01.as_str()];
    assert!(bucketed.is_finite());
}

#[test]
fn test_metrics_with_deflation_protection() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.deflation_protection =
        finstack_quant_valuations_fixed_income::inflation_linked_bond::DeflationProtection::AllPayments;

    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    let metrics = [MetricId::RealYield, MetricId::IndexRatio];

    // Act
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    // Assert - all metrics should calculate successfully
    for metric in &metrics {
        assert!(result.get_measures().contains_key(metric.as_str()));
        let value = result.get_measures()[metric.as_str()];
        assert!(value.is_finite());
    }
}

#[test]
fn test_breakeven_inflation_metric_consistency() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act
    let result = ilb
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::BreakevenInflation],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let breakeven_via_framework = result.get_measures()[MetricId::BreakevenInflation.as_str()];

    let benchmark = ilb
        .nominal_benchmark_bond
        .as_deref()
        .expect("benchmark bond");
    let benchmark_clean = benchmark
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct
        .expect("benchmark clean quote");
    let breakeven_direct = ilb
        .breakeven_inflation_vs_bond(benchmark, benchmark_clean, &ctx, as_of)
        .unwrap();

    // Assert - should be identical since both use the same calculation path
    relative_eq(
        breakeven_via_framework,
        breakeven_direct,
        EPSILON,
        "breakeven consistency",
    );

    // Without nominal_benchmark_bond, BreakevenInflation must error (no curve-zero fallback per Rec 05 §4).
    let mut no_bench = sample_tips();
    no_bench.nominal_benchmark_bond = None;
    assert!(
        no_bench
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::BreakevenInflation],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .is_err()
    );
}

/// Breakeven metric against an explicitly identified comparable nominal coupon bond (Rec 05 §4).
///
/// - 10y annual 3% nominal coupon bond quoted at par => nominal annual yield = 3.0% exactly.
/// - 10y semi-annual 4% real coupon linker quoted at par => real Street yield = 4.0%
///   => effective annual real = 1.02^2 - 1 = 4.04%.
/// - Expected breakeven = 1.03 / 1.0404 - 1 = -0.009996155324874967.
#[test]
fn test_breakeven_inflation_metric_non_flat_nominal_curve() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::InflationLag;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, InflationCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId, Rate};

    use finstack_quant_valuations_fixed_income::inflation_linked_bond::{
        DeflationProtection, IndexationMethod, InflationLinkedBond,
    };

    let as_of = d(2025, 1, 15);
    let maturity = d(2035, 1, 15);

    let mut benchmark = {
        let __issue = as_of;
        let __maturity = maturity;
        let __rate: finstack_quant_core::types::Rate = Rate::from_percent(3.0).expect("rate");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::None,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("NOM-10Y-3PCT-ANNUAL".into())
                .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-OIS".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("nominal benchmark");
    benchmark.settlement_convention = Some(
        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        },
    );
    benchmark.quote_compounding = finstack_quant_core::math::Compounding::ANNUAL;
    benchmark.cashflow_spec = finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
        0.03,
        Tenor::annual(),
        DayCount::Thirty360,
    )
    .expect("fixed cashflow spec");
    benchmark
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);

    let mut bond = InflationLinkedBond::builder()
        .id(InstrumentId::new("ILB-BEI-BENCH"))
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .real_coupon(rust_decimal::Decimal::try_from(0.04).unwrap())
        .frequency(Tenor::semi_annual())
        .day_count(DayCount::Thirty360)
        .issue_date(as_of)
        .maturity(maturity)
        .base_cpi(100.0)
        .base_date(as_of)
        .indexation_method(IndexationMethod::Tips)
        .lag(InflationLag::None)
        .deflation_protection(DeflationProtection::MaturityOnly)
        .floor_vol_surface_id(finstack_quant_core::types::CurveId::new("CPI-ZERO-VOL"))
        .business_day_convention(BusinessDayConvention::Following)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .inflation_index_id(CurveId::new("US-CPI"))
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .nominal_benchmark_bond(Box::new(benchmark))
        .attributes(Attributes::new())
        .build()
        .unwrap();
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0); // par => real yield = 4% Street exactly

    // Non-flat nominal curve: unrelated curve zeros (1% at 1y, 5% at 10y) must NOT drive breakeven.
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (1.0, 0.990_099_009_900_990_1),
            (10.0, 0.613_913_253_540_759_1),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    // Flat CPI so the real-yield leg is unaffected by inflation.
    let inflation = InflationCurve::builder("US-CPI")
        .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 100.0), (11.0, 100.0)])
        .build()
        .unwrap();
    let ctx = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(inflation)
        .expect("insert market curve")
        .insert_inflation_index(
            finstack_quant_valuations_test_support::inflation::simple_index(
                "US-CPI",
                as_of,
                100.0,
                Currency::USD,
            ),
        )
        .insert_surface(zero_floor_vol());

    let result = bond
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::BreakevenInflation],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let breakeven = result.get_measures()[MetricId::BreakevenInflation.as_str()];

    // Annual Fisher breakeven for 3% nominal coupon bond and 4.04% effective real.
    let expected = -0.009_996_155_324_874_967;

    assert!(
        (breakeven - expected).abs() < 1e-5,
        "breakeven mismatch: got {breakeven:.8}, expected {expected:.8}"
    );
}
