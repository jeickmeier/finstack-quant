//! Schema registry for the covenants crate.
//!
//! Every root serde contract the bindings exchange with a host is registered
//! here; the types it embeds are emitted as `$defs` of those roots. The
//! `gen_covenants_schemas` binary writes one JSON Schema per
//! entry, and the WASM package generates its TypeScript declarations from
//! them.

use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::schema::{SchemaArtifact, example};
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;
use serde_json::Value;
use time::Month;

use crate::templates::{
    CovenantTemplate, MonetaryTemplateTerm, RatioTemplateTerm, TemplateCovenantTerms,
};
use crate::{
    BatchCovenantForecast, ConsequenceConflictPolicy, ConsequenceExecutionReport, Covenant,
    CovenantEngine, CovenantForecast, CovenantForecastConfig, CovenantReport, CovenantScope,
    CovenantSpec, CovenantType, CovenantValue, DatedCovenantReports, DatedMetricSeries,
    DatedMetrics, ForecastMode, FutureBreach, HashMapMetricSource, IndeterminatePolicy,
    MaturityConflictRule, RateConflictRule, SweepConflictRule, ThresholdSchedule,
    forecast_breaches, forecast_covenant,
};

fn example_date(month: Month, day: u8) -> Result<Date> {
    Date::from_calendar_date(2026, month, day)
        .map_err(|error| Error::Internal(format!("build example date: {error}")))
}

fn default_terms(label: &str, frequency: Tenor) -> TemplateCovenantTerms {
    TemplateCovenantTerms {
        label: label.to_owned(),
        scope: CovenantScope::Maintenance,
        test_frequency: frequency,
        is_active: true,
        cure_period_days: Some(30),
        consequences: Vec::new(),
        springing_condition: None,
        indeterminate_policy: IndeterminatePolicy::Indeterminate,
        comparison_rounding: None,
    }
}

fn example_conflict_policy() -> ConsequenceConflictPolicy {
    ConsequenceConflictPolicy {
        rate_increase: RateConflictRule::Cumulative,
        cash_sweep: SweepConflictRule::MaxFraction,
        cash_trap: SweepConflictRule::MaxFraction,
        accelerate_maturity: MaturityConflictRule::EarliestDate,
    }
}

/// A maximum Debt / EBITDA covenant of 4.50x that steps down to 4.25x from Q3 2026.
fn leverage_spec() -> Result<CovenantSpec> {
    let covenant = Covenant::new(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "max_total_leverage",
        CovenantScope::Maintenance,
        Tenor::quarterly(),
        true,
        Some(30),
    );
    let schedule = ThresholdSchedule::new(vec![
        (example_date(Month::January, 1)?, CovenantValue::Scalar(4.5)),
        (
            example_date(Month::September, 30)?,
            CovenantValue::Scalar(4.25),
        ),
    ])?;
    Ok(CovenantSpec::with_metric(covenant, "debt_to_ebitda")
        .with_denominator_metric("ebitda")
        .with_threshold_schedule(schedule))
}

/// Sponsor loan maintenance package with explicit denominators and operative terms.
fn example_engine() -> Result<CovenantEngine> {
    let coverage = Covenant::new(
        CovenantType::MinInterestCoverage { threshold: 2.0 },
        "min_interest_coverage",
        CovenantScope::Maintenance,
        Tenor::quarterly(),
        true,
        Some(30),
    );
    let engine = CovenantEngine::new(vec![
        leverage_spec()?,
        CovenantSpec::with_metric(coverage, "interest_coverage")
            .with_denominator_metric("cash_interest"),
    ]);
    engine.validate()?;
    Ok(engine)
}

