//! Counterexamples from the statements process and binding audit.
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_statements::adjustments::{Adjustment, NormalizationConfig, normalize};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::evaluator::{EvalWarning, StatementResult};
use finstack_quant_statements::types::CapitalFxPolicy;
use finstack_quant_statements::types::NodeValueType;
use indexmap::indexmap;
use serde_json::json;
use time::macros::date;

fn q(year: i32, quarter: u8) -> PeriodId {
    PeriodId::quarter(year, quarter).unwrap()
}

#[test]
fn declared_units_must_match_observations() {
    let model = {
        let mut model_builder = ModelBuilder::new("units");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value(
            "x",
            &[(q(2025, 1), Money::from((100_i64, Currency::EUR)).into())],
        );
        model_builder.build().unwrap()
    };
    for value_type in [
        NodeValueType::Scalar,
        NodeValueType::Monetary {
            currency: Currency::USD,
        },
    ] {
        let mut invalid = model.clone();
        invalid.nodes.get_mut("x").unwrap().value_type = Some(value_type);
        assert!(invalid.validate_semantics().is_err());
    }
}

#[test]
fn sparse_period_plans_are_rejected() {
    let mut model = {
        let mut model_builder = ModelBuilder::new("sparse");
        model_builder.periods("2024Q1..2025Q1", None).unwrap();
        model_builder.value(
            "x",
            &[
                (q(2024, 1), 100.0.into()),
                (q(2024, 2), 200.0.into()),
                (q(2024, 3), 100.0.into()),
                (q(2024, 4), 100.0.into()),
                (q(2025, 1), 100.0.into()),
            ],
        );
        model_builder.compute("far", "lag(x,100)").unwrap();
        model_builder.compute("ttm", "ttm(x)").unwrap();
        model_builder.compute("previous_year", "lag(x,4)").unwrap();
        model_builder.build().unwrap()
    };
    let mut rows = model.periods.to_vec();
    rows.retain(|period| period.get_id() != q(2024, 2));
    model.periods =
        finstack_quant_core::dates::PeriodPlan::new(model.periods.get_calendar(), rows).unwrap();
    let error = Evaluator::new()
        .evaluate(&model)
        .expect_err("a plan with a missing period is not a canonical timeline");
    assert!(error.to_string().contains("contiguous"), "{error}");
}

#[test]
fn a_hidden_actual_is_not_forecast_and_the_suffix_starts_from_the_last_actual() {
    let mut model = {
        let mut model_builder = ModelBuilder::new("availability");
        model_builder.periods("2025Q1..Q4", Some("2025Q3")).unwrap();
        model_builder.value(
            "x",
            &[
                (q(2025, 1), 100.0.into()),
                (q(2025, 2), 200.0.into()),
                (q(2025, 3), 300.0.into()),
            ],
        );
        model_builder.build().unwrap()
    };
    let node = model.nodes.get_mut("x").unwrap();
    node.forecast =
        Some(serde_json::from_value(json!({"method":"growth_pct","params":{"rate":0.1}})).unwrap());
    node.node_type = finstack_quant_statements::types::NodeType::Mixed;
    node.availability_dates = indexmap! {q(2025,1) => date!(2025-04-10), q(2025,2) => date!(2025-12-01), q(2025,3) => date!(2025-10-10)};
    model.source_snapshot = Some("original".to_string());
    let result = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            date!(2025 - 11 - 01),
            finstack_quant_statements::evaluator::ObservationCutoff::Through(date!(2025 - 11 - 01)),
        )
        .unwrap();
    // Q2 is an actual period whose observation is not yet published at the
    // cutoff. A forecast is eligible only in a forecast period, so Q2 is
    // unavailable, not forecast.
    let hidden = result.get_cell("x", &q(2025, 2)).unwrap();
    assert_eq!(
        hidden.reason,
        Some(finstack_quant_statements::evaluator::UnavailableReason::HiddenByCutoff)
    );
    // The suffix is Q4 and its base is the visible Q3 observation.
    assert!((result.get("x", &q(2025, 4)).unwrap() - 330.0).abs() < 1e-10);
}

