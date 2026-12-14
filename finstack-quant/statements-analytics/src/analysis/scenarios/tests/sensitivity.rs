use super::*;
use crate::test_support::HandSetResult;
use finstack_quant_statements::builder::ModelBuilder;

#[test]
fn test_max_target_impact_rejects_nonfinite_and_overflowing_deltas() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let metric = "gross_profit".to_string();

    let mut baseline = StatementResult::new();
    baseline.set_scalar(&metric, period, 100.0).expect("finite");

    let mut scenario = StatementResult::new();
    scenario.set_cell(
        &metric,
        period,
        finstack_quant_statements::evaluator::ResultCell::unavailable(
            finstack_quant_statements::evaluator::UnavailableReason::MissingInput,
        ),
    );

    assert!(max_target_impact(&baseline, &scenario, &["gross_profit".to_string()]).is_err());
    baseline
        .cells
        .get_mut("gross_profit")
        .expect("metric")
        .insert(
            period,
            finstack_quant_statements::evaluator::ResultCell::scalar(-f64::MAX).expect("finite"),
        );
    scenario
        .cells
        .get_mut("gross_profit")
        .expect("metric")
        .insert(
            period,
            finstack_quant_statements::evaluator::ResultCell::scalar(f64::MAX).expect("finite"),
        );
    assert!(max_target_impact(&baseline, &scenario, &["gross_profit".to_string()]).is_err());
    scenario
        .cells
        .get_mut("gross_profit")
        .expect("metric")
        .clear();
    assert!(max_target_impact(&baseline, &scenario, &["gross_profit".to_string()]).is_err());
}

#[test]
fn test_descending_f64_orders_infinite_before_finite_and_nan_last() {
    let mut values = [10.0, f64::INFINITY, f64::NAN];

    values.sort_by(|lhs, rhs| descending_f64(*lhs, *rhs));

    assert!(values[0].is_infinite());
    assert_eq!(values[1], 10.0);
    assert!(values[2].is_nan());
}

#[test]
fn rejects_oversized_diagonal_and_tornado_sweeps() {
    let period = PeriodId::quarter(2025, 1).expect("period");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("limits");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("periods");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
        model_builder_1.build().expect("model")
    };
    for mode in [SensitivityMode::Diagonal, SensitivityMode::Tornado] {
        let mut config = SensitivityConfig::new(mode);
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period,
            100.0,
            vec![100.0; MAX_SCENARIOS + 1],
        ));
        assert!(
            run_sensitivity(&model, &config, None, None, None)
                .expect_err("too many scenarios")
                .to_string()
                .contains("10000 scenarios")
        );
    }
}

#[test]
fn bounds_work_for_large_models_even_when_scenario_count_is_small() {
    let period = PeriodId::quarter(2025, 1).expect("period");
    let mut builder = {
        let mut model_builder_1 = ModelBuilder::new("work-limit");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("periods");
        model_builder_1
    };
    for index in 0..1001 {
        builder.value(
            format!("node_{index}"),
            &[(period, AmountOrScalar::scalar(1.0))],
        );
    }
    let model = builder.build().expect("model");
    let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
    config.add_parameter(ParameterSpec::new(
        "node_0",
        period,
        1.0,
        vec![1.0; MAX_SCENARIOS],
    ));
    assert!(
        run_sensitivity(&model, &config, None, None, None)
            .expect_err("too many evaluation cells")
            .to_string()
            .contains("evaluation cells")
    );
}
