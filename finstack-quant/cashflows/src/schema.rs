//! JSON Schema registry and validation resources owned by the cashflows crate.

use crate::accrual::AccrualConfig;
use crate::aggregation::PeriodAggregation;
use crate::builder::{
    AmortizationSpec, CashFlowSchedule, DefaultModelSpec, FeeSpec, FixedCouponSpec,
    FloatingCouponSpec, PrepaymentModelSpec, RecoveryModelSpec, ScheduleParams, StepUpCouponSpec,
};
use crate::json::CashflowScheduleBuildSpec;
use crate::sculpting::{
    CfadsAlignment, SculptedDebtResult, SculptingConstraints, SculptingRequest, TargetDscrSpec,
    sculpt_debt,
};
use crate::traits::ScheduleBuildOpts;
#[cfg(feature = "jsonschema-validate")]
use finstack_quant_core::Error;
use finstack_quant_core::Result;
use finstack_quant_core::{dates::Date, money::Money};
use serde_json::Value;

/// Typed cashflow definitions eligible for assertion-checked externalization.
pub const CASHFLOW_SCHEMA_DEFINITIONS: &[finstack_quant_core::schema::ExternalSchemaDefinition] = &[
    finstack_quant_core::schema::ExternalSchemaDefinition::new::<crate::builder::DefaultModelSpec>(
        "DefaultModelSpec",
        "https://finstack_quant.dev/schemas/cashflow/1/default_model_spec.schema.json",
    ),
    finstack_quant_core::schema::ExternalSchemaDefinition::new::<crate::builder::FeeSpec>(
        "FeeSpec",
        "https://finstack_quant.dev/schemas/cashflow/1/fee_specs.schema.json",
    ),
    finstack_quant_core::schema::ExternalSchemaDefinition::new::<crate::builder::FixedCouponSpec>(
        "FixedCouponSpec",
        "https://finstack_quant.dev/schemas/cashflow/1/coupon_specs.schema.json",
    ),
    finstack_quant_core::schema::ExternalSchemaDefinition::new::<crate::builder::PrepaymentModelSpec>(
        "PrepaymentModelSpec",
        "https://finstack_quant.dev/schemas/cashflow/1/prepayment_model_spec.schema.json",
    ),
    finstack_quant_core::schema::ExternalSchemaDefinition::new::<crate::builder::RecoveryModelSpec>(
        "RecoveryModelSpec",
        "https://finstack_quant.dev/schemas/cashflow/1/recovery_model_spec.schema.json",
    ),
    finstack_quant_core::schema::ExternalSchemaDefinition::new::<crate::builder::ScheduleParams>(
        "ScheduleParams",
        "https://finstack_quant.dev/schemas/cashflow/1/schedule_params.schema.json",
    ),
];

/// Package a derived cashflow schema using canonical shared definitions.
///
/// This pass changes only reference placement: shared definitions are
/// replaced by their equivalent published `$id`, then newly unreachable local
/// definitions are removed.
///
/// # Arguments
///
/// * `schema` - Complete schema generated from a cashflow serde type.
fn package_cashflow_schema(schema: &mut Value) -> Result<()> {
    finstack_quant_core::schema::externalize_schema_definitions(
        schema,
        finstack_quant_core::schema::COMMON_SCHEMA_DEFINITIONS,
    )
}

/// Render every registered schema once per process.
///
/// The published files under `schemas/cashflow/1/` are exactly these renders
/// (the schema gen-check enforces it), so validation reads the registry
/// rather than a second, hand-kept list of embedded files. Errors are cached
/// as `String` because `finstack_quant_core::Error` is not `Clone`.
#[cfg(feature = "jsonschema-validate")]
fn parsed_schemas() -> &'static std::result::Result<Vec<(String, jsonschema::Resource)>, String> {
    static CACHE: std::sync::OnceLock<
        std::result::Result<Vec<(String, jsonschema::Resource)>, String>,
    > = std::sync::OnceLock::new();

    CACHE.get_or_init(|| {
        ARTIFACTS
            .iter()
            .map(|artifact| {
                let schema = artifact
                    .generate()
                    .map_err(|err| format!("render cashflow schema {}: {err}", artifact.id))?;
                let resource = jsonschema::Resource::from_contents(schema).map_err(|err| {
                    format!("invalid cashflow schema resource {}: {err}", artifact.id)
                })?;
                Ok((artifact.id.to_string(), resource))
            })
            .collect()
    })
}

