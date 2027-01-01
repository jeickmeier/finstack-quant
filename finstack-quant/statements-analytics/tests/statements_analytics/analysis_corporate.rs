//! Corporate analysis integration tests.
#![allow(clippy::expect_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::CheckSuite;
use finstack_quant_statements::checks::builtins::NonFiniteCheck;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::AmountOrScalar;
use finstack_quant_statements_analytics::analysis::{DcfInputs, DcfOptions, evaluate_dcf};
use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;
use time::Month;

use crate::dcf;

fn non_finite_suite() -> CheckSuite {
    CheckSuite::builder("corporate-test")
        .add_check(NonFiniteCheck {
            nodes: finstack_quant_statements::checks::builtins::NodeSelection::all(),
        })
        .build()
        .expect("unique check ids")
}

#[test]
fn test_dcf_evaluation_gordon_growth() {
    let mut model = {
        let mut model_builder = ModelBuilder::new("test-corp");
        model_builder
            .periods("2025Q1..Q4", None)
            .expect("valid periods");
        model_builder.value_money(
            "ufcf",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    Money::new(110_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    Money::new(120_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    Money::new(130_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("valid model")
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
                net_debt_override: Some(50_000.0),
            },
            DcfOptions::default(),
            dcf::forecast_start(&model),
        ),
        None,
    )
    .expect("DCF evaluation should succeed");

    // Independent ACT/365.25 worksheet in 120-digit Decimal, using the
    // exact binary64 quote of 10%. Check each reporting row before summing.
    let expected = [
        (
            0.243_668_720_054_757,
            0.977_043_494_485_75,
            97_704.349_448_575,
        ),
        (
            0.492_813_141_683_778_2,
            0.954_115_916_505_785_6,
            104_952.750_815_636_42,
        ),
        (
            0.744_695_414_099_931_6,
            0.931_483_265_867_549_7,
            111_777.991_904_105_96,
        ),
        (
            0.996_577_686_516_084_9,
            0.909_387_485_924_007_1,
            118_220.373_170_120_92,
        ),
    ];
    assert_eq!(result.periods.len(), 4);
    for (row, (years, factor, pv)) in result.periods.iter().zip(expected) {
        assert!((row.discount_years - years).abs() < 1.12e-16);
        assert!((row.discount_factor - factor).abs() < 2.23e-16);
        assert!((row.present_value - pv).abs() < 4.37e-11);
    }

    // ACT/365.25 worksheet, days 89/180/272/364. Annualized
    // FCFF 460,000, terminal 5,865,000, USD amounts within a cent.
    assert!((result.enterprise_value.amount() - 5766213.070282739).abs() < 0.01);
    assert!((result.equity_value.amount() - 5716213.070282739).abs() < 0.01);
    assert_eq!(result.equity_value.currency(), Currency::USD);
}

#[test]
fn test_dcf_rejects_scalar_ufcf_node() {
    let mut model = {
        let mut model_builder = ModelBuilder::new("scalar-ufcf");
        model_builder.periods("2025Q1..Q1", None).expect("periods");
        model_builder.value_scalar(
            "ufcf",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                100_000.0,
            )],
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("model")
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
    .expect_err("scalar UFCF must fail");
    assert!(error.to_string().contains("must be monetary"));
}

#[test]
fn test_cs_cashflows_populated_on_statement_result() {
    let issue = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("valid date");

    let model = {
        let mut model_builder = ModelBuilder::new("cs-test");
        model_builder
            .periods("2025Q1..Q2", None)
            .expect("valid periods");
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
        model_builder.add_debt(
            "BOND-001",
            fixed_bond(
                "BOND-001",
                Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                0.05,
                issue,
                maturity,
                "USD-OIS",
            ),
        );
        model_builder.build().expect("model should build")
    };

    // Market context with a simple discount curve
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve should build");
    let market_ctx = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let mut evaluator = Evaluator::new();
    let result = evaluator
        .evaluate_with_market(
            &model,
            &market_ctx,
            issue,
            finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
        )
        .expect("evaluation should succeed");

    // cs_cashflows should be populated when model has a capital structure
    assert!(
        result.cs_cashflows.is_some(),
        "cs_cashflows should be Some when model has capital_structure"
    );

    let cs = result.cs_cashflows.as_ref().expect("cs_cashflows present");

    // Should have per-instrument data for BOND-001
    assert!(
        cs.by_instrument.contains_key("BOND-001"),
        "by_instrument should contain BOND-001"
    );

    // Should have totals for both periods
    let q1 = PeriodId::quarter(2025, 1).expect("valid period fixture");
    let q2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
    assert!(cs.totals.contains_key(&q1), "totals should contain Q1 2025");
    assert!(cs.totals.contains_key(&q2), "totals should contain Q2 2025");

    // Bullet principal remains at par throughout the first half.
    let total_balance_q1 = cs
        .get_component("debt_balance", "total", &q1)
        .expect("total debt balance Q1");
    assert_eq!(total_balance_q1, 10_000_000.0);
    assert_eq!(
        cs.get_component("debt_balance", "total", &q2)
            .expect("total debt balance Q2"),
        10_000_000.0
    );
}

#[test]
fn test_dcf_with_market_context() {
    let mut model = {
        let mut model_builder = ModelBuilder::new("mkt-test");
        model_builder
            .periods("2025Q1..Q4", None)
            .expect("valid periods");
        model_builder.value_money(
            "ufcf",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("valid model")
    };
    dcf::snapshot(&mut model);

    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let options = DcfOptions::default();

    // Test with None market context
    let result_no_market = evaluate_dcf(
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
            options.clone(),
            dcf::forecast_start(&model),
        ),
        None,
    )
    .expect("should succeed without market context");

    assert_eq!(result_no_market.equity_value.currency(), Currency::USD);

    let market = MarketContext::new();
    let result_with_market = evaluate_dcf(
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
            options,
            as_of,
        ),
        Some(&market),
    )
    .expect("should succeed with market context and as_of");

    // Flat quarterly 100k receipts plus 5.1m Gordon terminal at 10%.
    for value in [&result_with_market, &result_no_market] {
        assert!((value.enterprise_value.amount() - 5015079.194490745).abs() < 0.01);
        assert!((value.equity_value.amount() - 5015079.194490745).abs() < 0.01);
    }
    // With empty market, results should be the same
    assert!(
        (result_no_market.equity_value.amount() - result_with_market.equity_value.amount()).abs()
            < 0.01,
        "Results should match for empty vs None market context"
    );
}

#[test]
fn test_dcf_excludes_historical_periods_from_explicit_flows() {
    let mut model = {
        let mut model_builder = ModelBuilder::new("hist-vs-forecast");
        model_builder
            .periods("2025Q1..Q4", Some("2025Q2"))
            .expect("valid periods");
        model_builder.value_money(
            "ufcf",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    Money::new(110_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    Money::new(120_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    Money::new(130_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("valid model")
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
    .expect("DCF evaluation should succeed");

    let dcf = result
        .dcf_instrument
        .expect("dcf instrument should be returned");
    assert_eq!(
        dcf.flows.len(),
        2,
        "only forecast periods should feed DCF flows"
    );
    assert_eq!(dcf.flows[0].1.amount(), 120_000.0);
    assert_eq!(dcf.flows[1].1.amount(), 130_000.0);
}

#[test]
fn test_dcf_uses_as_of_for_valuation_date_and_auto_net_debt() {
    let mut model = {
        let mut model_builder = ModelBuilder::new("hist-boundary-dcf");
        model_builder
            .periods("2025Q1..Q4", Some("2025Q2"))
            .expect("valid periods");
        model_builder.value_money(
            "ufcf",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    Money::new(110_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    Money::new(120_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    Money::new(130_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        );
        model_builder.value(
            "total_debt",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::amount(100.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::amount(100.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::amount(40.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::amount(10.0, Currency::USD).unwrap(),
                ),
            ],
        );
        model_builder.value(
            "cash",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::amount(0.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::amount(0.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::amount(0.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::amount(0.0, Currency::USD).unwrap(),
                ),
            ],
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("valid model")
    };
    dcf::snapshot(&mut model);

    let as_of = Date::from_calendar_date(2025, Month::August, 15).expect("valid date");
    let mut request = dcf::request(
        &model,
        DcfInputs {
            wacc: 0.10,
            terminal_value: TerminalValueSpec::GordonGrowth {
                stable_growth_rate: 0.02,
            },
            ufcf_node: "ufcf".to_string(),
            net_debt_override: None,
        },
        DcfOptions::default(),
        as_of,
    );
    let remainder = PeriodId::quarter(2025, 3).expect("quarter");
    let mut node = finstack_quant_statements::types::NodeSpec::new(
        "forward_ufcf",
        finstack_quant_statements::types::NodeType::Value,
    );
    node.values = Some(indexmap::IndexMap::from([(
        remainder,
        AmountOrScalar::Amount(Money::from((60_000_i64, Currency::USD))),
    )]));
    model.nodes.insert(node.node_id.clone(), node);
    assert!(
        evaluate_dcf(&model, &request, None)
            .unwrap_err()
            .to_string()
            .contains("modeled forward remainder")
    );
    request.projection.forward_remainder_node = Some("forward_ufcf".to_string());
    let result = evaluate_dcf(&model, &request, None).expect("dated DCF");
    assert_eq!(result.periods[0].free_cash_flow, 60_000.0);

    let last_available_period = model
        .periods
        .iter()
        .rev()
        .find(|period| period.get_end() <= as_of)
        .expect("balance-sheet period before valuation date");
    let dcf = result
        .dcf_instrument
        .as_ref()
        .expect("dcf instrument should be returned");

    assert_eq!(
        dcf.valuation_date, as_of,
        "DCF should discount from the supplied as-of date"
    );
    assert!(
        (result.net_debt.amount() - 100.0).abs() < 1e-9,
        "auto net debt should come from the latest balance sheet before as-of"
    );
    assert_eq!(
        last_available_period.get_id(),
        PeriodId::quarter(2025, 2).expect("valid period fixture")
    );
}

#[test]
fn test_dcf_forecast_only_requires_opening_balance_or_override() {
    let mut model = {
        let mut model_builder = ModelBuilder::new("forecast-only-dcf");
        model_builder
            .periods("2025Q1..Q4", None)
            .expect("valid periods");
        model_builder.value_money(
            "ufcf",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    Money::new(110_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    Money::new(120_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    Money::new(130_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        );
        model_builder.value(
            "total_debt",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::amount(100.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::amount(75.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::amount(40.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::amount(10.0, Currency::USD).unwrap(),
                ),
            ],
        );
        model_builder.value(
            "cash",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    AmountOrScalar::amount(0.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    AmountOrScalar::amount(0.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    AmountOrScalar::amount(0.0, Currency::USD).unwrap(),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    AmountOrScalar::amount(0.0, Currency::USD).unwrap(),
                ),
            ],
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("valid model")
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
                net_debt_override: None,
            },
            DcfOptions::default(),
            dcf::forecast_start(&model),
        ),
        None,
    )
    .expect_err("future forecast balances must not be used for opening net debt");
    assert!(result.to_string().contains("No balance-sheet period"));
}

// --- Parity tests: all wrapper entrypoints must produce identical results ---

fn make_simple_dcf_model() -> finstack_quant_statements::types::FinancialModelSpec {
    {
        let mut model_builder = ModelBuilder::new("parity-dcf");
        model_builder
            .periods("2025Q1..Q4", None)
            .expect("valid periods");
        model_builder.value_money(
            "ufcf",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    Money::new(110_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    Money::new(120_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    Money::new(130_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("valid model")
    }
}

#[test]
fn parity_orchestrator_dcf_matches_standalone() {
    use finstack_quant_statements_analytics::analysis::CorporateAnalysisBuilder;
    let mut model = make_simple_dcf_model();
    dcf::snapshot(&mut model);
    let tv = TerminalValueSpec::GordonGrowth {
        stable_growth_rate: 0.02,
    };

    let request = dcf::request(
        &model,
        DcfInputs {
            wacc: 0.10,
            terminal_value: tv,
            ufcf_node: "ufcf".to_string(),
            net_debt_override: Some(50_000.0),
        },
        DcfOptions::default(),
        dcf::forecast_start(&model),
    );
    let standalone = evaluate_dcf(&model, &request, None).expect("standalone DCF");

    let orchestrated = CorporateAnalysisBuilder::new(model)
        .dcf(request)
        .checks(non_finite_suite())
        .analyze()
        .expect("orchestrated analysis")
        .equity
        .expect("equity result");

    for value in [&standalone, &orchestrated] {
        assert!((value.enterprise_value.amount() - 5766213.070282739).abs() < 0.01);
        assert!((value.equity_value.amount() - 5716213.070282739).abs() < 0.01);
    }
    assert!(
        (standalone.equity_value.amount() - orchestrated.equity_value.amount()).abs() < 1e-6,
        "standalone and orchestrated DCF must match: {} vs {}",
        standalone.equity_value.amount(),
        orchestrated.equity_value.amount()
    );
}

// --- Quant review fixes: terminal-flow annualization, discounting basis ---

/// Quarterly grid + Gordon Growth: the terminal flow must be annualized as
/// the trailing sum of the final year's quarters, so the TV matches the
/// hand-computed Gordon value on the annual flow.
#[test]
fn quarterly_gordon_terminal_value_uses_annualized_flow() {
    let mut model = make_simple_dcf_model(); // quarterly UFCF: 100k,110k,120k,130k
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
    .expect("DCF evaluation");

    let dcf = result.dcf_instrument.expect("instrument");
    let annual_flow = 460_000.0;
    assert_eq!(
        dcf.normalized_annual_fcff.map(|flow| flow.amount()),
        Some(annual_flow)
    );

    let tv = dcf.calculate_terminal_value().expect("terminal value");
    let expected_tv = 5_865_000.0;
    assert!(
        (tv - expected_tv).abs() < 1e-6,
        "quarterly-grid TV must capitalize the trailing annual flow: expected {expected_tv}, got {tv}"
    );
}

/// Annual grid: terminal value behavior is unchanged (last flow used as-is).
#[test]
fn annual_gordon_terminal_value_unchanged() {
    let mut model = {
        let mut model_builder = ModelBuilder::new("annual-dcf");
        model_builder
            .periods("2025..2027", None)
            .expect("valid periods");
        model_builder.value_money(
            "ufcf",
            &[
                (
                    PeriodId::annual(2025).expect("valid annual period"),
                    Money::new(400_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::annual(2026).expect("valid annual period"),
                    Money::new(440_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::annual(2027).expect("valid annual period"),
                    Money::new(480_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        );
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("valid model")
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
    .expect("DCF evaluation");

    let dcf = result.dcf_instrument.expect("instrument");
    assert_eq!(
        dcf.normalized_annual_fcff.map(|flow| flow.amount()),
        Some(480_000.0)
    );

    let tv = dcf.calculate_terminal_value().expect("terminal value");
    let expected_tv = 6_120_000.0;
    assert!((tv - expected_tv).abs() < 1e-6);
}

/// A "USD-DISCOUNT" market curve must not change the discounting basis:
/// all components stay on WACC and equity = EV - net debt holds exactly.
#[test]
fn usd_discount_curve_does_not_mix_discounting_bases() {
    let mut model = make_simple_dcf_model();
    dcf::snapshot(&mut model);
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let usd_discount = DiscountCurve::builder("USD-DISCOUNT")
        .base_date(base_date)
        .knots([(0.0, 1.0), (5.0, 0.8)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(usd_discount)
        .expect("insert market curve");

    let net_debt = 50_000.0;
    let with_market = evaluate_dcf(
        &model,
        &dcf::request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: TerminalValueSpec::GordonGrowth {
                    stable_growth_rate: 0.02,
                },
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(net_debt),
            },
            DcfOptions::default(),
            base_date,
        ),
        Some(&market),
    )
    .expect("DCF with market");

    let without_market = evaluate_dcf(
        &model,
        &dcf::request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: TerminalValueSpec::GordonGrowth {
                    stable_growth_rate: 0.02,
                },
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(net_debt),
            },
            DcfOptions::default(),
            dcf::forecast_start(&model),
        ),
        None,
    )
    .expect("DCF without market");

    // Internal consistency of the envelope: equity = EV - net debt.
    for value in [&with_market, &without_market] {
        assert!((value.enterprise_value.amount() - 5766213.070282739).abs() < 1e-6);
        assert_eq!(value.net_debt.amount(), 50_000.0);
        assert_eq!(
            value.equity_bridge.as_ref().unwrap().net_adjustment(),
            50_000.0
        );
        assert!((value.equity_value.amount() - 5716213.070282739).abs() < 1e-6);
    }

    // Loading a conventionally-named curve must not change the valuation.
    assert!(
        (with_market.equity_value.amount() - without_market.equity_value.amount()).abs() < 1e-6,
        "a USD-DISCOUNT market curve must not alter the WACC discounting basis"
    );

    // The DCF carries no discount-curve reference at all: it discounts at its
    // own WACC, so a market curve cannot change the basis.
    assert!(with_market.dcf_instrument.is_some());
}

/// NaN terminal-value parameters must error instead of producing NaN values.
#[test]
fn nan_terminal_value_parameters_error() {
    let mut model = make_simple_dcf_model();
    dcf::snapshot(&mut model);

    let result = evaluate_dcf(
        &model,
        &dcf::request(
            &model,
            DcfInputs {
                wacc: 0.10,
                terminal_value: TerminalValueSpec::GordonGrowth {
                    stable_growth_rate: f64::NAN,
                },
                ufcf_node: "ufcf".to_string(),
                net_debt_override: Some(0.0),
            },
            DcfOptions::default(),
            dcf::forecast_start(&model),
        ),
        None,
    );
    assert!(result.is_err(), "NaN growth_rate must fail closed");
}

#[test]
fn stable_growth_above_policy_ceiling_is_rejected() {
    let mut model = make_simple_dcf_model();
    dcf::snapshot(&mut model);
    let mut request = dcf::request(
        &model,
        DcfInputs {
            wacc: 0.10,
            terminal_value: TerminalValueSpec::GordonGrowth {
                stable_growth_rate: 0.04,
            },
            ufcf_node: "ufcf".to_string(),
            net_debt_override: Some(0.0),
        },
        DcfOptions::default(),
        dcf::forecast_start(&model),
    );
    request.projection.stable_growth_ceiling = Some(0.03);
    let error =
        evaluate_dcf(&model, &request, None).expect_err("growth above policy ceiling must fail");
    assert!(error.to_string().contains("ceiling"));
}

/// Standalone DCF must evaluate statements with market + as_of so
/// curve-dependent capital-structure nodes such as `cs.interest` resolve.
#[test]
fn evaluate_dcf_uses_curve_for_cs_interest() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let disc_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.8)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let mut model = {
        let mut model_builder = ModelBuilder::new("dcf-cs-interest");
        model_builder
            .periods("2025Q1..Q4", Some("2025Q1"))
            .expect("periods");
        model_builder.value_money(
            "revenue",
            &[
                (
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 2).expect("valid period fixture"),
                    Money::new(1_100_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 3).expect("valid period fixture"),
                    Money::new(1_200_000.0, Currency::USD).expect("valid money fixture"),
                ),
                (
                    PeriodId::quarter(2025, 4).expect("valid period fixture"),
                    Money::new(1_300_000.0, Currency::USD).expect("valid money fixture"),
                ),
            ],
        );
        model_builder
            .availability_dates(
                "revenue",
                &[(
                    PeriodId::quarter(2025, 1).expect("valid period fixture"),
                    as_of,
                )],
            )
            .expect("availability");
        model_builder.add_debt(
            "BOND-001",
            fixed_bond(
                "BOND-001",
                Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                0.05,
                as_of,
                Date::from_calendar_date(2026, Month::January, 1).expect("valid date"),
                "USD-OIS",
            ),
        );
        model_builder
            .compute("ufcf", "revenue - cs.interest_expense.total")
            .expect("formula");
        model_builder.with_meta("currency", serde_json::json!("USD"));
        model_builder.build().expect("model")
    };
    dcf::snapshot(&mut model);

    let no_market = evaluate_dcf(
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
            as_of,
        ),
        None,
    )
    .expect("a fixed-rate bond's contractual coupons need no market data");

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
            as_of,
        ),
        Some(&market),
    )
    .expect("standalone DCF must evaluate CS interest from the market curve");

    // Semiannual 30/360 July coupon is USD 25,000. Annual FCFF
    // includes actual Q1, explicit PV includes Q2 to Q4 only.
    for value in [&result, &no_market] {
        assert!((value.enterprise_value.amount() - 56371932.86555667).abs() < 0.01);
        let dcf = value.dcf_instrument.as_ref().unwrap();
        assert_eq!(dcf.flows.len(), 3);
        assert_eq!(dcf.flows[0].1.amount(), 1_100_000.0);
        assert_eq!(dcf.flows[1].1.amount(), 1_175_000.0);
        assert_eq!(dcf.flows[2].1.amount(), 1_300_000.0);
        assert_eq!(dcf.normalized_annual_fcff.unwrap().amount(), 4_575_000.0);
    }
}

/// Quarterly model with actuals through 2025Q2 whose UFCF is explicit in
/// every quarter, as in the analyst model the UI values with a market.
fn quarter_end_dcf_model() -> finstack_quant_statements::types::FinancialModelSpec {
    let mut model_builder = ModelBuilder::new("quarter-end-as-of");
    model_builder
        .periods("2025Q1..Q4", Some("2025Q2"))
        .expect("valid periods");
    let flows: Vec<_> = (1..=4)
        .map(|q| {
            (
                PeriodId::quarter(2025, q).expect("valid period fixture"),
                Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
            )
        })
        .collect();
    model_builder.value_money("ufcf", &flows);
    model_builder.with_meta("currency", serde_json::json!("USD"));
    model_builder.build().expect("valid model")
}

fn dcf_with_market_as_of(as_of: Date) -> finstack_quant_statements::Result<()> {
    let mut model = quarter_end_dcf_model();
    dcf::snapshot(&mut model);
    model
        .get_node_mut("ufcf")
        .unwrap()
        .availability_dates
        .insert(
            PeriodId::quarter(2025, 2).unwrap(),
            time::macros::date!(2025 - 07 - 01),
        );
    let request = dcf::request(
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
        as_of,
    );
    evaluate_dcf(&model, &request, Some(&MarketContext::new())).map(|_| ())
}

#[test]
fn dcf_uses_only_observations_published_by_the_cut() {
    dcf_with_market_as_of(time::macros::date!(2025 - 06 - 30))
        .expect_err("quarter-end valuation cannot read the next day's publication");
    dcf_with_market_as_of(time::macros::date!(2025 - 07 - 01))
        .expect("the publication becomes visible on the cutoff date");
    let message = dcf_with_market_as_of(time::macros::date!(2026 - 01 - 01))
        .expect_err("no forecast flow ends after the model")
        .to_string();
    assert!(
        message.contains("in forecast periods ending after the valuation date 2026-01-01"),
        "{message}"
    );
}

/// A fixed-rate bond from the canonical Valuations constructor (US corporate
/// conventions: semi-annual 30/360), ready to attach with `add_debt`.
fn fixed_bond(
    id: &str,
    notional: finstack_quant_core::money::Money,
    coupon_rate: f64,
    issue: finstack_quant_core::dates::Date,
    maturity: finstack_quant_core::dates::Date,
    curve: &str,
) -> finstack_quant_statements::types::FinancialStatementInstrument {
    use finstack_quant_core::types::{CurveId, InstrumentId};
    finstack_quant_statements::types::FinancialStatementInstrument::Bond(
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id(InstrumentId::new(id))
            .notional(notional)
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
                    coupon_rate,
                    finstack_quant_core::dates::Tenor::semi_annual(),
                    finstack_quant_core::dates::DayCount::Thirty360,
                )
                .expect("valid cashflow spec"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new(curve))
            .settlement_convention(
                finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                },
            )
            .build()
            .expect("valid bond"),
    )
}

/// The three-statement suite reconciles `interest_expense` with the interest
/// the model's capital structure earned, with no node named.
#[test]
fn the_suite_reconciles_interest_expense_with_the_capital_structure() {
    use finstack_quant_statements::checks::{CheckOutcome, CheckResult, Severity};
    use finstack_quant_statements_analytics::analysis::{
        ThreeStatementPolicy, three_statement_checks,
    };

    let start = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let quarters =
        [1, 2, 3, 4].map(|quarter| PeriodId::quarter(2025, quarter).expect("valid period"));
    // The suite's interest check on a 5% semi-annual bond of 10 million,
    // against a model reporting `interest`, and the bond's quarterly totals.
    let reconcile = |issue: Date, interest: [f64; 4]| {
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(start)
                    .knots([(0.0, 1.0), (5.0, 0.9)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve should build"),
            )
            .expect("insert market curve");
        let mut builder = ModelBuilder::new("cs-interest");
        builder.periods("2025Q1..Q4", None).expect("valid periods");
        let reported: Vec<_> = quarters
            .iter()
            .zip(interest)
            .map(|(quarter, amount)| (*quarter, AmountOrScalar::scalar(amount)))
            .collect();
        builder.value("interest_expense", &reported);
        builder.add_debt(
            "BOND-001",
            fixed_bond(
                "BOND-001",
                Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
                0.05,
                issue,
                Date::from_calendar_date(2030, issue.month(), 1).expect("valid date"),
                "USD-OIS",
            ),
        );
        let model = builder.build().expect("model should build");
        let results = Evaluator::new()
            .evaluate_with_market(
                &model,
                &market,
                start,
                finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
            )
            .expect("evaluation should succeed");
        // One cent: accrued interest is not a whole number of cents.
        let policy = ThreeStatementPolicy {
            config: finstack_quant_statements::checks::CheckConfig {
                default_tolerance: 0.01,
                ..Default::default()
            },
            ..Default::default()
        };
        let report = three_statement_checks(&model, policy)
            .expect("valid suite")
            .run(&model, &results)
            .expect("suite should run");
        let check = report
            .results
            .iter()
            .find(|result| result.check_id == "interest_expense_reconciliation")
            .expect("the suite lists the interest check")
            .clone();
        let totals = results
            .cs_cashflows
            .expect("capital structure flows")
            .totals;
        (check, quarters.map(|quarter| totals[&quarter].clone()))
    };
    let failed = |check: &CheckResult| -> Vec<PeriodId> {
        let expected = if check.findings.is_empty() {
            CheckOutcome::Pass
        } else {
            CheckOutcome::Fail
        };
        assert_eq!(check.outcome, expected);
        check
            .findings
            .iter()
            .map(|finding| {
                assert_eq!(finding.severity, Severity::Error);
                let nodes: Vec<&str> = finding.nodes.iter().map(|node| node.as_str()).collect();
                assert_eq!(
                    nodes,
                    [
                        "interest_expense",
                        "cs.interest_expense.total",
                        "cs.accrued_interest.total",
                        "cs.interest_arrears.total"
                    ]
                );
                finding.period.expect("a period finding")
            })
            .collect()
    };
    let paid = |totals: &[finstack_quant_statements::capital_structure::CashflowBreakdown; 4]| {
        totals.clone().map(|total| {
            total
                .interest_expense_total()
                .expect("one currency")
                .amount()
        })
    };
    // A quarter of 5% on 10 million on the bond's 30/360 count:
    // 10,000,000 x 0.05 x 90/360.
    let quarterly = [125_000.0; 4];

    // A bond issued a month into the model opens at zero, so every quarter
    // is compared. It earns two months in Q1 and pays its first coupon in Q3.
    let inside = Date::from_calendar_date(2025, Month::February, 1).expect("valid date");
    let (unreconciled, totals) = reconcile(inside, [1.0; 4]);
    assert_eq!(
        totals[0].opening_balance.map(|opening| opening.amount()),
        Some(0.0)
    );
    assert_eq!(paid(&totals), [0.0, 0.0, 250_000.0, 0.0]);
    assert_eq!(failed(&unreconciled), quarters);
    // What each quarter earned, although only one quarter pays a coupon. Q1
    // earns two months: 10,000,000 x 0.05 x 60/360.
    let (reconciled, _) = reconcile(inside, [83_333.33, 125_000.0, 125_000.0, 125_000.0]);
    assert!(failed(&reconciled).is_empty());
    // One per cent short of what Q2 earned fails.
    let (short, _) = reconcile(inside, [83_333.33, 123_750.0, 125_000.0, 125_000.0]);
    assert_eq!(failed(&short), [quarters[1]]);

    // A bond issued a quarter before the model: coupons fall in Q2 and Q4.
    // The interest accrued at the model's start is not on record, so the
    // first quarter is not compared.
    let before = Date::from_calendar_date(2024, Month::October, 1).expect("valid date");
    let (unreconciled, totals) = reconcile(before, [1.0; 4]);
    assert_eq!(
        totals[0].opening_balance.map(|opening| opening.amount()),
        Some(10_000_000.0)
    );
    assert_eq!(paid(&totals), [0.0, 250_000.0, 0.0, 250_000.0]);
    assert_eq!(failed(&unreconciled), quarters[1..]);
    let (reconciled, _) = reconcile(before, quarterly);
    assert!(failed(&reconciled).is_empty());
}
