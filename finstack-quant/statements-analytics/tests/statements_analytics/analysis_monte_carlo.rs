//! Monte Carlo analysis integration tests.
#![allow(clippy::expect_used)]

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::MonteCarloConfig;
use finstack_quant_statements::types::{AmountOrScalar, ForecastSpec};

#[test]
fn evaluate_monte_carlo_produces_deterministic_results() {
    let model = {
        let mut model_builder = ModelBuilder::new("mc-test");
        model_builder
            .periods("2025Q1..Q4", Some("2025Q2"))
            .expect("valid periods");
        let mut model_builder = model_builder.mixed("revenue");
        model_builder.values(&[
            (
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            ),
            (
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(110_000.0),
            ),
        ]);
        model_builder.forecast(ForecastSpec::normal(120_000.0, 10_000.0, 42));
        let model_builder = model_builder.build().expect("valid mixed node");
        model_builder.build().expect("valid model")
    };

    let config = MonteCarloConfig::new(32, 7, ["revenue"]);

    let mut eval1 = finstack_quant_statements::evaluator::Evaluator::new();
    let mut eval2 = finstack_quant_statements::evaluator::Evaluator::new();

    let res1 = eval1
        .evaluate_monte_carlo(&model, &config, None)
        .expect("mc eval 1");
    let res2 = eval2
        .evaluate_monte_carlo(&model, &config, None)
        .expect("mc eval 2");

    assert_eq!(res1.n_paths, res2.n_paths);
    assert_eq!(res1.percentiles, res2.percentiles);
    assert_eq!(res1.percentile_results.len(), res2.percentile_results.len());

    let p95_series_1 = res1
        .percentile_by_period("revenue", 0.95)
        .expect("p95 series");
    let p95_series_2 = res2
        .percentile_by_period("revenue", 0.95)
        .expect("p95 series");
    assert_eq!(p95_series_1, p95_series_2);
}

#[test]
fn evaluate_monte_carlo_correlated_normals_constant_spread() {
    let mut fp_b = ForecastSpec::normal(200.0, 10.0, 42);
    fp_b = fp_b
        .clone()
        .with_param("correlation_with", serde_json::json!("a"))
        .unwrap();
    fp_b = fp_b
        .clone()
        .with_param("correlation", serde_json::json!(1.0))
        .unwrap();

    let model = {
        let mut model_builder = ModelBuilder::new("mc-corr");
        model_builder
            .periods("2025Q1..Q4", Some("2025Q2"))
            .expect("valid periods");
        let mut model_builder = model_builder.mixed("a");
        model_builder.values(&[
            (
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            ),
            (
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(110_000.0),
            ),
        ]);
        model_builder.forecast(ForecastSpec::normal(100.0, 10.0, 42));
        let model_builder = model_builder.build().expect("valid mixed node");
        let mut model_builder = model_builder.mixed("b");
        model_builder.values(&[
            (
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            ),
            (
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(110_000.0),
            ),
        ]);
        model_builder.forecast(fp_b);
        model_builder.formula("a").expect("valid formula");
        let model_builder = model_builder.build().expect("valid mixed node");
        model_builder.build().expect("valid model")
    };

    let config = MonteCarloConfig::new(4, 1, ["a", "b"]);
    let mut eval = finstack_quant_statements::evaluator::Evaluator::new();
    let res = eval
        .evaluate_monte_carlo(&model, &config, None)
        .expect("mc eval");

    let q3 = PeriodId::quarter(2025, 3).expect("valid period fixture");
    let a = res
        .percentile_by_period("a", 0.5)
        .expect("a")
        .get(&q3)
        .copied()
        .expect("a q3");
    let b = res
        .percentile_by_period("b", 0.5)
        .expect("b")
        .get(&q3)
        .copied()
        .expect("b q3");
    // Independent forecast-stream v1 worksheet: SHA256 canonical key,
    // PCG XSL-RR 128/64 and Box-Muller. Run 1, node a, method seed 42,
    // paths 0..3 have central innovations 1.0996670140 and 1.1064189645.
    // R-7 median, 110k opening level, 10 sigma, drifts 100/200.
    assert!((a - 110111.03042989268).abs() < 1e-9);
    assert!((b - 110211.03042989268).abs() < 1e-9);
}

#[test]
fn evaluate_monte_carlo_correlated_lognormals_preserve_ratio() {
    let mut fp_b = ForecastSpec::log_normal(4.0, 0.2, 42);
    fp_b = fp_b
        .clone()
        .with_param("correlation_with", serde_json::json!("a"))
        .unwrap();
    fp_b = fp_b
        .clone()
        .with_param("correlation", serde_json::json!(1.0))
        .unwrap();

    let model = {
        let mut model_builder = ModelBuilder::new("mc-corr-lognormal");
        model_builder
            .periods("2025Q1..Q4", Some("2025Q2"))
            .expect("valid periods");
        let mut model_builder = model_builder.mixed("a");
        model_builder.values(&[
            (
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            ),
            (
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(110_000.0),
            ),
        ]);
        model_builder.forecast(ForecastSpec::log_normal(3.0, 0.2, 42));
        let model_builder = model_builder.build().expect("valid mixed node");
        let mut model_builder = model_builder.mixed("b");
        model_builder.values(&[
            (
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            ),
            (
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(110_000.0),
            ),
        ]);
        model_builder.forecast(fp_b);
        model_builder.formula("a").expect("valid formula");
        let model_builder = model_builder.build().expect("valid mixed node");
        model_builder.build().expect("valid model")
    };

    let config = MonteCarloConfig::new(4, 1, ["a", "b"]);
    let mut eval = finstack_quant_statements::evaluator::Evaluator::new();
    let res = eval
        .evaluate_monte_carlo(&model, &config, None)
        .expect("mc eval");

    let q3 = PeriodId::quarter(2025, 3).expect("valid period fixture");
    let a = res
        .percentile_by_period("a", 0.5)
        .expect("a")
        .get(&q3)
        .copied()
        .expect("a q3");
    let b = res
        .percentile_by_period("b", 0.5)
        .expect("b")
        .get(&q3)
        .copied()
        .expect("b q3");
    // Same four streams. R-7 midpoint of the two central lognormal
    // levels, 110k opening, log drifts 2.98/3.98, volatility 0.2.
    // A few ulps at the reported million-unit scale.
    assert!((a - 2700221.786022931).abs() < 1e-7);
    assert!((b - 7339963.81375536).abs() < 1e-7);
}

#[test]
fn evaluate_monte_carlo_correlated_forecast_rejects_unknown_peer() {
    let mut fp = ForecastSpec::normal(120_000.0, 10_000.0, 42);
    fp = fp
        .clone()
        .with_param("correlation_with", serde_json::json!("missing_node"))
        .unwrap();
    fp = fp
        .clone()
        .with_param("correlation", serde_json::json!(0.5))
        .unwrap();

    let result = {
        let mut model_builder = ModelBuilder::new("mc-corr-missing-peer");
        model_builder
            .periods("2025Q1..Q4", Some("2025Q2"))
            .expect("valid periods");
        let mut model_builder = model_builder.mixed("revenue");
        model_builder.values(&[
            (
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            ),
            (
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                AmountOrScalar::scalar(110_000.0),
            ),
        ]);
        model_builder.forecast(fp);
        let model_builder = model_builder.build().expect("valid mixed node");
        model_builder.build()
    };

    // The peer is checked when the model is built, before any path runs.
    let err = result.expect_err("unknown peer should fail");
    assert!(
        err.to_string().contains("correlation peer 'missing_node'"),
        "{err}"
    );
}
