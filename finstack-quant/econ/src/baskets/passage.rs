//! Continuously monitored scalar OU passages and symmetric renewal trades.

use crate::{
    check_finite,
    checks::{ensure_finite_computation, map_core_numeric},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, expm1},
        integration::gauss_legendre_integrate_adaptive,
        solver::BrentSolver,
        special_functions::norm_cdf_unchecked,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, SQRT_2};

/// Dimensionless distance in units of diffusion / sqrt(speed).
/// Limiting the domain keeps exp(u²) and erfc(u) separately representable.
const LIMIT: f64 = 26.;

fn length(speed: f64, diffusion: f64) -> Result<f64> {
    check_finite(&[speed, diffusion])?;
    if speed <= 0. || diffusion <= 0. {
        return Err(Error::Validation(
            "Positive OU speed and diffusion required".into(),
        ));
    }
    positive(diffusion / speed.sqrt())
}

fn positive(x: f64) -> Result<f64> {
    if x > 0. && x.is_finite() {
        Ok(x)
    } else {
        Err(Error::Computation("Unresolved OU scale or passage".into()))
    }
}

fn integrate(f: impl Fn(f64) -> f64, lo: f64, hi: f64) -> Result<f64> {
    gauss_legendre_integrate_adaptive(|x| Ok(f(x)), lo, hi, 16, 1e-12, 18, 100_000)
        .map_err(|e| map_core_numeric("OU passage integral", e))
}

/// Expected time for a continuously observed Ornstein–Uhlenbeck spread to
/// first hit a level from either side, zero when already at the level.
///
/// # Arguments
///
/// * `start` - Finite starting level in spread units.
/// * `target` - Finite absorbing level in the same units.
/// * `mean` - Finite long-run spread level.
/// * `speed` - Positive mean-reversion speed per desired time unit.
/// * `diffusion` - Positive diffusion in spread units per square root of time.
///
/// # Errors
///
/// Rejects invalid coefficients, endpoint distances beyond 26 diffusion /
/// sqrt(speed) from equilibrium or unresolved integration and scaling.
pub fn ou_passage(start: f64, target: f64, mean: f64, speed: f64, diffusion: f64) -> Result<f64> {
    check_finite(&[start, target, mean])?;
    let scale = length(speed, diffusion)?;
    if (start - target).abs() == 0. {
        return Ok(0.);
    }
    let sign = if target > start { 1. } else { -1. };
    let a = sign * (start - mean) / scale;
    let b = sign * (target - mean) / scale;
    if a.abs().max(b.abs()) > LIMIT {
        return Err(Error::Validation(
            "OU passage outside integration range".into(),
        ));
    }
    // erfc(-u) = 2 Φ(√2 u). Evaluate the lower tail directly throughout the bounded interval.
    let integral = integrate(|u| exp(u * u) * (2. * norm_cdf_unchecked(SQRT_2 * u)), a, b)?;
    positive(PI.sqrt() * integral / speed)
}

/// Symmetric entry and liquidation levels for one repeating long-spread trade.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OuBands {
    /// Lower level at which to enter long, in spread units.
    pub entry: f64,
    /// Upper level at which to exit, in spread units.
    pub exit: f64,
    /// Mean time from entry to exit plus waiting flat for the next entry.
    pub cycle_time: f64,
    /// Expected net spread units earned per time unit over repeated cycles.
    pub reward_rate: f64,
}

/// Optimize symmetric OU thresholds for [Bertram's renewal objective](https://doi.org/10.1016/j.physa.2010.01.045).
///
/// Enter one unit long at the lower level, sell at the upper level, then
/// wait flat for reentry. Maximize net spread per expected cycle time under
/// continuous monitoring, immediate fills and a fixed round-trip cost.
/// These are absolute levels for a one-sided cycle, separate from band_positions.
///
/// # Arguments
///
/// * `mean` - Finite long-run level in spread units.
/// * `speed` - Positive mean-reversion speed per time unit.
/// * `diffusion` - Positive spread diffusion per square root of time.
/// * `cost` - Strictly positive total cost per completed cycle in spread units.
///
/// # Errors
///
/// Rejects invalid coefficients, an optimum outside the integration range
/// and unresolved threshold, duration or reward arithmetic.
pub fn ou_thresholds(mean: f64, speed: f64, diffusion: f64, cost: f64) -> Result<OuBands> {
    check_finite(&[mean, cost])?;
    let scale = length(speed, diffusion)?;
    if cost <= 0. {
        return Err(Error::Validation(
            "Positive round-trip cost required".into(),
        ));
    }
    let c = positive(0.5 * cost / scale)?;
    // For half-width a, maximize (a-c)/integral_0^a exp(t²)dt.
    // Evaluate a - exp(-a²) integral_0^a exp(t²)dt without cancellation.
    let equation = |a: f64| Ok(integrate(|t| -expm1((t - a) * (t + a)), 0., a)? - c);
    if equation(LIMIT)? < 0. {
        return Err(Error::Validation(
            "OU optimum outside integration range".into(),
        ));
    }
    let a = BrentSolver::new(1e-13, 120)?
        .solve_in_bracket(equation, 0., LIMIT)
        .map_err(|e| map_core_numeric("OU threshold", e))?;
    if equation(a)?.abs() > 1e-9 * c {
        return Err(Error::Computation("Unresolved OU threshold".into()));
    }
    let width = positive(a * scale)?;
    let entry = ensure_finite_computation(mean - width, "OU entry")?;
    let exit = ensure_finite_computation(mean + width, "OU exit")?;
    if entry >= mean || exit <= mean {
        return Err(Error::Computation("OU thresholds lost resolution".into()));
    }
    let cycle_time = positive(4. * PI.sqrt() * integrate(|u| exp(u * u), 0., a)? / speed)?;
    let reward_rate = positive((2. * width - cost) / cycle_time)?;
    Ok(OuBands {
        entry,
        exit,
        cycle_time,
        reward_rate,
    })
}
