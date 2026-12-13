//! The fit of one cohort: one penalized solve under squared loss, penalized
//! iteratively reweighted least squares under the Huber loss.
//!
//! ```text
//! theta  = solve(omega = 1)                      # squared-loss start
//! sigma  = scale(z - H theta)
//!
//! for k = 1 .. max_iterations:
//!     r      = z - H theta
//!     delta  = max(floor, multiple * sigma)
//!     omega  = min(1, delta / |r|)
//!     theta' = solve(omega)
//!     if k <= burn_in:
//!         sigma = scale(z - H theta')            # still adapting
//!     else if change(theta, theta') <= tolerance:
//!         stop: converged
//!     theta = theta'
//! ```
//!
//! The scale is frozen after `burn_in` reweighted solves and the stop test
//! runs only after the freeze. With the scale fixed the loop minimizes one
//! convex function; re-estimating the scale at every iteration is not a
//! descent method and can cycle between two scales on a small cohort.

use finstack_quant_core::Result;

use super::scale::residual_scale;
use super::system::{Solution, Solve, System};
use crate::diagnostics::{IdentifiabilityCheck, Outcome};
use crate::spec::{Loss, SolveControl};

/// What the fit of one cohort produced.
#[derive(Debug)]
pub(crate) struct CohortSolve {
    /// How the fit ended.
    pub(crate) outcome: Outcome,
    /// Coefficients in original units; present only when converged.
    pub(crate) coefficients: Option<Vec<f64>>,
    /// Number of reweighted solves run.
    pub(crate) iterations: u32,
    /// Effective degrees of freedom at the final weights; present only when
    /// converged.
    pub(crate) degrees_of_freedom: Option<f64>,
    /// Residual scale the threshold was last set from; Huber loss only.
    pub(crate) scale: Option<f64>,
    /// Huber threshold last used; Huber loss only.
    pub(crate) threshold: Option<f64>,
    /// Smallest scaled pivot over every solve, or the pivot that failed.
    pub(crate) min_pivot: Option<f64>,
}

/// Fit one cohort.
///
/// Fails only when a solve meets a non-finite number; what the data cannot
/// identify, and a budget that runs out, are outcomes.
pub(crate) fn solve_cohort(
    system: &System<'_>,
    loss: &Loss,
    control: &SolveControl,
) -> Result<CohortSolve> {
    let start = match system.solve(None)? {
        Solve::Solved(solution) => solution,
        Solve::Unidentified { pivot } => return Ok(unidentified(0, None, pivot)),
    };
    let Loss::Huber {
        multiple,
        floor,
        burn_in,
    } = loss
    else {
        return converged(start, 0, None);
    };

    let weights = system.weights();
    let mut min_pivot = start.min_pivot;
    let mut current = start.coefficients;
    let mut scale = residual_scale(&system.residuals(&current), weights);
    for iteration in 1..=control.max_iterations {
        let threshold = floor.max(multiple * scale);
        let robust: Vec<f64> = system
            .residuals(&current)
            .iter()
            .map(|residual| {
                let size = residual.abs();
                if size <= threshold {
                    1.0
                } else {
                    threshold / size
                }
            })
            .collect();
        let solution = match system.solve(Some(&robust))? {
            Solve::Solved(solution) => solution,
            Solve::Unidentified { pivot } => {
                return Ok(unidentified(iteration, Some((scale, threshold)), pivot));
            }
        };
        min_pivot = min_pivot.min(solution.min_pivot);
        if iteration <= *burn_in {
            scale = residual_scale(&system.residuals(&solution.coefficients), weights);
        } else if change(&current, &solution.coefficients) <= control.tolerance {
            let mut solve = converged(solution, iteration, Some((scale, threshold)))?;
            solve.min_pivot = Some(min_pivot);
            return Ok(solve);
        }
        current = solution.coefficients;
    }
    Ok(CohortSolve {
        outcome: Outcome::NotConverged {},
        coefficients: None,
        iterations: control.max_iterations,
        degrees_of_freedom: None,
        scale: Some(scale),
        threshold: Some(floor.max(multiple * scale)),
        min_pivot: Some(min_pivot),
    })
}

/// Largest absolute coefficient change, relative to the largest absolute
/// coefficient of the new solution, in original units. Zero when both are
/// zero.
fn change(previous: &[f64], next: &[f64]) -> f64 {
    let largest = next.iter().fold(0.0_f64, |acc, value| acc.max(value.abs()));
    let moved = previous
        .iter()
        .zip(next)
        .fold(0.0_f64, |acc, (before, after)| {
            acc.max((after - before).abs())
        });
    if moved == 0.0 { 0.0 } else { moved / largest }
}

fn converged(
    solution: Solution,
    iterations: u32,
    scale_and_threshold: Option<(f64, f64)>,
) -> Result<CohortSolve> {
    let degrees_of_freedom = solution.degrees_of_freedom()?;
    Ok(CohortSolve {
        outcome: Outcome::Converged {},
        min_pivot: Some(solution.min_pivot),
        coefficients: Some(solution.coefficients),
        iterations,
        degrees_of_freedom: Some(degrees_of_freedom),
        scale: scale_and_threshold.map(|(scale, _)| scale),
        threshold: scale_and_threshold.map(|(_, threshold)| threshold),
    })
}

