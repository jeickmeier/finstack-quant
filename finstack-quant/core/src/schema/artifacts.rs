//! Core JSON-Schema artifact table and [`schema_artifact!`](crate::schema_artifact) macro.

use super::{SchemaArtifact, example};
use crate::config::FinstackConfig;
use crate::dates::{PeriodPlan, Schedule, ScheduleSpec};
use crate::market_data::context::MarketContextState;
use crate::market_data::surfaces::VolCubeExpirySlice;
use crate::math::stats::OlsResult;
use crate::rating_scales::{RatingScaleEntry, ScorecardScale};
use crate::table::TableEnvelope;
use crate::{Error, Result};
use serde_json::Value;

/// Register one schema artifact for a contract type under a crate's family.
///
/// Expands to a [`SchemaArtifact`] at
/// `schemas/<family>/1/<file>.schema.json` whose `$id` is the matching
/// `https://finstack_quant.dev/schemas/<family>/1/<file>.schema.json`. The
/// title is the Rust type name (or the trailing `title = "..."` argument),
/// the description is `summary`, and the index kind is the named
/// [`SchemaKind`](crate::schema::SchemaKind) variant.
///
/// # Arguments
///
/// * `$ty` - Contract type in scope at the call site; must implement
///   [`SerdeSchema`](crate::schema::SerdeSchema) for inputs and components.
///   Output documents require `Serialize` and `JsonSchema`.
/// * `$family` - Schema family directory (for example `"analytics"`).
/// * `$file` - Snake-case file stem inside the family's `1/` directory: a string
///   literal, or `stringify!` of a name.
/// * `$kind` - [`SchemaKind`](crate::schema::SchemaKind) variant name: `Input`, `Output` or `Component`.
/// * `$summary` - One sentence describing the contract.
/// * `title = $title` - Optional schema title when it differs from the type name.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::market_data::context::MarketContextState;
/// use finstack_quant_core::schema::SchemaArtifact;
///
/// const ENTRY: SchemaArtifact = finstack_quant_core::schema_artifact!(
///     MarketContextState,
///     "market_data",
///     "market_context_state",
///     Input,
///     "Complete market-data snapshot."
/// );
/// assert_eq!(ENTRY.title, "MarketContextState");
/// ```
#[macro_export]
macro_rules! schema_artifact {
    ($ty:ident, $family:literal, $file:expr_2021, $kind:ident, $summary:literal) => {
        $crate::schema_artifact!(
            $ty,
            $family,
            $file,
            $kind,
            $summary,
            title = stringify!($ty)
        )
    };
    ($ty:ident, $family:literal, $file:expr_2021, $kind:ident, $summary:literal, title = $title:expr_2021) => {
        $crate::schema_artifact!(@register $kind, $ty,
            concat!("schemas/", $family, "/1/", $file, ".schema.json"),
            concat!(
                "https://finstack_quant.dev/schemas/",
                $family,
                "/1/",
                $file,
                ".schema.json"
            ),
            $title,
            $summary
        )
    };
    (@register Output, $ty:ident, $($arg:expr_2021),+) => {
        $crate::schema::SchemaArtifact::output::<$ty>($($arg),+)
    };
    (@register $kind:ident, $ty:ident, $($arg:expr_2021),+) => {
        $crate::schema::SchemaArtifact::new::<$ty>($($arg),+).with_kind($crate::schema::SchemaKind::$kind)
    };
}

/// A valid but empty market snapshot.
///
/// Deliberately minimal: its job is to show the required-key shape, including
/// the mandatory `hierarchy` key whose value may be an explicit `null`.
fn market_context_state_examples() -> Result<Vec<Value>> {
    let state = crate::market_data::context::MarketContextState::try_from(
        &crate::market_data::context::MarketContext::new(),
    )?;
    let value = serde_json::to_value(&state)
        .map_err(|error| Error::Internal(format!("serialize market context example: {error}")))?;
    Ok(vec![value])
}

/// A two-row table: one string dimension and one float measure.
fn table_envelope_examples() -> Result<Vec<Value>> {
    use crate::table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope};
    let table = TableEnvelope::new(
        vec![
            TableColumn::new(
                "ticker",
                TableColumnData::String(vec!["AAPL".to_string(), "MSFT".to_string()]),
            )
            .with_role(TableColumnRole::Dimension),
            TableColumn::new("weight", TableColumnData::Float64(vec![0.6, 0.4]))
                .with_role(TableColumnRole::Measure),
        ],
        Default::default(),
    )?;
    example(&table)
}

/// Two calendar quarters, the first marked actual.
fn period_plan_examples() -> Result<Vec<Value>> {
    let plan = crate::dates::build_periods("2025Q1..Q2", Some("2025Q1"))?;
    example(&plan)
}

/// A one-year monthly, unadjusted schedule with every choice stated.
fn schedule_spec_example() -> Result<crate::dates::ScheduleSpec> {
    let start = crate::dates::create_date(2025, time::Month::January, 15)?;
    let end = crate::dates::create_date(2026, time::Month::January, 15)?;
    crate::dates::Schedule::builder(start, end)?
        .frequency(crate::dates::Tenor::monthly())
        .stub_rule(crate::dates::StubKind::None)
        .grid(crate::dates::GridMode::Natural)
        .unadjusted()
        .to_spec()
}

/// The persisted inputs of [`schedule_examples`].
fn schedule_spec_examples() -> Result<Vec<Value>> {
    example(&schedule_spec_example()?)
}

/// The schedule generated from [`schedule_spec_example`].
fn schedule_examples() -> Result<Vec<Value>> {
    example(&crate::dates::Schedule::from_spec(schedule_spec_example()?)?)
}

