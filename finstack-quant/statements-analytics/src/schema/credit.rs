//! Schema examples for credit context, capital structure, recovery, scoring
//! and covenant contracts.

use super::fixtures::{
    SENIOR_BOND, appraisal, corporate_run, covenant_engine, covenant_run, covenant_spec,
    cushion_bindings, date, first, quarters,
};
use crate::analysis::{
    CapitalStructureSummaryConfig, CreditAssessmentConfig, CreditContextSpec, CreditMeasure,
    CreditScoringModel, RecoveryValuationCase, RecoveryWaterfallSpec, RevolverDefaultDrawPolicy,
    StatementCovenantAssessment, StatementScoringMapping, ValuationInput,
    assess_statement_covenants, capital_structure_summary, compute_covenant_cushions,
    credit_assessment, evaluate_credit_context, forecast_statement_covenants, recovery_waterfall,
    score_statement,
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

// --- Statistical credit scores -------------------------------------------

/// Zmijewski node bindings over an annual statement.
fn zmijewski_mapping() -> StatementScoringMapping {
    StatementScoringMapping {
        total_assets: "assets".into(),
        total_liabilities: "liabilities".into(),
        working_capital: None,
        retained_earnings: None,
        ebit: None,
        sales: None,
        book_equity: None,
        current_assets: Some("current_assets".into()),
        current_liabilities: Some("current_liabilities".into()),
        net_income: Some("net_income".into()),
    }
}

/// The Altman Z market-equity observation and the statement-only Zmijewski model.
pub(super) fn credit_scoring_model_examples() -> Result<Vec<Value>> {
    let mut examples = example(&CreditScoringModel::AltmanZ {
        market_equity: Money::from((1_500_i64, Currency::USD)),
        as_of: date(2025, 12, 31)?,
    })?;
    examples.extend(example(&CreditScoringModel::Zmijewski)?);
    Ok(examples)
}

/// Zmijewski node bindings, scored on a one-year statement.
pub(super) fn statement_scoring_mapping_examples() -> Result<Vec<Value>> {
    let period = PeriodId::annual(2025)?;
    let mut builder = ModelBuilder::new("annual-scoring");
    builder.periods("2025..2025", None)?;
    for (node, amount) in [
        ("assets", 1_000_i64),
        ("liabilities", 500),
        ("net_income", 75),
        ("current_assets", 200),
        ("current_liabilities", 125),
    ] {
        builder.value_money(node, &[(period, Money::from((amount, Currency::USD)))]);
    }
    let results = Evaluator::new().evaluate(&builder.build()?)?;
    let mapping = zmijewski_mapping();
    score_statement(&results, &period, &mapping, &CreditScoringModel::Zmijewski)?;
    example(&mapping)
}

// --- Credit assessment ---------------------------------------------------

/// Debt, EBITDA and debt service bound to the covenant fixture's nodes.
fn assessment_config() -> CreditAssessmentConfig {
    CreditAssessmentConfig {
        debt_node: "debt".into(),
        ebitda_node: "ebitda".into(),
        interest_expense_node: "service".into(),
        cash_node: None,
        cash_interest_node: None,
        capex_node: None,
        fcf_node: None,
        liquidity_node: None,
    }
}

/// Debt, EBITDA and debt service bound to explicit statement nodes.
pub(super) fn credit_assessment_config_examples() -> Result<Vec<Value>> {
    example(&assessment_config())
}

/// The Q4 assessment with its quarterly trend.
pub(super) fn credit_assessment_examples() -> Result<Vec<Value>> {
    let (_, results) = covenant_run()?;
    example(&credit_assessment(
        &results,
        PeriodId::quarter(2025, 4)?,
        &assessment_config(),
    )?)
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

/// The forecast breaches dated from the 2024 year-end publication.
pub(super) fn statement_covenant_forecast_examples() -> Result<Vec<Value>> {
    let (model, results) = covenant_run()?;
    example(&forecast_statement_covenants(
        &covenant_engine(),
        &model,
        &results,
        &covenant_spec()?,
        CovenantForecastConfig {
            reference_date: Some(super::fixtures::covenant_cutoff()?),
            ..CovenantForecastConfig::default()
        },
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
