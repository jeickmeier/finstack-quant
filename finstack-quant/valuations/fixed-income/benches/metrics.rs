//! Bond metric benchmarks: metric menus, monthly yield risk, and five bonds in sequence.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_fixed_income::bond::Bond;
#[path = "../../benches/support/mod.rs"]
mod support;
use std::hint::black_box;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);

/// Create a simple market with discount curve for benchmarking
fn create_benchmark_market() -> MarketContext {
    // Create discount curve with builder pattern
    let discount_curve = DiscountCurve::builder("USD-OIS")
        .base_date(AS_OF)
        .knots([
            (0.0, 1.0),
            (0.08, 0.9985), // ~30 days
            (0.25, 0.9950), // ~90 days
            (0.5, 0.9890),  // ~180 days
            (1.0, 0.9750),
            (2.0, 0.9500),
            (3.0, 0.9250),
            (5.0, 0.8800),
            (7.0, 0.8400),
            (10.0, 0.7800),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    MarketContext::new()
        .insert(discount_curve)
        .expect("insert market curve")
}

/// Create a bond instrument for benchmarking
fn create_benchmark_bond() -> Bond {
    let notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let coupon_rate = 0.05;
    let maturity_date = AS_OF + time::Duration::days(365 * 5);

    Bond::builder()
        .id("BOND-5Y".into())
        .notional(notional)
        .issue_date(AS_OF)
        .maturity(maturity_date)
        .cashflow_spec(
            finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
                coupon_rate,
                finstack_quant_core::dates::Tenor::semi_annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("valid fixed spec"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .settlement_convention(
            finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ..Default::default()
            },
        )
        .build()
        .expect("Bond::builder should succeed with valid parameters")
        .with_stub(finstack_quant_core::dates::StubKind::ShortFront)
        .expect("valid stub")
}

/// Untimed shape check, so a failed setup is not timed as pricing.
fn check_metrics(result: &ValuationResult, metrics: &[MetricId]) {
    assert_eq!(result.value.currency(), Currency::USD);
    assert!(result.value.amount().is_finite());
    for metric in metrics {
        assert!(
            result.metric(metric.clone()).is_some_and(f64::is_finite),
            "{metric}"
        );
    }
}

/// Nine standard bond metrics in one request.
fn bench_metrics_bond_standard(c: &mut Criterion) {
    // Standard bond metrics
    let metric_ids = vec![
        MetricId::Dv01,
        MetricId::Convexity,
        MetricId::DurationMod,
        MetricId::DurationMac,
        MetricId::Ytm,
        MetricId::CleanPrice,
        MetricId::DirtyPrice,
        MetricId::Accrued,
        MetricId::Theta,
    ];

    c.bench_function("metrics_bond_9_standard_metrics", |b| {
        let market = create_benchmark_market();
        let bond = create_benchmark_bond();
        support::bench(
            b,
            || {
                bond.price_with_metrics(
                    black_box(&market),
                    black_box(AS_OF),
                    black_box(&metric_ids),
                    finstack_quant_valuations_core::instruments::PricingOptions::default(),
                )
                .expect("standard bond metrics")
            },
            |result| check_metrics(result, &metric_ids),
        );
    });
}

/// Benchmark subset of metrics (pricing only)
fn bench_metrics_pricing_only(c: &mut Criterion) {
    // Just pricing metrics (no greeks/risk)
    let metric_ids = vec![
        MetricId::CleanPrice,
        MetricId::DirtyPrice,
        MetricId::Accrued,
    ];

    c.bench_function("metrics_bond_3_pricing_metrics", |b| {
        let market = create_benchmark_market();
        let bond = create_benchmark_bond();
        support::bench(
            b,
            || {
                bond.price_with_metrics(
                    black_box(&market),
                    black_box(AS_OF),
                    black_box(&metric_ids),
                    finstack_quant_valuations_core::instruments::PricingOptions::default(),
                )
                .expect("bond pricing metrics")
            },
            |result| check_metrics(result, &metric_ids),
        );
    });
}

/// Benchmark metric computation with varying number of metrics
fn bench_metrics_scaling(c: &mut Criterion) {
    // Test with different numbers of metrics
    let all_metrics = vec![
        MetricId::CleanPrice,
        MetricId::DirtyPrice,
        MetricId::Accrued,
        MetricId::Ytm,
        MetricId::DurationMod,
        MetricId::DurationMac,
        MetricId::Convexity,
        MetricId::Dv01,
        MetricId::Theta,
        MetricId::ZSpread,
    ];

    let mut group = c.benchmark_group("metrics_scaling");

    {
        let num_metrics = 5;
        let metric_ids: Vec<MetricId> = all_metrics.iter().take(num_metrics).cloned().collect();

        group.bench_with_input(
            BenchmarkId::new("metrics", num_metrics),
            &metric_ids,
            |b, ids| {
                let market = create_benchmark_market();
                let bond = create_benchmark_bond();
                support::bench(
                    b,
                    || {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(AS_OF),
                            black_box(ids),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                        .expect("bond metric scaling")
                    },
                    |result| check_metrics(result, ids),
                );
            },
        );
    }

    group.finish();
}

/// Benchmark metric computation for multiple instruments (portfolio-like)
fn bench_metrics_portfolio(c: &mut Criterion) {
    let metric_ids = vec![MetricId::Dv01, MetricId::Convexity, MetricId::DurationMod];

    c.bench_function("metrics_portfolio_5_bonds_3_metrics", |b| {
        let market = create_benchmark_market();
        let maturities = [2, 3, 5, 7, 10];
        let bonds: Vec<Bond> = maturities
            .iter()
            .map(|years| {
                Bond::builder()
                    .id(format!("BOND-{}Y", years).into())
                    .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
                    .issue_date(AS_OF)
                    .maturity(AS_OF + time::Duration::days(365 * years))
                    .cashflow_spec(
                        finstack_quant_valuations_fixed_income::bond::CashflowSpec::fixed(
                            0.05,
                            finstack_quant_core::dates::Tenor::semi_annual(),
                            finstack_quant_core::dates::DayCount::Thirty360,
                        )
                        .expect("valid fixed spec"),
                    )
                    .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                    .discount_curve_id("USD-OIS".into())
                    .settlement_convention(
                        finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                            settlement_days: 1,
                            settlement_calendar_id: Some("usny".into()),
                            ..Default::default()
                        },
                    )
                    .build()
                    .expect("valid portfolio bond")
                    .with_stub(finstack_quant_core::dates::StubKind::ShortFront)
                    .expect("valid stub")
            })
            .collect();
        support::bench(
            b,
            || {
                bonds
                    .iter()
                    .map(|bond| {
                        bond.price_with_metrics(
                            black_box(&market),
                            black_box(AS_OF),
                            black_box(&metric_ids),
                            finstack_quant_valuations_core::instruments::PricingOptions::default(),
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .expect("all portfolio bond metrics")
            },
            |results| {
                assert_eq!(results.len(), maturities.len());
                for result in results {
                    check_metrics(result, &metric_ids);
                }
            },
        );
    });
}

fn bench_bond_yield_risk(c: &mut Criterion) {
    use finstack_quant_core::dates::{DateExt, DayCount, Tenor};
    use finstack_quant_valuations_fixed_income::bond::CashflowSpec;

    let mut group = c.benchmark_group("bond_yield_risk");
    let metrics = [
        MetricId::Ytm,
        MetricId::DurationMac,
        MetricId::DurationMod,
        MetricId::Convexity,
        MetricId::YieldDv01,
    ];
    for months in [12, 60, 360] {
        group.bench_function(BenchmarkId::from_parameter(months), |b| {
            let market = create_benchmark_market();
            let mut bond = create_benchmark_bond();
            bond.maturity = AS_OF.add_months(months).expect("maturity");
            bond.cashflow_spec = CashflowSpec::fixed(0.05, Tenor::monthly(), DayCount::Thirty360)
                .expect("monthly fixed cash");
            bond.quote_compounding = finstack_quant_core::math::Compounding::MONTHLY;
            bond.settlement_convention = None;
            bond.instrument_pricing_overrides
                .market_quotes
                .quoted_clean_price_pct = Some(100.0);
            support::bench(
                b,
                || {
                    bond.price_with_metrics(&market, AS_OF, &metrics, Default::default())
                        .expect("monthly Street yield risk")
                },
                |result| check_metrics(result, &metrics),
            );
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_bond_yield_risk,
    bench_metrics_bond_standard,
    bench_metrics_pricing_only,
    bench_metrics_scaling,
    bench_metrics_portfolio
);
criterion_main!(benches);
