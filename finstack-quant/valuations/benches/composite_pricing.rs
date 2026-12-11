//! Scaling benchmarks for fixed-quantity composite valuation and decomposition.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::composite::{
    CompositeInstrument, CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
};
use finstack_quant_valuations::instruments::equity::spot::Equity;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::results::ValuationDetails;
use std::hint::black_box;
use time::macros::date;
mod support;

fn composite_with_legs(count: usize) -> CompositeInstrument {
    let legs = (0..count)
        .map(|index| {
            let id = format!("LEG-{index}");
            let price = 75.0 + index as f64;
            CompositeLegSpec::new(
                id.clone(),
                InstrumentJson::Equity(
                    Equity::new(id.clone(), id, Currency::USD)
                        .with_quantity(1.0)
                        .with_quoted_spot(price),
                ),
                if index % 2 == 0 { 1.0 } else { -1.0 },
            )
        })
        .collect();
    CompositeSpec::new(
        format!("COMPOSITE-{count}"),
        Currency::USD,
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        legs,
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(date!(2025 - 01 - 02))
    .expect("benchmark composite must be valid")
    .instrument
}

fn benchmark_composite_pricing(c: &mut Criterion) {
    let as_of = date!(2025 - 01 - 02);
    let mut group = c.benchmark_group("composite_fixed_quantity");
    for count in [2usize, 8, 32, 64] {
        group.bench_with_input(BenchmarkId::new("value", count), &count, |b, &count| {
            let market = MarketContext::new();
            let instrument = composite_with_legs(count);
            support::bench(
                b,
                || {
                    instrument
                        .value(black_box(&market), black_box(as_of))
                        .expect("benchmark valuation must succeed")
                },
                |value| {
                    assert_eq!(value.currency(), Currency::USD);
                    assert_eq!(value.amount(), -(count as f64) / 2.0);
                },
            );
        });
        group.bench_with_input(
            BenchmarkId::new("primitive_exposure", count),
            &count,
            |b, &count| {
                let market = MarketContext::new();
                let instrument = composite_with_legs(count);
                support::bench(
                    b,
                    || {
                        instrument
                            .primitive_exposures(
                                black_box(&market),
                                black_box(as_of),
                                black_box(&[]),
                                PricingOptions::default(),
                            )
                            .expect("benchmark decomposition must succeed")
                    },
                    |report| {
                        assert_eq!(report.reporting_currency, Currency::USD);
                        assert_eq!(report.paths.len(), count);
                        assert_eq!(report.aggregates.len(), count);
                        for (index, path) in report.paths.iter().enumerate() {
                            let id = format!("LEG-{index}");
                            let quantity = if index % 2 == 0 { 1.0 } else { -1.0 };
                            assert_eq!(path.instrument_id.as_str(), id);
                            assert_eq!(path.quantity, quantity);
                            assert_eq!(path.value.currency(), Currency::USD);
                            assert_eq!(path.value.amount(), quantity * (75.0 + index as f64));
                            assert!(path.instrument.is_some());
                            assert!(path.measures.values().all(|value| value.is_finite()));
                        }
                        for aggregate in &report.aggregates {
                            assert_eq!(aggregate.net_quantity.abs(), 1.0);
                            assert_eq!(aggregate.gross_quantity, 1.0);
                            assert_eq!(aggregate.net_value.currency(), Currency::USD);
                            assert_eq!(aggregate.gross_value.currency(), Currency::USD);
                            assert!(aggregate.net_value.amount().is_finite());
                            assert_eq!(
                                aggregate.gross_value.amount(),
                                aggregate.net_value.amount().abs()
                            );
                        }
                        let net_value: f64 = report
                            .aggregates
                            .iter()
                            .map(|aggregate| aggregate.net_value.amount())
                            .sum();
                        assert_eq!(net_value, -(count as f64) / 2.0);
                    },
                );
            },
        );
    }
    group.finish();
}

// The same nine shares, prices and path quantities at every depth. Each
// extra level replaces two primitives with one nested composite.
fn nested_composite(depth: usize) -> CompositeInstrument {
    let mut legs = composite_with_legs(9).spec.legs;
    for level in 1..depth {
        let id = format!("INNER-{level}");
        let children = legs.split_off(legs.len() - 2);
        let inner = CompositeSpec::new(
            id.clone(),
            Currency::USD,
            Money::from((1_000_000_i64, Currency::USD)),
            children,
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        )
        .initialize_fixed(date!(2025 - 01 - 02))
        .expect("valid inner composite")
        .instrument;
        legs.push(CompositeLegSpec::new(
            id,
            InstrumentJson::Composite(Box::new(inner)),
            1.0,
        ));
    }
    CompositeSpec::new(
        "ROOT",
        Currency::USD,
        Money::from((1_000_000_i64, Currency::USD)),
        legs,
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(date!(2025 - 01 - 02))
    .expect("valid root")
    .instrument
}

fn repeated_composite(depth: u32) -> CompositeInstrument {
    let as_of = date!(2025 - 01 - 02);
    // Each wrapper holds its predecessor plus one more unit of the same
    // equity. This exercises both tree traversal and repeated definitions.
    let mut instrument = composite_with_legs(2);
    let repeated = instrument.spec.legs[0].clone();
    for level in 2..=depth {
        let child = CompositeLegSpec::new(
            instrument.spec.id.clone(),
            InstrumentJson::Composite(Box::new(instrument)),
            1.0,
        );
        instrument = CompositeSpec::new(
            format!("NESTED-{level}"),
            Currency::USD,
            Money::from((1_000_000_i64, Currency::USD)),
            vec![child, repeated.clone()],
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        )
        .initialize_fixed(as_of)
        .expect("valid nested composite")
        .instrument;
    }
    instrument
}

fn benchmark_nested_composites(c: &mut Criterion) {
    let mut group = c.benchmark_group("composite_nested");
    let market = MarketContext::new();
    let as_of = date!(2025 - 01 - 02);
    for depth in [1, 2, 4, 8] {
        group.bench_function(BenchmarkId::new("validate", depth), |b| {
            let instrument = nested_composite(depth);
            b.iter(|| {
                black_box(&instrument)
                    .validate_invariants()
                    .expect("valid tree")
            });
        });
        for (name, menu) in [("pv", vec![]), ("delta", vec![MetricId::Delta])] {
            group.bench_function(BenchmarkId::new(name, depth), |b| {
                let instrument = nested_composite(depth);
                support::bench(
                    b,
                    || {
                        instrument
                            .price_with_metrics(&market, as_of, &menu, PricingOptions::default())
                            .expect("nested composite price")
                    },
                    |result| {
                        assert_eq!(result.value, Money::from((79_i64, Currency::USD)));
                        let Some(ValuationDetails::Composite(details)) = &result.details else {
                            panic!("missing composite details")
                        };
                        assert_eq!(details.exposures.paths.len(), 9);
                        assert_eq!(details.leg_results.len(), 10 - depth);
                        if menu.is_empty() {
                            assert!(result.measures.is_empty());
                        } else {
                            for index in 0..9 {
                                let id = format!("LEG-{index}");
                                let delta = MetricId::composite(&MetricId::Delta, &[&id]);
                                let quantity = if index % 2 == 0 { 1.0 } else { -1.0 };
                                assert_eq!(result.measures.get(&delta), Some(&quantity));
                            }
                        }
                    },
                );
            });
        }
    }
    for depth in [2, 5, 8] {
        let instrument = repeated_composite(depth);
        group.bench_function(BenchmarkId::new("value", depth), |b| {
            support::bench(
                b,
                || {
                    instrument
                        .value(black_box(&market), black_box(as_of))
                        .expect("nested PV")
                },
                |value| {
                    assert_eq!(value.currency(), Currency::USD);
                    assert_eq!(value.amount(), f64::from(depth) * 75.0 - 76.0);
                },
            );
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    benchmark_composite_pricing,
    benchmark_nested_composites
);
criterion_main!(benches);
