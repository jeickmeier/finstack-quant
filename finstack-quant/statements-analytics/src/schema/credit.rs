//! Schema examples for credit context, capital structure, recovery, scoring
//! and covenant contracts.

use super::fixtures::{
    SENIOR_BOND, appraisal, corporate_run, covenant_engine, covenant_run, covenant_spec,
    cushion_bindings, date, first, quarterly_usd, quarters,
};
use crate::analysis::{
    CapitalStructureSummaryConfig, CovenantBridgePoint, CreditContextSpec, CreditDownsideSpec,
    CreditMeasure, CreditScoringModel, DownsideFacility, DownsidePeriod, DownsideScenario,
    RecoveryValuationCase, RecoveryWaterfallSpec, RevolverDefaultDrawPolicy,
    StatementCovenantAssessment, ValuationInput, assess_statement_covenants,
    capital_structure_summary, compute_covenant_cushions, covenant_bridge, credit_assessment,
    credit_downside, evaluate_credit_context, forecast_statement_covenants, recovery_waterfall,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::money::Money;
use finstack_quant_core::schema::example;
use finstack_quant_core::{Error, Result};
use finstack_quant_covenants::CovenantForecastConfig;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use indexmap::IndexMap;
use serde_json::Value;

// --- Credit context ------------------------------------------------------

/// Senior-bond loan-to-value on Q1 and Q2 of the corporate fixture's run.
fn credit_context_spec() -> Result<CreditContextSpec> {
    let (_, results) = corporate_run()?;
    let run_id = results
        .provenance
        .as_ref()
        .map(|run| run.run_id.clone())
        .ok_or_else(|| Error::Internal("corporate example run has no provenance".into()))?;
    let [q1, q2, ..] = quarters()?;
    Ok(CreditContextSpec {
        borrowing_id: SENIOR_BOND.to_owned(),
        run_id,
        currency: Currency::USD,
        periods: vec![q1, q2],
        measures: vec![CreditMeasure::LoanToValue],
        cfads_node: None,
        earnings_node: None,
        recognized_interest_node: None,
        cash_fees_node: None,
        reference_values: vec![appraisal()?],
    })
}

/// Senior-bond loan-to-value on Q1 and Q2 against a matched appraisal.
pub(super) fn credit_context_spec_examples() -> Result<Vec<Value>> {
    example(&credit_context_spec()?)
}

/// Q1 is measured against the appraisal; Q2 has no matched value.
pub(super) fn credit_context_report_examples() -> Result<Vec<Value>> {
    let (_, results) = corporate_run()?;
    example(&evaluate_credit_context(&results, &credit_context_spec()?)?)
}

// --- Capital structure and recovery --------------------------------------

/// The Q4 debt stack measured against LTM EBITDA.
fn summary_config() -> Result<CapitalStructureSummaryConfig> {
    Ok(CapitalStructureSummaryConfig::new(
        PeriodId::quarter(2025, 4)?,
        "ebitda",
    ))
}

/// The Q4 debt stack measured against LTM EBITDA.
pub(super) fn capital_structure_summary_config_examples() -> Result<Vec<Value>> {
    example(&summary_config()?)
}

/// Leverage, coverage and maturity wall of the senior bond at Q4.
pub(super) fn capital_structure_summary_examples() -> Result<Vec<Value>> {
    let (model, results) = corporate_run()?;
    example(&capital_structure_summary(
        &results,
        &model,
        &summary_config()?,
    )?)
}

/// A 1.5x distressed case and a 3.0x par case with a 5% administrative cost.
fn recovery_spec() -> Result<RecoveryWaterfallSpec> {
    Ok(RecoveryWaterfallSpec {
        summary_config: summary_config()?,
        cases: vec![
            RecoveryValuationCase {
                name: "distressed_1.5x".into(),
                valuation: ValuationInput::EbitdaMultiple { multiple: 1.5 },
            },
            RecoveryValuationCase {
                name: "par_3x".into(),
                valuation: ValuationInput::EbitdaMultiple { multiple: 3.0 },
            },
        ],
        admin_cost_fraction: 0.05,
        include_cash: false,
        include_accrued_interest: false,
        revolver_default_draw: RevolverDefaultDrawPolicy::DrawnOnly,
        market_prices_pct: IndexMap::from([(SENIOR_BOND.into(), 85.0)]),
        group: None,
    })
}

/// A 1.5x distressed case and a 3.0x par case with the bond quoted at 85.
pub(super) fn recovery_waterfall_spec_examples() -> Result<Vec<Value>> {
    example(&recovery_spec()?)
}

/// The bond is the fulcrum at 1.5x and recovers in full at 3.0x.
pub(super) fn recovery_waterfall_report_examples() -> Result<Vec<Value>> {
    let (model, results) = corporate_run()?;
    example(&recovery_waterfall(&results, &model, &recovery_spec()?)?)
}

// --- Credit downside -----------------------------------------------------

fn downside_spec() -> Result<CreditDownsideSpec> {
    let test_date = date(2026, 3, 31)?;
    let scenario = |name: &str, ebitda, cash_available, pd, estate| DownsideScenario {
        run_id: name.into(),
        pd: Some(pd),
        estate: Some(estate),
        periods: vec![DownsidePeriod {
            date: test_date,
            debt: 400.0,
            ebitda: Some(ebitda),
            cash_available,
            cash_due: 10.0,
            principal_due: 30.0,
            refinancing: 5.0,
        }],
    };
    Ok(CreditDownsideSpec {
        obligor_id: "A".into(),
        as_of: date(2025, 12, 31)?,
        currency: Currency::USD,
        leverage_limit: 5.0,
        facilities: vec![DownsideFacility {
            facility_id: "RCF".into(),
            tranche_id: "R1".into(),
            rank: 0,
            drawn: 80.0,
            undrawn: 20.0,
            ccf: 0.5,
            lgd: Some(0.4),
        }],
        base: scenario("base", 100.0, 35.0, 0.02, 90.0),
        downside: scenario("downside", 80.0, 30.0, 0.04, 60.0),
        severe: scenario("severe", 79.0, 5.0, 0.10, 0.0),
    })
}

/// A revolver claim exposed to three conditional quarterly forecasts.
pub(super) fn credit_downside_spec_examples() -> Result<Vec<Value>> {
    example(&downside_spec()?)
}

/// Downside reaches the 5× limit, severe breaches it and has zero recovery.
pub(super) fn credit_downside_examples() -> Result<Vec<Value>> {
    example(&credit_downside(&downside_spec()?)?)
}

// --- Statistical credit scores -------------------------------------------

/// The Altman Z market-equity observation and the statement-only Zmijewski model.
pub(super) fn credit_scoring_model_examples() -> Result<Vec<Value>> {
    let mut examples = example(&CreditScoringModel::AltmanZ {
        market_equity: Money::from((1_500_i64, Currency::USD)),
        as_of: date(2025, 12, 31)?,
    })?;
    examples.extend(example(&CreditScoringModel::Zmijewski)?);
    Ok(examples)
}

/// A score from the statement-only model paired with its fiscal year.
pub(super) fn score_series_examples() -> Result<Vec<Value>> {
    use finstack_quant_models::credit::scoring::{ZmijewskiInput, zmijewski_score};
    let score = zmijewski_score(&ZmijewskiInput {
        net_income_to_total_assets: 0.05,
        total_liabilities_to_total_assets: 0.5,
        current_assets_to_current_liabilities: 1.5,
    })?;
    example(&crate::analysis::ScoreSeries::new(
        vec![PeriodId::annual(2025)?],
        vec![score],
    )?)
}

// --- Credit assessment ---------------------------------------------------

/// The Q4 assessment with its quarterly trend, read from the standard items
/// `total_debt`, `ebitda` and `interest_expense`.
pub(super) fn credit_assessment_examples() -> Result<Vec<Value>> {
    let mut builder = ModelBuilder::new("credit-assessment-example");
    builder.periods("2025Q1..Q4", None)?;
    builder.value_money("total_debt", &quarterly_usd([300.0, 500.0, 450.0, 400.0])?);
    builder.value_money("ebitda", &quarterly_usd([100.0, 100.0, 110.0, 120.0])?);
    builder.value_money(
        "interest_expense",
        &quarterly_usd([25.0, 60.0, 40.0, 35.0])?,
    );
    let results = Evaluator::new().evaluate(&builder.build()?)?;
    example(&credit_assessment(&results, PeriodId::quarter(2025, 4)?)?)
}

// --- Covenants -----------------------------------------------------------

fn assessment() -> Result<StatementCovenantAssessment> {
    let (model, results) = covenant_run()?;
    assess_statement_covenants(&covenant_engine(), &model, &results, &covenant_spec()?)
}

/// Maximum leverage and minimum DSCR over Q1 and Q2, bound to ratio nodes.
pub(super) fn statement_covenant_spec_examples() -> Result<Vec<Value>> {
    example(&covenant_spec()?)
}

/// Both covenants pass in Q1 and breach in Q2.
pub(super) fn statement_covenant_assessment_examples() -> Result<Vec<Value>> {
    example(&assessment()?)
}

/// Deterministic base-case covenant forecast across the selected projected quarters.
pub(super) fn statement_covenant_forecast_examples() -> Result<Vec<Value>> {
    let (model, results) = covenant_run()?;
    example(&forecast_statement_covenants(
        &covenant_engine(),
        &model,
        &results,
        &covenant_spec()?,
        CovenantForecastConfig::deterministic(finstack_quant_covenants::CovenantScope::Maintenance),
    )?)
}

/// Debt over EBITDA behind the leverage covenant.
pub(super) fn covenant_cushion_binding_examples() -> Result<Vec<Value>> {
    first(&cushion_bindings(), "covenant cushion binding")
}

/// Q1 leverage headroom: 3.0x against a 4.0x maximum.
pub(super) fn covenant_cushion_row_examples() -> Result<Vec<Value>> {
    let (_, results) = covenant_run()?;
    let rows = compute_covenant_cushions(&assessment()?, &results, &cushion_bindings())?;
    first(&rows, "covenant cushion row")
}

/// Leverage from 3.0x to 5.0x between Q1 and Q2, all from the higher debt.
pub(super) fn covenant_bridge_examples() -> Result<Vec<Value>> {
    let (_, results) = covenant_run()?;
    let assessment = assessment()?;
    let [q1, q2, ..] = quarters()?;
    let point = |period| CovenantBridgePoint {
        assessment: &assessment,
        results: &results,
        period,
    };
    let bindings = cushion_bindings();
    let leverage = bindings
        .first()
        .ok_or_else(|| Error::Internal("covenant bridge example needs a binding".into()))?;
    example(&covenant_bridge(point(q1), point(q2), leverage)?)
}
