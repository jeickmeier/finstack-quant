//! Regression coverage for unit-safe formula checks and normalization reports.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::float_cmp)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::dates::StubKind;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId, Rate};
use finstack_quant_statements::adjustments::{Adjustment, NormalizationConfig};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::checks::builtins::BalanceSheetArticulation;
use finstack_quant_statements::checks::{
    Check, CheckCategory, CheckContext, CheckSuite, FormulaCheckSpec, Severity,
};
use finstack_quant_statements::evaluator::{Evaluator, StatementResult};
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec, NodeId};
use finstack_quant_statements::types::{FinancialStatementInstrument, NodeValueType};
use time::macros::date;

fn q1() -> PeriodId {
    PeriodId::quarter(2025, 1).unwrap()
}

fn formula_check(formula: &str, tolerance: Option<f64>) -> FormulaCheckSpec {
    FormulaCheckSpec {
        id: "accounting_units".into(),
        name: "Accounting units".into(),
        category: CheckCategory::AccountingIdentity,
        severity: Severity::Error,
        formula: formula.into(),
        message_template: "Identity failed in {period}".into(),
        mode: if tolerance.is_some() {
            finstack_quant_statements::checks::FormulaCheckMode::Residual
        } else {
            finstack_quant_statements::checks::FormulaCheckMode::Predicate
        },
        scope: finstack_quant_statements::checks::PeriodScope::AllPeriods,
        eligibility: None,
        tolerance,
    }
}

fn currency_model() -> FinancialModelSpec {
    {
        let mut model_builder = ModelBuilder::new("check units");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value(
            "usd",
            &[(q1(), AmountOrScalar::amount(100.0, Currency::USD).unwrap())],
        );
        model_builder.value(
            "eur",
            &[(q1(), AmountOrScalar::amount(100.0, Currency::EUR).unwrap())],
        );
        model_builder.value("count", &[(q1(), 100.0.into())]);
        model_builder.build().unwrap()
    }
}

#[test]
fn formula_checks_reject_incompatible_units_before_comparing_equal_numbers() {
    let model = currency_model();
    let results = Evaluator::new().evaluate(&model).unwrap();
    for (formula, tolerance) in [
        ("usd == eur", None),
        ("usd - eur", Some(0.01)),
        ("usd == count", None),
        ("usd - count", Some(0.01)),
        ("usd > 0", None),
    ] {
        let error = formula_check(formula, tolerance)
            .execute(&CheckContext::new(&model, &results))
            .expect_err("equal raw values must not hide incompatible units");
        assert!(
            error.to_string().contains("Dimensional mismatch"),
            "{formula}: {error}"
        );
    }
}

#[test]
fn formula_checks_reject_stale_result_units_instead_of_trusting_them() {
    let model = currency_model();
    let mut results = Evaluator::new().evaluate(&model).unwrap();
    results.node_value_types.insert(
        "eur".into(),
        NodeValueType::Monetary {
            currency: Currency::USD,
        },
    );
    let error = formula_check("usd - eur", Some(0.01))
        .execute(&CheckContext::new(&model, &results))
        .unwrap_err();
    assert!(error.to_string().contains("result units"));
}

#[test]
fn formula_checks_recover_missing_type_metadata_from_the_model() {
    let mut model = currency_model();
    let mut results = Evaluator::new().evaluate(&model).unwrap();
    results.node_value_types.clear();
    for node in model.nodes.values_mut() {
        node.value_type = None;
    }
    assert!(
        formula_check("usd - eur", Some(0.01))
            .execute(&CheckContext::new(&model, &results))
            .is_err()
    );
    for (formula, tolerance) in [("usd - usd", Some(0.01)), ("usd / usd == 1", None)] {
        assert!(
            formula_check(formula, tolerance)
                .execute(&CheckContext::new(&model, &results))
                .unwrap()
                .passed()
        );
    }
}

