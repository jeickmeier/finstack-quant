//! Stochastic recovery models for credit portfolio pricing.
//!
//! This module provides recovery-rate models used alongside latent-factor
//! default models. Recovery is expressed in decimals, so `0.40` means a 40%
//! recovery rate and `0.60` LGD.
//!
//! The caller selects a constant rate or logistic-normal recovery.
//! For independent standard normals z and e, the recovery log odds equal
//! `logit(center) + logit_scale * (a*z + sqrt((1-a)(1+a))*e)`.
//! Positive loading a lowers recovery in low-factor credit stress.
//! Conditional recovery integrates the residual e, while unconditional
//! recovery integrates both factors.
//!
//! # References
//!
//! - Default/recovery empirical evidence: `docs/REFERENCES.md#altman-et-al-2005-recovery`
//!
//! - Stochastic recovery model context: `docs/REFERENCES.md#andersen-sidenius-2005-rfl`
//!

pub(crate) mod correlated;
pub(crate) mod spec;
#[cfg(test)]
mod tests;

use super::error::Result;
pub(crate) use correlated::CorrelatedRecovery;
#[cfg(test)]
pub(super) use spec::RecoverySpec;
use spec::{validate_correlated_inputs, validate_finite_recovery_input};
