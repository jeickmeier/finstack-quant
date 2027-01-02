//! Scenario P&L and replay benchmarks.
//!
//! These workflows value one book many times and reuse work between the valuations of a
//! request, which a benchmark of one valuation does not show.

#[path = "bench_common.rs"]
mod bench_common;

use bench_common::{
    BookTerms, base_date, build_market_context, create_market_context, create_portfolio,
};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_attribution::AttributionMethod;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::replay::{
    ReplayConfig, ReplayErrorPolicy, ReplayMode, ReplayTimeline, replay_portfolio,
};
use finstack_quant_portfolio::scenarios::scenario_pnl;
use finstack_quant_portfolio::valuation::{PortfolioValuationOptions, RequestedMetrics};
use finstack_quant_scenarios::{CurveKind, OperationSpec, ScenarioSpec};
use std::hint::black_box;
use time::macros::date;

fn full_workflow_matrix_enabled() -> bool {
    std::env::var("FINSTACK_PORTFOLIO_BENCH_FULL").is_ok_and(|value| value == "1")
}

/// Mixed book without credit positions. The hazard curve has no par quotes, which
/// spread risk needs.
fn workflow_book(num_positions: usize) -> Portfolio {
    create_portfolio(
        num_positions,
        &BookTerms {
            // After the last replay date, because attribution does not support an
            // observation published inside its window.
            variance_start: date!(2026 - 01 - 02),
            excluded: &["CDS_", "CDSOPTION_", "CDSTRANCHE_"],
            ..Default::default()
        },
    )
}

/// Parallel USD discount shocks in steps of 2.5 bp.
fn market_scenarios(count: usize) -> Vec<ScenarioSpec> {
    (0..count)
        .map(|index| ScenarioSpec {
            id: format!("rates_{index}"),
            name: None,
            description: None,
            operations: vec![OperationSpec::CurveParallelBp {
                curve_kind: CurveKind::Discount,
                curve_id: "USD-OIS".into(),
                discount_curve_id: None,
                bp: 2.5 * (index + 1) as f64,
            }],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        })
        .collect()
}

fn bench_scenario_pnl_workflows(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("portfolio_scenario_pnl_workflows");
    group.sample_size(10);
    let portfolio = workflow_book(120);
    let market = create_market_context();
    let config = FinstackConfig::default();
    let run = |scenarios: &[ScenarioSpec]| {
        scenario_pnl(
            black_box(&portfolio),
            black_box(scenarios),
            black_box(&market),
            black_box(&config),
        )
        .expect("scenario P&L")
    };

    let single = market_scenarios(1);
    group.bench_function(format!("single/{}pos", portfolio.positions().len()), |b| {
        b.iter(|| run(&single));
    });
    for scenario_count in [10usize, 100] {
        let scenarios = market_scenarios(scenario_count);
        group.bench_function(BenchmarkId::new("repeated_single", scenario_count), |b| {
            b.iter(|| {
                scenarios
                    .iter()
                    .map(|scenario| run(std::slice::from_ref(scenario)))
                    .collect::<Vec<_>>()
            });
        });
        group.bench_function(BenchmarkId::new("bounded_batch", scenario_count), |b| {
            b.iter(|| run(&scenarios));
        });
    }
    group.finish();
}

fn bench_scenario_pnl_scale(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("portfolio_scenario_pnl_scale");
    group.sample_size(10);
    let market = create_market_context();
    let config = FinstackConfig::default();
    let scenario = market_scenarios(1);
    let mut position_counts = vec![120usize];
    if full_workflow_matrix_enabled() {
        position_counts.push(3_000);
    }
    for position_count in position_counts {
        let portfolio = create_portfolio(position_count, &BookTerms::default());
        group.bench_function(
            BenchmarkId::from_parameter(format!("{position_count}pos")),
            |b| {
                b.iter(|| {
                    scenario_pnl(
                        black_box(&portfolio),
                        black_box(&scenario),
                        black_box(&market),
                        black_box(&config),
                    )
                    .expect("scenario P&L")
                });
            },
        );
    }
    group.finish();
}

/// Daily snapshots that alternate between the base market and a shifted one.
fn replay_timeline(snapshot_count: usize) -> ReplayTimeline {
    let snapshots = (0..snapshot_count)
        .map(|index| {
            let date = base_date() + time::Duration::days(index as i64);
            let shift = if index % 2 == 0 { 0. } else { 0.001 };
            (date, build_market_context(date, shift))
        })
        .collect();
    ReplayTimeline::new(snapshots).expect("ordered benchmark timeline")
}

fn bench_replay_workflows(criterion: &mut Criterion) {
    let mut group = criterion.benchmark_group("portfolio_replay_workflows");
    group.sample_size(10);
    let config = FinstackConfig::default();
    let pv_only = ReplayConfig {
        mode: ReplayMode::PvOnly,
        attribution_method: AttributionMethod::MetricsBased,
        valuation_options: PortfolioValuationOptions {
            strict_risk: false,
            metrics: RequestedMetrics::Only(Vec::new()),
        },
        on_error: ReplayErrorPolicy::Strict,
    };
    let metrics_attribution = ReplayConfig {
        mode: ReplayMode::FullAttribution,
        attribution_method: AttributionMethod::MetricsBased,
        valuation_options: PortfolioValuationOptions::default(),
        on_error: ReplayErrorPolicy::Strict,
    };

    let mut book_sizes = vec![40usize];
    if full_workflow_matrix_enabled() {
        book_sizes.push(300);
    }
    for position_count in book_sizes {
        let book = workflow_book(position_count);
        // Risk on the three convertibles takes about 90% of an attribution step, and
        // `portfolio_attribution` already times it.
        let mut positions = book.positions().to_vec();
        positions.retain(|position| !position.instrument_id.starts_with("CONV_"));
        let mut no_convertibles = book.clone();
        no_convertibles
            .set_positions(positions)
            .expect("book without convertibles");
        let attributed_count = no_convertibles.positions().len();
        for (name, options, portfolio, count, snapshot_counts) in [
            ("pv_only", &pv_only, &book, position_count, [20, 250]),
            (
                "metrics_attribution",
                &metrics_attribution,
                &no_convertibles,
                attributed_count,
                [20, 60],
            ),
        ] {
            for snapshots in snapshot_counts {
                let timeline = replay_timeline(snapshots);
                let shape = format!("{count}pos_{snapshots}snap");
                group.bench_function(BenchmarkId::new(name, shape), |b| {
                    b.iter(|| {
                        replay_portfolio(
                            black_box(portfolio),
                            black_box(&timeline),
                            black_box(options),
                            black_box(&config),
                        )
                        .expect("portfolio replay")
                    });
                });
            }
        }
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_scenario_pnl_workflows,
    bench_scenario_pnl_scale,
    bench_replay_workflows
);
criterion_main!(benches);
