//! Statement operations benchmarks.
//!
//! Measures performance of statement modeling operations:
//! - Model building (periods, nodes, formulas)
//! - Model evaluation (simple to complex models)
//! - DSL parsing and compilation
//! - Forecast methods (forward fill, growth, seasonal, etc.)
//! - Registry operations
//! - Capital structure integration
//! - Results export (table conversion)
//!
//! Covers the main public APIs of finstack-quant-statements to track performance
//! characteristics and regression over time.

use criterion::{Criterion, criterion_group, criterion_main};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::registry::Registry;
use finstack_quant_statements::types::{
    AmountOrScalar, FinancialModelSpec, ForecastMethod, ForecastSpec,
};
use indexmap::IndexMap;
use std::hint::black_box;

// Model Building Benchmarks

fn bench_model_building(c: &mut Criterion) {
    let mut group = c.benchmark_group("model_building");

    // Simple model with value nodes
    group.bench_function("simple_value_model", |b| {
        b.iter(|| {
            let mut model_builder = ModelBuilder::new("test");
            model_builder.periods("2025Q1..Q4", None).unwrap();
            model_builder.value(
                "revenue",
                &[
                    (
                        PeriodId::quarter(2025, 1).expect("valid period fixture"),
                        AmountOrScalar::scalar(100_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 2).expect("valid period fixture"),
                        AmountOrScalar::scalar(110_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 3).expect("valid period fixture"),
                        AmountOrScalar::scalar(120_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 4).expect("valid period fixture"),
                        AmountOrScalar::scalar(130_000.0),
                    ),
                ],
            );
            model_builder.build().unwrap()
        })
    });

    // Model with computed nodes
    group.bench_function("computed_nodes_model", |b| {
        b.iter(|| {
            let mut model_builder = ModelBuilder::new("test");
            model_builder.periods("2025Q1..Q4", None).unwrap();
            model_builder.value(
                "revenue",
                &[
                    (
                        PeriodId::quarter(2025, 1).expect("valid period fixture"),
                        AmountOrScalar::scalar(100_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 2).expect("valid period fixture"),
                        AmountOrScalar::scalar(110_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 3).expect("valid period fixture"),
                        AmountOrScalar::scalar(120_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 4).expect("valid period fixture"),
                        AmountOrScalar::scalar(130_000.0),
                    ),
                ],
            );
            model_builder.compute("cogs", "revenue * 0.6").unwrap();
            model_builder
                .compute("gross_profit", "revenue - cogs")
                .unwrap();
            model_builder.compute("opex", "revenue * 0.2").unwrap();
            model_builder
                .compute("ebitda", "gross_profit - opex")
                .unwrap();
            model_builder.build().unwrap()
        })
    });

    // Large model with many nodes
    group.bench_function("large_model_50_nodes", |b| {
        b.iter(|| {
            let mut builder = {
                let mut model_builder = ModelBuilder::new("test");
                model_builder.periods("2025Q1..Q4", None).unwrap();
                model_builder.value(
                    "revenue",
                    &[
                        (
                            PeriodId::quarter(2025, 1).expect("valid period fixture"),
                            AmountOrScalar::scalar(100_000.0),
                        ),
                        (
                            PeriodId::quarter(2025, 2).expect("valid period fixture"),
                            AmountOrScalar::scalar(110_000.0),
                        ),
                        (
                            PeriodId::quarter(2025, 3).expect("valid period fixture"),
                            AmountOrScalar::scalar(120_000.0),
                        ),
                        (
                            PeriodId::quarter(2025, 4).expect("valid period fixture"),
                            AmountOrScalar::scalar(130_000.0),
                        ),
                    ],
                );
                model_builder
            };

            // Add 49 computed nodes (50 total including revenue)
            for i in 1..50 {
                builder
                    .compute(
                        format!("metric_{}", i),
                        format!("revenue * {}", 0.01 * i as f64),
                    )
                    .unwrap();
            }

            builder.build().unwrap()
        })
    });

    group.finish();
}

// Model Evaluation Benchmarks

