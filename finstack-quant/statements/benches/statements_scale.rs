//! Growth of statement evaluation with paths, periods and formulas.
//!
//! `statements_operations` measures models of at most 24 periods and 50 nodes.

#[path = "support/models.rs"]
mod models;

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_statements::checks::{
    Check, CheckCategory, CheckContext, FormulaCheckSpec, Severity,
};
use finstack_quant_statements::evaluator::{Evaluator, MonteCarloConfig};
use models::{build_large_lbo_model, build_mc_model, build_rolling_model};
use std::hint::black_box;

// Monte Carlo scaling

fn bench_monte_carlo_scaling(c: &mut Criterion) {
    let model = build_mc_model();
    let mut group = c.benchmark_group("monte_carlo_scaling");
    group.sample_size(10);

    {
        let &n_paths = &1_000usize;
        group.throughput(Throughput::Elements(n_paths as u64));
        group.bench_with_input(
            BenchmarkId::from_parameter(n_paths),
            &n_paths,
            |b, &paths| {
                b.iter(|| {
                    let mut evaluator = Evaluator::new();
                    let config = MonteCarloConfig::new(
                        paths,
                        42,
                        model.nodes.keys().map(ToString::to_string),
                    );
                    black_box(
                        evaluator
                            .evaluate_monte_carlo(black_box(&model), &config, None)
                            .unwrap(),
                    )
                });
            },
        );
    }
    group.finish();
}

// Rolling-window scaling

fn bench_rolling_window_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("rolling_window_scaling");

    for n_periods in [24, 120] {
        let n_rolling = 25;
        let model = build_rolling_model(n_rolling, n_periods);
        let id = if n_periods == 24 {
            BenchmarkId::new("rolling_count", n_rolling)
        } else {
            BenchmarkId::new("long_history", n_periods)
        };
        group.throughput(Throughput::Elements((n_rolling * n_periods) as u64));
        group.bench_with_input(id, &model, |b, model| {
            b.iter(|| {
                let mut evaluator = Evaluator::new();
                black_box(evaluator.evaluate(black_box(model)).unwrap())
            });
        });
    }
    group.finish();
}

// Large LBO-shaped model

fn bench_large_lbo_model(c: &mut Criterion) {
    let mut group = c.benchmark_group("large_lbo_model");
    group.sample_size(10);

    {
        let &(n_nodes, n_months) = &(100usize, 60usize);
        let model = build_large_lbo_model(n_nodes, n_months);
        let label = format!("{}x{}", n_nodes, n_months);
        group.throughput(Throughput::Elements((n_nodes * n_months) as u64));
        group.bench_with_input(BenchmarkId::new("evaluate", &label), &model, |b, model| {
            b.iter(|| {
                let mut evaluator = Evaluator::new();
                black_box(evaluator.evaluate(black_box(model)).unwrap())
            });
        });
        let mut evaluator = Evaluator::new();
        let prepared = evaluator.prepare(&model).unwrap();
        group.bench_with_input(BenchmarkId::new("prepared", &label), &model, |b, model| {
            b.iter(|| {
                black_box(
                    evaluator
                        .evaluate_prepared(black_box(model), &prepared)
                        .unwrap(),
                )
            });
        });
    }
    group.finish();
}

// Formula checks on completed results

fn bench_formula_check_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("formula_check_scaling");
    for n_periods in [60usize, 120, 240] {
        let model = build_large_lbo_model(100, n_periods);
        let results = Evaluator::new().evaluate(&model).unwrap();
        let check = FormulaCheckSpec {
            id: "revenue_positive".into(),
            name: "Revenue positive".into(),
            category: CheckCategory::InternalConsistency,
            severity: Severity::Error,
            formula: "revenue > 0".into(),
            message_template: "Revenue was not positive in {period}".into(),
            mode: finstack_quant_statements::checks::FormulaCheckMode::Predicate,
            scope: finstack_quant_statements::checks::PeriodScope::AllPeriods,
            eligibility: None,
            tolerance: None,
        };
        let context = CheckContext::new(&model, &results);
        assert_eq!(check.execute(&context).unwrap().evaluated, n_periods);
        group.throughput(Throughput::Elements(n_periods as u64));
        group.bench_with_input(
            BenchmarkId::from_parameter(n_periods),
            &context,
            |b, context| {
                b.iter(|| black_box(check.execute(black_box(context)).unwrap()));
            },
        );
        let historical = FormulaCheckSpec {
            id: "ebitda_trend".into(),
            name: "EBITDA trend".into(),
            formula: "ebitda >= lag(ebitda, 1)".into(),
            eligibility: Some("revenue > cogs".into()),
            message_template: "EBITDA declined in {period}".into(),
            ..check
        };
        assert_eq!(historical.execute(&context).unwrap().evaluated, n_periods);
        group.bench_with_input(
            BenchmarkId::new("eligible_lag", n_periods),
            &context,
            |b, context| {
                b.iter(|| black_box(historical.execute(black_box(context)).unwrap()));
            },
        );
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_monte_carlo_scaling,
    bench_rolling_window_scaling,
    bench_large_lbo_model,
    bench_formula_check_scaling
);
criterion_main!(benches);
