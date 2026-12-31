//! Product-independent credit models and analytics.
//!
//! This module owns structural and reduced-form models, rating migration,
//! scoring, probability-of-default calibration, loss-given-default models,
//! recovery allocation, and liability-management analytics.
//!
//! # Module Organization
//!
//! - [`MertonModel`]: Merton / Black-Cox / CreditGrades structural default models.
//! - [`migration`]: Rating transition matrices and continuous-time simulation.
//! - [`pd`]: Probability-of-default calibration and master scales.
//! - [`lgd`]: Loss-given-default, recovery, and exposure-at-default models.
//! - [`scoring`]: Altman, Ohlson, and Zmijewski credit-scoring models.
//! - [`RatingFactorTable`]: Explicit rating-factor snapshots and WARF inversion.
//! - [`entity_recovery`]: Recoveries on claims against a group of legal entities.
//! - [`liability_management`]: Distressed-exchange and LME analytics.
//! - [`lme_recovery`]: Recoveries before and after a drop-down, uptier or double dip.
//! - [`DynamicRecoverySpec`]: notional-dependent recovery curves for PIK accrual.
//! - [`EndogenousHazardSpec`]: leverage-dependent hazard-rate feedback functions.
//! - [`ToggleExerciseModel`]: threshold, stochastic, and nested-MC PIK toggle rules.
//! - [`market_anchored`]: convert market-quoted fractional credit volatility
//!   into the absolute parameters the callable lattice and the
//!   revolving-credit CIR process consume.

mod dynamic_recovery;
mod endogenous_hazard;
pub mod entity_recovery;
pub(crate) mod input;
pub mod lgd;
pub mod liability_management;
pub mod lme_recovery;
pub mod market_anchored;
mod merton;
pub mod migration;
mod payment_rounding;
pub mod pd;
pub mod pool;
mod rating_factors;
pub(crate) mod registry;
pub mod scoring;
mod tables;
mod toggle_exercise;

pub use dynamic_recovery::{DynamicRecoveryModel, DynamicRecoverySpec};
pub use endogenous_hazard::{EndogenousHazardSpec, LeverageHazardMap};
pub use merton::calibration::CdsProxyFit;
pub use merton::dynamics::{AssetDynamics, MertonBarrierType};
pub use merton::equity::{
    MertonEquityControls, MertonEquityDiagnostics, MertonPdControls, MertonPdDiagnostics,
    MertonPdMeasure,
};
pub use merton::hazard_curve::{MertonHazardTerms, SurvivalBasis};
pub use merton::model::MertonModel;
pub use merton::report::{
    MertonImpliedEquity, MertonReport, MertonReportBasis, MertonReportIssue, MertonReportMeasure,
    MertonReportRequest, MertonReportSource, merton_report,
};
pub use merton::simulation::SimulatedPaths;
pub use rating_factors::{CalibrationSnapshot, RatingFactorRow, RatingFactorTable};
pub use toggle_exercise::{
    CreditState, CreditStateInput, CreditStateVariable, EquityComparison, EquityComparisonParams,
    EquityDecision, StochasticToggle, ThresholdDirection, ThresholdToggle, ToggleExerciseModel,
};
