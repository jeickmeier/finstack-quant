//! Verify covenant assessment and forecast use the same explicitly bound statement observations.

use std::collections::BTreeMap;

use finstack_quant_core::{
    dates::{Date, PeriodId, Tenor},
    market_data::context::MarketContext,
};
use finstack_quant_covenants::{
    Covenant, CovenantAssessmentState, CovenantEngine, CovenantForecastConfig, CovenantScope,
    CovenantSpec, CovenantType, CovenantWindow,
};
use finstack_quant_statements::{
    builder::ModelBuilder,
    capital_structure::{CovenantObservationBinding, CovenantStatementUnit},
    evaluator::{Evaluator, ObservationCutoff, StatementResult},
    types::FinancialModelSpec,
};
use finstack_quant_statements_analytics::analysis::{
    StatementCovenantSpec, assess_statement_covenants, forecast_statement_covenants,
};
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
        ]),
    };
    (model, results, spec)
}

fn engine(window_start: Date) -> CovenantEngine {
    let coverage = CovenantSpec::with_metric(
        Covenant::new(
            CovenantType::MinInterestCoverage { threshold: 3.0 },
            COVERAGE,
        )
        .with_test_frequency(Tenor::quarterly()),
        "coverage",
    );
    let leverage = CovenantSpec::with_metric(
        Covenant::new(CovenantType::MaxDebtToEbitda { threshold: 3.5 }, LEVERAGE)
            .with_test_frequency(Tenor::quarterly()),
        "leverage",
    );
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
            .map(|row| row.assessments[1].state)
            .collect::<Vec<_>>(),
        [
            CovenantAssessmentState::Inactive,
            CovenantAssessmentState::Inactive,
            CovenantAssessmentState::Incomplete,
            CovenantAssessmentState::Assessed,
        ]
    );
    assert_eq!(
        report.periods[2].assessments[1].missing_metric.as_deref(),
        Some("leverage")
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
        CovenantForecastConfig {
            reference_date: Some(CUTOFF),
            ..CovenantForecastConfig::default()
        },
    )
    .unwrap();
    assert_eq!(forecast.reference_date, CUTOFF);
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
