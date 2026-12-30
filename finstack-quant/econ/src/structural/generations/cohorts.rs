//! Demographic models and bracketed capital clearing for [`crate::cohorts()`]. Finite
//! lives use period survival probabilities. Perpetual youth uses a continuous
//! mortality intensity and a local saddle path.

use super::{CohortDate, LifeCycleSpec, YouthDate, YouthSpec, life, youth};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Household demographics and equilibrium concept.
///
/// [`crate::cohorts()`] returns the corresponding [`crate::CohortFit`] variant. Pick
/// finite ages for a tax announcement and age profiles or perpetual youth for a local
/// continuous-time path under a constant mortality hazard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CohortSpec {
    /// Finite lives, annuitized saving and payroll-financed pensions.
    LifeCycle {
        /// Preferences, survival and policy path in one-period units.
        economy: LifeCycleSpec,
    },
    /// Blanchard perpetual youth with a constant death intensity.
    Youth {
        /// Continuous-time endowments, debt and nominal policy.
        economy: YouthSpec,
    },
}

/// Stationary allocations and date-ordered reform responses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CohortFit {
    /// Finite-age equilibrium. Vectors run from entry through death.
    LifeCycle {
        /// Cross-sectional age probabilities for a constant birth flow.
        population: Vec<f64>,
        /// Steady state before the first reform announcement.
        initial: Box<CohortDate>,
        /// Steady state at the permanent payroll tax.
        terminal: Box<CohortDate>,
        /// Announced reform path, starting with predetermined assets.
        path: Vec<CohortDate>,
        /// Largest final age-asset discrepancy relative to one plus the terminal level.
        terminal_error: f64,
        /// Number of full backward/forward path sweeps.
        iterations: usize,
    },
    /// Continuous-time local saddle solution around the selected steady state.
    Youth {
        /// Stationary capital levels in declared bracket order.
        roots: Vec<f64>,
        /// Zero-based index into `roots` identifying the steady state used for the
        /// path.
        selected: usize,
        /// Allocation and instantaneous policy rates at the selected capital root.
        steady: YouthDate,
        /// Continuous-time eigenvalues in stable then unstable order.
        eigenvalues: [f64; 2],
        /// Consumption loading on a unit initial capital deviation.
        slope: f64,
        /// Linearized stable path at the requested observation dates.
        path: Vec<YouthDate>,
    },
}

pub(super) fn invalid(reason: &str) -> Error {
    Error::Validation(format!("Household economy: {reason}"))
}
pub(super) fn failed(reason: &str) -> Error {
    Error::Computation(format!("Household economy: {reason}"))
}

pub(super) fn controls(tolerance: f64, iterations: usize) -> Result<()> {
    if !(1e-14..=1e-4).contains(&tolerance) || iterations == 0 {
        return Err(invalid(
            "require tolerance in [1e-14, 1e-4] and positive iteration count",
        ));
    }
    Ok(())
}

pub(super) fn bracket<T>(
    [mut lo, mut hi]: [f64; 2],
    tolerance: f64,
    limit: usize,
    mut evaluate: impl FnMut(f64) -> Result<(f64, T)>,
) -> Result<T> {
    if !(lo > 0. && hi > lo && hi.is_finite()) {
        return Err(invalid(
            "capital brackets must be positive, finite and increasing",
        ));
    }
    let mut left = None;
    for step in 0..limit {
        let k = match step {
            0 => lo,
            1 => hi,
            _ => lo + (hi - lo) * 0.5,
        };
        let (residual, solution) = evaluate(k)?;
        if !residual.is_finite() {
            return Err(failed("nonfinite market residual"));
        }
        // An approximate endpoint alone is not evidence of a root. Require
        // a sign change before accepting a tolerance-based interior result.
        if residual == 0. || (step >= 2 && residual.abs() <= tolerance) {
            return Ok(solution);
        }
        let sign = residual.is_sign_positive();
        if Some(sign) == left {
            if step == 1 {
                return Err(invalid(
                    "capital bracket does not straddle a clearing price",
                ));
            }
            lo = k;
        } else if left.is_some() {
            hi = k;
        } else {
            left = Some(sign);
        }
    }
    Err(failed("stationary root did not clear"))
}

/// Solve a finite-age payroll reform or a perpetual-youth saddle path.
///
/// # Arguments
///
/// * `spec` - [`crate::CohortSpec`]. Select [`crate::LifeCycleSpec`] for period survival
///   probabilities and payroll taxes. Order ages from entry through death and supply the
///   entire tax path known at date zero, with the last rate permanent. Select
///   [`crate::YouthSpec`] for continuous-time mortality and a local transition from
///   initial capital. Provide one policy shift per observation time, and identify the
///   desired root when supplying several capital brackets.
///
/// # Returns
///
/// A [`crate::CohortFit`] matching the specification. The finite-life case includes
/// age profiles and both steady states. The youth case reports bracketed roots, the
/// selected steady state and a local path at the requested times.
///
/// # Errors
///
/// Rejects infeasible resources, ambiguous or non-saddle roots, excessive
/// memory or work, and unresolved capital or terminal conditions.
///
/// # References
///
/// - Blanchard (1984), [Debt, Deficits and Finite
///   Horizons](https://doi.org/10.3386/w1389). The perpetual-youth option uses
///   constant mortality. The finite-age option instead uses an explicit survival
///   schedule and payroll-funded pensions.
///
/// # Examples
///
/// Solve a two-age economy with one working age and an unchanged payroll tax. The
/// announced path covers one date.
///
/// ```
/// use finstack_quant_econ::{CohortFit, CohortSpec, LifeCycleSpec, cohorts};
///
/// let economy = LifeCycleSpec {
///     discount: 1.0, risk_aversion: 1.0, survival: vec![0.5, 0.0], efficiency: vec![1.0],
///     productivity: 6.0, capital_share: 0.5, depreciation: 1.0,
///     initial_tax: 0.0, taxes: vec![0.0], capital_bounds: [0.3333333333333333, 1.0],
///     tolerance: 1e-11, terminal_tolerance: 1e-7, max_iterations: 100,
/// };
/// let fit = cohorts(&CohortSpec::LifeCycle { economy })?;
/// assert!(matches!(fit, CohortFit::LifeCycle { path, .. } if path.len() == 1));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn cohorts(spec: &CohortSpec) -> Result<CohortFit> {
    match spec {
        CohortSpec::LifeCycle { economy } => life::solve(economy),
        CohortSpec::Youth { economy } => youth::solve(economy),
    }
}
