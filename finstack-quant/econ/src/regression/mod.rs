//! Shared regression design helpers and estimators.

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