fn bench_model_evaluation(c: &mut Criterion) {
    let q4 = PeriodId::quarter(2025, 4).unwrap();
    let mut group = c.benchmark_group("model_evaluation");

    // Simple value-only model
    let simple_model = {
        let mut model_builder = ModelBuilder::new("simple");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(120_000.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(130_000.0),
                ),
            ],
        );
        model_builder.build().unwrap()
    };

    // The final reported quarter is the fourth input.
    assert_eq!(
        Evaluator::new()
            .evaluate(&simple_model)
            .unwrap()
            .get("revenue", &q4),
        Some(130_000.0)
    );
    group.bench_function("evaluate_value_only", |b| {
        b.iter(|| {
            let mut evaluator = Evaluator::new();
            black_box(evaluator.evaluate(&simple_model).unwrap())
        })
    });

    // Model with calculations
    let calc_model = {
        let mut model_builder = ModelBuilder::new("calc");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(120_000.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(130_000.0),
                ),
            ],
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder.compute("opex", "revenue * 0.2").unwrap();
        model_builder
            .compute("ebitda", "gross_profit - opex")
            .unwrap();
        model_builder.build().unwrap()
    };

    // The two expense margins leave 20% of Q4 sales.
    assert_eq!(
        Evaluator::new()
            .evaluate(&calc_model)
            .unwrap()
            .get("ebitda", &q4),
        Some(26_000.0)
    );
    group.bench_function("evaluate_with_calculations", |b| {
        b.iter(|| {
            let mut evaluator = Evaluator::new();
            black_box(evaluator.evaluate(&calc_model).unwrap())
        })
    });

    // P&L model with time-series functions
    let ts_model = {
        let mut model_builder = ModelBuilder::new("timeseries");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(120_000.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(130_000.0),
                ),
            ],
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder.compute("opex", "revenue * 0.2").unwrap();
        model_builder
            .compute("ebitda", "gross_profit - opex")
            .unwrap();
        model_builder
            .compute("revenue_growth", "pct_change(revenue)")
            .unwrap();
        model_builder
            .compute("revenue_qoq", "diff(revenue)")
            .unwrap();
        model_builder
            .compute("revenue_ttm", "rolling_sum(revenue, 4)")
            .unwrap();
        model_builder
            .compute("revenue_avg_3q", "rolling_mean(revenue, 3)")
            .unwrap();
        model_builder.build().unwrap()
    };

    // The four reported quarters range from 100k to 130k.
    assert_eq!(
        Evaluator::new()
            .evaluate(&ts_model)
            .unwrap()
            .get("revenue_ttm", &q4),
        Some(460_000.0)
    );
    group.bench_function("evaluate_with_timeseries", |b| {
        b.iter(|| {
            let mut evaluator = Evaluator::new();
            black_box(evaluator.evaluate(&ts_model).unwrap())
        })
    });

    // Large model
    let mut large_builder = {
        let mut model_builder = ModelBuilder::new("large");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(120_000.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(130_000.0),
                ),
            ],
        );
        model_builder
    };

    for i in 1..50 {
        large_builder
            .compute(
                format!("metric_{}", i),
                format!("revenue * {}", 0.01 * i as f64),
            )
            .unwrap();
    }
    let large_model = large_builder.build().unwrap();

    // The last metric represents 49% of Q4 sales.
    assert_eq!(
        Evaluator::new()
            .evaluate(&large_model)
            .unwrap()
            .get("metric_49", &q4),
        Some(63_700.0)
    );
    group.bench_function("evaluate_50_nodes", |b| {
        b.iter(|| {
            let mut evaluator = Evaluator::new();
            black_box(evaluator.evaluate(&large_model).unwrap())
        })
    });

    // Model with many periods
    let mut monthly_values = Vec::new();
    for m in 1..=24 {
        monthly_values.push((
            PeriodId::month(2025 + (m - 1) / 12, (((m - 1) % 12) + 1) as u8)
                .expect("valid period fixture"),
            AmountOrScalar::scalar(100_000.0 + m as f64 * 1000.0),
        ));
    }

    let monthly_model = {
        let mut model_builder = ModelBuilder::new("monthly");
        model_builder.periods("2025M01..2026M12", None).unwrap();
        model_builder.value("revenue", &monthly_values);
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder
            .compute("revenue_ttm", "rolling_sum(revenue, 12)")
            .unwrap();
        model_builder.build().unwrap()
    };

    // The last twelve monthly amounts run from 113k through 124k.
    assert_eq!(
        Evaluator::new()
            .evaluate(&monthly_model)
            .unwrap()
            .get("revenue_ttm", &PeriodId::month(2026, 12).unwrap()),
        Some(1_422_000.0)
    );
    group.bench_function("evaluate_24_periods", |b| {
        b.iter(|| {
            let mut evaluator = Evaluator::new();
            black_box(evaluator.evaluate(&monthly_model).unwrap())
        })
    });

    group.finish();
}

// DSL Parsing and Compilation Benchmarks

