//! Schema registry for the covenants crate.
//!
//! Every root serde contract the bindings exchange with a host is registered
//! here; the types it embeds are emitted as `$defs` of those roots. The
//! `gen_covenants_schemas` binary writes one JSON Schema per
//! entry, and the WASM package generates its TypeScript declarations from
//! them. Render an entry with
//! [`SchemaArtifact::generate`](finstack_quant_core::schema::SchemaArtifact::generate).

use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::schema::{SchemaArtifact, example};
use finstack_quant_core::{Error, Result};
use serde_json::Value;
use time::Month;

use crate::templates::CovenantTemplate;
use crate::{
    Covenant, CovenantEngine, CovenantForecast, CovenantForecastConfig, CovenantReport,
    CovenantSpec, CovenantType, DatedCovenantReports, DatedMetricSeries, DatedMetrics,
    FutureBreach, HashMapMetricSource, ThresholdSchedule, forecast_breaches, forecast_covenant,
};

fn example_date(month: Month, day: u8) -> Result<Date> {
    Date::from_calendar_date(2026, month, day)
        .map_err(|error| Error::Internal(format!("build example date: {error}")))
}

/// A maximum Debt / EBITDA covenant of 4.50x that steps down to 4.25x from
/// the third-quarter 2026 test date.
fn leverage_spec() -> Result<CovenantSpec> {
    let covenant = Covenant::new(
        CovenantType::MaxDebtToEbitda { threshold: 4.5 },
        "max_total_leverage",
    )
    .with_test_frequency(Tenor::quarterly());
    let schedule = ThresholdSchedule::new(vec![
        (example_date(Month::January, 1)?, 4.5),
        (example_date(Month::September, 30)?, 4.25),
    ])?;
    Ok(CovenantSpec::with_metric(covenant, "debt_to_ebitda").with_threshold_schedule(schedule))
}

/// A sponsor loan's maintenance package: the stepping leverage covenant plus
/// a minimum EBIT / interest coverage of 2.00x, both tested quarterly.
///
/// Every computed example derives from this engine and
/// [`example_quarters`] through the public covenant API, so each published
/// payload is one the contract itself produced.
fn example_engine() -> Result<CovenantEngine> {
    let coverage = Covenant::new(
        CovenantType::MinInterestCoverage { threshold: 2.0 },
        "min_interest_coverage",
    )
    .with_test_frequency(Tenor::quarterly());
    let engine = CovenantEngine::new(vec![
        leverage_spec()?,
        CovenantSpec::with_metric(coverage, "interest_coverage"),
    ]);
    engine.validate()?;
    Ok(engine)
}