/// USD 2,000 at 10% pays a USD 100 semiannual coupon on January 1.
fn usd_coupon_model(include_eur: bool) -> (FinancialModelSpec, StatementResult) {
    let mut builder = ModelBuilder::new("coupon units");
    builder.periods("2025Q1..Q1", None).unwrap();
    builder.value_money("usd", &[(q1(), Money::from((100_i64, Currency::USD)))]);
    if include_eur {
        builder.value_money("eur", &[(q1(), Money::from((100_i64, Currency::EUR)))]);
    }
    let bond = {
    let __issue = date!(2024 - 01 - 01);
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.1).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("notes".into())
            .notional(Money::from((2_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    builder.add_debt("notes", FinancialStatementInstrument::Bond(bond));
    let model = builder.build().unwrap();
    let results = Evaluator::new().evaluate(&model).unwrap();
    (model, results)
}

#[test]
fn formula_checks_validate_capital_structure_reporting_units() {
    let (model, results) = usd_coupon_model(true);
    let flows = results.cs_cashflows.as_ref().unwrap();
    assert_eq!(
        flows.totals[&q1()].interest_expense_cash,
        Money::from((100_i64, Currency::USD))
    );

    assert!(
        formula_check("cs.interest_expense.total == usd", None)
            .execute(&CheckContext::new(&model, &results))
            .unwrap()
            .passed()
    );
    assert!(
        formula_check("cs.interest_expense.total == eur", None)
            .execute(&CheckContext::new(&model, &results))
            .is_err()
    );
}

#[test]
fn formula_checks_reject_incorrect_reporting_currency_metadata() {
    let (usd_model, mut results) = usd_coupon_model(false);
    results.cs_cashflows.as_mut().unwrap().reporting_currency = Some(Currency::EUR);
    let error = formula_check("cs.interest_expense.total == usd", None)
        .execute(&CheckContext::new(&usd_model, &results))
        .unwrap_err();
    assert!(error.to_string().contains("result currency"));
}

#[test]
fn formula_checks_keep_native_instrument_units_distinct_from_reporting_totals() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    use finstack_quant_statements::evaluator::ObservationCutoff;
    use std::sync::Arc;
    let bond = {
    let __issue = date!(2024 - 01 - 01);
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.1).unwrap();
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id(InstrumentId::new("EUR_BOND"))
            .notional(Money::from((1_000_i64, Currency::EUR)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id(CurveId::new("EUR-OIS"))
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    // First January coupon on EUR 1000 at 10% semiannual is EUR 50.
    // At the March close 1.20 USD/EUR gives USD 60.
    let observations = || {
        let mut builder = ModelBuilder::new("native currency declaration");
        builder.periods("2025Q1..Q1", None).unwrap();
        builder.value_money("usd", &[(q1(), Money::from((60_i64, Currency::USD)))]);
        builder.value_money("eur", &[(q1(), Money::from((50_i64, Currency::EUR)))]);
        builder
    };
    let mut builder = observations();
    builder.add_debt("EUR_BOND", FinancialStatementInstrument::Bond(bond));
    builder.reporting_currency(Currency::USD);
    builder.fx_policy(finstack_quant_statements::types::CapitalFxPolicy::PeriodEnd);
    let model = builder.build().unwrap();
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.2)])
        .unwrap();
    let market = MarketContext::new().insert_fx(Arc::new(FxMatrix::new(Arc::new(provider), None)));
    let mut results = Evaluator::new()
        .evaluate_with_market(
            &model,
            &market,
            date!(2025 - 01 - 01),
            ObservationCutoff::FullSnapshot,
        )
        .unwrap();
    let flows = results.cs_cashflows.as_ref().unwrap();
    assert_eq!(
        flows.by_instrument["EUR_BOND"][&q1()].interest_expense_cash,
        Money::from((50_i64, Currency::EUR))
    );
    assert_eq!(
        flows.totals[&q1()].interest_expense_cash,
        Money::from((60_i64, Currency::USD))
    );

    let result_only_model = observations().build().unwrap();
    for check_model in [&model, &result_only_model] {
        for formula in [
            "cs.interest_expense.EUR_BOND == eur",
            "cs.interest_expense.total == usd",
        ] {
            assert!(
                formula_check(formula, None)
                    .execute(&CheckContext::new(check_model, &results))
                    .unwrap()
                    .passed()
            );
        }
        let error = formula_check(
            "cs.interest_expense.EUR_BOND == cs.interest_expense.total",
            None,
        )
        .execute(&CheckContext::new(check_model, &results))
        .unwrap_err();
        assert!(error.to_string().contains("Dimensional mismatch"));
    }

    // Malformed external results must be rejected even with matching amounts.
    let total = flows.totals[&q1()].clone();
    results
        .cs_cashflows
        .as_mut()
        .unwrap()
        .by_instrument
        .get_mut("EUR_BOND")
        .unwrap()
        .insert(q1(), total);
    let error = formula_check("cs.interest_expense.EUR_BOND == usd", None)
        .execute(&CheckContext::new(&model, &results))
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("instrument 'EUR_BOND' result currency")
    );
}