fn bench_dsl_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("dsl_operations");

    group.bench_function("parse_simple_formula", |b| {
        b.iter(|| {
            black_box(finstack_quant_statements::dsl::parse_formula("revenue * 0.6").unwrap())
        })
    });

    group.bench_function("parse_complex_formula", |b| {
        b.iter(|| {
            black_box(
                finstack_quant_statements::dsl::parse_formula(
                    "(revenue - cogs) * (1 - tax_rate) + interest_income",
                )
                .unwrap(),
            )
        })
    });

    group.bench_function("parse_timeseries_formula", |b| {
        b.iter(|| {
            black_box(
                finstack_quant_statements::dsl::parse_formula(
                    "rolling_mean(revenue, 4) * pct_change(revenue) + lag(revenue, 1)",
                )
                .unwrap(),
            )
        })
    });

    // Compile to core expression
    let ast = finstack_quant_statements::dsl::parse_formula("revenue * 0.6").unwrap();

    group.bench_function("compile_simple_ast", |b| {
        b.iter(|| black_box(finstack_quant_statements::dsl::compile(&ast).unwrap()))
    });

    let complex_ast = finstack_quant_statements::dsl::parse_formula(
        "(revenue - cogs) * (1 - tax_rate) + interest_income",
    )
    .unwrap();

    group.bench_function("compile_complex_ast", |b| {
        b.iter(|| black_box(finstack_quant_statements::dsl::compile(&complex_ast).unwrap()))
    });

    group.finish();
}

// Forecast Method Benchmarks

fn bench_forecast_methods(c: &mut Criterion) {
    let q4 = PeriodId::quarter(2025, 4).unwrap();
    let mut group = c.benchmark_group("forecast_methods");

    // Forward fill
    let ff_model = {
        let mut model_builder = ModelBuilder::new("forward_fill");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast("revenue", ForecastSpec::forward_fill());
        model_builder.build().unwrap()
    };

    // A constant series retains the only observation.
    assert_eq!(
        Evaluator::new()
            .evaluate(&ff_model)
            .unwrap()
            .get("revenue", &q4),
        Some(100_000.0)
    );
    group.bench_function("forecast_forward_fill", |b| {
        b.iter(|| {
            let mut evaluator = Evaluator::new();
            black_box(evaluator.evaluate(&ff_model).unwrap())
        })
    });

    // Growth rate
    let growth_model = {
        let mut model_builder = ModelBuilder::new("growth");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast("revenue", ForecastSpec::growth(0.05));
        model_builder.build().unwrap()
    };

    // Three quarters of 5% compound growth from 100k.
    // One micro-dollar allows binary64 rounding in the forecast checks.
    assert!(
        (Evaluator::new()
            .evaluate(&growth_model)
            .unwrap()
            .get("revenue", &q4)
            .unwrap()
            - 115_762.5)
            .abs()
            < 1e-6
    );
    group.bench_function("forecast_growth_rate", |b| {
        b.iter(|| {
            let mut evaluator = Evaluator::new();
            black_box(evaluator.evaluate(&growth_model).unwrap())
        })
    });

    // Seasonal pattern
    let mut seasonal_params = IndexMap::new();
    seasonal_params.insert(
        "historical".into(),
        serde_json::json!([
            100_000.0, 110_000.0, 120_000.0, 110_000.0, 105_000.0, 115_000.0, 125_000.0, 115_000.0
        ]),
    );
    seasonal_params.insert("season_length".into(), serde_json::json!(4));
    seasonal_params.insert("mode".into(), serde_json::json!("multiplicative"));

    let seasonal_model = {
        let mut model_builder = ModelBuilder::new("seasonal");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(ForecastMethod::Seasonal, seasonal_params).unwrap(),
        );
        model_builder.build().unwrap()
    };

    // Offline worksheet with centered quarterly trend rising 1,250 per quarter
    // to 116,875 and the third of four mean-one seasonal ratios.
    assert!(
        (Evaluator::new()
            .evaluate(&seasonal_model)
            .unwrap()
            .get("revenue", &q4)
            .unwrap()
            - 126_609.260_128_691_17)
            .abs()
            < 1e-6
    );
    group.bench_function("forecast_seasonal", |b| {
        b.iter(|| {
            let mut evaluator = Evaluator::new();
            black_box(evaluator.evaluate(&seasonal_model).unwrap())
        })
    });

    // Log-normal distribution (deterministic with seed)
    let lognormal_model = {
        let mut model_builder = ModelBuilder::new("lognormal");
        model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
        model_builder.value(
            "revenue",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast("revenue", ForecastSpec::log_normal(0.05, 0.10, 42));
        model_builder.build().unwrap()
    };

    // Independent Python V1 c1/SHA-256, PCG XSL-RR 128/64, Box-Muller
    // worksheet, revenue stream 42 with three log increments at drift .045.
    assert!(
        (Evaluator::new()
            .evaluate(&lognormal_model)
            .unwrap()
            .get("revenue", &q4)
            .unwrap()
            - 110_162.893_356_593_17)
            .abs()
            < 1e-6
    );
    group.bench_function("forecast_lognormal", |b| {
        b.iter(|| {
            let mut evaluator = Evaluator::new();
            black_box(evaluator.evaluate(&lognormal_model).unwrap())
        })
    });

    group.finish();
}

