//! Verify covenant assessment and forecast use the same explicitly bound statement observations.

use std::collections::BTreeMap;

use finstack_quant_core::{
    config::RoundingMode,
    currency::Currency,
    dates::{Date, FiscalConfig, PeriodId, Tenor, build_fiscal_periods},
    market_data::context::MarketContext,
    money::Money,
};
use finstack_quant_covenants::{
    ComparisonRounding, Covenant, CovenantEngine, CovenantForecastConfig, CovenantOutcome,
    CovenantScope, CovenantSpec, CovenantType, CovenantValue, CovenantWaiver, CovenantWindow,
    ForecastMode, SpringingCondition, ThresholdSource, ThresholdTest,
};
use finstack_quant_statements::{
    builder::ModelBuilder,
    capital_structure::{CovenantObservationBinding, CovenantStatementUnit},
    evaluator::{Evaluator, ObservationCutoff, StatementResult},
    types::FinancialModelSpec,
};
use finstack_quant_statements_analytics::analysis::{
    CovenantCushionBinding, StatementCovenantSpec, assess_statement_covenants,
    compute_covenant_cushions, forecast_statement_covenants,
};
use rust_decimal::Decimal;
use time::macros::date;

const CUTOFF: Date = date!(2023 - 12 - 31);
const COVERAGE: &str = "min_interest_coverage";
const LEVERAGE: &str = "max_debt_to_ebitda";

fn statement() -> (FinancialModelSpec, StatementResult, StatementCovenantSpec) {
    let periods = [1, 2, 3, 4].map(|quarter| PeriodId::quarter(2024, quarter).unwrap());
    let mut builder = ModelBuilder::new("borrower");
    builder.periods("2024Q1..Q4", None).unwrap();
    builder.source_snapshot("approved-forecast");
    builder.value_scalar(
        "coverage",
        &periods
            .into_iter()
            .zip([5.0, 5.0, 5.0, 2.5])
            .collect::<Vec<_>>(),
    );
    builder.value_scalar("leverage", &[(periods[3], 3.0)]);
    builder.value_scalar("ebitda", &periods.map(|p| (p, 100.0)));
    builder.value_scalar("interest", &periods.map(|p| (p, 20.0)));
    let model = builder.build().unwrap();
    let results = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            CUTOFF,
            ObservationCutoff::Through(CUTOFF),
        )
        .unwrap();
    let spec = StatementCovenantSpec {
        scope: CovenantScope::Maintenance,
        covenant_ids: vec![COVERAGE.into(), LEVERAGE.into()],
        periods: periods.to_vec(),
        observed_through: CUTOFF,
        bindings: BTreeMap::from([
            (
                "coverage".into(),
                CovenantObservationBinding {
                    node: "coverage".into(),
                    unit: CovenantStatementUnit::Ratio,
                },
            ),
            (
                "leverage".into(),
                CovenantObservationBinding {
                    node: "leverage".into(),
                    unit: CovenantStatementUnit::Ratio,
                },
            ),
            (
                "ebitda".into(),
                CovenantObservationBinding {
                    node: "ebitda".into(),
                    unit: CovenantStatementUnit::Ratio,
                },
            ),
            (
                "interest".into(),
                CovenantObservationBinding {
                    node: "interest".into(),
                    unit: CovenantStatementUnit::Ratio,
                },
            ),
        ]),
    };
    (model, results, spec)
}

fn engine(window_start: Date) -> CovenantEngine {
    let coverage = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MinInterestCoverage { threshold: 3.0 },
            COVERAGE,
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        "coverage",
    )
    .with_denominator_metric("interest");
    let leverage = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MaxDebtToEbitda { threshold: 3.5 },
            LEVERAGE,
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            Some(30),
        ),
        "leverage",
    )
    .with_denominator_metric("ebitda");
    let mut engine = CovenantEngine::default();
    engine.add_spec(coverage.clone());
    engine.add_window(CovenantWindow {
        start: window_start,
        end: date!(2024 - 12 - 31),
        covenants: vec![leverage, coverage],
    });
    engine
}

#[test]
fn statement_covenants_retain_inactive_and_incomplete_evidence() {
    let (model, results, spec) = statement();
    let report =
        assess_statement_covenants(&engine(date!(2024 - 07 - 01)), &model, &results, &spec)
            .unwrap();
    assert_eq!(report.provenance, results.provenance.unwrap());
    assert_eq!(
        report
            .periods
            .iter()
            .map(|row| row.assessments[1].outcome)
            .collect::<Vec<_>>(),
        [
            CovenantOutcome::Inactive,
            CovenantOutcome::Inactive,
            CovenantOutcome::Incomplete,
            CovenantOutcome::Passed,
        ]
    );
    assert_eq!(
        report.periods[2].assessments[1].missing_metric.as_deref(),
        Some("leverage")
    );
    assert_eq!(
        report.periods[3].assessments[1]
            .report
            .as_ref()
            .unwrap()
            .is_actual,
        Some(false)
    );
}