/// Return the embedded cashflow schemas as JSON-Schema resolver resources.
///
/// # Errors
///
/// Returns a validation error if a checked-in schema is malformed.
#[cfg(feature = "jsonschema-validate")]
pub fn resources() -> Result<Vec<(String, jsonschema::Resource)>> {
    match parsed_schemas() {
        Ok(entries) => Ok(entries.clone()),
        Err(err) => Err(Error::Validation(err.clone())),
    }
}

/// Canonical `FixedCouponSpec`: a 4.25% semi-annual coupon.
fn coupon_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(&example_fixed_coupon()?, "fixed coupon spec")
}

/// The coupon shared by the coupon and build-spec examples.
fn example_fixed_coupon() -> finstack_quant_core::Result<crate::builder::FixedCouponSpec> {
    Ok(crate::builder::FixedCouponSpec {
        coupon_type: Default::default(),
        rate: "0.0425".parse().map_err(|error| {
            finstack_quant_core::Error::Internal(format!("parse example coupon rate: {error}"))
        })?,
        schedule: example_schedule()?,
    })
}

/// Canonical `PrepaymentModelSpec`: a flat 6% annual CPR.
fn prepayment_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(
        &crate::builder::PrepaymentModelSpec::Constant { cpr: 0.06 },
        "prepayment model spec",
    )
}

/// Canonical `FeeSpec` payloads, one per shape.
fn fee_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let date = finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 15)
        .map_err(|error| {
            finstack_quant_core::Error::Internal(format!("build example fee date: {error}"))
        })?;
    let fixed = crate::builder::FeeSpec::Fixed {
        date,
        amount: finstack_quant_core::money::Money::from((
            25000_i64,
            finstack_quant_core::currency::Currency::USD,
        )),
    };
    serialize_example(&fixed, "fee spec")
}

/// Canonical `ScheduleParams`: a semi-annual USD bond schedule.
fn schedule_params_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(&example_schedule()?, "schedule params")
}

/// The schedule shared by the schedule and coupon examples.
fn example_schedule() -> finstack_quant_core::Result<crate::builder::ScheduleParams> {
    Ok(crate::builder::ScheduleParams {
        frequency: finstack_quant_core::dates::Tenor::parse("6M").map_err(|error| {
            finstack_quant_core::Error::Internal(format!("parse example frequency: {error}"))
        })?,
        day_count: finstack_quant_core::dates::DayCount::ActActIsma,
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
        calendar_id: "sifma".into(),
        stub: Default::default(),
        end_of_month: false,
        payment_lag_days: 0,
        adjust_accrual_dates: false,
        roll_rule: Default::default(),
    })
}

/// Canonical `RecoveryModelSpec`: 40% recovery, three-month lag.
fn recovery_model_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(
        &crate::builder::RecoveryModelSpec {
            rate: 0.40,
            recovery_lag: 3,
            severity_vector: None,
        },
        "recovery model spec",
    )
}

/// Canonical `AmortizationSpec`: the bullet default.
fn amortization_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(
        &crate::builder::AmortizationSpec::default(),
        "amortization spec",
    )
}

/// Canonical `DefaultModelSpec`: a flat 2% annual CDR.
fn default_model_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(
        &crate::builder::DefaultModelSpec::Constant { cdr: 0.02 },
        "default model spec",
    )
}

/// Canonical `AccrualConfig`: linear cash-coupon quotation with no ex-coupon rule.
fn accrual_config_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(&crate::accrual::AccrualConfig::default(), "accrual config")
}

