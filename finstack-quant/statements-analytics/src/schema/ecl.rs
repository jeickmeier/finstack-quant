//! Schema examples for IFRS 9, CECL and credit-impaired ECL contracts.

use super::fixtures::{date, first, usd};
use crate::analysis::{
    CeclConfig, EclConfig, EclScenario, Exposure, ImpairedEclScenario, ImpairedExposure,
    QualitativeFlags, RecoveryEvidence, Stage, StagingConfig, WeightedEclResult, classify_stage,
    compute_cecl, compute_ecl_weighted, compute_impaired_ecl, compute_impaired_ecl_weighted,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::schema::example;
use finstack_quant_core::wire::DecimalWire;
use rust_decimal::Decimal;
use serde_json::Value;

// --- Performing exposures ------------------------------------------------

/// A two-year 1m BBB term loan at a 5% effective rate and 45% LGD.
fn exposure() -> Exposure {
    Exposure {
        id: "loan-001".to_string(),
        currency: finstack_quant_core::currency::Currency::USD,
        segments: vec!["corporate".to_string()],
        ead: 1_000_000.0,
        eir: 0.05,
        remaining_maturity_years: 2.0,
        lgd: 0.45,
        days_past_due: 0,
        current_rating: Some("BBB".to_string()),
        origination_rating: Some("BBB".to_string()),
        qualitative_flags: QualitativeFlags::default(),
        consecutive_performing_periods: 0,
        previous_stage: None,
        ead_schedule: None,
        undrawn: 0.0,
        ccf: 0.75,
    }
}

/// A 60% base and 40% downside cumulative-PD scenario pair.
fn scenarios() -> Vec<EclScenario> {
    vec![
        EclScenario {
            id: "base".to_string(),
            weight: DecimalWire(Decimal::new(6, 1)),
            pd_schedule: Some(vec![(0.0, 0.0), (1.0, 0.02), (2.0, 0.04)]),
            lgd_override: None,
        },
        EclScenario {
            id: "downside".to_string(),
            weight: DecimalWire(Decimal::new(4, 1)),
            pd_schedule: Some(vec![(0.0, 0.0), (1.0, 0.04), (2.0, 0.08)]),
            lgd_override: Some(0.55),
        },
    ]
}

fn weighted_ecl() -> Result<WeightedEclResult> {
    compute_ecl_weighted(
        &exposure(),
        Stage::Stage2,
        &scenarios(),
        &EclConfig::default(),
    )
}

/// A two-year BBB term loan at a 5% effective rate and 45% LGD.
pub(super) fn exposure_examples() -> Result<Vec<Value>> {
    example(&exposure())
}

/// The default quarterly-bucket IFRS 9 configuration.
pub(super) fn ecl_config_examples() -> Result<Vec<Value>> {
    let config = EclConfig::default();
    config.validate()?;
    example(&config)
}

/// The default CECL configuration.
pub(super) fn cecl_config_examples() -> Result<Vec<Value>> {
    let config = CeclConfig::default();
    config.validate()?;
    example(&config)
}

/// The default IFRS 9 staging thresholds.
pub(super) fn staging_config_examples() -> Result<Vec<Value>> {
    example(&StagingConfig::default())
}

/// The downside scenario: a steeper PD curve with a 55% LGD override.
pub(super) fn ecl_scenario_examples() -> Result<Vec<Value>> {
    let downside = scenarios()
        .pop()
        .ok_or_else(|| finstack_quant_core::Error::Internal("no ECL scenario example".into()))?;
    example(&downside)
}

/// Lifetime (Stage 2) ECL weighted across the base and downside scenarios.
pub(super) fn weighted_ecl_result_examples() -> Result<Vec<Value>> {
    example(&weighted_ecl()?)
}

/// The base scenario's weighted contribution.
pub(super) fn ecl_scenario_outcome_examples() -> Result<Vec<Value>> {
    first(&weighted_ecl()?.scenario_breakdown, "ECL scenario outcome")
}

/// The loan's lifetime CECL allowance across both scenarios.
pub(super) fn cecl_result_examples() -> Result<Vec<Value>> {
    example(&compute_cecl(
        &exposure(),
        &scenarios(),
        &CeclConfig::default(),
    )?)
}

/// A PD rise from 1% to 20% since origination moves the loan to Stage 2.
pub(super) fn stage_result_examples() -> Result<Vec<Value>> {
    example(&classify_stage(
        &exposure(),
        0.20,
        0.01,
        &StagingConfig::default(),
    )?)
}

// --- Credit-impaired exposures -------------------------------------------

/// A 100 USD defaulted loan carried at a 10% original effective rate.
fn impaired_exposure() -> Result<ImpairedExposure> {
    Ok(ImpairedExposure {
        exposure_id: "loan-impaired".to_owned(),
        carrying_amount_source: "approved-ledger".to_owned(),
        carrying_amount: usd(100.0)?,
        reporting_date: date(2025, 1, 1)?,
        effective_interest_rate: DecimalWire(Decimal::new(10, 2)),
        recovery_day_count: DayCount::Act365F,
    })
}

/// An 88 USD workout recovery expected one year after the report date.
fn recovery() -> Result<RecoveryEvidence> {
    Ok(RecoveryEvidence {
        source_id: "approved-workout".to_owned(),
        amount: usd(88.0)?,
        date: date(2026, 1, 1)?,
    })
}

/// A 70% workout and a 30% liquidation recovery scenario.
fn impaired_scenarios() -> Result<Vec<ImpairedEclScenario>> {
    Ok(vec![
        ImpairedEclScenario {
            id: "workout".into(),
            weight: DecimalWire(Decimal::new(7, 1)),
            recovery: Some(recovery()?),
        },
        ImpairedEclScenario {
            id: "liquidation".into(),
            weight: DecimalWire(Decimal::new(3, 1)),
            recovery: Some(RecoveryEvidence {
                source_id: "liquidation-appraisal".to_owned(),
                amount: usd(40.0)?,
                date: date(2026, 7, 1)?,
            }),
        },
    ])
}

/// A 100 USD defaulted loan carried at a 10% original effective rate.
pub(super) fn impaired_exposure_examples() -> Result<Vec<Value>> {
    example(&impaired_exposure()?)
}

/// An 88 USD workout recovery expected one year after the report date.
pub(super) fn recovery_evidence_examples() -> Result<Vec<Value>> {
    example(&recovery()?)
}

/// The 88 USD recovery discounted one year at 10% leaves a 20 USD allowance.
pub(super) fn impaired_ecl_result_examples() -> Result<Vec<Value>> {
    example(&compute_impaired_ecl(&impaired_exposure()?, &recovery()?)?)
}

/// The 70% workout scenario and its dated recovery.
pub(super) fn impaired_ecl_scenario_examples() -> Result<Vec<Value>> {
    first(&impaired_scenarios()?, "impaired ECL scenario")
}

/// The allowance weighted across the workout and liquidation scenarios.
pub(super) fn weighted_impaired_ecl_result_examples() -> Result<Vec<Value>> {
    example(&compute_impaired_ecl_weighted(
        &impaired_exposure()?,
        &impaired_scenarios()?,
    )?)
}
