//! Schema examples for scenario, sensitivity, variance, goal-seek,
//! introspection, backtesting and statement-extension contracts.

use super::fixtures::{covenant_run, date, first, without_timing};
use crate::analysis::{
    DependencyTracer, GoalSeekDriver, GoalSeekSearch, GoalSeekSpec, GoalSeekTarget, ParameterSpec,
    ScenarioDefinition, ScenarioResults, ScenarioSet, SensitivityConfig, SensitivityMode,
    SensitivityResult, VarianceConfig, backtest_forecast, evaluate_scenario_set, explain_formula,
    generate_tornado_entries, goal_seek, run_sensitivity, run_variance, scenario_diff,
    variance_bridge,
};
use crate::extensions::{
    AccountType, AnalystScore, ArticulationCheck, CorkscrewAccount, CorkscrewConfig,
    CorkscrewExtension, CreditScorecardExtension, FactorScoring, NotchAdjustment, ScorecardConfig,
    internal_scorecard_template,
};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::schema::example;
use finstack_quant_core::{Error, Result};
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::{DependencyGraph, Evaluator, StatementResult};
use finstack_quant_statements::types::{
    AmountOrScalar, FinancialModelSpec, ForecastMethod, ForecastSpec,
};
use indexmap::IndexMap;
use serde_json::Value;

/// The first two quarters of 2025.
fn half_year() -> Result<[PeriodId; 2]> {
    Ok([PeriodId::quarter(2025, 1)?, PeriodId::quarter(2025, 2)?])
}

/// Revenue, 40% COGS and EBITDA over the first half of 2025.
fn operating_model() -> Result<FinancialModelSpec> {
    let [q1, q2] = half_year()?;
    let mut builder = ModelBuilder::new("operating-example");
    builder.source_snapshot("operating-plan");
    builder.periods("2025Q1..Q2", None)?;
    builder.value(
        "revenue",
        &[
            (q1, AmountOrScalar::scalar(100_000.0)),
            (q2, AmountOrScalar::scalar(110_000.0)),
        ],
    );
    builder.compute("cogs", "revenue * 0.4")?;
    builder.compute("ebitda", "revenue - cogs")?;
    Ok(builder.build()?)
}

fn operating_results() -> Result<(FinancialModelSpec, StatementResult)> {
    let model = operating_model()?;
    let results = Evaluator::new().evaluate(&model)?;
    Ok((model, without_timing(results)))
}

// --- Scenarios and variance ----------------------------------------------

/// A base case and a downside that inherits it with Q1 revenue cut to 90,000.
fn scenario_set() -> Result<ScenarioSet> {
    let [q1, _] = half_year()?;
    Ok(ScenarioSet {
        scenarios: IndexMap::from([
            ("base".to_owned(), ScenarioDefinition::default()),
            (
                "downside".to_owned(),
                ScenarioDefinition {
                    parent: Some("base".to_owned()),
                    period_overrides: IndexMap::from([(
                        "revenue".to_owned(),
                        IndexMap::from([(q1, AmountOrScalar::scalar(90_000.0))]),
                    )]),
                    ..ScenarioDefinition::default()
                },
            ),
        ]),
    })
}

fn scenario_results() -> Result<ScenarioResults> {
    let mut results =
        evaluate_scenario_set(&operating_model()?, &scenario_set()?, None, None, None)?;
    for result in results.scenarios.values_mut() {
        *result = without_timing(std::mem::take(result));
    }
    Ok(results)
}

fn scenario(results: &ScenarioResults, name: &str) -> Result<StatementResult> {
    results
        .get(name)
        .cloned()
        .ok_or_else(|| Error::Internal(format!("scenario example '{name}' is missing")))
}

/// A base case and a downside that inherits it with Q1 revenue cut to 90,000.
pub(super) fn scenario_set_examples() -> Result<Vec<Value>> {
    example(&scenario_set()?)
}

/// Both scenarios evaluated on the operating model.
pub(super) fn scenario_results_examples() -> Result<Vec<Value>> {
    example(&scenario_results()?)
}

/// Downside against base for revenue and EBITDA in both quarters.
pub(super) fn scenario_diff_examples() -> Result<Vec<Value>> {
    example(&scenario_diff(
        &scenario_results()?,
        "base",
        "downside",
        &["revenue".to_owned(), "ebitda".to_owned()],
        &half_year()?,
    )?)
}