/// A one-year, USD 1mm, 4.25% semi-annual bullet bond.
fn example_build_spec() -> finstack_quant_core::Result<crate::json::CashflowScheduleBuildSpec> {
    let date = |year, month, day| {
        finstack_quant_core::dates::Date::from_calendar_date(year, month, day).map_err(|error| {
            finstack_quant_core::Error::Internal(format!("build example schedule date: {error}"))
        })
    };
    Ok(crate::json::CashflowScheduleBuildSpec {
        notional: crate::builder::Notional {
            initial: finstack_quant_core::money::Money::from((
                1_000_000_i64,
                finstack_quant_core::currency::Currency::USD,
            )),
            amort: Default::default(),
        },
        issue_date: date(2025, time::Month::January, 15)?,
        maturity: date(2026, time::Month::January, 15)?,
        coupon_program: vec![crate::json::CouponLegSpec::Fixed {
            spec: example_fixed_coupon()?,
        }],
        payment_program: Vec::new(),
        fees: Vec::new(),
        principal_events: Vec::new(),
        principal_exchange: Default::default(),
        prepayment_application_order: Default::default(),
        as_of: None,
    })
}

/// Canonical `CashflowScheduleBuildSpec`: the inputs of [`cashflow_schedule_examples`].
fn build_spec_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(&example_build_spec()?, "cashflow schedule build spec")
}

/// Canonical `SculptingRequest`: 2-year semi-annual fixed-rate 1.30x DSCR loan.
fn example_sculpting_request() -> finstack_quant_core::Result<SculptingRequest> {
    let date = |year, month, day| {
        Date::from_calendar_date(year, month, day).map_err(|error| {
            finstack_quant_core::Error::Internal(format!("build sculpting example date: {error}"))
        })
    };
    let usd = finstack_quant_core::currency::Currency::USD;
    Ok(SculptingRequest {
        issue_date: date(2025, time::Month::January, 15)?,
        maturity: date(2026, time::Month::January, 15)?,
        currency: usd,
        cfads: vec![
            (
                date(2025, time::Month::July, 15)?,
                Money::from((650_000_i64, usd)),
            ),
            (
                date(2026, time::Month::January, 15)?,
                Money::from((650_000_i64, usd)),
            ),
        ],
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: crate::builder::RateSpec::Fixed { rate: 0.06 },
        schedule: example_schedule()?,
        periodic_fee_bp: rust_decimal::Decimal::ZERO,
        constraints: SculptingConstraints::default(),
        as_of: None,
    })
}

fn sculpting_request_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(&example_sculpting_request()?, "sculpting request")
}

fn sculpted_debt_result_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let result = sculpt_debt(&example_sculpting_request()?, None)?;
    serialize_example(&result, "sculpted debt result")
}

/// Canonical `CashFlowSchedule`: the schedule built from [`example_build_spec`].
fn cashflow_schedule_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(
        &example_build_spec()?.build(None, None)?,
        "cashflow schedule",
    )
}

/// Canonical `PeriodAggregation`: [`example_build_spec`]'s flows by calendar quarter.
fn period_aggregation_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let schedule = example_build_spec()?.build(None, None)?;
    let flows: Vec<(Date, Money)> = schedule
        .flows
        .iter()
        .map(|flow| (flow.get_date(), flow.get_amount()))
        .collect();
    let plan = finstack_quant_core::dates::build_periods("2025Q1..2026Q1", None)?;
    serialize_example(
        &crate::aggregation::aggregate_by_period(&flows, plan.get_periods())?,
        "period aggregation",
    )
}

/// Canonical `ScheduleBuildOpts`: a notional hint over default metadata.
fn schedule_build_opts_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    serialize_example(
        &crate::traits::ScheduleBuildOpts {
            notional_hint: Some(finstack_quant_core::money::Money::from((
                1_000_000_i64,
                finstack_quant_core::currency::Currency::USD,
            ))),
            meta: Default::default(),
        },
        "schedule build opts",
    )
}

