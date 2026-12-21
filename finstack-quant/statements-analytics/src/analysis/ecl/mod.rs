//! Expected Credit Loss (ECL) framework for IFRS 9 and CECL.
//!
//! This module implements the complete ECL computation pipeline:
//!
//! - **Stage classification** ([`crate::analysis::ecl::staging`]) -- IFRS 9 three-stage impairment model
//!   with quantitative (PD delta, DPD backstops) and qualitative triggers
//! - **ECL calculation** ([`crate::analysis::ecl::engine`]) -- time-bucketed PD x LGD x EAD x DF
//!   integration with probability-weighted macro scenarios
//! - **CECL variant** ([`crate::analysis::ecl::cecl`]) -- US GAAP ASC 326 lifetime ECL with
//!   reasonable-and-supportable forecast and historical reversion
//!
//! # Quick Start
//!
//! ```
//! use finstack_quant_statements_analytics::analysis::{
//!     EclConfig, EclScenario, Exposure, QualitativeFlags, Stage, StagingConfig, classify_stage,
//!     compute_ecl_weighted,
//! };
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let exposure = Exposure {
//!     id: "loan-1".to_string(),
//!     currency: finstack_quant_core::currency::Currency::USD,
//!     segments: vec!["corporate".to_string()],
//!     ead: 1_000_000.0,
//!     eir: 0.06,
//!     remaining_maturity_years: 3.0,
//!     lgd: 0.45,
//!     days_past_due: 0,
//!     current_rating: Some("BBB".to_string()),
//!     origination_rating: Some("BBB".to_string()),
//!     qualitative_flags: QualitativeFlags::default(),
//!     consecutive_performing_periods: 0,
//!     previous_stage: None,
//!     ead_schedule: None,
//!     undrawn: 0.0,
//!     ccf: 0.75,
//! };
//!
//! // Lifetime PDs over the remaining term at reporting and at origination.
//! let staging = classify_stage(&exposure, 0.06, 0.06, &StagingConfig::default())?;
//! let scenario = EclScenario {
//!     id: "base".into(),
//!     weight: finstack_quant_core::wire::DecimalWire("1.0".parse()?),
//!     pd_schedule: Some(vec![(0.0, 0.0), (1.0, 0.02), (5.0, 0.10)]),
//!     lgd_override: None,
//! };
//! let ecl = compute_ecl_weighted(&exposure, staging.stage, &[scenario], &EclConfig::default())?;
//!
//! assert_eq!(staging.stage, Stage::Stage1);
//! // The total is absent if a positive-weight scenario could not be measured.
//! // Four equal quarterly loss amounts of 2,250 at 6% midpoint discount.
//! assert!((ecl.ecl.unwrap() - 8742.732176751277).abs() < 1e-8);
//! # Ok(())
//! # }
//! ```
//!
//! # References
//!
//! - IFRS 9 Financial Instruments, Section 5.5 -- Impairment `docs/REFERENCES.md#ifrs-9-impairment`
//! - ASC 326-20 -- Financial Instruments: Credit Losses `docs/REFERENCES.md#asc-326-cecl`
//! - Basel Committee on Banking Supervision (2015), "Guidance on credit risk
//!   and accounting for expected credit losses" `docs/REFERENCES.md#bcbs-2015-ecl-guidance`

pub(crate) mod cecl;
pub(crate) mod engine;
mod generated_defaults;
pub(crate) mod policy;
pub(crate) mod recovery;
pub(crate) mod request;
pub(crate) mod staging;
pub(crate) mod types;

pub(crate) use cecl::{CeclConfig, CeclMethodology, ReversionMethod};
pub(crate) use engine::{EclConfig, LgdType, MacroScenario};
pub(crate) use staging::StagingConfig;