/// Four projected 2026 quarter-end rows of leverage, coverage, and denominators.
fn example_quarters() -> Result<Vec<DatedMetrics>> {
    [
        (Month::March, 31, 3.9, 3.1, 100.0, 20.0),
        (Month::June, 30, 4.1, 2.8, 105.0, 22.0),
        (Month::September, 30, 4.4, 2.5, 98.0, 24.0),
        (Month::December, 31, 4.0, 2.7, 110.0, 23.0),
    ]
    .into_iter()
    .map(|(month, day, leverage, coverage, ebitda, interest)| {
        Ok(DatedMetrics {
            date: example_date(month, day)?,
            is_actual: Some(false),
            metrics: [
                (
                    "debt_to_ebitda".to_string(),
                    CovenantValue::Scalar(leverage),
                ),
                (
                    "interest_coverage".to_string(),
                    CovenantValue::Scalar(coverage),
                ),
                ("ebitda".to_string(), CovenantValue::Scalar(ebitda)),
                ("cash_interest".to_string(), CovenantValue::Scalar(interest)),
            ]
            .into_iter()
            .collect(),
        })
    })
    .collect()
}

fn example_series() -> Result<DatedMetricSeries> {
    DatedMetricSeries::new(example_quarters()?)
}

fn covenant_engine_examples() -> Result<Vec<Value>> {
    example(&example_engine()?)
}

fn covenant_forecast_examples() -> Result<Vec<Value>> {
    example(&forecast_covenant(
        &leverage_spec()?,
        &example_series()?,
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )?)
}

fn batch_covenant_forecast_examples() -> Result<Vec<Value>> {
    example(&forecast_breaches(
        &example_engine()?,
        &example_series()?,
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )?)
}

fn covenant_forecast_config_examples() -> Result<Vec<Value>> {
    let deterministic = CovenantForecastConfig::deterministic(CovenantScope::Maintenance);
    let analytic = CovenantForecastConfig::new(
        CovenantScope::Maintenance,
        ForecastMode::Analytic {
            volatility: 0.25,
            reference_date: example_date(Month::January, 1)?,
        },
        Some(0.05),
    )?;
    forecast_covenant(&leverage_spec()?, &example_series()?, analytic.clone())?;
    let mut examples = example(&deterministic)?;
    examples.extend(example(&analytic)?);
    Ok(examples)
}

fn covenant_report_examples() -> Result<Vec<Value>> {
    let metrics = HashMapMetricSource::from_pairs([
        ("debt_to_ebitda", 4.4),
        ("ebitda", 98.0),
        ("interest_coverage", 2.5),
        ("cash_interest", 24.0),
    ])?;
    let reports = example_engine()?.evaluate(
        &metrics,
        example_date(Month::September, 30)?,
        CovenantScope::Maintenance,
    )?;
    let report: &CovenantReport = reports
        .get("max_total_leverage")
        .ok_or_else(|| Error::Internal("covenant report example is missing".into()))?;
    example(report)
}

fn covenant_template_examples() -> Result<Vec<Value>> {
    let template = CovenantTemplate::LboStandard {
        debt_to_ebitda: RatioTemplateTerm {
            terms: default_terms("max_debt_ebitda", Tenor::quarterly()),
            threshold: 5.0,
            metric_id: "debt_to_ebitda".to_owned(),
            denominator_metric_id: "ebitda".to_owned(),
        },
        interest_coverage: RatioTemplateTerm {
            terms: default_terms("min_interest_coverage", Tenor::quarterly()),
            threshold: 2.0,
            metric_id: "interest_coverage".to_owned(),
            denominator_metric_id: "cash_interest".to_owned(),
        },
        fixed_charge_coverage: RatioTemplateTerm {
            terms: default_terms("min_fcc", Tenor::quarterly()),
            threshold: 1.25,
            metric_id: "fixed_charge_coverage".to_owned(),
            denominator_metric_id: "fixed_charges".to_owned(),
        },
        max_capex: MonetaryTemplateTerm {
            terms: default_terms("max_capex", Tenor::annual()),
            threshold: CovenantValue::Decimal(Decimal::from(25_000_000)),
            metric_id: "capex".to_owned(),
        },
        conflict_policy: example_conflict_policy(),
    };
    CovenantEngine::from_template(&template)?;
    example(&template)
}

