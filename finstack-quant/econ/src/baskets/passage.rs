//! Continuously monitored scalar OU passages and symmetric renewal trades.
//!
//! Both calculations use the same spread and time units as the drift and diffusion inputs.
//! Continuous first hits can occur between observations, so the resulting durations need
//! not match a discretely monitored strategy.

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
/// * `start` - Finite current spread level in the same units as the target and equilibrium.
/// * `target` - Finite absorbing level, above or below `start`. Equal endpoints give zero
///   duration. Otherwise both endpoints must lie within `26 × diffusion / sqrt(speed)` of
///   equilibrium.
/// * `mean` - Finite equilibrium level toward which the spread drifts, expressed in the same
///   spread units as `start`.
/// * `speed` - Finite positive mean-reversion rate per chosen time unit. A rate per year
///   makes the returned expected waiting time a number of years.
/// * `diffusion` - Finite positive instantaneous volatility in spread units per square root
///   of the time unit used for `speed`. Use the diffusion coefficient from
///   [`crate::ou_fit()`], distinct from the stationary spread deviation.
///
/// # Returns
///
/// Mean first hitting time in the time unit implied by `speed` and `diffusion`. Equal
/// endpoints give zero.
///
/// # Errors
///
/// Rejects invalid coefficients, endpoint distances beyond 26 diffusion /
/// sqrt(speed) from equilibrium or unresolved integration and scaling.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::ou_passage;
///
/// // The spread is in basis points. A speed per year gives a duration in years.
/// let years = ou_passage(45., 50., 50., 1.5, 8.)?;
/// assert!(years > 0.);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Bertram (2010). [Analytic Solutions for Optimal Statistical Arbitrage
///   Trading](https://doi.org/10.1016/j.physa.2010.01.045). The one-way hitting time is one leg
///   of the renewal cycle.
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

/// Optimize symmetric OU thresholds for Bertram’s renewal objective.
///
/// Enter one unit long at the lower level, sell at the upper level, then
/// wait flat for reentry. Maximize net spread per expected cycle time under
/// continuous monitoring, immediate fills and a fixed round-trip cost.
/// These are absolute levels for a one-sided cycle. [`crate::band_positions()`] uses Z-scores.
///
/// # Arguments
///
/// * `mean` - Finite equilibrium level in spread units. It centers the symmetric lower entry
///   and upper liquidation levels.
/// * `speed` - Finite positive rate of mean reversion per time unit. The same unit governs
///   the expected cycle length and reward rate.
/// * `diffusion` - Finite positive instantaneous volatility in spread units per square root
///   of time. Match its time convention to `speed` when scaling distances from equilibrium.
/// * `cost` - Finite positive total round-trip cost for one spread unit, expressed as a
///   spread-level difference. Combine both sides of the trade before optimizing.
///
/// # Returns
///
/// Absolute lower entry and upper exit levels, expected duration of a full round trip
/// including the wait for reentry, and net reward per time unit.
///
/// # Errors
///
/// Rejects invalid coefficients, an optimum outside the integration range
/// and unresolved threshold, duration or reward arithmetic.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{ou_passage, ou_thresholds};
///
/// // Speed is per year and diffusion is in spread units per square root of a year.
/// let bands = ou_thresholds(0., 2., 1., 0.05)?;
/// let holding_years = ou_passage(bands.entry, bands.exit, 0., 2., 1.)?;
/// assert!(holding_years > 0.);
/// assert!(holding_years < bands.cycle_time);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Bertram (2010). [Analytic Solutions for Optimal Statistical Arbitrage
///   Trading](https://doi.org/10.1016/j.physa.2010.01.045). Uses the expected net reward per
///   cycle divided by expected cycle duration.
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
