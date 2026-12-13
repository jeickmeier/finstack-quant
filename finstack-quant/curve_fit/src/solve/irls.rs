//! The fit of one problem: one penalized solve under squared loss, penalized
//! iteratively reweighted least squares under the Huber loss, and either of
//! them under linear rows.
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
//!
//! Under rows the fit above runs first, with no row in it, and fixes the
//! thresholds for good. Its last solve is then minimized under the rows
//! ([`constrain`]). When every row already holds that changes nothing, and
//! the fit is the unconstrained one to the bit. Otherwise the loop goes on
//! at the frozen thresholds, each solve followed by its minimum under the
//! rows, until the same stop test passes:
//!
//! ```text
//! theta = constrain(last solve of the fit above)
//! if the rows changed nothing, or the loss is squared: done
//!
//! for k = (solves so far) + 1 .. max_iterations:
//!     omega  = min(1, delta_c / |z - H theta|)   # delta_c frozen
//!     theta' = constrain(solve(omega))
//!     if change(theta, theta') <= tolerance:
//!         stop: converged
//!     theta = theta'
//! ```
//!
//! With the thresholds fixed this minimizes one convex function over the
//! points the rows allow. The two loops share one budget of reweighted
//! solves.

use finstack_quant_core::Result;

use super::qp::{Program, Row, constrain};
use super::scale::residual_scale;
use super::system::{Solution, Solve, System};
use crate::diagnostics::{IdentifiabilityCheck, Outcome, SolveFailure};
use crate::spec::{Loss, SolveControl};

/// What the fit of one problem produced.
#[derive(Debug)]
pub(crate) struct ProblemSolve {
    /// How the fit ended.
    pub(crate) outcome: Outcome,
    /// The final solve, with the coefficients of the fit in original units:
    /// under rows, the minimizer of that solve among the points the rows
    /// allow. Present only when converged.
    pub(crate) solution: Option<Solution>,
    /// Number of reweighted solves run, with and without the rows.
    pub(crate) iterations: u32,
    /// For each block, the residual scale its threshold was last set from
    /// and that threshold; Huber loss only.
    pub(crate) scales: Option<Vec<(f64, f64)>>,
    /// Smallest scaled pivot over every solve, or the pivot that failed.
    pub(crate) min_pivot: Option<f64>,
    /// The rows at the fit; present only when the problem has rows and
    /// converged.
    pub(crate) rows: Option<RowValues>,
}

/// The rows of a problem at its fit.
#[derive(Debug)]
pub(crate) struct RowValues {
    /// `coefficients' theta - bound` of each row, on the fitting scale.
    pub(crate) slacks: Vec<f64>,
    /// Lagrange multiplier of each row at the weights of the final solve.
    /// Not unique when rows that bind depend on one another.
    pub(crate) multipliers: Vec<f64>,
}

/// What [`solve_problem`] found.
#[derive(Debug)]
pub(crate) enum Fit {
    /// The fit ran to an outcome.
    Ended(Box<ProblemSolve>),
    /// No point satisfies the rows.
    Refused(Refusal),
}

/// Why the rows of a problem allow no point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// An equality repeats the other equalities and is not met where they
    /// are.
    Inconsistent {
        /// Position of the row.
        row: usize,
    },
    /// The rows are infeasible, and this is the row the solver's rule
    /// names.
    Infeasible {
        /// Position of the row.
        row: usize,
    },
}

/// Fit one problem under `rows`, which may be empty.
///
/// Fails when a solve meets a non-finite number. What the data cannot
/// identify and a budget that runs out are outcomes, and so is a
/// constrained solve that does not finish, leaves a row outside the
/// feasibility tolerance, or refuses under new weights rows it has already
/// satisfied. Rows no point satisfies are a [`Fit::Refused`], decided by
/// the first solve under them.
/// A problem that does not converge without its rows is not tried with
/// them.
pub(crate) fn solve_problem(
    system: &System<'_>,
    loss: &Loss,
    control: &SolveControl,
    rows: &[Row],
) -> Result<Fit> {
    let free = unconstrained(system, loss, control)?;
    if rows.is_empty() {
        return Ok(Fit::Ended(Box::new(free)));
    }
    constrained(system, control, rows, free)
}

