//! Regression coverage for valuation acceptance and monetary input contracts.
use finstack_quant_core::{dates::PeriodId, market_data::context::MarketContext};
use finstack_quant_statements::{builder::ModelBuilder, types::AmountOrScalar};
use finstack_quant_statements_analytics::analysis::{
    GoalSeekDriver, GoalSeekSearch, GoalSeekSpec, GoalSeekTarget, goal_seek,
};
use time::macros::date;

use crate::dcf;

#[test]
fn discontinuous_objective_is_rejected_without_mutation() {
    let q = PeriodId::quarter(2025, 1).unwrap();
    for search in [
        GoalSeekSearch::Bracket {
            lower: -1.0,
            upper: 1.0,
        },
        GoalSeekSearch::Bounded {
            lower: -2.0,
            upper: 2.0,
            start: 1.0,
            initial_half_width: 0.25,
            max_expansions: 8,
        },
    ] {
        let model = {
            let mut model_builder = ModelBuilder::new("discontinuous");
            model_builder.source_snapshot("goal-seek-fixture");
            model_builder.periods("2025Q1..Q1", None).unwrap();
            model_builder.value("driver", &[(q, AmountOrScalar::scalar(1.))]);
            model_builder
                .compute("target", "if(driver < 0, 0, 1)")
                .unwrap();
            model_builder.build().unwrap()
        };
        let before = serde_json::to_value(&model).unwrap();
        let error = goal_seek(
            &model,
            &GoalSeekSpec {
                target: GoalSeekTarget::Cell {
                    node: "target".into(),
                    period: q,
                },
                target_value: AmountOrScalar::Scalar(0.5),
                target_tolerance: AmountOrScalar::Scalar(1e-7),
                driver: GoalSeekDriver::Cell {
                    node: "driver".into(),
                    period: q,
                },
                driver_tolerance: 1e-10,
                max_iterations: 100,
                search,
                as_of: date!(2024 - 12 - 31),
                observed_through: date!(2024 - 12 - 31),
                update_model: true,
            },
            &MarketContext::new(),
        )
        .expect_err("no attainable target");
        assert!(error.to_string().contains("residual"), "{error}");
        assert_eq!(serde_json::to_value(&model).unwrap(), before);
    }
}

#[test]
fn credit_reports_and_checks_reject_mixed_currency_ratios() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_statements::checks::{Check, CheckContext};
    use finstack_quant_statements::evaluator::Evaluator;
    use finstack_quant_statements_analytics::analysis::{
        CoverageFloorCheck, LeverageRangeCheck, credit_assessment,
    };
    let period = PeriodId::annual(2025).expect("valid annual period");
    let model = {
        let mut model_builder = ModelBuilder::new("mixed credit units");
        model_builder.source_snapshot("goal-seek-fixture");
        model_builder.periods("2025..2025", None).unwrap();
        model_builder.value(
            "total_debt",
            &[(
                period,
                AmountOrScalar::amount(100.0, Currency::USD).unwrap(),
            )],
        );
        model_builder.value(
            "ebitda",
            &[(period, AmountOrScalar::amount(10.0, Currency::EUR).unwrap())],
        );
        model_builder.value(
            "interest_expense",
            &[(period, AmountOrScalar::amount(2.0, Currency::GBP).unwrap())],
        );
        model_builder.build().unwrap()
    };
    let mut results = Evaluator::new().evaluate(&model).unwrap();
    let report = credit_assessment(&results, period).unwrap();
    assert_eq!(report.leverage_ratio, None);
    assert_eq!(report.interest_coverage, None);
    let context = CheckContext::new(&model, &results);
    let leverage = LeverageRangeCheck {
        debt_node: "total_debt".into(),
        ebitda_node: "ebitda".into(),
        warn_range: (0.0, 6.0),
        error_range: (0.0, 8.0),
    };
    let coverage = CoverageFloorCheck {
        numerator_node: "ebitda".into(),
        denominator_node: "interest_expense".into(),
        min_warning: 2.0,
        min_error: 1.0,
    };
    assert!(leverage.execute(&context).is_err());
    assert!(coverage.execute(&context).is_err());
    results.node_value_types.clear();
    let report = credit_assessment(&results, period).unwrap();
    assert_eq!(report.leverage_ratio, None);
    assert_eq!(report.interest_coverage, None);
    let context = CheckContext::new(&model, &results);
    assert!(leverage.execute(&context).is_err());
    assert!(coverage.execute(&context).is_err());
}