/// A three-band illustrative scorecard scale covering `[0, 100]`; its numbers
/// are an example policy, not an agency calibration.
fn scorecard_scale_examples() -> Result<Vec<Value>> {
    use crate::rating_scales::{RatingLevel, ScorecardScale};
    example(&ScorecardScale::new(
        "Illustrative internal scale",
        vec![
            RatingLevel::new("A", 90.0, 80.0)?,
            RatingLevel::new("B", 70.0, 50.0)?,
            RatingLevel::new("C", 20.0, 0.0)?,
        ],
        Some("Example utility bands; not an agency calibration".to_string()),
    )?)
}

/// The illustrative scale of [`scorecard_scale_examples`] registered under an
/// id with its provenance.
fn rating_scale_entry_examples() -> Result<Vec<Value>> {
    use crate::rating_scales::{RatingLevel, RatingScaleEntry, ScorecardScale};
    example(&RatingScaleEntry::new(
        "illustrative",
        "Example utility bands; not an agency calibration",
        ScorecardScale::new(
            "Illustrative internal scale",
            vec![
                RatingLevel::new("A", 90.0, 80.0)?,
                RatingLevel::new("B", 70.0, 50.0)?,
                RatingLevel::new("C", 20.0, 0.0)?,
            ],
            None,
        )?,
    )?)
}

/// A one-year-expiry normal-volatility slice over two tenors and three strikes.
fn vol_cube_expiry_slice_examples() -> Result<Vec<Value>> {
    use crate::market_data::surfaces::{VolCubeExpirySlice, VolQuoteType};
    let slice = VolCubeExpirySlice::from_grid(
        "USD-SWAPTION-1Y",
        1.0,
        &[2.0, 5.0],
        &[0.02, 0.03, 0.04],
        &[0.0085, 0.008, 0.0082, 0.009, 0.0086, 0.0088],
        VolQuoteType::Normal,
        None,
    )?;
    example(&slice)
}

/// Exact fit of y = 1 + 2x on the three predictors -1, 0 and 1.
fn ols_result_examples() -> Result<Vec<Value>> {
    example(&OlsResult {
        coefficients: vec![2.0],
        intercept: Some(1.0),
        r_squared: 1.0,
        adj_r_squared: 1.0,
        residual_std_error: 0.0,
        residuals: vec![0.0; 3],
        n_obs: 3,
        n_features: 1,
    })
}

/// Bankers rounding with yen output at zero decimals; no extension section,
/// because each one is validated by the crate that owns its key.
fn finstack_config_examples() -> Result<Vec<Value>> {
    let mut config = FinstackConfig::default();
    config.rounding.mode = Some(crate::config::RoundingMode::Bankers);
    config
        .rounding
        .output_scale
        .set_scale(crate::currency::Currency::JPY, 0)?;
    example(&config)
}

/// The core crate's schema registry.
///
/// This lives beside the emitter rather than in the generator binary, so the
/// generator, the contract tests and the bindings all render from one
/// definition. Render an entry with [`SchemaArtifact::generate`].
pub const ARTIFACTS: &[SchemaArtifact] = &[
    schema_artifact!(
        FinstackConfig,
        "config",
        "finstack_config",
        Input,
        "Rounding policy, numerical tolerance and versioned extension sections supplied to a calculation."
    )
    .with_examples(finstack_config_examples),
    schema_artifact!(
        OlsResult,
        "math",
        "ols_result",
        Output,
        "Ordinary least-squares coefficients, residuals and fit diagnostics."
    )
    .with_examples(ols_result_examples),
    crate::schema_artifact!(
    MarketContextState,
    "market_data",
    "market_context_state",
    Input,
    "Canonical v1 persisted snapshot of a complete market-data context.",
    title = "Market Context State"
)
    .with_summary(
        "Curves, surfaces, prices, series and FX for one valuation date; the market input to \
             every pricing, scenario and attribution call.",
    )
    .with_examples(market_context_state_examples),
    crate::schema_artifact!(
    TableEnvelope,
    "table",
    "table_envelope",
    Output,
    "Column-oriented table with a shared row count and typed column storage."
)
    .with_examples(table_envelope_examples),
    crate::schema_artifact!(
    PeriodPlan,
    "dates",
    "period_plan",
    Output,
    "Ordered reporting periods with their calendar bounds and actual/forecast flags."
)
    .with_examples(period_plan_examples),
    crate::schema_artifact!(
    ScheduleSpec,
    "dates",
    "schedule_spec",
    Input,
    "Persisted inputs of a date schedule: range, frequency, stub, adjustment and lags."
)
    .with_examples(schedule_spec_examples),
    crate::schema_artifact!(
    Schedule,
    "dates",
    "schedule",
    Output,
    "Generated accrual, payment and fixing dates with any construction warnings."
)
    .with_examples(schedule_examples),
    crate::schema_artifact!(
    ScorecardScale,
    "rating_scales",
    "scorecard_scale",
    Output,
    "Named scorecard rating scale: rating levels ordered best to worst with score thresholds."
)
    .with_examples(scorecard_scale_examples),
    crate::schema_artifact!(
    RatingScaleEntry,
    "rating_scales",
    "rating_scale_entry",
    Output,
    "One registered scorecard scale with its normalized id and the provenance of its numbers."
)
    .with_examples(rating_scale_entry_examples),
    crate::schema_artifact!(
    VolCubeExpirySlice,
    "market_data",
    "vol_cube_expiry_slice",
    Output,
    "Tenor-by-strike volatility quotes at a fixed option expiry, preserving quote convention and displacement.",
    title = "Volatility Cube Expiry Slice"
)
    .with_examples(vol_cube_expiry_slice_examples),
];
