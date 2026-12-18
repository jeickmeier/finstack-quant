use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::{ObservationCutoff, StatementResult};
use finstack_quant_statements::types::AmountOrScalar;
use finstack_quant_statements_analytics::analysis::{
    ParameterSpec, PathShockMode, RateShockCurveKind, SensitivityConfig, SensitivityMode,
    SensitivityResult, SensitivityScenario, generate_tornado_entries, run_sensitivity,
};

#[test]
fn test_diagonal_sensitivity() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("valid period range");
        model_builder_1.value(
            "revenue",
            &[
                (period, AmountOrScalar::scalar(100_000.0)),
                (period2, AmountOrScalar::scalar(100_000.0)),
            ],
        );
        model_builder_1
            .compute("cogs", "revenue * 0.4")
            .expect("valid formula");
        model_builder_1
            .compute("gross_profit", "revenue - cogs")
            .expect("valid formula");
        model_builder_1.build().expect("valid model")
    };

    let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
    config.add_parameter(
        ParameterSpec::with_percentages("revenue", period, 100_000.0, vec![-10.0, 0.0, 10.0])
            .expect("finite shocks"),
    );
    config.add_target_metric("gross_profit");

    let result = run_sensitivity(&model, &config, None, None, None)
        .expect("sensitivity analysis should succeed");
    assert_eq!(result.scenarios.len(), 3); // 3 perturbations
}

#[test]
fn test_full_grid_sensitivity_builds_cartesian_product() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("valid period range");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100_000.0))]);
        model_builder_1.value("cogs", &[(period, AmountOrScalar::scalar(40_000.0))]);
        model_builder_1
            .compute("gross_profit", "revenue - cogs")
            .expect("valid formula");
        model_builder_1.build().expect("valid model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::FullGrid);
    config.add_parameter(ParameterSpec::new(
        "revenue",
        period,
        100_000.0,
        vec![90_000.0, 110_000.0],
    ));
    config.add_parameter(ParameterSpec::new(
        "cogs",
        period,
        40_000.0,
        vec![35_000.0, 45_000.0],
    ));
    config.add_target_metric("gross_profit");

    let result =
        run_sensitivity(&model, &config, None, None, None).expect("full grid should succeed");
    assert_eq!(result.scenarios.len(), 4);
    assert!(
        result
            .scenarios
            .iter()
            .all(|scenario| scenario.parameter_values.len() == 2)
    );
}

#[test]
fn test_tornado_orders_scenarios_by_target_metric_impact() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("valid period range");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100_000.0))]);
        model_builder_1.value("cogs", &[(period, AmountOrScalar::scalar(40_000.0))]);
        model_builder_1
            .compute("gross_profit", "revenue - cogs")
            .expect("valid formula");
        model_builder_1.build().expect("valid model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::Tornado);
    config.add_parameter(ParameterSpec::new(
        "revenue",
        period,
        100_000.0,
        vec![80_000.0, 120_000.0],
    ));
    config.add_parameter(ParameterSpec::new(
        "cogs",
        period,
        40_000.0,
        vec![30_000.0, 50_000.0],
    ));
    config.add_target_metric("gross_profit");

    let result =
        run_sensitivity(&model, &config, None, None, None).expect("tornado should succeed");
    assert_eq!(result.scenarios.len(), 4);
    assert_eq!(
        result.scenarios[0].parameter_values.keys().next(),
        Some(&"revenue@2025Q1".to_string())
    );
    assert_eq!(
        result.scenarios[1].parameter_values.keys().next(),
        Some(&"revenue@2025Q1".to_string())
    );
}

