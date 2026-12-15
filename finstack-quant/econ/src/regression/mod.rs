//! Shared regression design helpers and estimators.

pub(crate) mod bootstrap;
pub(crate) mod covariance;
mod design;
pub(crate) mod inference;
pub(crate) mod linear;
pub(crate) mod logit;
pub(crate) mod quantile;
pub(crate) mod report;
pub(crate) mod robust;

pub(crate) use design::{design, fitted, predict};
