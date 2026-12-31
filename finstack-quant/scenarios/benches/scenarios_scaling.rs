//! Growth of a scenario run with the number of operations, curves, bonds and specs.
//!
//! Read the time per element across sizes: a rising value means that a run no longer
//! grows linearly. `scenarios` measures one small scenario of each kind.

#[path = "support/fixtures.rs"]
mod fixtures;

use std::hint::black_box;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::hierarchy::{HierarchyTarget, MarketDataHierarchy};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::CurveId;
use finstack_quant_scenarios::{CurveKind, OperationSpec, TimeRollMode, compose_scenarios};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::pricer::InstrumentType;
use fixtures::{
    AS_OF, Inputs, USD_SOFR, bench_apply, calibrate_hazard, compose_specs, sample_bond, spec,
};

fn discount_curve(id: &str) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(AS_OF)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.25, 0.99),
            (0.5, 0.98),
            (1.0, 0.96),
            (2.0, 0.92),
            (5.0, 0.82),
            (10.0, 0.65),
            (30.0, 0.35),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn lean_market() -> MarketContext {
    MarketContext::new()
        .insert(discount_curve(USD_SOFR))
        .expect("insert market curve")
}

/// Hierarchy `{root}/USD/{id}` with one `target(id)` per leaf, loaded through serde.
fn single_branch_hierarchy(
    root: &str,
    ids: &[String],
    target: fn(CurveId) -> MarketDataTarget,
) -> MarketDataHierarchy {
    let leaves: Vec<serde_json::Value> = ids
        .iter()
        .map(|id| {
            serde_json::json!({
                "name": id,
                "node": { "targets": [target(CurveId::from(id.as_str()))] },
            })
        })
        .collect();
    serde_json::from_value(serde_json::json!({
        "roots": [{
            "name": root,
            "node": { "children": [{ "name": "USD", "node": { "children": leaves } }] },
        }]
    }))
    .expect("valid bench hierarchy")
}

/// `n` discount curves under `Rates/USD/*`, plus the same ids in the market.
fn hierarchy_market(n_curves: usize) -> MarketContext {
    let ids: Vec<String> = (0..n_curves).map(|i| format!("USD_DISC_{i}")).collect();
    let mut market = MarketContext::new();
    for id in &ids {
        market
            .insert_mut(discount_curve(id))
            .expect("insert market curve");
    }
    market.set_hierarchy(single_branch_hierarchy(
        "Rates",
        &ids,
        MarketDataTarget::DiscountCurve,
    ));
    market
}

/// `n` hazard curves under `Credit/USD/*`, plus one shared discount curve. Each hazard
/// curve has ten pillars, with spreads that rise from about 60 bp to 150 bp.
fn hierarchy_hazard_market(n_curves: usize) -> MarketContext {
    let ids: Vec<String> = (0..n_curves).map(|i| format!("USD_HAZARD_{i}")).collect();
    let discount = discount_curve(USD_SOFR);
    let mut market = lean_market();
    for (i, id) in ids.iter().enumerate() {
        let mut level = 50.0 + i as f64;
        let spreads = [
            "6M", "1Y", "2Y", "3Y", "4Y", "5Y", "7Y", "10Y", "15Y", "20Y",
        ]
        .map(|tenor| {
            level += 10.0;
            (tenor, level)
        });
        market
            .insert_mut(calibrate_hazard(AS_OF, &discount, id, 0.40, &spreads))
            .expect("insert market curve");
    }
    market.set_hierarchy(single_branch_hierarchy(
        "Credit",
        &ids,
        MarketDataTarget::HazardCurve,
    ));
    market
}

/// `n` bonds that mature in one to ten years.
fn sample_bonds(n: usize) -> Vec<Bond> {
    (0..n)
        .map(|i| sample_bond(&format!("BENCH-BOND-{i}"), 1 + (i % 10) as i32))
        .collect()
}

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
    let target = HierarchyTarget {
        path: vec!["Rates".into(), "USD".into()],
        tag_filter: None,
    };
    let scenario = spec(
        "hier_all",
        vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target,
            bp: 10.0,
            discount_curve_id: None,
        }],
    );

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
    let target = HierarchyTarget {
        path: vec!["Credit".into(), "USD".into()],
        tag_filter: None,
    };
    let scenario = spec(
        "hier_par_cds",
        vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            target,
            bp: 10.0,
            discount_curve_id: Some(USD_SOFR.into()),
        }],
    );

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
    let scenario = spec(
        "spread",
        vec![OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::Bond],
            bp: 25.0,
        }],
    );

    for n in [50_usize, 200, 500] {
        let inputs = Inputs {
            bonds: Some(sample_bonds(n)),
            ..Inputs::market(lean_market())
        };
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
    let scenario = spec(
        "roll",
        vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
        }],
    );

    for n in [10_usize, 40, 80] {
        let inputs = Inputs {
            bonds: Some(sample_bonds(n)),
            ..Inputs::market(lean_market())
        };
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
            b.iter(|| compose_scenarios(black_box(scenarios.clone())).expect("compose"));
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
