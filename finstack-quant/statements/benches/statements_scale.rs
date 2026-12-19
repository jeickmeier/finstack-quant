//! Production-scale benchmarks for `finstack-quant-statements`.
//!
//! Complements `statements_operations.rs` (which targets correctness-sized
//! models, 4–24 periods × ≤50 nodes) with the workload sizes encountered in
//! real LBO and credit work:
//!
//! - **`monte_carlo_scaling`** — 1,000 Monte Carlo paths. Surfaces
//!   per-path overhead (forecast cache rebuilds, accumulator merges) that is
//!   invisible at small path counts.
//! - **`rolling_window_scaling`** — N rolling-aggregate formulas referencing
//!   the same node over short and long histories.
//! - **`large_lbo_model`** — fresh and prepared evaluations of the same
//!   100-node, five-year monthly model.
//! - **`formula_check_scaling`** — current and historical checks on a wide
//!   statement over progressively longer timelines.
//!
//! Run with `cargo bench -p finstack-quant-statements --bench statements_scale`.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::{
    Check, CheckCategory, CheckContext, CheckOutcome, FormulaCheckSpec, Severity,
};
use finstack_quant_statements::evaluator::{Evaluator, MonteCarloConfig};
use finstack_quant_statements::types::{
    AmountOrScalar, FinancialModelSpec, ForecastMethod, ForecastSpec,
};
use indexmap::IndexMap;
use std::hint::black_box;

// Monte Carlo scaling

/// Build a small forecast model that exercises the Monte Carlo path loop.
fn build_mc_model() -> FinancialModelSpec {
    let actual_q = PeriodId::quarter(2024, 4).expect("valid period fixture");
    let mut params = IndexMap::new();
    params.insert("mean".into(), serde_json::json!(0.05));
    params.insert("std_dev".into(), serde_json::json!(0.02));
    params.insert("seed".into(), serde_json::json!("42"));

    {
        let mut model_builder = ModelBuilder::new("mc-model");
        model_builder
            .periods("2024Q4..2026Q4", Some("2024Q4"))
            .unwrap();
        model_builder.value("revenue", &[(actual_q, AmountOrScalar::scalar(100.0))]);
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(ForecastMethod::Normal, params).unwrap(),
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder.build().unwrap()
    }
}