#[test]
fn tornado_run_rejects_missing_requested_metric() {
    let period = PeriodId::quarter(2025, 1).expect("period");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("missing-target");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("periods");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
        model_builder_1.build().expect("model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::Tornado);
    config.add_parameter(ParameterSpec::new("revenue", period, 100.0, vec![90.0]));
    config.add_target_metric("missing");
    assert!(
        run_sensitivity(&model, &config, None, None, None)
            .expect_err("missing target")
            .to_string()
            .contains("Missing tornado metric")
    );
}

#[test]
fn tornado_run_rejects_overflowing_impact_from_finite_values() {
    let period = PeriodId::quarter(2025, 1).expect("period");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("overflowing-impact");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("periods");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(-f64::MAX))]);
        model_builder_1.build().expect("model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::Tornado);
    config.add_parameter(ParameterSpec::new(
        "revenue",
        period,
        -f64::MAX,
        vec![f64::MAX],
    ));
    config.add_target_metric("revenue");
    assert!(
        run_sensitivity(&model, &config, None, None, None)
            .expect_err("overflowing impact")
            .to_string()
            .contains("impacts must be finite")
    );
}

#[test]
fn test_full_grid_scenario_metadata_distinguishes_period_overrides() {
    let period1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("valid period range");
        model_builder_1.value(
            "revenue",
            &[
                (period1, AmountOrScalar::scalar(100_000.0)),
                (period2, AmountOrScalar::scalar(110_000.0)),
            ],
        );
        model_builder_1.build().expect("valid model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::FullGrid);
    config.add_parameter(ParameterSpec::new(
        "revenue",
        period1,
        100_000.0,
        vec![90_000.0, 110_000.0],
    ));
    config.add_parameter(ParameterSpec::new(
        "revenue",
        period2,
        110_000.0,
        vec![100_000.0, 120_000.0],
    ));

    let result =
        run_sensitivity(&model, &config, None, None, None).expect("full grid should succeed");
    assert_eq!(result.scenarios.len(), 4);
    assert!(result.scenarios.iter().all(|scenario| {
        scenario.parameter_values.contains_key("revenue@2025Q1")
            && scenario.parameter_values.contains_key("revenue@2025Q2")
    }));
}

#[test]
fn test_generate_tornado_entries_rejects_nonfinite_target() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let metric = "gross_profit".to_string();
    let mut config = SensitivityConfig::new(SensitivityMode::Tornado);
    config.add_parameter(ParameterSpec::new(
        "revenue",
        period,
        100.0,
        vec![90.0, 110.0],
    ));
    config.add_parameter(ParameterSpec::new("cogs", period, 40.0, vec![30.0, 50.0]));
    config.add_target_metric(metric.clone());

    use finstack_quant_statements::evaluator::{ResultCell, UnavailableReason};
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(ResultCell::scalar(value).is_err());
    }
    let make_results = |cell| {
        let mut results = StatementResult::new();
        results.set_cell(&metric, period, cell);
        results
    };

    let scenarios = vec![
        SensitivityScenario {
            parameter_values: [("revenue@2025Q1".to_string(), 90.0)].into_iter().collect(),
            results: make_results(ResultCell::scalar(80.0).unwrap()),
        },
        SensitivityScenario {
            parameter_values: [("revenue@2025Q1".to_string(), 110.0)]
                .into_iter()
                .collect(),
            results: make_results(ResultCell::scalar(120.0).unwrap()),
        },
        SensitivityScenario {
            parameter_values: [("cogs@2025Q1".to_string(), 30.0)].into_iter().collect(),
            results: make_results(ResultCell::unavailable(UnavailableReason::MissingInput)),
        },
        SensitivityScenario {
            parameter_values: [("cogs@2025Q1".to_string(), 50.0)].into_iter().collect(),
            results: make_results(ResultCell::unavailable(UnavailableReason::MissingInput)),
        },
    ];

    let result = SensitivityResult {
        config,
        scenarios,
        baseline: Some(make_results(ResultCell::scalar(100.0).unwrap())),
    };
    assert!(generate_tornado_entries(&result, &metric, period).is_err());
}