/// Four 2026 quarter-end observations of leverage and interest coverage.
///
/// Leverage drifts up to 4.40x in the third quarter, inside the original
/// 4.50x limit but through the 4.25x step-down; coverage stays above 2.00x.
fn example_quarters() -> Result<Vec<DatedMetrics>> {
    [
        (Month::March, 31, 3.9, 3.1),
        (Month::June, 30, 4.1, 2.8),
        (Month::September, 30, 4.4, 2.5),
        (Month::December, 31, 4.0, 2.7),
    ]
    .into_iter()
    .map(|(month, day, leverage, coverage)| {
        Ok(DatedMetrics {
            date: example_date(month, day)?,
            metrics: [
                ("debt_to_ebitda".to_string(), leverage),
                ("interest_coverage".to_string(), coverage),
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

/// The leverage covenant projected deterministically over the four quarters:
/// the step-down turns the third quarter into the first breach.
fn covenant_forecast_examples() -> Result<Vec<Value>> {
    example(&forecast_covenant(
        &leverage_spec()?,
        &example_series()?,
        CovenantForecastConfig::default(),
    )?)
}

/// The deterministic default, then an analytic stochastic forecast with 25%
/// annualized metric volatility measured from the start of 2026.
fn covenant_forecast_config_examples() -> Result<Vec<Value>> {
    let stochastic = CovenantForecastConfig {
        stochastic: true,
        volatility: Some(0.25),
        reference_date: Some(example_date(Month::January, 1)?),
        ..CovenantForecastConfig::default()
    };
    // Run it once so the published configuration is one the forecaster accepts.
    forecast_covenant(&leverage_spec()?, &example_series()?, stochastic.clone())?;
    let mut examples = example(&CovenantForecastConfig::default())?;
    examples.extend(example(&stochastic)?);
    Ok(examples)
}

/// The leverage test at the third-quarter test date: 4.40x against the
/// stepped-down 4.25x limit, a failed report with negative headroom.
fn covenant_report_examples() -> Result<Vec<Value>> {
    let metrics =
        HashMapMetricSource::from_pairs([("debt_to_ebitda", 4.4), ("interest_coverage", 2.5)]);
    let reports = example_engine()?.evaluate(&metrics, example_date(Month::September, 30)?)?;
    let report: &CovenantReport = reports
        .get("max_total_leverage")
        .ok_or_else(|| Error::Internal("covenant report example is missing".into()))?;
    example(report)
}

/// A sponsor-backed leveraged loan package: 5.0x leverage, 2.0x interest
/// and 1.25x fixed-charge coverage, and a 25m annual capex cap.
fn covenant_template_examples() -> Result<Vec<Value>> {
    let template = CovenantTemplate::LboStandard {
        initial_leverage: 5.0,
        interest_coverage: 2.0,
        fixed_charge_coverage: 1.25,
        max_capex: 25_000_000.0,
    };
    CovenantEngine::from_template(&template)?;
    example(&template)
}

/// Both covenants evaluated on the third-quarter row of the series.
fn dated_covenant_reports_examples() -> Result<Vec<Value>> {
    let series = example_engine()?.evaluate_series(&example_quarters()?)?;
    let third_quarter = series
        .get(2)
        .ok_or_else(|| Error::Internal("dated covenant reports example is missing".into()))?;
    example(third_quarter)
}

/// The first quarter-end row of leverage and interest coverage.
fn dated_metrics_examples() -> Result<Vec<Value>> {
    let quarters = example_quarters()?;
    let first = quarters
        .first()
        .ok_or_else(|| Error::Internal("dated metrics example is empty".into()))?;
    example(first)
}

/// The engine swept over the four quarters: the third-quarter leverage
/// breach of the 4.25x step-down.
fn future_breach_examples() -> Result<Vec<Value>> {
    let breaches = forecast_breaches(
        &example_engine()?,
        &example_series()?,
        CovenantForecastConfig::default(),
    )?;
    let first = breaches
        .first()
        .ok_or_else(|| Error::Internal("future breach example is empty".into()))?;
    example(first)
}

/// The crate's complete schema registry.
pub const ARTIFACTS: &[SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        CovenantEngine,
        "covenants",
        "covenant_engine",
        Input,
        "Covenant engine for evaluation and breach tracking."
    )
    .with_examples(covenant_engine_examples),
    finstack_quant_core::schema_artifact!(
        CovenantForecast,
        "covenants",
        "covenant_forecast",
        Output,
        "Forecast output with headroom analytics."
    )
    .with_examples(covenant_forecast_examples),
    finstack_quant_core::schema_artifact!(
        CovenantForecastConfig,
        "covenants",
        "covenant_forecast_config",
        Input,
        "Covenant forecast configuration."
    )
    .with_examples(covenant_forecast_config_examples),
    finstack_quant_core::schema_artifact!(
        CovenantReport,
        "covenants",
        "covenant_report",
        Output,
        "Covenant check result."
    )
    .with_examples(covenant_report_examples),
    finstack_quant_core::schema_artifact!(
        CovenantTemplate,
        "covenants",
        "covenant_template",
        Input,
        "One standard covenant package and its thresholds."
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
        "Covenant metric values observed on one date."
    )
    .with_examples(dated_metrics_examples),
    finstack_quant_core::schema_artifact!(
        FutureBreach,
        "covenants",
        "future_breach",
        Output,
        "A projected covenant breach."
    )
    .with_examples(future_breach_examples),
];
