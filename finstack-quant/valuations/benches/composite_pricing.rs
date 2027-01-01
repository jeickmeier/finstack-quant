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
use std::hint::black_box;
use time::macros::date;
mod support;

/// Spot holdings of one unit each, long and short in turn, quoted from USD 75 upwards.
fn composite_with_legs(count: usize) -> CompositeInstrument {
    let legs = (0..count)
        .map(|index| {
            let id = format!("LEG-{index}");
            CompositeLegSpec::new(
                id.clone(),
                InstrumentJson::Equity(
                    Equity::new(id.clone(), id, Currency::USD, 1.0, "USD-OIS")
                        .with_quantity(1.0)
                        .with_quoted_spot(75.0 + index as f64),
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
            b.iter(|| {
                instrument
                    .value(black_box(&market), black_box(as_of))
                    .expect("benchmark valuation must succeed")
            });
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
                    |report| assert_eq!(report.paths.len(), count),
                );
            },
        );
    }
    group.finish();
}

// The same nine shares at every depth. Each extra level
// replaces two primitives with one nested composite.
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
                b.iter(|| {
                    instrument
                        .price_with_metrics(&market, as_of, &menu, PricingOptions::default())
                        .expect("nested composite price")
                });
            });
        }
    }
    for depth in [2, 5, 8] {
        let instrument = repeated_composite(depth);
        group.bench_function(BenchmarkId::new("value", depth), |b| {
            b.iter(|| {
                instrument
                    .value(black_box(&market), black_box(as_of))
                    .expect("nested PV")
            });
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