#[test]
fn ewm_normalizes_after_each_observation() {
    let model = {
        let mut model_builder = ModelBuilder::new("ewm");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value(
            "x",
            &[
                (q(2025, 1), 1.0.into()),
                (q(2025, 3), 3.0.into()),
                (q(2025, 4), 4.0.into()),
            ],
        );
        model_builder.compute("mean", "ewm_mean(x,0.5)").unwrap();
        model_builder.compute("var", "ewm_var(x,0.5)").unwrap();
        model_builder.build().unwrap()
    };
    let result = Evaluator::new().evaluate(&model).unwrap();
    assert!((result.get("mean", &q(2025, 4)).unwrap() - 3.1666666666666665).abs() < 1e-12);
    assert!((result.get("var", &q(2025, 4)).unwrap() - 1.8636363636363635).abs() < 1e-12);
}

#[test]
fn normalization_preserves_units_and_rejects_foreign_sources_and_caps() {
    let model = {
        let mut model_builder = ModelBuilder::new("normalization");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value(
            "usd",
            &[(q(2025, 1), Money::from((100_i64, Currency::USD)).into())],
        );
        model_builder.value(
            "eur",
            &[(q(2025, 1), Money::from((100_i64, Currency::EUR)).into())],
        );
        model_builder.build().unwrap()
    };
    let mut result = Evaluator::new().evaluate(&model).unwrap();
    let invalid: NormalizationConfig = serde_json::from_value(json!({"target_node":"usd","output_node":"adjusted","adjustments":[{"id":"a","name":"a","value":{"type":"fraction_of_node","node_id":"eur","fraction":0.1}}]})).unwrap();
    assert!(normalize(&result, &invalid).is_err());
    let invalid_cap: NormalizationConfig = serde_json::from_value(json!({"target_node":"usd","output_node":"adjusted","adjustments":[{"id":"a","name":"a","value":{"type":"fixed","amounts":{"2025Q1":{"amount":"10","currency":"USD"}}},"cap":{"type":"reference","base_node":"eur","fraction":0.1}}]})).unwrap();
    assert!(normalize(&result, &invalid_cap).is_err());
    // A fixed amount and an absolute cap carry the target's currency.
    for amount in [json!(10), json!({"amount":"10","currency":"EUR"})] {
        let foreign: NormalizationConfig = serde_json::from_value(json!({"target_node":"usd","output_node":"adjusted","adjustments":[{"id":"a","name":"a","value":{"type":"fixed","amounts":{"2025Q1":amount}}}]})).unwrap();
        assert!(normalize(&result, &foreign).is_err());
    }
    let ten = Money::from((10_i64, Currency::USD));
    let config = NormalizationConfig::new("usd", "adjusted")
        .add_adjustment(Adjustment::fixed(
            "a",
            "a",
            indexmap! {q(2025,1)=>ten.into()},
        ))
        .unwrap();
    finstack_quant_statements::adjustments::merge_into_results(&mut result, &config).unwrap();
    assert_eq!(
        result.get_money("adjusted", &q(2025, 1)),
        Some(Money::from((110_i64, Currency::USD)))
    );
    assert_eq!(
        result.get_money("usd", &q(2025, 1)),
        Some(Money::from((100_i64, Currency::USD)))
    );
}

#[test]
fn every_cash_period_checks_its_components_even_without_a_prior_balance() {
    use finstack_quant_statements::checks::CheckSuiteSpec;
    let model = {
        let mut model_builder = ModelBuilder::new("cash");
        model_builder.periods("2025Q1..Q1", None).unwrap();
        model_builder.value("cash", &[(q(2025, 1), 100.0.into())]);
        model_builder.value("total", &[(q(2025, 1), 0.0.into())]);
        model_builder.value("cfo", &[(q(2025, 1), 100.0.into())]);
        model_builder.value("cfi", &[(q(2025, 1), 0.0.into())]);
        model_builder.value("cff", &[(q(2025, 1), 0.0.into())]);
        model_builder.build().unwrap()
    };
    let spec: CheckSuiteSpec = serde_json::from_value(json!({"name":"cash","builtin_checks":[{"type":"cash_reconciliation","cash_balance_node":"cash","total_cash_flow_node":"total","opening_balance":{"date":"2025-01-01","value":0.0},"cfo_node":"cfo","cfi_node":"cfi","cff_node":"cff"}]})).unwrap();
    let result = Evaluator::new()
        .with_checks(spec.resolve().unwrap())
        .evaluate(&model)
        .unwrap();
    assert_eq!(result.check_report.unwrap().summary.failed, 1);
}