#[test]
fn credit_checks_reject_overflowing_ratios() {
    use finstack_quant_statements::checks::{Check, CheckContext};
    use finstack_quant_statements::evaluator::Evaluator;
    use finstack_quant_statements_analytics::analysis::{CoverageFloorCheck, LeverageRangeCheck};
    let period = PeriodId::annual(2025).expect("valid annual period");
    let model = {
        let mut model_builder = ModelBuilder::new("overflowing credit ratio");
        model_builder.source_snapshot("goal-seek-fixture");
        model_builder.periods("2025..2025", None).unwrap();
        model_builder.value("large", &[(period, AmountOrScalar::scalar(100.0))]);
        model_builder.value("small", &[(period, AmountOrScalar::scalar(1e-320))]);
        model_builder.build().unwrap()
    };
    let results = Evaluator::new().evaluate(&model).unwrap();
    let context = CheckContext::new(&model, &results);
    assert!(
        LeverageRangeCheck {
            debt_node: "large".into(),
            ebitda_node: "small".into(),
            warn_range: (0.0, 6.0),
            error_range: (0.0, 8.0),
        }
        .execute(&context)
        .is_err()
    );
    assert!(
        CoverageFloorCheck {
            numerator_node: "large".into(),
            denominator_node: "small".into(),
            min_warning: 2.0,
            min_error: 1.0,
        }
        .execute(&context)
        .is_err()
    );
}

#[test]
fn credit_reports_reject_contradictory_numeric_and_monetary_values() {
    use finstack_quant_core::{currency::Currency, money::Money};
    use finstack_quant_statements::evaluator::Evaluator;
    use finstack_quant_statements_analytics::analysis::credit_assessment;
    let period = PeriodId::annual(2025).expect("valid annual period");
    let model = {
        let mut model_builder = ModelBuilder::new("contradictory monetary projection");
        model_builder.source_snapshot("goal-seek-fixture");
        model_builder.periods("2025..2025", None).unwrap();
        model_builder.value_money(
            "total_debt",
            &[(period, Money::from((500_i64, Currency::USD)))],
        );
        model_builder.value_money("ebitda", &[(period, Money::from((100_i64, Currency::USD)))]);
        model_builder.build().unwrap()
    };
    let mut results = Evaluator::new().evaluate(&model).unwrap();
    assert_eq!(
        credit_assessment(&results, period).unwrap().leverage_ratio,
        Some(5.0)
    );
    results.cells.get_mut("ebitda").unwrap().insert(
        period,
        finstack_quant_statements::evaluator::ResultCell::scalar(1_000.0).expect("finite"),
    );
    assert_eq!(
        credit_assessment(&results, period).unwrap().leverage_ratio,
        None
    );
    let precise = Money::from_decimal_str("100.12345", Currency::USD).unwrap();
    results.set_cell(
        "ebitda",
        period,
        finstack_quant_statements::evaluator::ResultCell::money(precise),
    );
    assert_eq!(
        credit_assessment(&results, period).unwrap().leverage_ratio,
        Some(4.993835110556018)
    );
}