fn dated_covenant_reports_examples() -> Result<Vec<Value>> {
    let series =
        example_engine()?.evaluate_series(&example_quarters()?, CovenantScope::Maintenance)?;
    let third_quarter = series
        .get(2)
        .ok_or_else(|| Error::Internal("dated covenant reports example is missing".into()))?;
    example(third_quarter)
}

fn dated_metrics_examples() -> Result<Vec<Value>> {
    let quarters = example_quarters()?;
    let first = quarters
        .first()
        .ok_or_else(|| Error::Internal("dated metrics example is empty".into()))?;
    example(first)
}

fn future_breach_examples() -> Result<Vec<Value>> {
    let batch = forecast_breaches(
        &example_engine()?,
        &example_series()?,
        CovenantForecastConfig::deterministic(CovenantScope::Maintenance),
    )?;
    let first = batch
        .breaches
        .first()
        .ok_or_else(|| Error::Internal("future breach example is empty".into()))?;
    example(first)
}

fn consequence_execution_report_examples() -> Result<Vec<Value>> {
    example(&ConsequenceExecutionReport {
        committed: Vec::new(),
        failure: None,
    })
}

/// The crate's complete schema registry (10 published roots).
pub const ARTIFACTS: &[SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        BatchCovenantForecast,
        "covenants",
        "batch_covenant_forecast",
        Output,
        "Batch covenant forecast separating coverage, base-case breaches, and probability alerts."
    )
    .with_examples(batch_covenant_forecast_examples),
    finstack_quant_core::schema_artifact!(
        ConsequenceExecutionReport,
        "covenants",
        "consequence_execution_report",
        Output,
        "Result of executing covenant breach consequences with partial-commit visibility."
    )
    .with_examples(consequence_execution_report_examples),
    finstack_quant_core::schema_artifact!(
        CovenantEngine,
        "covenants",
        "covenant_engine",
        Input,
        "Covenant engine for evaluation, chronological breach tracking, and consequence execution."
    )
    .with_examples(covenant_engine_examples),
    finstack_quant_core::schema_artifact!(
        CovenantForecast,
        "covenants",
        "covenant_forecast",
        Output,
        "Single-covenant forecast output with effective terms, provenance, and separate headroom summaries."
    )
    .with_examples(covenant_forecast_examples),
    finstack_quant_core::schema_artifact!(
        CovenantForecastConfig,
        "covenants",
        "covenant_forecast_config",
        Input,
        "Explicit covenant forecast configuration."
    )
    .with_examples(covenant_forecast_config_examples),
    finstack_quant_core::schema_artifact!(
        CovenantReport,
        "covenants",
        "covenant_report",
        Output,
        "Self-describing covenant check result."
    )
    .with_examples(covenant_report_examples),
    finstack_quant_core::schema_artifact!(
        CovenantTemplate,
        "covenants",
        "covenant_template",
        Input,
        "Named covenant package assembled solely from explicit agreement terms."
    )
    .with_examples(covenant_template_examples),
    finstack_quant_core::schema_artifact!(
        DatedCovenantReports,
        "covenants",
        "dated_covenant_reports",
        Output,
        "Covenant reports produced for one test date of a series evaluation."
    )
    .with_examples(dated_covenant_reports_examples),
    finstack_quant_core::schema_artifact!(
        DatedMetrics,
        "covenants",
        "dated_metrics",
        Input,
        "Typed covenant metric values observed or projected on one date."
    )
    .with_examples(dated_metrics_examples),
    finstack_quant_core::schema_artifact!(
        FutureBreach,
        "covenants",
        "future_breach",
        Output,
        "A projected base-case covenant breach or stochastic probability alert."
    )
    .with_examples(future_breach_examples),
];