// Registry Benchmarks

fn bench_registry_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("registry_operations");

    // Load registry
    group.bench_function("create_empty_registry", |b| {
        b.iter(|| black_box(Registry::new()))
    });

    // Load builtins
    group.bench_function("load_builtin_metrics", |b| {
        b.iter(|| {
            let mut registry = Registry::new();
            registry.load_builtins().unwrap();
            black_box(registry)
        })
    });

    // Lookup metrics
    let mut registry = Registry::new();
    registry.load_builtins().unwrap();

    group.bench_function("lookup_metric", |b| {
        b.iter(|| black_box(registry.get("fin.gross_margin").unwrap()))
    });

    group.bench_function("check_metric_exists", |b| {
        b.iter(|| black_box(registry.has("fin.gross_margin")))
    });

    group.finish();
}

// Results Export Benchmarks

fn bench_results_export(c: &mut Criterion) {
    let mut group = c.benchmark_group("results_export");

    // Small model export
    let small_model = {
        let mut model_builder = ModelBuilder::new("small");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(120_000.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(130_000.0),
                ),
            ],
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let small_results = evaluator.evaluate(&small_model).unwrap();
    // 40% margin on Q4 sales.
    assert_eq!(
        small_results.get("gross_profit", &PeriodId::quarter(2025, 4).unwrap()),
        Some(52_000.0)
    );

    group.bench_function("export_to_long_table", |b| {
        b.iter(|| black_box(small_results.to_table_long().unwrap()))
    });

    group.bench_function("export_to_wide_table", |b| {
        b.iter(|| black_box(small_results.to_table_wide().unwrap()))
    });

    // Large model export
    let mut large_builder = {
        let mut model_builder = ModelBuilder::new("large");
        model_builder.periods("2025M01..2026M12", None).unwrap();
        model_builder
    };

    let mut monthly_values = Vec::new();
    for m in 1..=24 {
        monthly_values.push((
            PeriodId::month(2025 + (m - 1) / 12, (((m - 1) % 12) + 1) as u8)
                .expect("valid period fixture"),
            AmountOrScalar::scalar(100_000.0 + m as f64 * 1000.0),
        ));
    }

    large_builder.value("revenue", &monthly_values);

    for i in 1..=20 {
        large_builder
            .compute(
                format!("metric_{}", i),
                format!("revenue * {}", 0.05 * i as f64),
            )
            .unwrap();
    }

    let large_model = large_builder.build().unwrap();
    let mut evaluator = Evaluator::new();
    let large_results = evaluator.evaluate(&large_model).unwrap();
    // The final metric is 100% of December revenue.
    assert_eq!(
        large_results.get("metric_20", &PeriodId::month(2026, 12).unwrap()),
        Some(124_000.0)
    );

    group.bench_function("export_large_to_long_table", |b| {
        b.iter(|| black_box(large_results.to_table_long().unwrap()))
    });

    group.bench_function("export_large_to_wide_table", |b| {
        b.iter(|| black_box(large_results.to_table_wide().unwrap()))
    });

    group.finish();
}

// Serialization Benchmarks

fn bench_serialization(c: &mut Criterion) {
    let mut group = c.benchmark_group("serialization");

    let model = {
        let mut model_builder = ModelBuilder::new("serialize_test");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(100_000.0),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::scalar(110_000.0),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::scalar(120_000.0),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::scalar(130_000.0),
                ),
            ],
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder.compute("opex", "revenue * 0.2").unwrap();
        model_builder
            .compute("ebitda", "gross_profit - opex")
            .unwrap();
        model_builder.build().unwrap()
    };

    group.bench_function("serialize_model_to_json", |b| {
        b.iter(|| black_box(serde_json::to_string(&model).unwrap()))
    });

    let json = serde_json::to_string(&model).unwrap();

    group.bench_function("deserialize_model_from_json", |b| {
        b.iter(|| black_box(serde_json::from_str::<FinancialModelSpec>(&json).unwrap()))
    });

    group.finish();
}

// Full End-to-End Benchmarks

