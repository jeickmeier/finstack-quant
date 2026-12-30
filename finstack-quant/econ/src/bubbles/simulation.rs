//! Shared Monte Carlo upper-tail decisions for recursive scans and variance ratios.
//!
//! The caller supplies a signed or absolute statistic and draws on that same scale. Count
//! numerical ties as exceedances and require strict separation from the critical value for
//! rejection.

use crate::{
    check_finite, check_level,
    series::metric::{critical_value, exceedance_count_with_ties, inclusive_p_value},
};
use finstack_quant_core::{Error, Result, math::random::Pcg64Rng};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A simulated upper-tail test on the signed statistic or its absolute value.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SimulatedTail {
    /// Upper order statistic at ceil(level × (replications + 1)).
    pub critical: f64,
    /// Number of draws at least as extreme as the observed statistic.
    pub exceedances: usize,
    /// Inclusive add-one probability, with resolution 1 / (replications + 1).
    pub p_value: f64,
    /// The statistic exceeds the critical value, counting numerical ties against rejection.
    pub reject: bool,
}

pub(super) fn simulated_tail(observed: f64, draws: &mut [f64], level: f64) -> SimulatedTail {
    let tolerance = 64. * f64::EPSILON * observed.abs().max(1.);
    let exceedances = exceedance_count_with_ties(observed, draws, tolerance);
    let critical = critical_value(draws, level);
    SimulatedTail {
        critical,
        exceedances,
        p_value: inclusive_p_value(exceedances, draws.len()),
        reject: observed - critical > tolerance,
    }
}

pub(super) fn validate(y: &[f64], first: i32, seed: u64, draws: usize, level: f64) -> Result<i32> {
    check_level(level)?;
    if seed >= 1_u64 << 53 || draws < 2 || level > draws as f64 / (draws as f64 + 1.) {
        return Err(Error::Validation(
            "simulation needs a JS-safe seed, B >= 2 and level <= B/(B+1)".into(),
        ));
    }
    if y.len() < 4 {
        return Err(Error::Validation(
            "at least four consecutive levels are required".into(),
        ));
    }
    let last = i32::try_from(y.len() - 1)
        .ok()
        .and_then(|d| first.checked_add(d))
        .ok_or_else(|| Error::Validation("sample period exceeds the signed 32-bit range".into()))?;
    check_finite(y)?;
    Ok(last)
}

pub(super) fn sign(rng: &mut Pcg64Rng) -> f64 {
    if rng.index(2) == 0 { -1. } else { 1. }
}