#[test]
fn override_at_period_outside_model_grid_errors() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("valid period range");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100_000.0))]);
        model_builder_1.build().expect("valid model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
    // 2026Q1 is not in the model grid: previously a silent no-op scenario.
    config.add_parameter(ParameterSpec::new(
        "revenue",
        PeriodId::quarter(2026, 1).expect("valid period fixture"),
        100_000.0,
        vec![90_000.0, 110_000.0],
    ));

    let err = run_sensitivity(&model, &config, None, None, None)
        .expect_err("period outside the grid must error");
    assert!(
        err.to_string().contains("not part of the model"),
        "unexpected error: {err}"
    );
}

#[test]
fn tornado_entries_anchor_on_true_baseline_when_base_not_in_grid() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("test");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("valid period range");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100_000.0))]);
        model_builder_1
            .compute("gross_profit", "revenue * 0.6")
            .expect("valid formula");
        model_builder_1.build().expect("valid model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
    // The base value (100k) is NOT one of the perturbations.
    config.add_parameter(ParameterSpec::new(
        "revenue",
        period,
        100_000.0,
        vec![90_000.0, 110_000.0],
    ));
    config.add_target_metric("gross_profit");

    let result = run_sensitivity(&model, &config, None, None, None).expect("tornado run");
    assert!(
        result.baseline.is_some(),
        "tornado runs must carry the unperturbed baseline"
    );

    let entries = generate_tornado_entries(&result, "gross_profit", period)
        .expect("tornado entries")
        .expect("one-at-a-time result");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].parameter_id, "revenue@2025Q1");
    // Baseline gross profit = 60k; downside 54k, upside 66k.
    assert!(
        (entries[0].downside - (-6_000.0)).abs() < 1e-9,
        "downside must anchor on the true baseline, got {}",
        entries[0].downside
    );
    assert!(
        (entries[0].upside - 6_000.0).abs() < 1e-9,
        "upside must anchor on the true baseline, got {}",
        entries[0].upside
    );
}

#[test]
fn monetary_sensitivity_preserves_node_currency() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("money-sensitivity");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("periods");
        model_builder_1.value_money(
            "revenue",
            &[(period, Money::from((100_000_i64, Currency::USD)))],
        );
        model_builder_1.build().expect("model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
    config.add_parameter(ParameterSpec::new(
        "revenue",
        period,
        100_000.0,
        vec![110_000.0],
    ));
    config.add_target_metric("revenue");

    let result = run_sensitivity(&model, &config, None, None, None).expect("sensitivity");
    let shocked = result.scenarios[0]
        .results
        .get_money("revenue", &period)
        .expect("monetary result");
    assert_eq!(shocked.currency(), Currency::USD);
    assert_eq!(shocked.amount(), 110_000.0);
}

#[test]
fn diagonal_with_several_missing_nodes_reports_the_first_in_order() {
    let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("missing_nodes");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("valid period range");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
        model_builder_1.build().expect("valid model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
    config.add_parameter(ParameterSpec::new("revenue", period, 100.0, vec![90.0]));
    for i in 0..8 {
        config.add_parameter(ParameterSpec::new(
            format!("missing_{i}"),
            period,
            1.0,
            vec![1.0, 2.0],
        ));
    }
    for _ in 0..20 {
        let err = run_sensitivity(&model, &config, None, None, None)
            .expect_err("missing nodes must fail");
        assert!(
            err.to_string().contains("'missing_0'"),
            "expected the first missing node, got {err}"
        );
    }
}

#[test]
fn tornado_parameter_identifiers_distinguish_same_node_in_different_periods() {
    let first = PeriodId::quarter(2025, 1).expect("quarter");
    let second = PeriodId::quarter(2025, 2).expect("quarter");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("period-identities");
        model_builder_1
            .periods("2025Q1..Q2", None)
            .expect("periods");
        model_builder_1.value(
            "revenue",
            &[
                (first, AmountOrScalar::scalar(100.0)),
                (second, AmountOrScalar::scalar(100.0)),
            ],
        );
        model_builder_1.build().expect("model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
    for period in [first, second] {
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period,
            100.0,
            vec![90.0, 110.0],
        ));
    }
    let result = run_sensitivity(&model, &config, None, None, None).expect("sensitivity");
    let entries = generate_tornado_entries(&result, "revenue", first)
        .expect("entries")
        .expect("one-at-a-time result");
    let ids: Vec<_> = entries
        .iter()
        .map(|entry| entry.parameter_id.as_str())
        .collect();
    assert_eq!(ids, ["revenue@2025Q1", "revenue@2025Q2"]);
}

