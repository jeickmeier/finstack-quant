//! The fit of one problem: one penalized solve under squared loss, penalized
//! iteratively reweighted least squares under the Huber loss.
//!
//! A problem is the rows of one cohort, or of every fitted cohort of a joint
//! fit. The residual scale and the threshold belong to a cohort, so a joint
//! fit carries one of each per block of rows; the coefficients, and so the
//! stop test, belong to the problem.
//!
//! ```text
//! theta   = solve(omega = 1)                     # squared-loss start
//! sigma_c = scale(residuals of cohort c)         # one per cohort
//!
//! for k = 1 .. max_iterations:
//!     r       = z - H theta
//!     delta_c = max(floor, multiple * sigma_c)
//!     omega   = min(1, delta_c / |r|)            # each row by its cohort
//!     theta'  = solve(omega)
//!     if k <= burn_in:
//!         sigma_c = scale(residuals of cohort c at theta')   # still adapting
//!     else if change(theta, theta') <= tolerance:
//!         stop: converged
//!     theta = theta'
//! ```
//!
//! The scales are frozen after `burn_in` reweighted solves and the stop test
//! runs only after the freeze. With the scales fixed the loop minimizes one
//! convex function; re-estimating a scale at every iteration is not a
//! descent method and can cycle between two scales on a small cohort.

use finstack_quant_core::Result;

use super::scale::residual_scale;
use super::system::{Solution, Solve, System};
use crate::diagnostics::{IdentifiabilityCheck, Outcome};
use crate::spec::{Loss, SolveControl};

/// What the fit of one problem produced.
#[derive(Debug)]
pub(crate) struct ProblemSolve {
    /// How the fit ended.
    pub(crate) outcome: Outcome,
    /// The final solve, with the coefficients in original units; present
    /// only when converged.
    pub(crate) solution: Option<Solution>,
    /// Number of reweighted solves run.
    pub(crate) iterations: u32,
    /// For each block, the residual scale its threshold was last set from
    /// and that threshold; Huber loss only.
    pub(crate) scales: Option<Vec<(f64, f64)>>,
    /// Smallest scaled pivot over every solve, or the pivot that failed.
    pub(crate) min_pivot: Option<f64>,
}