/// Canonical `FloatingCouponSpec`: quarterly SOFR plus 150 bp.
fn floating_coupon_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let spec: crate::builder::FloatingCouponSpec = serde_json::from_value(serde_json::json!({
        "rate_spec": {
            "index_id": "USD-SOFR-3M", "forward_curve_id": "USD-SOFR-3M",
            "spread_bp": "150",
            "reset_frequency": {"count": 3, "unit": "months"}
        },
        "frequency": {"count": 3, "unit": "months"},
        "day_count": "act_360",
        "business_day_convention": "modified_following",
        "calendar_id": "nyse",
        "stub": "none",
        "end_of_month": false,
        "payment_lag_days": 0
    }))
    .map_err(|error| {
        finstack_quant_core::Error::Internal(format!("parse example floating coupon: {error}"))
    })?;
    serialize_example(&spec, "floating coupon spec")
}

/// Canonical `StepUpCouponSpec`: 4.25% stepping to 5.25% after one year.
fn step_up_coupon_examples() -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let parse = |rate: &str| {
        rate.parse().map_err(|error| {
            finstack_quant_core::Error::Internal(format!("parse example coupon rate: {error}"))
        })
    };
    let step_date =
        finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::January, 15)
            .map_err(|error| {
                finstack_quant_core::Error::Internal(format!("build example step date: {error}"))
            })?;
    let spec = crate::builder::StepUpCouponSpec {
        coupon_type: Default::default(),
        initial_rate: parse("0.0425")?,
        step_schedule: vec![(step_date, parse("0.0525")?)],
        schedule: example_schedule()?,
    };
    serialize_example(&spec, "step-up coupon spec")
}

/// Serialize one spec as a single-element example list.
fn serialize_example<T: serde::Serialize>(
    value: &T,
    label: &str,
) -> finstack_quant_core::Result<Vec<serde_json::Value>> {
    let value = serde_json::to_value(value).map_err(|error| {
        finstack_quant_core::Error::Internal(format!("serialize example {label}: {error}"))
    })?;
    Ok(vec![value])
}