#[test]
fn rejects_oversized_cartesian_grid_before_preparing_model() {
    let period = PeriodId::quarter(2025, 1).expect("period");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("limits");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("periods");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
        model_builder_1.build().expect("model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::FullGrid);
    for index in 0..25 {
        // Missing nodes would fail during evaluation; the grid size must
        // fail first without constructing 2^25 combinations.
        config.add_parameter(ParameterSpec::new(
            format!("missing_{index}"),
            period,
            1.0,
            vec![0.0, 1.0],
        ));
    }
    let error = run_sensitivity(&model, &config, None, None, None).expect_err("oversized grid");
    assert!(error.to_string().contains("10000 scenarios"), "{error}");
}

#[test]
fn rejects_non_finite_and_duplicate_parameter_specs() {
    let period = PeriodId::quarter(2025, 1).expect("period");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("parameters");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("periods");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
        model_builder_1.build().expect("model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
    config.add_parameter(ParameterSpec::new("revenue", period, 100.0, vec![f64::NAN]));
    assert!(run_sensitivity(&model, &config, None, None, None).is_err());
    config.parameters[0] = ParameterSpec::new("revenue", period, 100.0, vec![90.0]);
    config.add_parameter(config.parameters[0].clone());
    assert!(run_sensitivity(&model, &config, None, None, None).is_err());
}

#[test]
fn full_grid_preserves_order_and_baseline_but_rejects_tornado_generation() {
    let period = PeriodId::quarter(2025, 1).expect("period");
    let model = {
        let mut model_builder_1 = ModelBuilder::new("grid");
        model_builder_1
            .periods("2025Q1..Q1", None)
            .expect("periods");
        model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
        model_builder_1.value("cost", &[(period, AmountOrScalar::scalar(20.0))]);
        model_builder_1
            .compute("profit", "revenue - cost")
            .expect("formula");
        model_builder_1.build().expect("model")
    };
    let mut config = SensitivityConfig::new(SensitivityMode::FullGrid);
    config.add_parameter(ParameterSpec::new(
        "revenue",
        period,
        100.0,
        vec![90.0, 110.0],
    ));
    config.add_parameter(ParameterSpec::new("cost", period, 20.0, vec![10.0, 30.0]));
    let mut result = run_sensitivity(&model, &config, None, None, None).expect("grid");
    assert_eq!(
        result
            .baseline
            .as_ref()
            .expect("baseline")
            .get("profit", &period),
        Some(80.0)
    );
    let profits: Vec<f64> = result
        .scenarios
        .iter()
        .map(|scenario| scenario.results.get("profit", &period).expect("profit"))
        .collect();
    assert_eq!(profits, vec![80.0, 60.0, 100.0, 80.0]);
    // Full-grid scenarios confound parameter impacts: a typed none, not an error.
    assert!(
        generate_tornado_entries(&result, "profit", period)
            .expect("full grid is not an error")
            .is_none()
    );
    // Public JSON results can mislabel joint shocks as one-at-a-time runs.
    result.config.mode = SensitivityMode::Diagonal;
    let error = generate_tornado_entries(&result, "profit", period)
        .expect_err("joint shocks must not masquerade as individual impacts");
    assert!(error.to_string().contains("exactly one"));
}

#[test]
fn missing_baseline_is_rejected_instead_of_using_a_shocked_scenario() {
    let result = SensitivityResult {
        config: SensitivityConfig::new(SensitivityMode::Diagonal),
        scenarios: vec![],
        baseline: None,
    };
    let period = PeriodId::quarter(2025, 1).expect("period");
    assert!(generate_tornado_entries(&result, "profit", period).is_err());
}

#[test]
fn tornado_generation_rejects_missing_targets_and_overflowing_impacts() {
    let period = PeriodId::quarter(2025, 1).expect("period");
    let later_period = PeriodId::quarter(2025, 2).expect("period");
    let make_result = |base: f64, minimum: f64, maximum: f64| {
        let make_statement = |value| {
            let mut statement = StatementResult::new();
            statement.set_cell(
                "profit",
                period,
                finstack_quant_statements::evaluator::ResultCell::scalar(value)
                    .expect("finite fixture"),
            );
            statement
        };
        let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
        config.add_parameter(ParameterSpec::new(
            "revenue",
            period,
            100.0,
            vec![90.0, 110.0],
        ));
        SensitivityResult {
            config,
            scenarios: [90.0, 110.0]
                .into_iter()
                .zip([minimum, maximum])
                .map(|(parameter, metric)| SensitivityScenario {
                    parameter_values: [("revenue@2025Q1".to_string(), parameter)]
                        .into_iter()
                        .collect(),
                    results: make_statement(metric),
                })
                .collect(),
            baseline: Some(make_statement(base)),
        }
    };
    let mut result = make_result(100.0, 90.0, 110.0);
    assert!(generate_tornado_entries(&result, "missing", period).is_err());
    assert!(generate_tornado_entries(&result, "profit", later_period).is_err());
    result.scenarios[0]
        .results
        .cells
        .get_mut("profit")
        .expect("metric")
        .clear();
    result.scenarios[0]
        .results
        .cells
        .get_mut("profit")
        .expect("metric")
        .insert(
            later_period,
            finstack_quant_statements::evaluator::ResultCell::scalar(90.0).expect("finite"),
        );
    // A scenario missing the metric at the requested period is rejected;
    // it must not compare different periods across scenarios.
    assert!(generate_tornado_entries(&result, "profit", period).is_err());

    for (base, minimum, maximum) in [(-f64::MAX, f64::MAX, f64::MAX), (0.0, -f64::MAX, f64::MAX)] {
        assert!(
            generate_tornado_entries(&make_result(base, minimum, maximum), "profit", period)
                .is_err()
        );
    }
    result.scenarios.clear();
    assert!(
        generate_tornado_entries(&result, "profit", period)
            .expect("no varied parameter")
            .is_some_and(|entries| entries.is_empty())
    );
}

#[test]
fn forecast_path_and_curve_parallel_bp_work_in_diagonal_and_full_grid() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::types::InstrumentId;
    use finstack_quant_statements::types::FinancialStatementInstrument;
    use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, CashflowSpec};
    use time::macros::date;

    let base_date = date!(2024 - 12 - 15);
    let q1 = PeriodId::quarter(2025, 1).unwrap();
    let q2 = PeriodId::quarter(2025, 2).unwrap();
    let q3 = PeriodId::quarter(2025, 3).unwrap();

    let coupon = CashflowSpec::floating(
        "USD-SOFR-3M",
        300.0,
        Tenor::quarterly(),
        DayCount::Act360,
        Some(0),
    )
    .expect("floating coupon resetting at the accrual start");
    let flt_bond = Bond::builder()
        .id(InstrumentId::new("FLT-FRN"))
        .notional(Money::new(10_000_000.0, Currency::USD).expect("notional"))
        .issue_date(base_date)
        .maturity(date!(2027 - 12 - 15))
        .cashflow_spec(coupon)
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
        .expect("floating rate note");

    let ois = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (5.0, 0.8187307530779818)])
        .build()
        .unwrap();
    let sofr = ForwardCurve::flat("USD-SOFR-3M", base_date, 0.04, DayCount::Act360).unwrap();
    let market = MarketContext::new()
        .insert(ois)
        .unwrap()
        .insert(sofr)
        .unwrap();

    let mut b = ModelBuilder::new("credit-grid");
    b.periods("2025Q1..Q3", Some("2025Q1")).unwrap();
    b.value_money(
        "revenue",
        &[
            (q1, Money::new(1_000_000.0, Currency::USD).unwrap()),
            (q2, Money::new(1_000_000.0, Currency::USD).unwrap()),
            (q3, Money::new(1_000_000.0, Currency::USD).unwrap()),
        ],
    );
    // Calculated EBITDA node shocked via ForecastPath MultiplicativePct.
    b.compute("ebitda", "revenue * 0.25").unwrap();
    b.add_debt("FLT-FRN", FinancialStatementInstrument::Bond(flt_bond));
    b.compute("interest", "cs.interest_expense_cash.FLT-FRN")
        .unwrap();
    b.compute("coverage", "ratio(ebitda, interest)").unwrap();
    let model = b.build().unwrap();

    // CurveParallelBp without market must fail cleanly.
    let mut no_mkt_cfg = SensitivityConfig::new(SensitivityMode::Diagonal);
    no_mkt_cfg.add_parameter(ParameterSpec::curve_parallel_bp(
        "USD-SOFR-3M",
        RateShockCurveKind::Forward,
        vec![0.0, 200.0],
    ));
    assert!(run_sensitivity(&model, &no_mkt_cfg, None, None, None).is_err());

    // 2D FullGrid: EBITDA forecast path (-20%, 0%) x SOFR (+0bp, +200bp).
    let mut grid_cfg = SensitivityConfig::new(SensitivityMode::FullGrid);
    grid_cfg.add_parameter(ParameterSpec::forecast_path(
        "ebitda",
        PathShockMode::MultiplicativePct,
        vec![-20.0, 0.0],
    ));
    grid_cfg.add_parameter(ParameterSpec::curve_parallel_bp(
        "USD-SOFR-3M",
        RateShockCurveKind::Forward,
        vec![0.0, 200.0],
    ));
    grid_cfg.add_target_metric("coverage");

    let res = run_sensitivity(
        &model,
        &grid_cfg,
        Some(&market),
        Some(base_date),
        Some(ObservationCutoff::FullSnapshot),
    )
    .expect("market-aware full grid");
    assert_eq!(res.scenarios.len(), 4);

    // Q1 is actual -> EBITDA stays 250k even in the -20% haircut scenario;
    // Q2 & Q3 are forecast -> EBITDA drops to 200k.
    let haircut_base_rate = &res.scenarios[0].results;
    let haircut_high_rate = &res.scenarios[1].results;
    let base_ebitda_base_rate = &res.scenarios[2].results;
    let base_ebitda_high_rate = &res.scenarios[3].results;

    assert_eq!(haircut_base_rate.get("ebitda", &q1), Some(250_000.0));
    assert_eq!(haircut_base_rate.get("ebitda", &q2), Some(200_000.0));
    assert_eq!(haircut_base_rate.get("ebitda", &q3), Some(200_000.0));

    // Decimal worksheet, USD 10m. Q2 accrues 92 days from March 15.
    // The March 17 fixing settles March 19. SOFR's three-month end
    // rolls from Juneteenth to June 20, so the underlying deposit
    // runs 93 days. Convert the 4% and 6% continuous zeros over that
    // ACT/360 interval before adding 300bp. One cent of interest
    // precision supports seven decimals of coverage on 200k or 250k.
    for (row, interest, coverage) in [
        (haircut_base_rate, 179418.86092326137, 1.1147100085845563),
        (haircut_high_rate, 231194.49692092353, 0.8650724937817481),
        (
            base_ebitda_base_rate,
            179418.86092326137,
            1.3933875107306954,
        ),
        (
            base_ebitda_high_rate,
            231194.49692092353,
            1.081_340_617_227_185,
        ),
    ] {
        let amount = row.get("interest", &q2).unwrap();
        let ratio = row.get("coverage", &q2).unwrap();
        assert!((amount - interest).abs() < 0.01, "{amount}");
        assert!((ratio - coverage).abs() < 1e-7, "{ratio}");
    }
}