#[test]
fn forecast_retains_coverage_and_applies_explicit_node_binding() {
    let (model, results, mut spec) = statement();
    spec.bindings.get_mut("leverage").unwrap().node = "coverage".into();
    let forecast = forecast_statement_covenants(
        &engine(date!(2024 - 07 - 01)),
        &model,
        &results,
        &spec,
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )
    .unwrap();
    assert_eq!(forecast.reference_date, None);
    assert_eq!(forecast.assessment.periods.len(), 4);
    assert_eq!(
        forecast
            .breaches
            .iter()
            .map(|breach| (breach.covenant_id.as_str(), breach.breach_date))
            .collect::<Vec<_>>(),
        [
            (LEVERAGE, date!(2024 - 09 - 30)),
            (COVERAGE, date!(2024 - 12 - 31))
        ]
    );
}

#[test]
fn full_snapshot_is_rejected_even_when_model_and_periods_match() {
    let (model, _, spec) = statement();
    let results = Evaluator::new().evaluate(&model).unwrap();
    let error = assess_statement_covenants(&engine(date!(2024 - 10 - 01)), &model, &results, &spec)
        .unwrap_err();
    assert!(error.to_string().contains("elected cutoff"), "{error}");
}

#[test]
fn statement_covenants_credit_11_exact_money_fiscal_outcomes_and_readonly_history() {
    let plan = build_fiscal_periods("2025Q1..Q2", FiscalConfig::new(7, 1).unwrap(), None).unwrap();
    let q1 = plan.get_periods()[0].get_id();
    let q2 = plan.get_periods()[1].get_id();
    let cutoff = date!(2024 - 06 - 30);

    // Fiscal calendar with [2024-07-01, 2024-10-01) => inclusive end 2024-09-30.
    let mut b = ModelBuilder::new("credit-11-fiscal");
    b.periods_explicit(plan).unwrap();
    b.source_snapshot("approved-fiscal-forecast");
    b.value_scalar("lev", &[(q1, 3.8), (q2, 4.1)]);
    b.value_scalar("ebitda", &[(q1, 100.0), (q2, -10.0)]);
    b.value_scalar("util", &[(q1, 0.2), (q2, 0.6)]);
    // Huge USD amounts that collapse in binary64 (> 2^53 cents) yet differ by 1 cent in Decimal.
    let cap = Money::from_decimal(
        Decimal::from_str_exact("100000000000000.00").unwrap(),
        Currency::USD,
    );
    let over_one_cent = Money::from_decimal(
        Decimal::from_str_exact("100000000000000.01").unwrap(),
        Currency::USD,
    );
    b.value_money("capex", &[(q1, cap), (q2, over_one_cent)]);
    let model = b.build().unwrap();
    let results = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            cutoff,
            ObservationCutoff::Through(cutoff),
        )
        .unwrap();

    let mut eng = CovenantEngine::new(vec![
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MaxDebtToEbitda { threshold: 4.0 },
                "lev",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            )
            .with_springing_condition(SpringingCondition {
                metric_id: "util".into(),
                test: ThresholdTest::Minimum(CovenantValue::Scalar(0.5)),
            }),
            "lev",
        )
        .with_denominator_metric("ebitda"),
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MaxCapex {
                    threshold: CovenantValue::Money(cap),
                },
                "capex",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "capex",
        ),
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MaxDebtToEbitda { threshold: 4.0 },
                "waived",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            ),
            "lev",
        )
        .with_denominator_metric("ebitda"),
        CovenantSpec::qualitative(Covenant::new(
            CovenantType::Affirmative {
                requirement: "Deliver compliance certificate".into(),
            },
            "cert",
            CovenantScope::Maintenance,
            Tenor::quarterly(),
            true,
            None,
        )),
    ]);
    eng.add_waiver(CovenantWaiver {
        covenant_id: "waived".into(),
        effective_date: date!(2024 - 07 - 01),
        expiry_date: None,
        amended_threshold: None,
        description: "full waiver".into(),
    });
    let spec = StatementCovenantSpec {
        scope: CovenantScope::Maintenance,
        covenant_ids: vec!["lev".into(), "capex".into(), "waived".into(), "cert".into()],
        periods: vec![q1, q2],
        observed_through: cutoff,
        bindings: BTreeMap::from([
            (
                "lev".into(),
                CovenantObservationBinding {
                    node: "lev".into(),
                    unit: CovenantStatementUnit::Ratio,
                },
            ),
            (
                "ebitda".into(),
                CovenantObservationBinding {
                    node: "ebitda".into(),
                    unit: CovenantStatementUnit::Ratio,
                },
            ),
            (
                "util".into(),
                CovenantObservationBinding {
                    node: "util".into(),
                    unit: CovenantStatementUnit::Ratio,
                },
            ),
            (
                "capex".into(),
                CovenantObservationBinding {
                    node: "capex".into(),
                    unit: CovenantStatementUnit::Money {
                        currency: Currency::USD,
                    },
                },
            ),
        ]),
    };

    let assessed = assess_statement_covenants(&eng, &model, &results, &spec).unwrap();
    assert_eq!(assessed.periods[0].date, date!(2024 - 09 - 30));
    assert_eq!(
        assessed.periods[0].assessments[0].outcome,
        CovenantOutcome::Untriggered
    );
    assert_eq!(
        assessed.periods[0].assessments[1].outcome,
        CovenantOutcome::Passed
    );
    assert_eq!(
        assessed.periods[0].assessments[2].outcome,
        CovenantOutcome::Waived
    );
    assert_eq!(
        assessed.periods[0].assessments[3].outcome,
        CovenantOutcome::RequiresExternalAssessment
    );
    // Q2: negative EBITDA => Indeterminate; capex breaches by exact 1 cent ($0.01).
    assert_eq!(
        assessed.periods[1].assessments[0].outcome,
        CovenantOutcome::Indeterminate
    );
    assert_eq!(
        assessed.periods[1].assessments[1].outcome,
        CovenantOutcome::Breached
    );
    assert_eq!(
        assessed.periods[1].assessments[1].threshold_source,
        Some(ThresholdSource::Static)
    );
    assert_eq!(
        assessed.periods[1].assessments[1]
            .report
            .as_ref()
            .unwrap()
            .headroom_raw,
        Some(CovenantValue::Money(Money::from_decimal(
            Decimal::new(-1, 2),
            Currency::USD
        )))
    );
    assert!(eng.breach_history.is_empty());

    // Empty breach list with full coverage on Q1 only (deterministic and explicit stochastic).
    let q1_only = StatementCovenantSpec {
        periods: vec![q1],
        covenant_ids: vec!["waived".into(), "cert".into()],
        ..spec
    };
    let mc_cfg = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::MonteCarlo {
            volatility: 0.25,
            reference_date: cutoff,
            num_paths: 100,
            seed: 42,
            antithetic: true,
        },
        Some(0.05),
    )
    .unwrap();
    let empty_fc = forecast_statement_covenants(&eng, &model, &results, &q1_only, mc_cfg).unwrap();
    assert!(empty_fc.breaches.is_empty());
    assert_eq!(empty_fc.assessment.periods[0].assessments.len(), 2);
    assert_eq!(empty_fc.sampling_meta.unwrap().executed_paths, 100);
    assert_eq!(empty_fc.reference_date, Some(cutoff));
    assert!(eng.breach_history.is_empty());
}