#[test]
fn valueless_result_cells_and_warnings_round_trip_and_validate_schema() {
    use finstack_quant_statements::evaluator::{CellStatus, ResultCell, UnavailableReason};

    // A published cell is finite or has no value; a non-finite number
    // survives only in a diagnostic warning.
    let mut result = StatementResult::new();
    for (id, value) in [
        ("nan", f64::NAN),
        ("positive", f64::INFINITY),
        ("negative", f64::NEG_INFINITY),
    ] {
        ResultCell::scalar(value).expect_err("a non-finite value is not a result cell");
        result.set_cell(
            id,
            q(2025, 1),
            ResultCell::unavailable(UnavailableReason::MissingInput),
        );
        result.meta.warnings.push(EvalWarning::NonFiniteValue {
            node_id: id.into(),
            period: q(2025, 1),
            value,
        });
    }
    result.set_cell(
        "masked",
        q(2025, 1),
        ResultCell::without_value(CellStatus::Masked),
    );
    result.set_cell("zero", q(2025, 1), ResultCell::scalar(0.0).unwrap());
    let json = serde_json::to_value(&result).unwrap();
    assert_eq!(
        json["cells"]["nan"]["2025Q1"],
        json!({"status": "unavailable", "reason": "missing_input"})
    );
    assert_eq!(
        json["cells"]["zero"]["2025Q1"],
        json!({"status": "value", "value": 0.0})
    );
    let restored: StatementResult = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(restored.cells, result.cells);
    assert_eq!(restored.get("nan", &q(2025, 1)), None);
    assert_eq!(restored.get("zero", &q(2025, 1)), Some(0.0));
    let schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../schemas/statements/1/statement_result.schema.json"
    ))
    .unwrap();
    assert!(jsonschema::validator_for(&schema).unwrap().is_valid(&json));
}

fn amortizing_loan(periods: &str, currency: Currency) -> ModelBuilder {
    use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType, RateSpec};
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    use finstack_quant_statements::types::FinancialStatementInstrument;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
    let loan = TermLoan::builder()
        .id("LOAN".into())
        .currency(currency)
        .notional_limit(Money::from((1_000_000_i64, currency)))
        .issue_date(date!(2025 - 01 - 15))
        .maturity(date!(2026 - 01 - 15))
        .rate(RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(12, 2),
        })
        .frequency(Tenor::monthly())
        .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
        .day_count(DayCount::Act360)
        .yield_basis(finstack_quant_valuations::metrics::returns::YieldBasis::Act360)
        .business_day_convention(BusinessDayConvention::Unadjusted)
        .calendar_id_opt(None)
        .stub(StubKind::None)
        .discount_curve_id("USD-OIS".into())
        .amortization(AmortizationSpec::PercentOfRemainingPerPeriod {
            fraction: rust_decimal::Decimal::new(1, 1),
        })
        .coupon_type(CouponType::Cash)
        .upfront_fee_opt(None)
        .ddtl_opt(None)
        .covenants_opt(None)
        .instrument_pricing_overrides(Default::default())
        .attributes(Default::default())
        .build()
        .unwrap();
    let mut builder = ModelBuilder::new("loan");
    builder.periods(periods, None).unwrap();
    builder.add_debt("LOAN", FinancialStatementInstrument::TermLoan(loan));
    builder
        .compute("interest", "cs.interest_expense_cash.total")
        .unwrap();
    builder.compute("debt", "cs.debt_balance.total").unwrap();
    builder
}

