//! Equity path-dependent Monte Carlo pricing benchmarks (autocallable and cliquet).

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::ModelKey;
use std::hint::black_box;

#[path = "../../benches/support/equity_mc.rs"]
mod equity_mc;
use equity_mc::{as_of, create_mc_market};
#[path = "support/exotics.rs"]
mod exotics;
use exotics::{autocallable_note, make_cliquet};
#[path = "../../benches/support/mod.rs"]
mod support;

fn bench_autocallable_mc(c: &mut Criterion) {
    let mut group = c.benchmark_group("autocallable_mc_10_knots");
    let as_of = as_of();
    let paths = 2_500_u64;
    group.throughput(Throughput::Elements(paths));
    group.bench_with_input(BenchmarkId::from_parameter(paths), &paths, |b, &paths| {
        let market = create_mc_market(as_of);
        let note = autocallable_note(paths as usize);
        assert_eq!(note.default_model(), ModelKey::MonteCarloGBM);
        support::bench(
            b,
            || {
                note.value(black_box(&market), black_box(as_of))
                    .expect("autocallable Monte Carlo price")
            },
            |value| assert!(value.amount().is_finite()),
        );
    });
    group.finish();
}

fn bench_cliquet_option_mc(c: &mut Criterion) {
    let mut group = c.benchmark_group("cliquet_option_mc");
    let as_of = as_of();
    let n_resets = 12;
    group.bench_with_input(
        BenchmarkId::from_parameter(format!("{n_resets}resets")),
        &n_resets,
        |b, &n_resets| {
            let market = create_mc_market(as_of);
            let option = make_cliquet(as_of, n_resets);
            assert_eq!(option.default_model(), ModelKey::MonteCarloGBM);
            support::bench(
                b,
                || {
                    option
                        .value(black_box(&market), black_box(as_of))
                        .expect("cliquet Monte Carlo price")
                },
                |value| assert!(value.amount().is_finite()),
            );
        },
    );
    group.finish();
}

criterion_group!(benches, bench_autocallable_mc, bench_cliquet_option_mc);
criterion_main!(benches);
