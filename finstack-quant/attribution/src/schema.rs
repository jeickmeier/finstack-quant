//! Schema registry for the attribution crate.
//!
//! The registry lives in the library rather than the generator binary so the
//! generator, the contract tests and the language bindings all render from one
//! definition. Render an entry with
//! [`SchemaArtifact::generate`](finstack_quant_core::schema::SchemaArtifact::generate);
//! `generated_schema` produces only the raw derived document and drifts from
//! the checked-in bytes.

use finstack_quant_core::schema::SchemaArtifact;

use crate::{
    AttributionEnvelope, AttributionInputs, AttributionOptions, AttributionResultEnvelope,
    PnlBucketShare, ReturnContributionResult, ReturnContributionSpec,
};

/// A three-position book by market value with one sector dimension and one
/// factor exposure: the smallest spec that exercises every section.
fn return_contribution_spec_example() -> finstack_quant_core::Result<ReturnContributionSpec> {
    serde_json::from_value(serde_json::json!({
        "positions": [
            {"id": "AAPL", "market_value": 6000.0, "return": 0.012, "groups": {"sector": "tech"}},
            {"id": "XOM", "market_value": 3000.0, "return": -0.004, "groups": {"sector": "energy"}},
            {"id": "CASH", "market_value": 1000.0, "return": 0.0003, "groups": {"sector": "cash"}}
        ],
        "factors": [{"factor": "equity_beta", "exposure": 0.9, "factor_return": 0.01}],
        "weighting": "gross"
    }))
    .map_err(|error| {
        finstack_quant_core::Error::Internal(format!("build return contribution example: {error}"))
    })
}

fn return_contribution_spec_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(&return_contribution_spec_example()?)
}

fn return_contribution_result_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let result = crate::attribute_return_contribution(&return_contribution_spec_example()?)?;
    finstack_quant_core::schema::example(&result)
}

/// A canonical attribution result: a small carry-only P&L decomposition.
///
/// Effects that did not contribute are explicit zeros rather than omitted, which
/// is what the wire actually carries and what a reader has to interpret. The
/// results metadata drops its timestamp so the published example is stable
/// across regenerations.
fn attribution_result_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;

    let date = |month, day| {
        finstack_quant_core::dates::Date::from_calendar_date(2024, month, day).map_err(|error| {
            finstack_quant_core::Error::Internal(format!("build example date: {error}"))
        })
    };
    let as_of_t0 = date(time::Month::January, 1)?;
    let as_of_t1 = date(time::Month::February, 1)?;
    let mut attribution = crate::PnlAttribution::new(
        Money::from((12500_i64, Currency::USD)),
        "DEP_3M",
        as_of_t0,
        as_of_t1,
        crate::AttributionMethod::default(),
    );
    attribution.mark_to_market_pnl = None;
    attribution.carry = attribution.total_pnl;
    attribution.residual = Money::from((0_i64, Currency::USD));
    attribution.meta.num_repricings = 1;
    attribution.meta.tolerance_abs = 1e-6;
    attribution.meta.tolerance_pct = 1e-6;
    attribution.meta.residual_pct = Some(0.0);
    let results_meta = finstack_quant_core::config::results_meta();
    let result = crate::spec::AttributionResult {
        attribution,
        results_meta,
    };
    let value = finstack_quant_core::schema::example_value(AttributionResultEnvelope::new(result))
        .map_err(|error| {
            finstack_quant_core::Error::Internal(format!(
                "serialize attribution result example: {error}"
            ))
        })?;
    Ok(vec![value])
}

/// The carry bucket of the example attribution result.
fn pnl_bucket_share_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;

    finstack_quant_core::schema::example(&PnlBucketShare {
        field: crate::PnlBucket::Carry,
        amount: Money::from((12500_i64, Currency::USD)),
        pct_of_total: Some(100.0),
    })
}

/// The shared inputs of the example attribution run: empty market snapshots
/// at two dates a month apart, with the default method.
fn attribution_inputs() -> finstack_quant_core::Result<AttributionInputs> {
    use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};

    let date = |month, day| {
        finstack_quant_core::dates::Date::from_calendar_date(2024, month, day).map_err(|error| {
            finstack_quant_core::Error::Internal(format!("build example date: {error}"))
        })
    };
    let market = MarketContextState::try_from(&MarketContext::new())?;
    Ok(AttributionInputs {
        market_t0: market.clone(),
        market_t1: market,
        options: AttributionOptions::new(
            date(time::Month::January, 1)?,
            date(time::Month::February, 1)?,
            crate::AttributionMethod::default(),
        ),
    })
}