fn unidentified(
    iterations: u32,
    scale_and_threshold: Option<(f64, f64)>,
    pivot: f64,
) -> CohortSolve {
    CohortSolve {
        outcome: Outcome::Unidentified {
            check: IdentifiabilityCheck::Pivot,
        },
        coefficients: None,
        iterations,
        degrees_of_freedom: None,
        scale: scale_and_threshold.map(|(scale, _)| scale),
        threshold: scale_and_threshold.map(|(_, threshold)| threshold),
        min_pivot: Some(pivot),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(max_iterations: u32) -> SolveControl {
        SolveControl {
            tolerance: 1e-10,
            max_iterations,
            min_pivot: 1e-10,
        }
    }

    /// A constant fitted to `response` with unit weights and no penalty.
    fn location(response: &[f64], loss: &Loss, control: &SolveControl) -> CohortSolve {
        let design = vec![1.0; response.len()];
        let weights = vec![1.0; response.len()];
        let penalty = vec![0.0];
        let system = System::new(&design, response, &weights, &penalty, control.min_pivot)
            .expect("finite")
            .expect("scaled");
        solve_cohort(&system, loss, control).expect("finite")
    }

    #[test]
    fn squared_loss_is_one_solve() {
        let fit = location(&[1.0, 2.0, 6.0], &Loss::Squared {}, &control(10));
        assert_eq!(fit.outcome, Outcome::Converged {});
        assert_eq!(fit.iterations, 0);
        assert!((fit.coefficients.expect("converged")[0] - 3.0).abs() < 1e-12);
        assert!((fit.degrees_of_freedom.expect("converged") - 1.0).abs() < 1e-12);
        assert_eq!(fit.scale, None);
        assert_eq!(fit.threshold, None);
    }

    #[test]
    fn the_huber_fixed_point_solves_its_estimating_equation_at_the_frozen_scale() {
        let response = [0.1, -0.3, 0.2, 0.05, -0.15, 0.4, -0.2, 9.0];
        let loss = Loss::Huber {
            multiple: 1.345,
            floor: 1e-6,
            burn_in: 3,
        };
        let fit = location(&response, &loss, &control(200));
        assert_eq!(fit.outcome, Outcome::Converged {});
        assert!(fit.iterations > 3);
        let theta = fit.coefficients.expect("converged")[0];
        let threshold = fit.threshold.expect("huber");
        assert!((threshold - 1.345 * fit.scale.expect("huber")).abs() < 1e-15);
        // sum of psi(r) = 0, with psi the residual clipped to the threshold.
        let score: f64 = response
            .iter()
            .map(|value| (value - theta).clamp(-threshold, threshold))
            .sum();
        assert!(score.abs() < 1e-8, "{score}");
        // The outlier is clipped, so the estimate stays with the bulk.
        assert!(theta.abs() < 0.5, "{theta}");
    }

    #[test]
    fn a_zero_burn_in_takes_the_scale_from_the_squared_loss_residuals() {
        let response = [0.0, 1.0, 2.0, 3.0, 50.0];
        let loss = Loss::Huber {
            multiple: 1.0,
            floor: 1e-6,
            burn_in: 0,
        };
        let fit = location(&response, &loss, &control(200));
        // The squared-loss fit is the mean, 11.2; the residuals are -11.2,
        // -10.2, -9.2, -8.2 and 38.8; their median is -9.2, and the median
        // absolute deviation from it is 1.0.
        assert!((fit.scale.expect("huber") - 1.4826).abs() < 1e-12);
        assert_eq!(fit.outcome, Outcome::Converged {});
    }

    #[test]
    fn the_floor_bounds_the_threshold_when_the_fit_is_exact() {
        let loss = Loss::Huber {
            multiple: 1.345,
            floor: 0.25,
            burn_in: 2,
        };
        let fit = location(&[2.0, 2.0, 2.0, 2.0], &loss, &control(20));
        assert_eq!(fit.outcome, Outcome::Converged {});
        assert_eq!(fit.scale, Some(0.0));
        assert_eq!(fit.threshold, Some(0.25));
        assert_eq!(fit.iterations, 3);
    }

    #[test]
    fn a_budget_that_runs_out_is_an_outcome_without_coefficients() {
        let response = [0.1, -0.3, 0.2, 0.05, -0.15, 0.4, -0.2, 9.0];
        let loss = Loss::Huber {
            multiple: 1.345,
            floor: 1e-6,
            burn_in: 1,
        };
        let fit = location(&response, &loss, &control(2));
        assert_eq!(fit.outcome, Outcome::NotConverged {});
        assert_eq!(fit.iterations, 2);
        assert!(fit.coefficients.is_none());
        assert!(fit.degrees_of_freedom.is_none());
        assert!(fit.scale.is_some() && fit.threshold.is_some() && fit.min_pivot.is_some());
    }

    #[test]
    fn a_rejected_first_solve_is_unidentified() {
        let design = vec![1.0, 1.0, 1.0, 1.0];
        let response = vec![1.0, 2.0];
        let weights = vec![1.0; 2];
        let penalty = vec![0.0; 4];
        let system = System::new(&design, &response, &weights, &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        let fit = solve_cohort(&system, &Loss::Squared {}, &control(5)).expect("finite");
        assert_eq!(
            fit.outcome,
            Outcome::Unidentified {
                check: IdentifiabilityCheck::Pivot
            }
        );
        assert!(fit.coefficients.is_none());
        assert!(fit.min_pivot.expect("reported") < 1e-10);
    }

    #[test]
    fn the_change_is_relative_to_the_largest_coefficient() {
        assert_eq!(change(&[0.0, 0.0], &[0.0, 0.0]), 0.0);
        assert!((change(&[100.0, 1.0], &[100.0, 1.5]) - 0.005).abs() < 1e-15);
    }
}
