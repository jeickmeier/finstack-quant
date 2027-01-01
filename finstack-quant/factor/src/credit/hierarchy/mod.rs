//! Credit factor hierarchy artifact types (serde-first data model).
//!
//! This module defines the canonical calibration artifact for the credit
//! factor hierarchy. The central type is
//! [`CreditFactorModel`], a
//! fully self-contained JSON artifact produced by offline calibration and
//! consumed at runtime by attribution, risk, and vol-forecast pipelines.
//!
//! # Schema version
//!
//! [`CreditFactorModelSchema::CURRENT`](crate::credit::hierarchy::CreditFactorModelSchema::CURRENT)
//! is the exact
//! `"finstack_quant.credit_factor_model/1"` marker stored in the model's
//! `schema` field. Consumers must check this field before trusting any other
//! field.
//!
//! # Usage
//!
//! ```rust
//! use finstack_quant_factor::credit::hierarchy::{
//!     CreditFactorModel, CreditFactorModelSchema,
//! };
//!
//! // Restore and validate the six-issuer example from the factor crate.
//! let json = include_str!(concat!(
//!     env!("CARGO_MANIFEST_DIR"),
//!     "/tests/data/canonical/credit_factor_model.json"
//! ));
//!
//! let model = CreditFactorModel::from_json(json).expect("valid artifact");
//! assert_eq!(model.schema, CreditFactorModelSchema::CURRENT);
//! assert_eq!(model.issuer_ids().len(), 6);
//! ```
//!
//! # Design notes
//!
//! - Stable artifact structs use `#[serde(deny_unknown_fields)]` to catch schema
//!   drift early. `CreditCalibrationDiagnostics` is the explicitly open extension
//!   object for additive diagnostic fields.
//! - All keyed maps use `BTreeMap` for deterministic serialization order.

mod correlation;
mod model;
mod spec;

#[cfg(test)]
mod tests;

pub use correlation::FactorCorrelationMatrix;
pub use model::{
    CovarianceCalibrationDiagnostics, CreditCalibrationDiagnostics, CreditFactorModel,
    CreditFactorModelSchema, CreditModelData, CreditModelSource, DateRange, FactorHistories,
    FoldUpRecord, GenericFactorSpec, LevelAnchor, LevelsAtAnchor, VolModel, VolState,
};
pub use spec::{
    AdderVolSource, BetaSource, CreditHierarchySpec, FitQuality, HierarchyDimension,
    IssuerBetaMode, IssuerBetaOverride, IssuerBetaPolicy, IssuerBetaRow, IssuerBetas, IssuerProxy,
    IssuerTags, LoadingDecision, ResidualUnavailable, dimension_key,
};

pub use spec::valid_segment;