#[test]
fn reporting_grid_does_not_reprice_contractual_amortizing_interest() {
    let market = MarketContext::new();
    let quarterly = Evaluator::new()
        .evaluate_with_market(
            &amortizing_loan("2025Q1..Q3", Currency::USD)
                .build()
                .unwrap(),
            &market,
            date!(2025 - 01 - 15),
            finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
        )
        .unwrap();
    let monthly = Evaluator::new()
        .evaluate_with_market(
            &amortizing_loan("2025M1..M9", Currency::USD)
                .build()
                .unwrap(),
            &market,
            date!(2025 - 01 - 15),
            finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
        )
        .unwrap();
    // ACT/360 coupon ledger on 1m principal. Payment days from February
    // through September are 31,28,31,30,31,30,31,31 with 10% principal
    // amortization after each payment. Allow only sub-cent rounding.
    for (month, expected) in [
        (1, 0.0),
        (2, 10333.333333333334),
        (3, 8400.0),
        (4, 8370.0),
        (5, 7290.0),
        (6, 6779.7),
        (7, 5904.9),
        (8, 5491.557),
        (9, 4942.4013),
    ] {
        let actual = monthly
            .get("interest", &PeriodId::month(2025, month).unwrap())
            .unwrap();
        assert!((actual - expected).abs() < 1e-8, "month {month}: {actual}");
    }
    for (quarter, expected) in [(1, 18733.333333333332), (2, 22439.7), (3, 16338.8583)] {
        let actual = quarterly.get("interest", &q(2025, quarter)).unwrap();
        assert!(
            (actual - expected).abs() < 1e-8,
            "quarter {quarter}: {actual}"
        );
    }
}

#[test]
fn reporting_currency_requires_fx_even_with_one_native_currency() {
    let mut builder = amortizing_loan("2025Q1..Q1", Currency::EUR);
    builder.reporting_currency(Currency::USD);
    let error = builder.build().unwrap_err();
    assert!(error.to_string().contains("fx_policy"), "{error}");
}

#[test]
fn missing_fx_quote_preserves_native_loan_data_and_marks_both_totals_unavailable() {
    use finstack_quant_statements::evaluator::{ObservationCutoff, UnavailableReason};
    let mut builder = amortizing_loan("2025Q1..Q1", Currency::EUR);
    builder
        .reporting_currency(Currency::USD)
        .fx_policy(CapitalFxPolicy::PeriodEnd);
    let model = builder.build().unwrap();
    let results = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            date!(2025 - 01 - 15),
            ObservationCutoff::FullSnapshot,
        )
        .unwrap();
    let close = q(2025, 1);
    for metric in ["interest", "debt"] {
        assert_eq!(results.get(metric, &close), None);
        assert_eq!(
            results.get_cell(metric, &close).unwrap().reason,
            Some(UnavailableReason::MissingFxQuote)
        );
    }
    let flows = results.cs_cashflows.as_ref().unwrap();
    assert!(flows.totals.is_empty());
    assert!(flows.consolidation_unavailable[&close].contains("no FX matrix"));
    assert_eq!(
        flows.by_instrument["LOAN"][&close].debt_balance,
        Money::from((810_000_i64, Currency::EUR))
    );
}

#[test]
fn single_currency_totals_are_converted_at_the_reporting_snapshot() {
    use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, SimpleFxProvider};
    let mut builder = amortizing_loan("2025Q1..Q1", Currency::EUR);
    builder
        .reporting_currency(Currency::USD)
        .fx_policy(CapitalFxPolicy::PeriodEnd);
    let model = builder.build().unwrap();
    let fx = FxMatrix::new(std::sync::Arc::new(SimpleFxProvider::new()), None);
    fx.set_quote_on(
        Currency::EUR,
        Currency::USD,
        date!(2025 - 03 - 31),
        FxConversionPolicy::PeriodEnd,
        1.2,
    )
    .unwrap();
    let market = MarketContext::new().insert_fx(fx);
    let result = Evaluator::new()
        .evaluate_with_market(
            &model,
            &market,
            date!(2025 - 01 - 15),
            finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
        )
        .unwrap();
    let flows = result.cs_cashflows.as_ref().unwrap();
    assert_eq!(flows.reporting_currency, Some(Currency::USD));
    assert_eq!(
        flows.by_instrument["LOAN"][&q(2025, 1)].debt_balance,
        Money::from((810_000_i64, Currency::EUR))
    );
    assert!((result.get_money("debt", &q(2025, 1)).unwrap().amount() - 972_000.0).abs() < 1e-8);
    // EUR Feb/Mar coupons translated at the 1.20 USD/EUR snapshot.
    let interest = flows.by_instrument["LOAN"][&q(2025, 1)].interest_expense_cash;
    assert_eq!(interest.currency(), Currency::EUR);
    assert!((interest.amount() - 18_733.333333333332).abs() < 1e-8);
    assert!((result.get("interest", &q(2025, 1)).unwrap() - 22_480.0).abs() < 1e-8);
}