fn bench_end_to_end(c: &mut Criterion) {
    let q4 = PeriodId::quarter(2025, 4).unwrap();
    let mut group = c.benchmark_group("end_to_end");

    // Simple P&L model
    let simple_pl_model = || {
        let model = {
            let mut model_builder = ModelBuilder::new("pl");
            model_builder.periods("2025Q1..Q4", Some("2025Q2")).unwrap();
            model_builder.value(
                "revenue",
                &[
                    (
                        PeriodId::quarter(2025, 1).expect("valid period fixture"),
                        AmountOrScalar::scalar(1_000_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 2).expect("valid period fixture"),
                        AmountOrScalar::scalar(1_100_000.0),
                    ),
                ],
            );
            model_builder.forecast("revenue", ForecastSpec::growth(0.05));
            model_builder.compute("cogs", "revenue * 0.6").unwrap();
            model_builder
                .compute("gross_profit", "revenue - cogs")
                .unwrap();
            model_builder.compute("opex", "revenue * 0.15").unwrap();
            model_builder
                .compute("ebitda", "gross_profit - opex")
                .unwrap();
            model_builder.compute("margin", "ebitda / revenue").unwrap();
            model_builder.build().unwrap()
        };

        let mut evaluator = Evaluator::new();
        evaluator.evaluate(&model).unwrap()
    };
    // Q2 sales grown twice at 5% with a 25% EBITDA margin.
    // A micro-dollar absorbs only floating-point rounding.
    assert!((simple_pl_model().get("ebitda", &q4).unwrap() - 303_187.50).abs() < 1e-6);
    group.bench_function("simple_pl_model", |b| {
        b.iter(|| black_box(simple_pl_model()))
    });

    // Complex financial model
    let complex_financial_model = || {
        let mut seasonal_params = IndexMap::new();
        seasonal_params.insert(
            "historical".into(),
            serde_json::json!([
                1_000_000.0,
                1_100_000.0,
                1_200_000.0,
                1_150_000.0,
                1_050_000.0,
                1_150_000.0,
                1_250_000.0,
                1_200_000.0
            ]),
        );
        seasonal_params.insert("season_length".into(), serde_json::json!(4));
        seasonal_params.insert("mode".into(), serde_json::json!("multiplicative"));

        let model = {
            let mut model_builder = ModelBuilder::new("complex");
            model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
            model_builder.value(
                "revenue",
                &[(
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::scalar(1_000_000.0),
                )],
            );
            model_builder.forecast(
                "revenue",
                ForecastSpec::from_params(ForecastMethod::Seasonal, seasonal_params).unwrap(),
            );
            model_builder.compute("cogs", "revenue * 0.6").unwrap();
            model_builder
                .compute("gross_profit", "revenue - cogs")
                .unwrap();
            model_builder.compute("opex", "revenue * 0.15").unwrap();
            model_builder.compute("depreciation", "10000").unwrap();
            model_builder
                .compute("ebitda", "gross_profit - opex")
                .unwrap();
            model_builder
                .compute("ebit", "ebitda - depreciation")
                .unwrap();
            model_builder.compute("interest_expense", "50000").unwrap();
            model_builder
                .compute("ebt", "ebit - interest_expense")
                .unwrap();
            model_builder.compute("tax_expense", "ebt * 0.21").unwrap();
            model_builder
                .compute("net_income", "ebt - tax_expense")
                .unwrap();
            model_builder
                .compute("revenue_growth", "pct_change(revenue)")
                .unwrap();
            model_builder
                .compute("revenue_ttm", "rolling_sum(revenue, 4)")
                .unwrap();
            model_builder
                .compute("ebitda_margin", "ebitda / revenue")
                .unwrap();
            model_builder.build().unwrap()
        };

        let mut evaluator = Evaluator::new();
        evaluator.evaluate(&model).unwrap()
    };
    // Offline seasonal worksheet gives Q4 sales of 1,265,859.856241.
    // Apply a 25% EBITDA margin, 60k in costs and 21% tax.
    // A micro-dollar absorbs only floating-point rounding.
    assert!(
        (complex_financial_model().get("net_income", &q4).unwrap() - 202_607.321_607_597_96).abs()
            < 1e-6
    );
    group.bench_function("complex_financial_model", |b| {
        b.iter(|| black_box(complex_financial_model()))
    });

    group.finish();
}

// Criterion Configuration

criterion_group!(
    benches,
    bench_model_building,
    bench_model_evaluation,
    bench_dsl_operations,
    bench_forecast_methods,
    bench_registry_operations,
    bench_results_export,
    bench_serialization,
    bench_end_to_end
);

criterion_main!(benches);