fn bench_monte_carlo_scaling(c: &mut Criterion) {
    let model = build_mc_model();
    let mut group = c.benchmark_group("monte_carlo_scaling");
    group.sample_size(10); // long runs — keep the matrix wall-clock manageable

    {
        let &n_paths = &1_000usize;
        let config =
            MonteCarloConfig::new(n_paths, 42, model.nodes.keys().map(ToString::to_string));
        let paths = Evaluator::new()
            .evaluate_monte_carlo(&model, &config, None)
            .unwrap();
        // Python c1/SHA-256 keyed PCG XSL-RR 128/64 and Box-Muller, seeds 42.
        // Eight additive normal increments per path, then inclusive R-7
        // quantiles across 1,000 terminal values. Allow binary64 summation noise.
        let q4 = PeriodId::quarter(2026, 4).unwrap();
        for (p, expected) in [
            (0.05, 100.306_214_874_611_48),
            (0.50, 100.400_758_863_193_99),
            (0.95, 100.494_872_972_221_44),
        ] {
            let value = paths.percentile_by_period("revenue", p).unwrap()[&q4];
            assert!((value - expected).abs() < 1e-10, "p={p} got {value}");
        }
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

/// Build a model with a single value series plus N rolling-aggregate formulas
/// that all reference it.
fn build_rolling_model(n_rolling: usize, n_periods: usize) -> FinancialModelSpec {
    let revenue_values: Vec<(PeriodId, AmountOrScalar)> = (0..n_periods)
        .map(|i| {
            let period = PeriodId::quarter(2020 + (i / 4) as i32, ((i % 4) + 1) as u8)
                .expect("valid period fixture");
            (period, AmountOrScalar::scalar(100.0 + i as f64))
        })
        .collect();

    let period_range = format!(
        "2020Q1..{}Q{}",
        2020 + ((n_periods - 1) / 4) as i32,
        ((n_periods - 1) % 4) + 1
    );

    let mut builder = {
        let mut model_builder = ModelBuilder::new("rolling");
        model_builder.periods(&period_range, None).unwrap();
        model_builder.value("revenue", &revenue_values);
        model_builder
    };

    for i in 0..n_rolling {
        let window = (i % 6) + 2; // mix of window sizes 2..=7
        builder
            .compute(
                format!("rolling_{}", i),
                format!("rolling_mean(revenue, {})", window),
            )
            .unwrap();
    }

    builder.build().unwrap()
}

fn bench_rolling_window_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("rolling_window_scaling");

    for (n_periods, last_year, mean) in [(24, 2025, 122.5), (120, 2049, 218.5)] {
        let n_rolling = 25;
        let model = build_rolling_model(n_rolling, n_periods);
        // Last two quarter pairs are 122, 123 and 218, 219.
        let q4 = PeriodId::quarter(last_year, 4).unwrap();
        assert_eq!(
            Evaluator::new()
                .evaluate(&model)
                .unwrap()
                .get("rolling_0", &q4),
            Some(mean)
        );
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

/// Build a realistic-shaped LBO/operating model: monthly periods over five
/// years, ~100 derived nodes referencing a small shared driver set.
fn build_large_lbo_model(n_nodes: usize, n_months: usize) -> FinancialModelSpec {
    // Build a monthly period range like "2024M01..2028M12".
    let last_year = 2024 + ((n_months - 1) / 12) as i32;
    let last_month = ((n_months - 1) % 12) + 1;
    let period_range = format!("2024M01..{}M{:02}", last_year, last_month);

    let revenue_values: Vec<(PeriodId, AmountOrScalar)> = (0..n_months)
        .map(|i| {
            let period = PeriodId::month(2024 + (i / 12) as i32, ((i % 12) + 1) as u8)
                .expect("valid period fixture");
            (
                period,
                AmountOrScalar::scalar(1_000_000.0 + i as f64 * 1_000.0),
            )
        })
        .collect();

    let mut builder = {
        let mut model_builder = ModelBuilder::new("lbo");
        model_builder.periods(&period_range, None).unwrap();
        model_builder.value("revenue", &revenue_values);
        model_builder
    };

    // Three shared drivers + (n_nodes - 4) derived metrics that fan out from
    // the driver set. Mirrors the typical LBO shape: a handful of P&L drivers
    // feeding many ratio / margin / coverage outputs.
    builder
        .compute("cogs", "revenue * 0.55")
        .unwrap()
        .compute("opex", "revenue * 0.20")
        .unwrap()
        .compute("ebitda", "revenue - cogs - opex")
        .unwrap();

    for i in 0..n_nodes.saturating_sub(4) {
        let formula = match i % 5 {
            0 => format!("ebitda * {}", 0.01 + 0.001 * i as f64),
            1 => format!("revenue / {}", 1.0 + 0.001 * i as f64),
            2 => format!("rolling_mean(ebitda, 3) + {}", i as f64),
            3 => format!("lag(ebitda, 1) * {}", 0.5 + 0.001 * i as f64),
            _ => format!("ebitda - cogs * {}", 0.001 * i as f64),
        };
        builder.compute(format!("derived_{}", i), formula).unwrap();
    }

    builder.build().unwrap()
}

fn bench_large_lbo_model(c: &mut Criterion) {
    let mut group = c.benchmark_group("large_lbo_model");
    group.sample_size(10);

    {
        let &(n_nodes, n_months) = &(100usize, 60usize);
        let model = build_large_lbo_model(n_nodes, n_months);
        // Last month has 1,059,000 of revenue and a 25% margin.
        let last = PeriodId::month(2028, 12).unwrap();
        assert_eq!(
            Evaluator::new()
                .evaluate(&model)
                .unwrap()
                .get("ebitda", &last),
            Some(264_750.0)
        );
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
        assert_eq!(
            Evaluator::new()
                .evaluate_prepared(&model, &prepared)
                .unwrap()
                .get("ebitda", &last),
            Some(264_750.0)
        );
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
        let current = check.execute(&context).unwrap();
        assert_eq!(current.outcome, CheckOutcome::Pass);
        assert_eq!(current.evaluated, n_periods);
        assert!(current.findings.is_empty());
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
        // All months are eligible and EBITDA rises throughout. Only the
        // first observation lacks the previous month needed by the check.
        let trend = historical.execute(&context).unwrap();
        assert_eq!(trend.evaluated, n_periods);
        assert_eq!(trend.outcome, CheckOutcome::Incomplete);
        assert_eq!(trend.findings.len(), 1);
        assert!(trend.findings[0].coverage);
        assert_eq!(
            trend.findings[0].period,
            Some(PeriodId::month(2024, 1).unwrap())
        );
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
