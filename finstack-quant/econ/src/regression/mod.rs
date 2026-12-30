//! Shared regression design helpers and estimators.
//!
//! The estimators share an ordered predictor design and a leading constant convention.
//! Linear fits carry the covariance used by subsequent tests and predictions. Robust and
//! quantile fits instead share a pairs bootstrap with one sample across terms.

pub(crate) mod bootstrap;
pub(crate) mod covariance;
mod design;
pub(crate) mod inference;
pub(crate) mod linear;
pub(crate) mod logit;
mod overlap;
pub(crate) mod quantile;
pub(crate) mod report;
pub(crate) mod robust;
pub(crate) mod wild;

pub(crate) use design::{design, fitted, predict};
pub(crate) use overlap::require_score_overlap;