/// The fit of one problem with no row.
fn unconstrained(system: &System<'_>, loss: &Loss, control: &SolveControl) -> Result<ProblemSolve> {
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
        let robust = robustness(system, &current, &with_thresholds(&scales));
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
        rows: None,
    })
}

/// The fit `free` of a problem, carried on under `rows`.
fn constrained(
    system: &System<'_>,
    control: &SolveControl,
    rows: &[Row],
    mut fit: ProblemSolve,
) -> Result<Fit> {
    let Some(mut solution) = fit.solution.take() else {
        return Ok(Fit::Ended(Box::new(fit)));
    };
    let tolerance = control.feasibility_tolerance;
    let mut held = match constrain(&solution, rows, tolerance)? {
        Program::Solved(held) => held,
        Program::Inconsistent { row } => return Ok(Fit::Refused(Refusal::Inconsistent { row })),
        Program::Infeasible { row } => return Ok(Fit::Refused(Refusal::Infeasible { row })),
        Program::Failed(failure) => {
            fit.outcome = Outcome::SolveFailed { failure };
            return Ok(Fit::Ended(Box::new(fit)));
        }
    };
    // Under squared loss the one solve is the fit. Under the Huber loss it
    // is too when the rows changed nothing; otherwise the weights have to
    // follow the coefficients the rows moved.
    if let (Some(scales), Some(_)) = (fit.scales.clone(), held.iterations) {
        let mut min_pivot = solution
            .min_pivot
            .min(fit.min_pivot.unwrap_or(f64::INFINITY));
        loop {
            if fit.iterations == control.max_iterations {
                fit.outcome = Outcome::NotConverged {};
                fit.min_pivot = Some(min_pivot);
                return Ok(Fit::Ended(Box::new(fit)));
            }
            fit.iterations += 1;
            let robust = robustness(system, &held.coefficients, &scales);
            solution = match system.solve(Some(&robust))? {
                Solve::Solved(solution) => solution,
                Solve::Unidentified { pivot } => {
                    let ended = unidentified(fit.iterations, Some(scales), pivot);
                    return Ok(Fit::Ended(Box::new(ended)));
                }
            };
            min_pivot = min_pivot.min(solution.min_pivot);
            // The first solve under the rows found a point they allow, and
            // the points they allow do not depend on the weights: a refusal
            // now is the arithmetic's, not the rows'.
            let next = match constrain(&solution, rows, tolerance)? {
                Program::Solved(next) => next,
                Program::Failed(failure) => {
                    fit.outcome = Outcome::SolveFailed { failure };
                    fit.min_pivot = Some(min_pivot);
                    return Ok(Fit::Ended(Box::new(fit)));
                }
                Program::Inconsistent { .. } | Program::Infeasible { .. } => {
                    fit.outcome = Outcome::SolveFailed {
                        failure: SolveFailure::Stopped,
                    };
                    fit.min_pivot = Some(min_pivot);
                    return Ok(Fit::Ended(Box::new(fit)));
                }
            };
            let moved = change(&held.coefficients, &next.coefficients);
            held = next;
            if moved <= control.tolerance {
                break;
            }
        }
        fit.min_pivot = Some(min_pivot);
    }
    solution.coefficients = held.coefficients;
    fit.solution = Some(solution);
    fit.rows = Some(RowValues {
        slacks: held.slacks,
        multipliers: held.multipliers,
    });
    Ok(Fit::Ended(Box::new(fit)))
}

