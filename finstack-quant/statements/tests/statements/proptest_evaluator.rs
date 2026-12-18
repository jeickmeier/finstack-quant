//! Property-based tests for evaluator determinism.
//!
//! Verifies that evaluation produces consistent results.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, ForecastSpec};
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence::WithSource;

proptest! {
    #![proptest_config(ProptestConfig::with_failure_persistence(
        WithSource("proptest-regressions")
    ))]
    /// Test that evaluating the same model multiple times produces identical results
    #[test]
    fn evaluation_is_deterministic(
        revenue_q1 in 100_000.0..1_000_000.0,
        revenue_q2 in 100_000.0..1_000_000.0,
        cogs_multiplier in 0.4..0.8,
    ) {
        let model = {
            let mut model_builder = ModelBuilder::new("proptest");
            model_builder.periods("2025Q1..Q2", None).unwrap();
            model_builder.value("revenue", &[
                (PeriodId::quarter(2025, 1).expect("valid period fixture"), AmountOrScalar::scalar(revenue_q1)),
                (PeriodId::quarter(2025, 2).expect("valid period fixture"), AmountOrScalar::scalar(revenue_q2)),
            ]);
            model_builder.compute("cogs", format!("revenue * {}", cogs_multiplier)).unwrap();
            model_builder.compute("gross_profit", "revenue - cogs").unwrap();
            model_builder.build().unwrap()
        };

        // Evaluate 10 times
        let mut results_vec = Vec::new();
        for _ in 0..10 {
            let mut evaluator = Evaluator::new();
            let results = evaluator.evaluate(&model).unwrap();
            results_vec.push(results);
        }

        for (q, expected_revenue) in [(1, revenue_q1), (2, revenue_q2)] {
            let period = PeriodId::quarter(2025, q).unwrap();
            let first = results_vec[0].get("gross_profit", &period).expect("profit");
            for run in &results_vec {
                prop_assert_eq!(run.get("revenue", &period), Some(expected_revenue));
                prop_assert_eq!(run.get("gross_profit", &period), Some(first));
            }
        }
    }

    /// Test that DAG construction is deterministic
    #[test]
    fn dag_construction_deterministic(
        num_nodes in 3usize..10usize,
    ) {
        // Build a model with a chain of dependent nodes
        let mut builder = {
            let mut model_builder = ModelBuilder::new("dag_test");
            model_builder.periods("2025Q1..Q1", None).unwrap();
            model_builder.value("base", &[(PeriodId::quarter(2025, 1).expect("valid period fixture"), AmountOrScalar::scalar(100.0))]);
            model_builder
        };

        for i in 1..num_nodes {
            let prev = if i == 1 { "base".to_string() } else { format!("node_{}", i - 1) };
            builder.compute(format!("node_{}", i), format!("{} * 1.1", prev)).unwrap();
        }

        let model = builder.build().unwrap();

        // Build DAG multiple times
        let dag1 = finstack_quant_statements::evaluator::DependencyGraph::from_model(&model).unwrap();
        let dag2 = finstack_quant_statements::evaluator::DependencyGraph::from_model(&model).unwrap();

        // Dependencies should be identical
        prop_assert_eq!(dag1.dependencies.len(), dag2.dependencies.len());

        for (node_id, deps1) in &dag1.dependencies {
            let deps2 = dag2.dependencies.get(node_id).unwrap();
            prop_assert_eq!(deps1, deps2, "Dependencies differ for node {}", node_id);
        }
    }

    /// Test that seeded forecast methods are deterministic
    #[test]
    fn seeded_forecast_deterministic(
        seed in 1u64..1000u64,
        mean in 0.01..0.10,
        std_dev in 0.01..0.05,
    ) {
        let model = {
            let mut model_builder = ModelBuilder::new("forecast_test");
            model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
            model_builder.value("revenue", &[(PeriodId::quarter(2025, 1).expect("valid period fixture"), AmountOrScalar::scalar(100_000.0))]);
            model_builder.forecast("revenue", ForecastSpec::log_normal(mean, std_dev, seed));
            model_builder.build().unwrap()
        };

        // Evaluate twice with same seed
        let mut eval1 = Evaluator::new();
        let results1 = eval1.evaluate(&model).unwrap();

        let mut eval2 = Evaluator::new();
        let results2 = eval2.evaluate(&model).unwrap();

        // Results should be identical
        for q in 2..=4 {
            let period = PeriodId::quarter(2025, q).expect("valid period fixture");
            prop_assert_eq!(
                results1.get("revenue", &period).expect("seeded revenue"),
                results2.get("revenue", &period).expect("replayed revenue"),
                "Forecast not deterministic for Q{}", q
            );
        }
    }

    /// Test that growth forecast is consistent with parameters
    #[test]
    fn growth_forecast_consistent(
        base_value in 50_000.0..200_000.0,
        growth_rate in 0.01..0.20,
    ) {
        let model = {
            let mut model_builder = ModelBuilder::new("growth_test");
            model_builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
            model_builder.value("revenue", &[(PeriodId::quarter(2025, 1).expect("valid period fixture"), AmountOrScalar::scalar(base_value))]);
            model_builder.forecast("revenue", ForecastSpec::growth(growth_rate));
            model_builder.build().unwrap()
        };

        let mut evaluator = Evaluator::new();
        let results = evaluator.evaluate(&model).unwrap();

        // Any positive growth on a positive level raises revenue.
        let q1_value = results.get("revenue", &PeriodId::quarter(2025, 1).expect("valid period fixture")).unwrap();
        let q2_value = results.get("revenue", &PeriodId::quarter(2025, 2).expect("valid period fixture")).unwrap();

        prop_assert_eq!(q1_value, base_value);
        prop_assert!(q2_value > q1_value);
    }
}

/// Independent two-quarter amounts for 60% variable cost, plus two
/// quarterly growth cases in the range covered by the properties above.
#[test]
fn gross_profit_and_growth_levels() {
    for (base, growth, revenue, profit) in [
        (100_000., 0.05, [100_000., 105_000.], [40_000., 42_000.]),
        (125_000., 0.12, [125_000., 140_000.], [50_000., 56_000.]),
    ] {
        let mut builder = ModelBuilder::new("forecast-levels");
        builder.periods("2025Q1..Q2", Some("2025Q1")).unwrap();
        builder.value_scalar("revenue", &[(PeriodId::quarter(2025, 1).unwrap(), base)]);
        builder.forecast("revenue", ForecastSpec::growth(growth));
        builder.compute("cogs", "revenue * 0.6").unwrap();
        builder.compute("gross_profit", "revenue - cogs").unwrap();
        let result = Evaluator::new()
            .evaluate(&builder.build().unwrap())
            .unwrap();
        for ((quarter, sales), income) in [1, 2].into_iter().zip(revenue).zip(profit) {
            let p = PeriodId::quarter(2025, quarter).unwrap();
            assert!((result.get("revenue", &p).unwrap() - sales).abs() < 1e-9);
            assert!((result.get("gross_profit", &p).unwrap() - income).abs() < 1e-9);
        }
    }
}