#[test]
fn rounded_passing_covenant_reports_zero_cure_and_paydown() {
    let q1 = PeriodId::quarter(2024, 1).unwrap();
    let mut b = ModelBuilder::new("rounded-cushion");
    b.periods("2024Q1..Q1", None).unwrap();
    b.source_snapshot("approved-forecast");
    b.value_money("debt", &[(q1, Money::new(450.4, Currency::USD).unwrap())]);
    b.value_money("ebitda", &[(q1, Money::new(100.0, Currency::USD).unwrap())]);
    b.compute("leverage", "debt / ebitda").unwrap();
    let model = b.build().unwrap();
    let results = Evaluator::new()
        .evaluate_with_market(
            &model,
            &MarketContext::new(),
            CUTOFF,
            ObservationCutoff::Through(CUTOFF),
        )
        .unwrap();

    let eng = CovenantEngine::new(vec![
        CovenantSpec::with_metric(
            Covenant::new(
                CovenantType::MaxDebtToEbitda { threshold: 4.50 },
                "lev_r",
                CovenantScope::Maintenance,
                Tenor::quarterly(),
                true,
                Some(30),
            )
            .with_comparison_rounding(ComparisonRounding {
                scale: 2,
                mode: RoundingMode::Bankers,
            }),
            "leverage",
        )
        .with_denominator_metric("ebitda"),
    ]);
    let spec = StatementCovenantSpec {
        scope: CovenantScope::Maintenance,
        periods: vec![q1],
        covenant_ids: vec!["lev_r".into()],
        observed_through: CUTOFF,
        bindings: BTreeMap::from([
            (
                "leverage".into(),
                CovenantObservationBinding {
                    node: "leverage".into(),
                    unit: CovenantStatementUnit::Ratio,
                },
            ),
            (
                "ebitda".into(),
                CovenantObservationBinding {
                    node: "ebitda".into(),
                    unit: CovenantStatementUnit::Money {
                        currency: Currency::USD,
                    },
                },
            ),
        ]),
    };
    let assessed = assess_statement_covenants(&eng, &model, &results, &spec).unwrap();
    let rows = compute_covenant_cushions(
        &assessed,
        &results,
        &[CovenantCushionBinding {
            covenant_id: "lev_r".into(),
            numerator_node: Some("debt".into()),
            denominator_node: Some("ebitda".into()),
        }],
    )
    .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].passed, Some(true));
    assert_eq!(
        rows[0].equity_cure_required,
        Some(Money::from((0_i64, Currency::USD)))
    );
    assert_eq!(
        rows[0].debt_paydown_required,
        Some(Money::from((0_i64, Currency::USD)))
    );
}
