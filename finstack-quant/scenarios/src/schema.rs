//! JSON Schema generation helpers for scenario contracts.
use crate::{
    ApplicationEnvelope, HorizonResult, HorizonSummary, ScenarioSpec, ScenarioValidationReport,
    TemplateMetadata,
};
use finstack_quant_core::schema::{ExternalSchemaDefinition, externalize_schema_definitions};
use finstack_quant_statements::types::FinancialModelSpec;

/// Canonical title of the published scenario envelope schema.
pub const SCENARIO_SCHEMA_TITLE: &str = "Finstack Quant Scenario Specification";
/// Canonical description of the published scenario envelope schema.
pub const SCENARIO_SCHEMA_DESCRIPTION: &str = "Versioned scenario specification with typed market, instrument, statement, and time-roll operations.";

/// The canonical single-operation scenario every scenario example describes:
/// a 50 bp parallel shock to the USD discount curve.
fn example_scenario_spec() -> crate::ScenarioSpec {
    crate::ScenarioSpec {
        id: "usd_rates_stress".into(),
        name: Some("USD +50bp parallel".into()),
        description: Some("Parallel shock to the USD discount curve.".into()),
        operations: vec![crate::OperationSpec::CurveParallelBp {
            curve_kind: crate::CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 50.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    }
}

/// The persistence envelope example: [`example_scenario_spec`] wrapped with
/// its contract marker.
fn scenario_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let value = serde_json::to_value(crate::ScenarioEnvelope::new(example_scenario_spec()))
        .map_err(|error| {
            finstack_quant_core::Error::Internal(format!("serialize scenario example: {error}"))
        })?;
    Ok(vec![value])
}

/// The bare scenario specification example, identical to the envelope's
/// `scenario` payload.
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

fn package_application_envelope(schema: &mut serde_json::Value) -> finstack_quant_core::Result<()> {
    externalize_schema_definitions(
        schema,
        &[ExternalSchemaDefinition::new::<FinancialModelSpec>(
            "FinancialModelSpec",
            "https://finstack_quant.dev/schemas/statements/1/financial_model_spec.schema.json",
        )],
    )
}

/// One applied operation against an otherwise empty market.
///
/// Small on purpose: it shows the report keys a caller reads back without
/// carrying a calibrated market snapshot.
fn application_envelope_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let market = serde_json::to_value(
        finstack_quant_core::market_data::context::MarketContextState::try_from(
            &finstack_quant_core::market_data::context::MarketContext::new(),
        )?,
    )
    .map_err(|error| {
        finstack_quant_core::Error::Internal(format!("serialize example market: {error}"))
    })?;
    finstack_quant_core::schema::example(&crate::ApplicationEnvelope {
        market,
        model: None,
        instruments: None,
        report: crate::ApplicationReport {
            operations_applied: 1,
            user_operations: 1,
            expanded_operations: 1,
            changes: Default::default(),
            applied_shocks: Vec::new(),
            warnings: Vec::new(),
            meta: Some(finstack_quant_core::config::results_meta(
                &finstack_quant_core::config::FinstackConfig::default(),
            )),
            time_roll: None,
        },
    })
}

/// A one-month horizon on a deposit whose whole P&L is carry.
fn horizon_result_example() -> finstack_quant_core::Result<crate::HorizonResult> {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;

    let date = |month, day| {
        finstack_quant_core::dates::Date::from_calendar_date(2024, month, day).map_err(|error| {
            finstack_quant_core::Error::Internal(format!("build example date: {error}"))
        })
    };
    let pnl = Money::from((12_500_i64, Currency::USD));
    let mut attribution = finstack_quant_attribution::PnlAttribution::new(
        pnl,
        "DEP_3M",
        date(time::Month::January, 1)?,
        date(time::Month::February, 1)?,
        Default::default(),
    );
    attribution.carry = pnl;
    attribution.residual = Money::from((0_i64, Currency::USD));
    Ok(crate::HorizonResult {
        attribution,
        initial_value: Money::from((1_000_000_i64, Currency::USD)),
        terminal_value: Money::from((1_012_500_i64, Currency::USD)),
        horizon_days: Some(31),
        scenario_report: crate::ApplicationReport {
            operations_applied: 1,
            user_operations: 1,
            expanded_operations: 1,
            changes: Default::default(),
            applied_shocks: Vec::new(),
            warnings: Vec::new(),
            meta: None,
            time_roll: None,
        },
    })
}

fn horizon_result_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(&horizon_result_example()?)
}

/// The return summary of [`horizon_result_example`].
fn horizon_summary_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    finstack_quant_core::schema::example(&horizon_result_example()?.summary())
}

/// The crate's complete schema registry.
///
/// This lives in the library, not the generator binary, so the generator, the
/// contract tests and the bindings all render from one definition. Render an
/// entry with [`finstack_quant_core::schema::SchemaArtifact::generate`];
pub const ARTIFACTS: &[finstack_quant_core::schema::SchemaArtifact] = &[
    finstack_quant_core::schema::SchemaArtifact::new::<crate::ScenarioEnvelope>(
        "schemas/scenarios/1/scenario.schema.json",
        "https://finstack_quant.dev/schemas/scenarios/1/scenario.schema.json",
        SCENARIO_SCHEMA_TITLE,
        SCENARIO_SCHEMA_DESCRIPTION,
    )
    .with_kind(finstack_quant_core::schema::SchemaKind::Input)
    .with_summary("Ordered shock and roll operations over market, statement and valuation targets.")
    .with_examples(scenario_examples),
    finstack_quant_core::schema_artifact!(
        ScenarioSpec,
        "scenarios",
        "scenario_spec",
        Input,
        "Bare scenario specification: the ordered operations the scenario engine applies."
    )
    .with_examples(scenario_spec_examples),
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
    .with_examples(application_envelope_examples)
    .with_packager(package_application_envelope),
    finstack_quant_core::schema_artifact!(
        HorizonResult,
        "scenarios",
        "horizon_result",
        Output,
        "Horizon total return: factor-decomposed P&L with scenario context."
    )
    .with_examples(horizon_result_examples),
    finstack_quant_core::schema_artifact!(
        HorizonSummary,
        "scenarios",
        "horizon_summary",
        Output,
        "Derived total, annualized and per-factor returns of a horizon result."
    )
    .with_examples(horizon_summary_examples),
];