/// The robustness weight of every row at `coefficients`, one vector per
/// block: one inside the block's threshold, and the threshold over the
/// residual's size outside it. `scales` gives each block's scale and
/// threshold.
fn robustness(system: &System<'_>, coefficients: &[f64], scales: &[(f64, f64)]) -> Vec<Vec<f64>> {
    system
        .residuals(coefficients)
        .iter()
        .zip(scales)
        .map(|(residuals, (_, threshold))| {
            residuals
                .iter()
                .map(|residual| {
                    let size = residual.abs();
                    if size <= *threshold {
                        1.0
                    } else {
                        threshold / size
                    }
                })
                .collect()
        })
        .collect()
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
        rows: None,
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
        rows: None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::Sequence;
    use super::super::system::Block;
    use super::*;
    use crate::terms::NaturalCubic;

    fn control(max_iterations: u32) -> SolveControl {
        SolveControl {
            tolerance: 1e-10,
            max_iterations,
            min_pivot: 1e-10,
            feasibility_tolerance: 1e-9,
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
        free(&system, loss, control)
    }

    /// The fit of `system` with no row.
    fn free(system: &System<'_>, loss: &Loss, control: &SolveControl) -> ProblemSolve {
        match solve_problem(system, loss, control, &[]).expect("finite") {
            Fit::Ended(fit) => *fit,
            Fit::Refused(refusal) => panic!("no row to refuse: {refusal:?}"),
        }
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
        let fit = free(&system, &Loss::Squared {}, &control(5));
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
        let together = free(&system, &loss, &control);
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

    /// One problem with rows: what a `System` borrows, and the rows.
    struct Held {
        design: Vec<f64>,
        response: Vec<f64>,
        weights: Vec<f64>,
        penalty: Vec<f64>,
        rows: Vec<Row>,
    }

    impl Held {
        /// The fit without the rows, and what the fit under them found.
        fn fits(&self, loss: &Loss, control: &SolveControl) -> (ProblemSolve, Result<Fit>) {
            let system = System::new(
                dense(&self.design, &self.response, &self.weights),
                &self.penalty,
                control.min_pivot,
            )
            .expect("finite")
            .expect("scaled");
            (
                free(&system, loss, control),
                solve_problem(&system, loss, control, &self.rows),
            )
        }

        /// `coefficients' theta - bound` of every row.
        fn slacks(&self, theta: &[f64]) -> Vec<f64> {
            self.rows
                .iter()
                .map(|row| {
                    let value: f64 = row.coefficients.iter().zip(theta).map(|(a, b)| a * b).sum();
                    value - row.bound
                })
                .collect()
        }
    }

    const HUBER: Loss = Loss::Huber {
        multiple: 1.345,
        floor: 0.5,
        burn_in: 5,
    };

    fn ended(fit: Result<Fit>) -> ProblemSolve {
        match fit.expect("a solve that finishes") {
            Fit::Ended(fit) => *fit,
            Fit::Refused(refusal) => panic!("refused: {refusal:?}"),
        }
    }

    /// The five knots of [`dipping`]'s spline and the thirty points of its
    /// grid.
    fn dipping_basis() -> (NaturalCubic, Vec<f64>) {
        let basis = NaturalCubic::new(&[1.0, 3.0, 5.0, 7.0, 10.0]).expect("increasing knots");
        let grid = (0..30)
            .map(|index| 0.6 + 10.8 * f64::from(index) / 29.0)
            .collect();
        (basis, grid)
    }

    /// A spline on five knots through sixty rows that rise, dip in the
    /// middle and rise again, three of them far off the curve, with the rows
    /// `rows_of` gives on a grid of thirty points.
    fn dipping(rows_of: fn(&NaturalCubic, &[f64]) -> Vec<Row>) -> Held {
        let (basis, grid) = dipping_basis();
        let mut sequence = Sequence(7);
        let (mut design, mut response) = (Vec::new(), Vec::new());
        let mut row = vec![0.0; basis.width()];
        for index in 0..60 {
            let x = 0.6 + 10.8 * f64::from(index) / 59.0;
            basis.row(x, &mut row);
            design.extend_from_slice(&row);
            let dip = -45.0 * (-(x - 6.0) * (x - 6.0) / 2.0).exp();
            let off = match index {
                11 => 80.0,
                30 => -70.0,
                47 => 90.0,
                _ => 0.0,
            };
            response.push(70.0 + 28.0 * (1.0 + x).ln() + dip + 2.0 * sequence.next() + off);
        }
        Held {
            penalty: basis.penalty().iter().map(|value| 0.5 * value).collect(),
            weights: vec![1.0; response.len()],
            rows: rows_of(&basis, &grid),
            design,
            response,
        }
    }

    /// The spline does not fall between neighbouring grid points.
    fn rising(basis: &NaturalCubic, grid: &[f64]) -> Vec<Row> {
        let width = basis.width();
        let (mut left, mut right) = (vec![0.0; width], vec![0.0; width]);
        grid.windows(2)
            .map(|pair| {
                basis.row(pair[0], &mut left);
                basis.row(pair[1], &mut right);
                Row {
                    coefficients: right.iter().zip(&left).map(|(a, b)| a - b).collect(),
                    bound: 0.0,
                    equality: false,
                }
            })
            .collect()
    }

    /// The spline stays at or below ten thousand at every grid point, which
    /// no fit of [`dipping`] comes near.
    fn loosely_capped(basis: &NaturalCubic, grid: &[f64]) -> Vec<Row> {
        let mut row = vec![0.0; basis.width()];
        grid.iter()
            .map(|x| {
                basis.row(*x, &mut row);
                Row {
                    coefficients: row.iter().map(|value| -value).collect(),
                    bound: -1e4,
                    equality: false,
                }
            })
            .collect()
    }

    /// A problem close to the pivot threshold: two of its four columns
    /// differ by three parts in a hundred thousand, the responses are the
    /// size of a spread in basis points with two of them far off, and five
    /// fitted values are held within sixty of what was observed.
    fn collinear() -> Held {
        let mut sequence = Sequence(4242);
        let (width, observations) = (4, 24);
        let mut design = Vec::new();
        for _ in 0..observations {
            let shared = sequence.next();
            design.extend([
                shared,
                shared + 3e-5 * sequence.next(),
                sequence.next(),
                sequence.next(),
            ]);
        }
        let response: Vec<f64> = (0..observations)
            .map(|index| {
                let off = if index % 11 == 3 { 900.0 } else { 0.0 };
                250.0 + 150.0 * sequence.next() + off
            })
            .collect();
        let rows = (0..5)
            .map(|row| Row {
                coefficients: design[row * width..(row + 1) * width].to_vec(),
                bound: response[row] - 60.0,
                equality: false,
            })
            .collect();
        Held {
            penalty: vec![0.0; width * width],
            weights: vec![1.0; observations],
            design,
            response,
            rows,
        }
    }

    fn solve_control(tolerance: f64, max_iterations: u32, feasibility: f64) -> SolveControl {
        SolveControl {
            tolerance,
            max_iterations,
            min_pivot: 1e-10,
            feasibility_tolerance: feasibility,
        }
    }

    #[test]
    fn a_robust_fit_under_rows_reaches_its_fixed_point_at_every_tolerance() {
        let held = dipping(rising);
        for tolerance in [1e-6, 1e-8, 1e-10, 1e-12] {
            let control = solve_control(tolerance, 100, 1e-9);
            let (free, fit) = held.fits(&HUBER, &control);
            let fit = ended(fit);
            assert_eq!(free.outcome, Outcome::Converged {});
            assert_eq!(fit.outcome, Outcome::Converged {}, "at {tolerance:e}");

            // Without the rows the curve falls through the dip.
            let unheld = held.slacks(&free.solution.as_ref().expect("converged").coefficients);
            assert!(unheld.iter().any(|slack| *slack < -1.0), "{unheld:?}");

            // Under them it does not, and it is flat somewhere.
            let solution = fit.solution.as_ref().expect("converged");
            let rows = fit.rows.as_ref().expect("rows");
            assert!(rows.slacks.iter().all(|slack| *slack >= -1e-9));
            assert!(rows.slacks.iter().any(|slack| slack.abs() <= 1e-9));
            for (reported, direct) in rows.slacks.iter().zip(held.slacks(&solution.coefficients)) {
                assert!(
                    (reported - direct).abs() < 1e-9,
                    "{reported} against {direct}"
                );
            }
            // A row that does not bind carries no more than the residue the
            // solver leaves on it.
            for (slack, multiplier) in rows.slacks.iter().zip(&rows.multipliers) {
                assert!(*multiplier >= 0.0);
                assert!(
                    slack.abs() <= 1e-9 || *multiplier <= 1e-9,
                    "{slack} {multiplier}"
                );
            }

            // The thresholds are the ones the first fit froze, and the
            // solves of both phases are counted.
            assert_eq!(fit.scales, free.scales);
            assert!(fit.iterations > free.iterations);
            assert!(fit.iterations < control.max_iterations);

            // A fixed point: reweighting at the fit and holding the rows
            // again moves no coefficient by more than the tolerance.
            let system = System::new(
                dense(&held.design, &held.response, &held.weights),
                &held.penalty,
                control.min_pivot,
            )
            .expect("finite")
            .expect("scaled");
            let robust = robustness(
                &system,
                &solution.coefficients,
                fit.scales.as_ref().expect("huber"),
            );
            let Solve::Solved(again) = system.solve(Some(&robust)).expect("finite") else {
                panic!("identified at the fit")
            };
            let Program::Solved(next) = constrain(&again, &held.rows, 1e-9).expect("finishes")
            else {
                panic!("feasible at the fit")
            };
            let moved = change(&solution.coefficients, &next.coefficients);
            assert!(moved <= tolerance, "moved {moved:e} at {tolerance:e}");
        }
    }

    #[test]
    fn rows_the_fit_already_satisfies_leave_it_unchanged_to_the_bit() {
        let held = dipping(loosely_capped);
        for loss in [HUBER, Loss::Squared {}] {
            let (free, fit) = held.fits(&loss, &solve_control(1e-8, 100, 1e-9));
            let fit = ended(fit);
            let (free_solution, solution) = (
                free.solution.as_ref().expect("converged"),
                fit.solution.as_ref().expect("converged"),
            );
            let bits = |values: &[f64]| {
                values
                    .iter()
                    .map(|value| value.to_bits())
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                bits(&solution.coefficients),
                bits(&free_solution.coefficients)
            );
            assert_eq!(fit.iterations, free.iterations);
            assert_eq!(fit.scales, free.scales);
            assert_eq!(fit.min_pivot, free.min_pivot);
            let rows = fit.rows.expect("rows");
            assert!(rows.slacks.iter().all(|slack| *slack > 9_000.0));
            assert!(rows.multipliers.iter().all(|multiplier| *multiplier == 0.0));
        }
    }

    #[test]
    fn squared_loss_under_rows_is_one_constrained_solve() {
        let held = dipping(rising);
        let (free, fit) = held.fits(&Loss::Squared {}, &solve_control(1e-8, 100, 1e-9));
        let fit = ended(fit);
        assert_eq!(fit.outcome, Outcome::Converged {});
        assert_eq!((free.iterations, fit.iterations), (0, 0));
        assert!(fit.scales.is_none());
        let rows = fit.rows.expect("rows");
        assert!(rows.slacks.iter().all(|slack| *slack >= -1e-9));
        assert!(rows.slacks.iter().any(|slack| slack.abs() <= 1e-9));
    }

    #[test]
    fn the_two_phases_share_one_budget() {
        let held = dipping(rising);
        let enough = solve_control(1e-8, 100, 1e-9);
        let (free, fit) = held.fits(&HUBER, &enough);
        let needed = ended(fit).iterations;
        assert!(free.iterations < needed);

        // One solve short of what both phases need: the first converges and
        // the second runs out.
        let short = solve_control(1e-8, needed - 1, 1e-9);
        let (free, fit) = held.fits(&HUBER, &short);
        let fit = ended(fit);
        assert_eq!(free.outcome, Outcome::Converged {});
        assert_eq!(fit.outcome, Outcome::NotConverged {});
        assert_eq!(fit.iterations, needed - 1);
        assert!(fit.solution.is_none());
        assert!(fit.rows.is_none());
        assert_eq!(fit.scales, free.scales);
        assert!(fit.min_pivot.is_some());
    }

    #[test]
    fn near_the_pivot_threshold_a_loose_stop_test_is_met_and_a_tight_one_runs_out() {
        // The smallest pivot is a few times the threshold, and the
        // coefficients on the two near-equal columns are in the hundreds of
        // thousands.
        let held = collinear();
        let (free, fit) = held.fits(&HUBER, &solve_control(1e-6, 200, 1e-6));
        let fit = ended(fit);
        assert_eq!(free.outcome, Outcome::Converged {});
        assert_eq!(fit.outcome, Outcome::Converged {});
        assert!(fit.min_pivot.expect("solved") < 1e-8);
        let rows = fit.rows.expect("rows");
        assert!(rows.slacks.iter().all(|slack| *slack >= -1e-6));
        assert!(rows.slacks.iter().any(|slack| slack.abs() <= 1e-6));

        // The loop under rows converges linearly here and far more slowly
        // than without them: a stop test of 1e-10 is past a budget of 400.
        let (_, fit) = held.fits(&HUBER, &solve_control(1e-10, 400, 1e-6));
        let fit = ended(fit);
        assert_eq!(fit.outcome, Outcome::NotConverged {});
        assert_eq!(fit.iterations, 400);
        assert!(fit.solution.is_none());
    }

    #[test]
    fn a_feasibility_tolerance_below_the_arithmetic_is_met_or_is_a_failed_solve() {
        // With coefficients near 4e5, a slack is known to a few parts in
        // 1e10: a tolerance of 1e-9 is at the edge of what a solve can
        // show. On the target this was written on the solve leaves one row
        // at -1.1e-9 and the solve fails; whichever way it falls, no fit is
        // returned with a row outside the tolerance.
        let held = collinear();
        for tolerance in [1e-6, 1e-8] {
            let (_, fit) = held.fits(&HUBER, &solve_control(tolerance, 400, 1e-9));
            let Fit::Ended(fit) = fit.expect("an outcome") else {
                panic!("the rows are feasible")
            };
            match fit.rows {
                Some(rows) => assert!(rows.slacks.iter().all(|slack| *slack >= -1e-9)),
                None => {
                    assert!(fit.solution.is_none());
                    assert!(
                        matches!(
                            fit.outcome,
                            Outcome::SolveFailed { .. } | Outcome::NotConverged {}
                        ),
                        "{:?}",
                        fit.outcome
                    );
                }
            }
        }
    }

    #[test]
    fn rows_no_point_satisfies_are_refused() {
        let (basis, _) = dipping_basis();
        let mut at_two = vec![0.0; basis.width()];
        basis.row(2.0, &mut at_two);
        let row = |sign: f64, bound: f64, equality: bool| Row {
            coefficients: at_two.iter().map(|value| sign * value).collect(),
            bound,
            equality,
        };
        let mut held = dipping(rising);

        // At least 10 and at most 0 at one point.
        held.rows = vec![row(1.0, 10.0, false), row(-1.0, 0.0, false)];
        let (_, fit) = held.fits(&HUBER, &solve_control(1e-8, 100, 1e-9));
        assert!(matches!(
            fit.expect("finishes"),
            Fit::Refused(Refusal::Infeasible { row: 0 | 1 })
        ));

        // Equal to 10 and equal to 20 at one point.
        held.rows = vec![row(1.0, 10.0, true), row(1.0, 20.0, true)];
        let (_, fit) = held.fits(&Loss::Squared {}, &solve_control(1e-8, 100, 1e-9));
        assert!(matches!(
            fit.expect("finishes"),
            Fit::Refused(Refusal::Inconsistent { row: 1 })
        ));
    }

    #[test]
    fn a_problem_the_data_does_not_identify_is_not_tried_with_its_rows() {
        // Two equal columns and no penalty.
        let design = [1.0, 1.0, 2.0, 2.0, 3.0, 3.0];
        let (response, weights, penalty) = ([1.0, 2.0, 4.0], [1.0; 3], [0.0; 4]);
        let system = System::new(dense(&design, &response, &weights), &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        let rows = [Row {
            coefficients: vec![1.0, 0.0],
            bound: 0.0,
            equality: false,
        }];
        let control = solve_control(1e-8, 100, 1e-9);
        let fit = ended(solve_problem(&system, &Loss::Squared {}, &control, &rows));
        assert!(matches!(fit.outcome, Outcome::Unidentified { .. }));
        assert!(fit.solution.is_none());
        assert!(fit.rows.is_none());
    }

    #[test]
    fn the_change_is_relative_to_the_largest_coefficient() {
        assert_eq!(change(&[0.0, 0.0], &[0.0, 0.0]), 0.0);
        assert!((change(&[100.0, 1.0], &[100.0, 1.5]) - 0.005).abs() < 1e-15);
    }
}
