use super::{CohortDate, LifeCycleSpec, YouthDate, YouthSpec, life, youth};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Household demographics and equilibrium concept.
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
        /// Zero-based chosen root.
        selected: usize,
        /// Stationary allocation and policy rates.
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
/// * `spec` - Annual or other consistently dated demographic, production and
///   policy inputs. Finite-age paths announce all tax rates at entry to date zero.
///   Perpetual-youth paths are local responses to the initial capital gap.
///
/// # Errors
///
/// Rejects infeasible resources, ambiguous or non-saddle roots, excessive
/// memory or work, and unresolved capital or terminal conditions.
pub fn cohorts(spec: &CohortSpec) -> Result<CohortFit> {
    match spec {
        CohortSpec::LifeCycle { economy } => life::solve(economy),
        CohortSpec::Youth { economy } => youth::solve(economy),
    }
}
