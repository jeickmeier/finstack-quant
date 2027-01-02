//! JSON Schema generation helpers for scenario contracts.
use crate::{
    ApplicationEnvelope, HorizonBreakeven, HorizonControls, HorizonResult, HorizonReturns,
    HorizonSummary, ScenarioOptions, ScenarioSpec, ScenarioValidationReport, TemplateMetadata,
};

/// Canonical title of the published scenario specification schema.
pub const SCENARIO_SCHEMA_TITLE: &str = "Finstack Quant Scenario Specification";
/// Canonical description of the published scenario specification schema.
pub const SCENARIO_SCHEMA_DESCRIPTION: &str = "Scenario specification with typed market, instrument, statement, and time-roll operations, as every host ingests it.";

fn example_shift() -> crate::OperationSpec {
    crate::OperationSpec::CurveParallelBp {
        curve_kind: crate::CurveKind::Discount,
        curve_id: "USD-OIS".into(),
        discount_curve_id: None,
        bp: 50.0,
    }
}

/// The canonical single-operation scenario every scenario example describes:
/// a 50 bp parallel shock to the USD discount curve.
fn example_scenario_spec() -> crate::ScenarioSpec {
    crate::ScenarioSpec {
        id: "usd_rates_stress".into(),
        name: Some("USD +50bp parallel".into()),
        description: Some("Parallel shock to the USD discount curve.".into()),
        operations: vec![example_shift()],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    }
}

/// The scenario specification example.
fn scenario_spec_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(&example_scenario_spec())
}

/// Structural diagnostics for the same valid curve shock as the input example.
fn scenario_validation_report_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(&example_scenario_spec().validation_report())
}

/// The metadata of the built-in 2008 global-financial-crisis template.
fn template_metadata_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let metadata = crate::list_builtin_template_metadata()?
        .into_iter()
        .find(|metadata| metadata.id == "gfc_2008")
        .ok_or_else(|| {
            finstack_quant_core::Error::Internal(
                "built-in template gfc_2008 is missing".to_string(),
            )
        })?;
    finstack_quant_core::schema::example(metadata)
}

/// A real applied snapshot, including its versioned identities.
fn application_envelope_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;
    let market = finstack_quant_core::market_data::context::MarketContext::new().insert(curve)?;
    let result = crate::apply_scenario(
        &example_scenario_spec(),
        market,
        as_of,
        None,
        None,
        None,
        None,
    )?;
    finstack_quant_core::schema::example(result.to_envelope())
}

/// A zero-coupon holder's one-month breakeven through the public executor.
fn horizon_example() -> finstack_quant_core::Result<HorizonBreakeven> {
    use finstack_quant_core::{
        currency::Currency,
        dates::DayCount,
        market_data::{context::MarketContext, term_structures::DiscountCurve},
        math::Compounding,
        money::Money,
    };
    use finstack_quant_valuations::instruments::{Instrument, fixed_income::bond::Bond};
    use std::sync::Arc;
    use time::macros::date;
    let start = date!(2025 - 01 - 15);
    let instrument: Arc<dyn Instrument> = Arc::new(Bond::zero_coupon(
        "USD-ZERO",
        Money::from((100_i64, Currency::USD)),
        start,
        date!(2026 - 01 - 15),
        Compounding::Continuous,
        "USD-OIS",
    )?);
    let market = MarketContext::new().insert(DiscountCurve::flat(
        "USD-OIS",
        start,
        0.04,
        DayCount::Act365F,
    )?)?;
    let hold = ScenarioSpec {
        id: "hold".into(),
        operations: vec![crate::OperationSpec::time_roll_forward(
            "1M",
            true,
            crate::TimeRollMode::CalendarDays,
            crate::TimeRollPolicy {
                fixings: crate::RollFixings::Preserve,
                volatility: crate::RollVolatility::Preserve,
                carry: false,
                hazard_rolls: vec![],
            },
        )],
        ..Default::default()
    };
    let controls = crate::HorizonControls {
        model: Some(finstack_quant_valuations::pricer::ModelKey::Discounting),
        method: finstack_quant_attribution::AttributionMethod::Parallel,
        execution_policy: finstack_quant_attribution::ExecutionPolicy::Parallel,
        full_cross_attribution: false,
        residual_abs: 1.0,
        residual_fraction: 0.001,
        calendar_id: None,
    };
    Ok(crate::horizon_breakeven(
        &instrument,
        &market,
        start,
        &hold,
        &example_shift(),
        controls,
        None,
    )?)
}