/// Fit one problem.
///
/// Fails only when a solve meets a non-finite number; what the data cannot
/// identify, and a budget that runs out, are outcomes.
pub(crate) fn solve_problem(
    system: &System<'_>,
    loss: &Loss,
    control: &SolveControl,
) -> Result<ProblemSolve> {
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
        return Ok(converged(start, 0, None));
    };

    // Each block's scale with the threshold it gives.
    let with_thresholds = |scales: &[f64]| -> Vec<(f64, f64)> {
        scales
            .iter()
            .map(|scale| (*scale, floor.max(multiple * scale)))
            .collect()
    };
    let block_scales = |coefficients: &[f64]| -> Vec<f64> {
        system
            .residuals(coefficients)
            .iter()
            .zip(system.blocks())
            .map(|(residuals, block)| residual_scale(residuals, block.weights))
            .collect()
    };
    let mut min_pivot = start.min_pivot;
    let mut current = start.coefficients;
    let mut scales = block_scales(&current);
    for iteration in 1..=control.max_iterations {
        let robust: Vec<Vec<f64>> = system
            .residuals(&current)
            .iter()
            .zip(&scales)
            .map(|(residuals, scale)| {
                let threshold = floor.max(multiple * scale);
                residuals
                    .iter()
                    .map(|residual| {
                        let size = residual.abs();
                        if size <= threshold {
                            1.0
                        } else {
                            threshold / size
                        }
                    })
                    .collect()
            })
            .collect();
        let solution = match system.solve(Some(&robust))? {
            Solve::Solved(solution) => solution,
            Solve::Unidentified { pivot } => {
                return Ok(unidentified(
                    iteration,
                    Some(with_thresholds(&scales)),
                    pivot,
                ));
            }
        };
        min_pivot = min_pivot.min(solution.min_pivot);
        if iteration <= *burn_in {
            scales = block_scales(&solution.coefficients);
        } else if change(&current, &solution.coefficients) <= control.tolerance {
            let mut solve = converged(solution, iteration, Some(with_thresholds(&scales)));
            solve.min_pivot = Some(min_pivot);
            return Ok(solve);
        }
        current = solution.coefficients;
    }
    Ok(ProblemSolve {
        outcome: Outcome::NotConverged {},
        solution: None,
        iterations: control.max_iterations,
        scales: Some(with_thresholds(&scales)),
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

fn converged(solution: Solution, iterations: u32, scales: Option<Vec<(f64, f64)>>) -> ProblemSolve {
    ProblemSolve {
        outcome: Outcome::Converged {},
        min_pivot: Some(solution.min_pivot),
        solution: Some(solution),
        iterations,
        scales,
    }
}

fn unidentified(iterations: u32, scales: Option<Vec<(f64, f64)>>, pivot: f64) -> ProblemSolve {
    ProblemSolve {
        outcome: Outcome::Unidentified {
            check: IdentifiabilityCheck::Pivot,
        },
        solution: None,
        iterations,
        scales,
        min_pivot: Some(pivot),
    }
}

#[cfg(test)]
mod tests {
    use super::super::system::Block;
    use super::*;

    fn control(max_iterations: u32) -> SolveControl {
        SolveControl {
            tolerance: 1e-10,
            max_iterations,
            min_pivot: 1e-10,
        }
    }

    /// One block that reaches every coefficient of its system in order.
    fn dense<'a>(design: &'a [f64], response: &'a [f64], weights: &'a [f64]) -> Vec<Block<'a>> {
        vec![Block {
            design,
            response,
            weights,
            columns: (0..design.len() / response.len()).collect(),
        }]
    }

    /// A constant fitted to `response` with unit weights and no penalty.
    fn location(response: &[f64], loss: &Loss, control: &SolveControl) -> ProblemSolve {
        let design = vec![1.0; response.len()];
        let weights = vec![1.0; response.len()];
        let penalty = vec![0.0];
        let system = System::new(
            dense(&design, response, &weights),
            &penalty,
            control.min_pivot,
        )
        .expect("finite")
        .expect("scaled");
        solve_problem(&system, loss, control).expect("finite")
    }

    /// The constant of a converged [`location`] fit.
    fn constant(fit: &ProblemSolve) -> f64 {
        fit.solution.as_ref().expect("converged").coefficients[0]
    }

    /// The scale and threshold of the single block of a [`location`] fit.
    fn scale_and_threshold(fit: &ProblemSolve) -> (f64, f64) {
        fit.scales.as_ref().expect("huber")[0]
    }

    #[test]
    fn squared_loss_is_one_solve() {
        let fit = location(&[1.0, 2.0, 6.0], &Loss::Squared {}, &control(10));
        assert_eq!(fit.outcome, Outcome::Converged {});
        assert_eq!(fit.iterations, 0);
        assert!((constant(&fit) - 3.0).abs() < 1e-12);
        let trace = fit
            .solution
            .expect("converged")
            .degrees_of_freedom(&[0], 1)
            .expect("finite");
        assert!((trace[0] - 1.0).abs() < 1e-12);
        assert!(fit.scales.is_none());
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
        let theta = constant(&fit);
        let (scale, threshold) = scale_and_threshold(&fit);
        assert!((threshold - 1.345 * scale).abs() < 1e-15);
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
        assert!((scale_and_threshold(&fit).0 - 1.4826).abs() < 1e-12);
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
        assert_eq!(scale_and_threshold(&fit), (0.0, 0.25));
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
        assert!(fit.solution.is_none());
        assert!(fit.scales.is_some() && fit.min_pivot.is_some());
    }

    #[test]
    fn a_rejected_first_solve_is_unidentified() {
        let design = vec![1.0, 1.0, 1.0, 1.0];
        let response = vec![1.0, 2.0];
        let weights = vec![1.0; 2];
        let penalty = vec![0.0; 4];
        let system = System::new(dense(&design, &response, &weights), &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        let fit = solve_problem(&system, &Loss::Squared {}, &control(5)).expect("finite");
        assert_eq!(
            fit.outcome,
            Outcome::Unidentified {
                check: IdentifiabilityCheck::Pivot
            }
        );
        assert!(fit.solution.is_none());
        assert!(fit.min_pivot.expect("reported") < 1e-10);
    }

    #[test]
    fn each_block_keeps_its_own_scale_and_threshold() {
        // Two constants, one per block, with nothing in common: a quiet
        // block and one a hundred times as dispersed. Fitted together, each
        // has the scale and the estimate it has when fitted alone.
        let quiet = [0.1, -0.3, 0.2, 0.05, -0.15, 0.4, -0.2, 9.0];
        let loud: Vec<f64> = quiet.iter().map(|value| 100.0 * value + 7.0).collect();
        let loss = Loss::Huber {
            multiple: 1.345,
            floor: 1e-6,
            burn_in: 3,
        };
        let control = control(200);
        let ones = vec![1.0; quiet.len()];
        let penalty = vec![0.0; 4];
        let blocks = vec![
            Block {
                design: &ones,
                response: &quiet,
                weights: &ones,
                columns: vec![0],
            },
            Block {
                design: &ones,
                response: &loud,
                weights: &ones,
                columns: vec![1],
            },
        ];
        let system = System::new(blocks, &penalty, control.min_pivot)
            .expect("finite")
            .expect("scaled");
        let together = solve_problem(&system, &loss, &control).expect("finite");
        assert_eq!(together.outcome, Outcome::Converged {});
        let scales = together.scales.as_ref().expect("huber");
        let coefficients = &together.solution.as_ref().expect("converged").coefficients;
        for (block, response) in [quiet.as_slice(), loud.as_slice()].iter().enumerate() {
            let alone = location(response, &loss, &control);
            assert_eq!(scales[block], scale_and_threshold(&alone));
            let size = constant(&alone).abs().max(1.0);
            assert!(
                (coefficients[block] - constant(&alone)).abs() < 1e-8 * size,
                "block {block}"
            );
        }
        assert!((scales[1].0 / scales[0].0 - 100.0).abs() < 1e-9);
    }

    #[test]
    fn the_change_is_relative_to_the_largest_coefficient() {
        assert_eq!(change(&[0.0, 0.0], &[0.0, 0.0]), 0.0);
        assert!((change(&[100.0, 1.0], &[100.0, 1.5]) - 0.005).abs() < 1e-15);
    }
}