#[test]
fn working_capital_rejects_currency_change_without_metadata() {
    use finstack_quant_core::{currency::Currency, money::Money};
    use finstack_quant_statements::checks::{Check, CheckContext};
    use finstack_quant_statements::evaluator::Evaluator;
    use finstack_quant_statements_analytics::analysis::WorkingCapitalConsistency;
    let first = PeriodId::quarter(2025, 1).unwrap();
    let second = PeriodId::quarter(2025, 2).unwrap();
    let model = {
        let mut model_builder = ModelBuilder::new("changed working capital currency");
        model_builder.source_snapshot("goal-seek-fixture");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value_money(
            "wc",
            &[
                (first, Money::from((0_i64, Currency::USD))),
                (second, Money::from((-10_i64, Currency::USD))),
            ],
        );
        model_builder.value_money(
            "assets",
            &[
                (first, Money::from((100_i64, Currency::USD))),
                (second, Money::from((110_i64, Currency::USD))),
            ],
        );
        model_builder.build().unwrap()
    };
    let mut results = Evaluator::new().evaluate(&model).unwrap();
    results.node_value_types.clear();
    results.set_cell(
        "assets",
        first,
        finstack_quant_statements::evaluator::ResultCell::money(Money::from((
            100_i64,
            Currency::EUR,
        ))),
    );
    let context = CheckContext::new(&model, &results);
    let error = WorkingCapitalConsistency {
        wc_change_cf_node: "wc".into(),
        current_assets_nodes: vec!["assets".into()],
        current_liabilities_nodes: Vec::new(),
        tolerance: None,
    }
    .execute(&context)
    .unwrap_err();
    assert!(error.to_string().contains("retain its type and currency"));
}

#[test]
fn growth_terminal_flow_rejects_missing_calendar_quarters() {
    use finstack_quant_core::{currency::Currency, money::Money};
    use finstack_quant_statements_analytics::analysis::{DcfInputs, DcfOptions, evaluate_dcf};
    use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;
    let values: Vec<_> = (2025..=2026)
        .flat_map(|year| {
            (1..=4).map(move |quarter| {
                (
                    PeriodId::quarter(year, quarter).unwrap(),
                    Money::from((25_i64, Currency::USD)),
                )
            })
        })
        .collect();
    let mut model = {
        let mut model_builder = ModelBuilder::new("sparse terminal year");
        model_builder.source_snapshot("goal-seek-fixture");
        model_builder.periods("2025Q1..2026Q4", None).unwrap();
        model_builder.value_money("ufcf", &values);
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().unwrap()
    };
    dcf::snapshot(&mut model);
    let terminal = TerminalValueSpec::GordonGrowth {
        stable_growth_rate: 0.02,
    };
    let valid = evaluate_dcf(
        &model,
        &dcf::request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: terminal.clone(),
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(0.0),
            },
            DcfOptions::default(),
            dcf::forecast_start(&model),
        ),
        None,
    )
    .unwrap();
    assert_eq!(
        valid
            .dcf_instrument
            .unwrap()
            .normalized_annual_fcff
            .map(|flow| flow.amount()),
        Some(100.0)
    );
    let missing_period = PeriodId::quarter(2026, 1).unwrap();
    let mut rows = model.periods.to_vec();
    rows.retain(|period| period.get_id() != missing_period);
    model.periods =
        finstack_quant_core::dates::PeriodPlan::new(model.periods.get_calendar(), rows).unwrap();
    model
        .nodes
        .get_mut("ufcf")
        .unwrap()
        .values
        .as_mut()
        .unwrap()
        .shift_remove(&missing_period);
    let error = model
        .validate_semantics()
        .expect_err("a plan with a missing period is not canonical");
    assert!(error.to_string().contains("contiguous"), "{error}");
    let error = evaluate_dcf(
        &model,
        &dcf::request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: terminal,
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(0.0),
            },
            DcfOptions::default(),
            dcf::forecast_start(&model),
        ),
        None,
    )
    .unwrap_err();
    assert!(error.to_string().contains("contiguous"), "{error}");
}