fn horizon_controls_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(horizon_example()?.get_result().get_controls())
}

fn horizon_result_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(horizon_example()?.get_result())
}

fn horizon_breakeven_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(&horizon_example()?)
}

fn horizon_summary_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(horizon_example()?.get_result().summary())
}

fn horizon_returns_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    use finstack_quant_core::{currency::Currency, money::Money};
    use time::macros::date;
    finstack_quant_core::schema::example(&crate::normalize_horizon_return(
        Money::from((100_i64, Currency::USD)),
        Money::from((10_i64, Currency::USD)),
        date!(2024 - 01 - 01),
        date!(2025 - 01 - 01),
    )?)
}

fn scenario_options_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(&ScenarioOptions {
        replay_build_id: None,
        statements: Some(crate::StatementConfig::full_snapshot()),
        calendar_id: None,
    })
}

/// The crate's complete schema registry.
///
/// This lives in the library, not the generator binary, so the generator, the
/// contract tests and the bindings all render from one definition. Render an
/// entry with [`finstack_quant_core::schema::SchemaArtifact::generate`];
pub const ARTIFACTS: &[finstack_quant_core::schema::SchemaArtifact] = &[
    finstack_quant_core::schema::SchemaArtifact::new::<ScenarioSpec>(
        "schemas/scenarios/1/scenario.schema.json",
        "https://finstack_quant.dev/schemas/scenarios/1/scenario.schema.json",
        SCENARIO_SCHEMA_TITLE,
        SCENARIO_SCHEMA_DESCRIPTION,
    )
    .with_kind(finstack_quant_core::schema::SchemaKind::Input)
    .with_summary("Ordered shock and roll operations over market, statement and valuation targets.")
    .with_examples(scenario_spec_examples),
    finstack_quant_core::schema_artifact!(
        ScenarioOptions,
        "scenarios",
        "scenario_options",
        Input,
        "Statement evaluation, ordered bindings, check suite, roll calendar and optional replay capture."
    )
    .with_examples(scenario_options_examples),
    finstack_quant_core::schema_artifact!(
        ScenarioValidationReport,
        "scenarios",
        "scenario_validation_report",
        Output,
        "Structural validation diagnostics without scenario application."
    )
    .with_examples(scenario_validation_report_examples),
    finstack_quant_core::schema_artifact!(
        TemplateMetadata,
        "scenarios",
        "template_metadata",
        Output,
        "Descriptive metadata of a built-in scenario template."
    )
    .with_examples(template_metadata_examples),
    finstack_quant_core::schema_artifact!(
        ApplicationEnvelope,
        "scenarios",
        "application_envelope",
        Output,
        "Scenario application result: mutated market, model and instruments with the report."
    )
    .with_examples(application_envelope_examples),
    finstack_quant_core::schema_artifact!(
        HorizonControls,
        "scenarios",
        "horizon_controls",
        Input,
        "Explicit attribution method, scheduling, cross effects and native and fractional residual limits."
    )
    .with_examples(horizon_controls_examples),
    finstack_quant_core::schema_artifact!(
        HorizonResult,
        "scenarios",
        "horizon_result",
        Output,
        "Horizon total return: factor-decomposed P&L with scenario context."
    )
    .with_examples(horizon_result_examples),
    finstack_quant_core::schema_artifact!(
        HorizonReturns,
        "scenarios",
        "horizon_returns",
        Output,
        "Holding and annualized decimal returns on positive opening capital."
    )
    .with_examples(horizon_returns_examples),
    finstack_quant_core::schema_artifact!(
        HorizonSummary,
        "scenarios",
        "horizon_summary",
        Output,
        "Derived total, annualized and per-factor returns of a horizon result."
    )
    .with_examples(horizon_summary_examples),
    finstack_quant_core::schema_artifact!(
        HorizonBreakeven,
        "scenarios",
        "horizon_breakeven",
        Output,
        "Parallel curve move, in basis points, at which a horizon P&L is zero, with the result there."
    )
    .with_examples(horizon_breakeven_examples),
];
