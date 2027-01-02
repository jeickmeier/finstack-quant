//! Growth of a scenario run with the number of operations, curves, bonds and specs.
//!
//! Read the time per element across sizes: a rising value means that a run no longer
//! grows linearly. `scenarios` measures one small scenario of each kind.

#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/scaling.rs"]
mod scaling;
#[path = "support/timing.rs"]
mod timing;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_scenarios::{CurveKind, OperationSpec, compose_scenarios};
use fixtures::{Inputs, USD_SOFR, compose_specs, spec};
use scaling::{
    bond_inputs, bond_spread_shock, hierarchy_hazard_market, hierarchy_market, lean_market,
    month_roll, par_cds_shock, rates_shock,
};
use timing::bench_apply;

fn scaling_same_curve_ops(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_same_curve_ops");
    let inputs = Inputs::market(lean_market());

    for n in [1_usize, 8, 24, 48] {
        let operations = (0..n)
            .map(|i| OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: USD_SOFR.into(),
                discount_curve_id: None,
                bp: 1.0 + i as f64,
            })
            .collect();
        let scenario = spec(&format!("same_curve_{n}"), operations);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            bench_apply(b, &scenario, &inputs)
        });
    }
    group.finish();
}

fn scaling_hierarchy_curves(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_hierarchy_curves");
    let scenario = rates_shock();

    for n in [16_usize, 64, 128] {
        let inputs = Inputs::market(hierarchy_market(n));
        group.throughput(Throughput::Elements(n as u64));
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            bench_apply(b, &scenario, &inputs)
        });
    }
    group.finish();
}

fn scaling_hierarchy_par_cds(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_hierarchy_par_cds_10_knots");
    group.sample_size(10);
    let scenario = par_cds_shock();

    for n in [2_usize, 4, 8] {
        let inputs = Inputs::market(hierarchy_hazard_market(n));
        group.throughput(Throughput::Elements(n as u64));
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            bench_apply(b, &scenario, &inputs)
        });
    }
    group.finish();
}

fn scaling_instrument_spread(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_instrument_spread");
    let scenario = bond_spread_shock();

    for n in [50_usize, 200, 500] {
        let inputs = bond_inputs(n, Some(0.0));
        timing::assert_spread(&scenario, &inputs, n, 25.0);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            bench_apply(b, &scenario, &inputs)
        });
    }
    group.finish();
}

fn scaling_time_roll_instruments(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_time_roll_instruments");
    group.sample_size(10);
    let scenario = month_roll();

    for n in [10_usize, 40, 80] {
        let inputs = bond_inputs(n, None);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            bench_apply(b, &scenario, &inputs)
        });
    }
    group.finish();
}

fn scaling_compose(c: &mut Criterion) {
    let mut group = c.benchmark_group("scaling_compose");

    for n in [10_usize, 50, 200] {
        let scenarios = compose_specs(n);
        group.throughput(Throughput::Elements(n as u64));
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            b.iter(|| {
                compose_scenarios("composed", black_box(scenarios.clone())).expect("compose")
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    scaling_same_curve_ops,
    scaling_hierarchy_curves,
    scaling_hierarchy_par_cds,
    scaling_instrument_spread,
    scaling_time_roll_instruments,
    scaling_compose,
);

criterion_main!(benches);
