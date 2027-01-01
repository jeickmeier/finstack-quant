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

// Contractual USD quote, signed units, and expected USD exposure for a
// separately tallied alternating long/short book. Each primitive occurs once.
const LEGS: [(f64, f64, f64); 64] = [
    (75.0, 1.0, 75.0),
    (76.0, -1.0, -76.0),
    (77.0, 1.0, 77.0),
    (78.0, -1.0, -78.0),
    (79.0, 1.0, 79.0),
    (80.0, -1.0, -80.0),
    (81.0, 1.0, 81.0),
    (82.0, -1.0, -82.0),
    (83.0, 1.0, 83.0),
    (84.0, -1.0, -84.0),
    (85.0, 1.0, 85.0),
    (86.0, -1.0, -86.0),
    (87.0, 1.0, 87.0),
    (88.0, -1.0, -88.0),
    (89.0, 1.0, 89.0),
    (90.0, -1.0, -90.0),
    (91.0, 1.0, 91.0),
    (92.0, -1.0, -92.0),
    (93.0, 1.0, 93.0),
    (94.0, -1.0, -94.0),
    (95.0, 1.0, 95.0),
    (96.0, -1.0, -96.0),
    (97.0, 1.0, 97.0),
    (98.0, -1.0, -98.0),
    (99.0, 1.0, 99.0),
    (100.0, -1.0, -100.0),
    (101.0, 1.0, 101.0),
    (102.0, -1.0, -102.0),
    (103.0, 1.0, 103.0),
    (104.0, -1.0, -104.0),
    (105.0, 1.0, 105.0),
    (106.0, -1.0, -106.0),
    (107.0, 1.0, 107.0),
    (108.0, -1.0, -108.0),
    (109.0, 1.0, 109.0),
    (110.0, -1.0, -110.0),
    (111.0, 1.0, 111.0),
    (112.0, -1.0, -112.0),
    (113.0, 1.0, 113.0),
    (114.0, -1.0, -114.0),
    (115.0, 1.0, 115.0),
    (116.0, -1.0, -116.0),
    (117.0, 1.0, 117.0),
    (118.0, -1.0, -118.0),
    (119.0, 1.0, 119.0),
    (120.0, -1.0, -120.0),
    (121.0, 1.0, 121.0),
    (122.0, -1.0, -122.0),
    (123.0, 1.0, 123.0),
    (124.0, -1.0, -124.0),
    (125.0, 1.0, 125.0),
    (126.0, -1.0, -126.0),
    (127.0, 1.0, 127.0),
    (128.0, -1.0, -128.0),
    (129.0, 1.0, 129.0),
    (130.0, -1.0, -130.0),
    (131.0, 1.0, 131.0),
    (132.0, -1.0, -132.0),
    (133.0, 1.0, 133.0),
    (134.0, -1.0, -134.0),
    (135.0, 1.0, 135.0),
    (136.0, -1.0, -136.0),
    (137.0, 1.0, 137.0),
    (138.0, -1.0, -138.0),
];

fn composite_with_legs(count: usize) -> CompositeInstrument {
    let legs = LEGS[..count]
        .iter()
        .enumerate()
        .map(|(index, &(price, quantity, _))| {
            let id = format!("LEG-{index}");
            CompositeLegSpec::new(
                id.clone(),
                InstrumentJson::Equity(
                    Equity::new(id.clone(), id, Currency::USD, 1.0, "USD-OIS")
                        .with_quantity(1.0)
                        .with_quoted_spot(price),
                ),
                quantity,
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
    for (count, expected_net) in [(2usize, -1.0), (8, -4.0), (32, -16.0), (64, -32.0)] {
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
                    assert_eq!(value.amount(), expected_net);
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
                            let (gross, quantity, net) = LEGS[index];
                            assert_eq!(path.instrument_id.as_str(), id);
                            assert_eq!(path.quantity, quantity);
                            assert_eq!(path.value.currency(), Currency::USD);
                            assert_eq!(path.value.amount(), net);
                            assert!(path.instrument.is_some());
                            assert!(path.measures.values().all(|value| value.is_finite()));
                            let aggregate = report
                                .aggregates
                                .iter()
                                .find(|entry| entry.instrument_id.as_str() == id)
                                .expect("aggregate for primitive");
                            assert_eq!(aggregate.net_quantity, quantity);
                            assert_eq!(aggregate.gross_quantity, 1.0);
                            assert_eq!(aggregate.net_value.currency(), Currency::USD);
                            assert_eq!(aggregate.gross_value.currency(), Currency::USD);
                            assert_eq!(aggregate.net_value.amount(), net);
                            assert_eq!(aggregate.gross_value.amount(), gross);
                        }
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
    for (depth, leg_count) in [(1, 9), (2, 8), (4, 6), (8, 2)] {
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
                        assert_eq!(details.leg_results.len(), leg_count);
                        if menu.is_empty() {
                            assert!(result.get_measures().is_empty());
                        } else {
                            for (index, &(_, quantity, _)) in LEGS[..9].iter().enumerate() {
                                let id = format!("LEG-{index}");
                                let delta = MetricId::composite(&MetricId::Delta, &[&id]);
                                assert_eq!(result.get_measures().get(&delta), Some(&quantity));
                            }
                        }
                    },
                );
            });
        }
    }
    for (depth, expected_net) in [(2, 74.0), (5, 299.0), (8, 524.0)] {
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
                    assert_eq!(value.amount(), expected_net);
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