fn checked_balance_sheet() -> (FinancialModelSpec, StatementResult, CheckSuite) {
    let model = {
        let mut model_builder = ModelBuilder::new("balance sheet");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("assets", &[(q1(), 100.0.into())]);
        model_builder.value("liabilities", &[(q1(), 60.0.into())]);
        model_builder.value("equity", &[(q1(), 40.0.into())]);
        model_builder.build().unwrap()
    };
    let suite = CheckSuite::builder("balance sheet")
        .add_check(BalanceSheetArticulation {
            assets_nodes: vec![NodeId::new("assets")],
            liabilities_nodes: vec![NodeId::new("liabilities")],
            equity_nodes: vec![NodeId::new("equity")],
            tolerance: None,
        })
        .build()
        .expect("unique check ids");
    let mut results = Evaluator::new().evaluate(&model).unwrap();
    results.check_report = Some(suite.run(&model, &results).unwrap());
    (model, results, suite)
}

#[test]
fn publishing_an_adjusted_metric_keeps_the_reported_values_and_their_report() {
    let (model, mut results, suite) = checked_balance_sheet();
    let original_report = results.check_report.clone();
    let config = NormalizationConfig::new("assets", "adjusted_assets")
        .add_adjustment(Adjustment::fixed(
            "asset_adjustment",
            "Asset adjustment",
            [(q1(), AmountOrScalar::scalar(50.0))].into_iter().collect(),
        ))
        .unwrap();

    finstack_quant_statements::adjustments::merge_into_results(&mut results, &config).unwrap();

    assert_eq!(results.get("adjusted_assets", &q1()), Some(150.0));
    // The reported line and the checks that describe it are untouched.
    assert_eq!(results.get("assets", &q1()), Some(100.0));
    assert_eq!(results.check_report, original_report);
    assert_eq!(suite.run(&model, &results).unwrap().summary.passed, 1);
}

#[test]
fn a_failed_publication_leaves_the_results_as_they_were() {
    let (_, mut results, _) = checked_balance_sheet();
    let original = results.clone();
    // An existing node is never overwritten.
    let collision = NormalizationConfig::new("assets", "liabilities");
    assert!(
        finstack_quant_statements::adjustments::merge_into_results(&mut results, &collision)
            .is_err()
    );
    let same = NormalizationConfig::new("assets", "assets");
    assert!(
        finstack_quant_statements::adjustments::merge_into_results(&mut results, &same).is_err()
    );
    assert_eq!(results.cells, original.cells);
    assert_eq!(results.check_report, original.check_report);
    assert!(results.normalizations.is_empty());
}

fn scalar_opening(value: f64) -> finstack_quant_statements::checks::DatedOpening {
    finstack_quant_statements::checks::DatedOpening {
        date: time::macros::date!(2025 - 01 - 01),
        value: finstack_quant_statements::types::AmountOrScalar::scalar(value),
    }
}