fn variance_config() -> Result<VarianceConfig> {
    Ok(VarianceConfig::new(
        "base",
        "downside",
        vec!["revenue", "ebitda"],
        half_year()?.to_vec(),
    ))
}

/// Revenue and EBITDA variance between the base and downside cases.
pub(super) fn variance_config_examples() -> Result<Vec<Value>> {
    let results = scenario_results()?;
    let config = variance_config()?;
    run_variance(
        &scenario(&results, "base")?,
        &scenario(&results, "downside")?,
        &config,
    )?;
    example(&config)
}

/// The Q1 EBITDA bridge from base to downside through revenue and COGS.
pub(super) fn bridge_chart_examples() -> Result<Vec<Value>> {
    let results = scenario_results()?;
    let [q1, _] = half_year()?;
    example(&variance_bridge(
        &scenario(&results, "base")?,
        &scenario(&results, "downside")?,
        "ebitda",
        q1,
        &["revenue", "cogs"],
        "base",
        "downside",
    )?)
}

// --- Sensitivity ---------------------------------------------------------

/// 2025Q1 actual revenue grown 5% a quarter, with a running total.
fn growth_model() -> Result<FinancialModelSpec> {
    let mut builder = ModelBuilder::new("growth-example");
    builder.periods("2025Q1..Q4", Some("2025Q1"))?;
    builder.value(
        "revenue",
        &[(PeriodId::quarter(2025, 1)?, AmountOrScalar::scalar(100.0))],
    );
    let params = IndexMap::from([("curve".into(), serde_json::json!([0.05, 0.05, 0.05]))]);
    builder.forecast(
        "revenue",
        ForecastSpec::from_params(ForecastMethod::CurvePct, params)?,
    );
    builder.compute("cumulative_revenue", "cumsum(revenue)")?;
    Ok(builder.build()?)
}

/// Q2 revenue shocked 10% down and up, read on cumulative revenue.
fn sensitivity() -> Result<SensitivityResult> {
    let mut config = SensitivityConfig::new(SensitivityMode::Diagonal);
    config.add_parameter(ParameterSpec::new(
        "revenue",
        PeriodId::quarter(2025, 2)?,
        105.0,
        vec![94.5, 115.5],
    ));
    config.add_target_metric("cumulative_revenue");
    let mut result = run_sensitivity(&growth_model()?, &config, None, None, None)?;
    result.baseline = result.baseline.map(without_timing);
    for scenario in &mut result.scenarios {
        scenario.results = without_timing(std::mem::take(&mut scenario.results));
    }
    Ok(result)
}

/// Q2 revenue shocked 10% down and up, read on cumulative revenue.
pub(super) fn sensitivity_result_examples() -> Result<Vec<Value>> {
    example(&sensitivity()?)
}

/// The Q2 revenue swing on Q4 cumulative revenue.
pub(super) fn tornado_entry_examples() -> Result<Vec<Value>> {
    let entries = generate_tornado_entries(
        &sensitivity()?,
        "cumulative_revenue",
        PeriodId::quarter(2025, 4)?,
    )?
    .ok_or_else(|| Error::Internal("diagonal sensitivity has tornado entries".into()))?;
    first(&entries, "tornado entry")
}

// --- Goal seek, introspection and backtesting ----------------------------

/// Solve Q1 revenue for 75,000 of Q1 EBITDA within a 0-200,000 bracket.
fn goal_seek_spec() -> Result<GoalSeekSpec> {
    let [q1, _] = half_year()?;
    let cutoff = date(2024, 12, 31)?;
    Ok(GoalSeekSpec {
        target: GoalSeekTarget::Cell {
            node: "ebitda".into(),
            period: q1,
        },
        target_value: AmountOrScalar::Scalar(75_000.0),
        target_tolerance: AmountOrScalar::Scalar(1e-7),
        driver: GoalSeekDriver::Cell {
            node: "revenue".into(),
            period: q1,
        },
        driver_tolerance: 1e-10,
        max_iterations: 100,
        search: GoalSeekSearch::Bracket {
            lower: 0.0,
            upper: 200_000.0,
        },
        as_of: cutoff,
        observed_through: cutoff,
        update_model: false,
    })
}