#[test]
fn growth_terminal_flow_rejects_partial_week_at_calendar_year_boundary() {
    use finstack_quant_core::{currency::Currency, money::Money};
    use finstack_quant_statements_analytics::analysis::{DcfInputs, DcfOptions, evaluate_dcf};
    use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;
    let values: Vec<_> = (1..=52)
        .map(|week| {
            (
                PeriodId::week(2025, week).unwrap(),
                Money::from((25_i64, Currency::USD)),
            )
        })
        .collect();
    let mut model = {
        let mut model_builder = ModelBuilder::new("unaligned weekly terminal year");
        model_builder.source_snapshot("goal-seek-fixture");
        model_builder.periods("2025W01..W52", None).unwrap();
        model_builder.value_money("ufcf", &values);
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().unwrap()
    };
    dcf::snapshot(&mut model);
    let error = evaluate_dcf(
        &model,
        &dcf::request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: TerminalValueSpec::GordonGrowth {
                    stable_growth_rate: 0.02,
                },
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(0.0),
            },
            DcfOptions::default(),
            dcf::forecast_start(&model),
        ),
        None,
    )
    .unwrap_err();
    assert!(error.to_string().contains("complete contiguous history"));
}

/// A valuation date inside the annual 2025 period leaves a July-December
/// stub. The annual identifier always spans the whole calendar year, so the
/// DCF refuses to discount it as the stub's flow without a modeled forward
/// remainder.
#[test]
fn growth_terminal_flow_rejects_annual_identifier_on_partial_year() {
    use finstack_quant_core::{currency::Currency, money::Money};
    use finstack_quant_statements_analytics::analysis::{DcfInputs, DcfOptions, evaluate_dcf};
    use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;
    let actual = PeriodId::annual(2024).expect("valid annual period");
    let forecast = PeriodId::annual(2025).expect("valid annual period");
    let mut model = {
        let mut model_builder = ModelBuilder::new("annual period across the valuation date");
        model_builder.source_snapshot("goal-seek-fixture");
        model_builder.periods("2024..2025", Some("2024")).unwrap();
        model_builder.value_money(
            "ufcf",
            &[
                (actual, Money::from((100_i64, Currency::USD))),
                (forecast, Money::from((100_i64, Currency::USD))),
            ],
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().unwrap()
    };
    dcf::snapshot(&mut model);
    let error = evaluate_dcf(
        &model,
        &dcf::request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: TerminalValueSpec::GordonGrowth {
                    stable_growth_rate: 0.02,
                },
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(0.0),
            },
            DcfOptions::default(),
            date!(2025 - 07 - 01),
        ),
        None,
    )
    .expect_err("an annual flow cannot stand in for its stub");
    assert!(
        error
            .to_string()
            .contains("crosses the DCF valuation date and requires a modeled forward remainder"),
        "{error}"
    );
}

#[test]
fn growth_terminal_flow_uses_complete_year_across_half_year_periods() {
    use finstack_quant_core::{currency::Currency, money::Money};
    use finstack_quant_statements_analytics::analysis::{DcfInputs, DcfOptions, evaluate_dcf};
    use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;
    let actual = PeriodId::half(2024, 2).expect("valid half-year period");
    let forecast = PeriodId::half(2025, 1).expect("valid half-year period");
    let mut model = {
        let mut model_builder = ModelBuilder::new("complete year across half-years");
        model_builder.source_snapshot("goal-seek-fixture");
        model_builder
            .periods("2024H2..2025H1", Some("2024H2"))
            .unwrap();
        model_builder.value_money(
            "ufcf",
            &[
                (actual, Money::from((100_i64, Currency::USD))),
                (forecast, Money::from((100_i64, Currency::USD))),
            ],
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().unwrap()
    };
    dcf::snapshot(&mut model);
    let result = evaluate_dcf(
        &model,
        &dcf::request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: TerminalValueSpec::GordonGrowth {
                    stable_growth_rate: 0.02,
                },
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(0.0),
            },
            DcfOptions::default(),
            dcf::forecast_start(&model),
        ),
        None,
    )
    .unwrap();
    let dcf = result.dcf_instrument.unwrap();
    assert_eq!(
        dcf.normalized_annual_fcff.map(|flow| flow.amount()),
        Some(200.0)
    );
    let terminal_value = dcf.calculate_terminal_value().unwrap();
    assert!((terminal_value - 2550.0).abs() < 1e-10);
}