/// The crate's complete schema registry, sorted by artifact path.
///
/// This lives in the library, not the generator binary, so the generator, the
/// contract tests and the bindings all render from one definition. Render an
/// entry with [`finstack_quant_core::schema::SchemaArtifact::generate`].
pub const ARTIFACTS: &[finstack_quant_core::schema::SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        AccrualConfig,
        "cashflow",
        "accrual_config",
        Input,
        "Schedule-driven accrued-interest configuration."
    )
    .with_packager(package_cashflow_schema)
    .with_summary(
        "Optional ex-coupon rule and coupon frequency for linear quotation of the original cash coupon.",
    )
    .with_examples(accrual_config_examples),
    finstack_quant_core::schema_artifact!(
        AmortizationSpec,
        "cashflow",
        "amortization_spec",
        Component,
        "Cashflow amortization specification."
    )
    .with_packager(package_cashflow_schema)
    .with_summary("How principal is repaid over the schedule.")
    .with_examples(amortization_examples),
    finstack_quant_core::schema_artifact!(
        CashFlowSchedule,
        "cashflow",
        "cashflow_schedule",
        Output,
        "Canonical cashflow schedule."
    )
    .with_packager(package_cashflow_schema)
    .with_summary(
        "Ordered classified cashflows with their notional, day count and schedule metadata.",
    )
    .with_examples(cashflow_schedule_examples),
    finstack_quant_core::schema_artifact!(
        CashflowScheduleBuildSpec,
        "cashflow",
        "cashflow_schedule_build_spec",
        Input,
        "Cashflow schedule build specification."
    )
    .with_packager(package_cashflow_schema)
    .with_summary(
        "Notional, dates, coupon program, fees and principal events that build a schedule.",
    )
    .with_examples(build_spec_examples),
    finstack_quant_core::schema_artifact!(
        FixedCouponSpec,
        "cashflow",
        "coupon_specs",
        Component,
        "Fixed coupon specification."
    )
    .with_packager(package_cashflow_schema)
    .with_summary("Coupon rate, frequency, day count and stub handling for one leg.")
    .with_examples(coupon_examples),
    finstack_quant_core::schema_artifact!(
        DefaultModelSpec,
        "cashflow",
        "default_model_spec",
        Component,
        "Cashflow default-model specification."
    )
    .with_packager(package_cashflow_schema)
    .with_summary("CDR curve, cumulative-loss or timing assumption driving defaults.")
    .with_examples(default_model_examples),
    finstack_quant_core::schema_artifact!(
        FeeSpec,
        "cashflow",
        "fee_specs",
        Component,
        "Cashflow fee specification."
    )
    .with_packager(package_cashflow_schema)
    .with_summary("Recurring or one-off fees attached to a schedule.")
    .with_examples(fee_examples),
    finstack_quant_core::schema_artifact!(
        FloatingCouponSpec,
        "cashflow",
        "floating_coupon_spec",
        Component,
        "Floating coupon specification."
    )
    .with_packager(package_cashflow_schema)
    .with_summary("Index, spread, caps and floors, reset rules and schedule for one floating leg.")
    .with_examples(floating_coupon_examples),
    finstack_quant_core::schema_artifact!(
        PeriodAggregation,
        "cashflow",
        "period_aggregation",
        Output,
        "Currency-preserving cashflow totals by reporting period."
    )
    .with_packager(package_cashflow_schema)
    .with_summary("Per-period, per-currency cashflow totals keyed by period code.")
    .with_examples(period_aggregation_examples),
    finstack_quant_core::schema_artifact!(
        PrepaymentModelSpec,
        "cashflow",
        "prepayment_model_spec",
        Component,
        "Cashflow prepayment-model specification."
    )
    .with_packager(package_cashflow_schema)
    .with_summary("CPR, PSA or custom vector driving voluntary prepayments.")
    .with_examples(prepayment_examples),
    finstack_quant_core::schema_artifact!(
        RecoveryModelSpec,
        "cashflow",
        "recovery_model_spec",
        Component,
        "Cashflow recovery-model specification."
    )
    .with_packager(package_cashflow_schema)
    .with_summary("Recovery rate and lag applied to defaulted balances.")
    .with_examples(recovery_model_examples),
    finstack_quant_core::schema_artifact!(
        ScheduleBuildOpts,
        "cashflow",
        "schedule_build_opts",
        Input,
        "Schedule-level inputs for building a schedule from existing flows."
    )
    .with_packager(package_cashflow_schema)
    .with_summary(
        "Notional hint and metadata stamped on a schedule built from dated or classified flows.",
    )
    .with_examples(schedule_build_opts_examples),
    finstack_quant_core::schema_artifact!(
        ScheduleParams,
        "cashflow",
        "schedule_params",
        Component,
        "Cashflow schedule construction parameters."
    )
    .with_packager(package_cashflow_schema)
    .with_summary("Frequency, day count, calendar, roll rules and stub for a payment schedule.")
    .with_examples(schedule_params_examples),
    finstack_quant_core::schema_artifact!(
        SculptedDebtResult,
        "cashflow",
        "sculpted_debt_result",
        Output,
        "DSCR-sculpted debt sizing result, amortization schedule, and coverage diagnostics."
    )
    .with_packager(package_cashflow_schema)
    .with_summary(
        "Sized principal, binding constraint, CustomPrincipal amortization, materialized CashFlowSchedule, and per-period DSCR diagnostics.",
    )
    .with_examples(sculpted_debt_result_examples),
    finstack_quant_core::schema_artifact!(
        SculptingRequest,
        "cashflow",
        "sculpting_request",
        Input,
        "DSCR / target-coverage debt sculpting request."
    )
    .with_packager(package_cashflow_schema)
    .with_summary(
        "CFADS forecast, target DSCR profile, coupon/schedule terms, and sizing constraints for debt sculpting.",
    )
    .with_examples(sculpting_request_examples),
    finstack_quant_core::schema_artifact!(
        StepUpCouponSpec,
        "cashflow",
        "step_up_coupon_spec",
        Component,
        "Step-up fixed coupon specification."
    )
    .with_packager(package_cashflow_schema)
    .with_summary("Initial coupon rate, dated rate steps and schedule for one step-up leg.")
    .with_examples(step_up_coupon_examples),
];