/// The shared attribution inputs on their own, without an instrument payload.
fn attribution_inputs_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(&attribution_inputs()?)
}

fn attribution_options_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(&attribution_inputs()?.options)
}

/// A minimal but complete attribution run, built from public constructors.
///
/// A deposit priced against an empty market at two dates: enough to show the
/// envelope's shape - instrument, both market snapshots, both as-of dates and
/// the method - without the example carrying a whole calibrated market.
fn attribution_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    let inputs = attribution_inputs()?;
    let maturity =
        finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::April, 1).map_err(
            |error| finstack_quant_core::Error::Internal(format!("build example date: {error}")),
        )?;

    let deposit = Deposit::builder()
        .id("DEP_3M".into())
        .notional(Money::from((1000000_i64, Currency::USD)))
        .start_date(inputs.options.as_of_t0)
        .maturity(maturity)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD-OIS".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .map_err(|error| {
            finstack_quant_core::Error::Internal(format!("build example deposit: {error}"))
        })?;

    let spec = crate::spec::AttributionSpec {
        instrument: InstrumentJson::Deposit(deposit),
        inputs,
    };

    let value = finstack_quant_core::schema::example_value(AttributionEnvelope::new(spec))
        .map_err(|error| {
            finstack_quant_core::Error::Internal(format!("serialize attribution example: {error}"))
        })?;
    Ok(vec![value])
}

/// The crate's complete schema registry, sorted by artifact path.
pub const ARTIFACTS: &[SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        AttributionEnvelope,
        "attribution",
        "attribution",
        Input,
        "Complete specification for P&L attribution runs with instrument and market snapshots",
        title = "Finstack Quant Attribution Specification"
    )
    .with_summary("One multi-period P&L attribution run: positions, markets and method.")
    .with_examples(attribution_examples),
    finstack_quant_core::schema_artifact!(
        AttributionInputs,
        "attribution",
        "attribution_inputs",
        Input,
        "Shared market snapshots, dates, method and options for a batch of instruments",
        title = "Finstack Quant Shared Attribution Inputs"
    )
    .with_summary("Shared attribution settings without an instrument payload.")
    .with_examples(attribution_inputs_examples),
    finstack_quant_core::schema_artifact!(
        AttributionOptions,
        "attribution",
        "attribution_options",
        Input,
        "Shared valuation dates, attribution method and options when native markets are supplied separately",
        title = "Finstack Quant Attribution Options"
    )
    .with_summary("Shared settings for attributing a batch against two existing market contexts.")
    .with_examples(attribution_options_examples),
    finstack_quant_core::schema_artifact!(
        AttributionResultEnvelope,
        "attribution",
        "attribution_result",
        Output,
        "Complete result of a P&L attribution run including factor decomposition and metadata",
        title = "Finstack Quant Attribution Result"
    )
    .with_summary("Attributed P&L by effect and grouping, with policy stamps.")
    .with_examples(attribution_result_examples),
    finstack_quant_core::schema_artifact!(
        PnlBucketShare,
        "attribution",
        "pnl_bucket_share",
        Output,
        "One money bucket of a P&L attribution with its share of total P&L",
        title = "Finstack Quant P&L Bucket Share"
    )
    .with_summary("A P&L bucket's field name, amount and share of total.")
    .with_examples(pnl_bucket_share_examples),
    finstack_quant_core::schema_artifact!(
        ReturnContributionSpec,
        "attribution",
        "return_contribution",
        Input,
        "Single-period return contribution: positions with weights or market values, groups, factors and an optional benchmark",
        title = "Finstack Quant Return Contribution Specification"
    )
    .with_summary("One period's position returns to decompose by instrument, group and factor.")
    .with_examples(return_contribution_spec_examples),
    finstack_quant_core::schema_artifact!(
        ReturnContributionResult,
        "attribution",
        "return_contribution_result",
        Output,
        "Return contribution by instrument, group and factor, with the benchmark-relative Brinson split when a benchmark is supplied",
        title = "Finstack Quant Return Contribution Result"
    )
    .with_summary("Contributions to one period's portfolio return.")
    .with_examples(return_contribution_result_examples),
];