#[test]
fn balance_sheet_arithmetic_overflow_fails_without_publishing_nonfinite_numbers() {
    for (assets, liabilities, equity, relative_tolerance) in [
        ([1e308, 1e308], 1e308, 1e308, 1e-9),
        ([1e308, 0.0], -1e308, -1.0, 1e-9),
        ([1e308, 0.0], 5e307, 5e307, 10.0),
    ] {
        let p2 = PeriodId::quarter(2025, 2).unwrap();
        let mut builder = ModelBuilder::new("overflow");
        builder.periods("2025Q1..Q2", None).unwrap();
        for (name, first, second) in [
            ("a1", assets[0], 40.0),
            ("a2", assets[1], 60.0),
            ("l", liabilities, 70.0),
            ("e", equity, 30.0),
        ] {
            builder.value_scalar(name, &[(q1(), first), (p2, second)]);
        }
        let model = builder.build().unwrap();
        let results = Evaluator::new().evaluate(&model).unwrap();
        let mut context = CheckContext::new(&model, &results);
        context.config.default_relative_tolerance = relative_tolerance;
        context.config.materiality_threshold = f64::MAX;
        let check = BalanceSheetArticulation {
            assets_nodes: vec!["a1".into(), "a2".into()],
            liabilities_nodes: vec!["l".into()],
            equity_nodes: vec!["e".into()],
            tolerance: None,
        };
        // An unrepresentable sum or tolerance is an execution error: no
        // verdict and no non-finite number is published.
        let error = check.execute(&context).unwrap_err();
        assert!(
            error.to_string().contains("cannot be represented"),
            "{error}"
        );
        let suite = CheckSuite::builder("overflow")
            .config(context.config)
            .add_check(check)
            .build()
            .expect("unique check ids");
        assert!(suite.run(&model, &results).is_err());
    }
}

#[test]
fn cash_identities_reject_intermediate_overflow() {
    use finstack_quant_statements::checks::builtins::CashReconciliation;
    let p2 = PeriodId::quarter(2025, 2).unwrap();
    let mut builder = ModelBuilder::new("cash overflow");
    builder.periods("2025Q1..Q2", None).unwrap();
    for (name, values) in [
        ("cash", [1e308, 1e308]),
        ("flow", [0.0, 1e308]),
        ("cfo", [0.0, 1e308]),
        ("cfi", [0.0, 1e308]),
        ("cff", [0.0, -1e308]),
    ] {
        builder.value_scalar(name, &[(q1(), values[0]), (p2, values[1])]);
    }
    let model = builder.build().unwrap();
    let results = Evaluator::new().evaluate(&model).unwrap();
    let check = CashReconciliation {
        cash_balance_node: "cash".into(),
        total_cash_flow_node: "flow".into(),
        opening_balance: scalar_opening(1e308),
        adjustment_nodes: Vec::new(),
        cfo_node: Some("cfo".into()),
        cfi_node: Some("cfi".into()),
        cff_node: Some("cff".into()),
        tolerance: None,
    };
    let error = check
        .execute(&CheckContext::new(&model, &results))
        .unwrap_err();
    assert!(
        error.to_string().contains("cannot be represented"),
        "{error}"
    );
}

#[test]
fn retained_earnings_rejects_intermediate_overflow() {
    use finstack_quant_statements::checks::builtins::RetainedEarningsReconciliation;
    let p2 = PeriodId::quarter(2025, 2).unwrap();
    let mut builder = ModelBuilder::new("retained earnings overflow");
    builder.periods("2025Q1..Q2", None).unwrap();
    for (name, values) in [
        ("re", [1e308, 1e308]),
        ("ni", [0.0, 1e308]),
        ("div", [0.0, 1e308]),
    ] {
        builder.value_scalar(name, &[(q1(), values[0]), (p2, values[1])]);
    }
    let model = builder.build().unwrap();
    let results = Evaluator::new().evaluate(&model).unwrap();
    let check = RetainedEarningsReconciliation {
        retained_earnings_node: "re".into(),
        net_income_node: "ni".into(),
        opening_balance: scalar_opening(1e308),
        dividends_node: Some("div".into()),
        other_adjustments: Vec::new(),
        tolerance: None,
        dividends_sign_convention: Default::default(),
    };
    let error = check
        .execute(&CheckContext::new(&model, &results))
        .unwrap_err();
    assert!(
        error.to_string().contains("cannot be represented"),
        "{error}"
    );
}