/// Solve Q1 revenue for 75,000 of Q1 EBITDA within a 0-200,000 bracket.
pub(super) fn goal_seek_spec_examples() -> Result<Vec<Value>> {
    example(&goal_seek_spec()?)
}

/// The solved revenue of 125,000 and both run identities.
pub(super) fn goal_seek_result_examples() -> Result<Vec<Value>> {
    example(&goal_seek(
        &operating_model()?,
        &goal_seek_spec()?,
        &MarketContext::new(),
    )?)
}

/// EBITDA's dependencies: revenue directly and through COGS.
pub(super) fn dependency_tree_examples() -> Result<Vec<Value>> {
    let model = operating_model()?;
    let graph = DependencyGraph::from_model(&model)?;
    example(&DependencyTracer::new(&model, &graph).dependency_tree("ebitda")?)
}

/// Q1 EBITDA explained through its formula components.
pub(super) fn explanation_examples() -> Result<Vec<Value>> {
    let (model, results) = operating_results()?;
    let [q1, _] = half_year()?;
    example(&explain_formula(&model, &results, "ebitda", &q1)?)
}

/// Accuracy of a four-quarter forecast against actuals.
pub(super) fn forecast_metrics_examples() -> Result<Vec<Value>> {
    example(&backtest_forecast(
        &[100.0, 110.0, 120.0, 130.0],
        &[98.0, 112.0, 118.0, 133.0],
    )?)
}

// --- Extensions ----------------------------------------------------------

/// The debt balance rolled forward by quarterly net borrowing.
fn corkscrew_config() -> CorkscrewConfig {
    CorkscrewConfig {
        accounts: vec![CorkscrewAccount {
            node_id: "debt".into(),
            account_type: AccountType::Liability,
            changes: vec!["net_borrowing".into()],
            decreases: vec![],
            beginning_balance_node: None,
        }],
        tolerance: 0.01,
        fail_on_error: false,
        articulation: ArticulationCheck::Auto,
    }
}

/// The debt balance rolled forward by quarterly net borrowing.
pub(super) fn corkscrew_config_examples() -> Result<Vec<Value>> {
    example(&corkscrew_config())
}

/// The debt roll-forward checked on the covenant fixture.
pub(super) fn corkscrew_report_examples() -> Result<Vec<Value>> {
    let (model, results) = covenant_run()?;
    example(&CorkscrewExtension::new(corkscrew_config()).execute(&model, &results)?)
}

/// The bundled template applied to the covenant fixture's last quarter.
fn scorecard_config() -> Result<ScorecardConfig> {
    let mut template = internal_scorecard_template()?;
    // The fixture has leverage and coverage nodes instead of the accounts.
    for (factor, formula) in template.groups[1]
        .factors
        .iter_mut()
        .zip(["leverage", "dscr"])
    {
        if let FactorScoring::Metric { formula: text, .. } = &mut factor.scoring {
            *text = formula.into();
        }
    }
    let score = |rating: &str, rationale: &str| AnalystScore {
        rating: rating.into(),
        rationale: rationale.into(),
    };
    Ok(ScorecardConfig {
        template,
        period: PeriodId::quarter(2025, 4)?,
        analyst_scores: IndexMap::from([
            (
                "market_position".into(),
                score("Strong", "Leading share in two regions"),
            ),
            ("diversification".into(), score("Fair", "Two product lines")),
            (
                "earnings_stability".into(),
                score("Strong", "Long contracts"),
            ),
        ]),
        adjustments: vec![NotchAdjustment {
            name: "liquidity".into(),
            notches: -1,
            date: date(2026, 2, 1)?,
            rationale: "The revolver matures within a year".into(),
        }],
        min_rating: Some("4".into()),
    })
}

/// The bundled internal template with analyst scores and one notch down.
pub(super) fn scorecard_config_examples() -> Result<Vec<Value>> {
    let config = scorecard_config()?;
    config.validate()?;
    example(&config)
}

/// The covenant fixture's last quarter graded with the bundled template.
pub(super) fn scorecard_report_examples() -> Result<Vec<Value>> {
    let (model, results) = covenant_run()?;
    example(&CreditScorecardExtension::new(scorecard_config()?)?.execute(&model, &results)?)
}

/// The bundled internal template.
pub(super) fn scorecard_template_examples() -> Result<Vec<Value>> {
    example(&internal_scorecard_template()?)
}