#[test]
fn small_ewm_weights_do_not_disappear_through_subtraction() {
    let model = {
        let mut model_builder = ModelBuilder::new("small-alpha");
        model_builder.periods("2025Q1..Q2", None).unwrap();
        model_builder.value("x", &[(q(2025, 1), 0.0.into()), (q(2025, 2), 1e20.into())]);
        model_builder
            .compute("mean", "ewm_mean(x, 0.00000000000000000001)")
            .unwrap();
        model_builder.build().unwrap()
    };
    let result = Evaluator::new().evaluate(&model).unwrap();
    assert!((result.get("mean", &q(2025, 2)).unwrap() - 1.0).abs() < 1e-12);
}

#[test]
fn fx_pivot_does_not_choose_reporting_currency() {
    use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
    let model = amortizing_loan("2025Q1..Q1", Currency::EUR)
        .build()
        .unwrap();
    let fx = FxMatrix::new(
        std::sync::Arc::new(SimpleFxProvider::new()),
        Some(Currency::USD),
    );
    fx.set_quotes(&[(Currency::EUR, Currency::USD, 1.2)])
        .unwrap();
    let market = MarketContext::new().insert_fx(fx);
    let actual = Evaluator::new()
        .evaluate_with_market(
            &model,
            &market,
            date!(2025 - 01 - 15),
            finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
        )
        .unwrap();
    let native = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            date!(2025 - 01 - 15),
            finstack_quant_statements::evaluator::ObservationCutoff::FullSnapshot,
        )
        .unwrap();
    for result in [&actual, &native] {
        assert_eq!(
            result.get_money("debt", &q(2025, 1)),
            Some(Money::from((810_000_i64, Currency::EUR)))
        );
    }
}

#[test]
fn a_dated_value_hidden_by_as_of_is_not_a_forecast_base_outside_the_actuals_range() {
    // No period is flagged actual; Q2's value is dated after the cutoff.
    let mut model = {
        let mut model_builder = ModelBuilder::new("availability-without-actuals");
        model_builder.periods("2025Q1..Q3", None).unwrap();
        model_builder.value(
            "x",
            &[(q(2025, 1), 100.0.into()), (q(2025, 2), 999.0.into())],
        );
        model_builder.build().unwrap()
    };
    let node = model.nodes.get_mut("x").unwrap();
    node.forecast =
        Some(serde_json::from_value(json!({"method":"growth_pct","params":{"rate":0.1}})).unwrap());
    node.node_type = finstack_quant_statements::types::NodeType::Mixed;
    node.availability_dates =
        indexmap! {q(2025,1) => date!(2025-04-10), q(2025,2) => date!(2025-12-01)};
    model.source_snapshot = Some("original".to_string());
    let result = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            date!(2025 - 11 - 01),
            finstack_quant_statements::evaluator::ObservationCutoff::Through(date!(2025 - 11 - 01)),
        )
        .unwrap();
    // Every period is a forecast period, so the suffix opens at Q1 and no
    // slot precedes it. Without a selected start level the forecast has no
    // base; the hidden Q2 value is not one.
    assert_eq!(result.get("x", &q(2025, 1)), Some(100.0));
    for quarter in [2, 3] {
        assert_eq!(
            result.get_cell("x", &q(2025, quarter)).unwrap().reason,
            Some(finstack_quant_statements::evaluator::UnavailableReason::MissingForecastBase)
        );
    }
}
