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

use finstack_quant_core::{
    Error, Result,
    math::scaled::{ScaledFloat, huber_weight},
};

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

impl ProblemSolve {
    /// A converged fit with no row held.
    fn converged(solution: Solution, iterations: u32, scales: Option<Vec<(f64, f64)>>) -> Self {
        Self {
            outcome: Outcome::Converged {},
            min_pivot: Some(solution.min_pivot),
            solution: Some(solution),
            iterations,
            scales,
            rows: None,
        }
    }

    /// A fit that ended at a matrix the data cannot identify, with `pivot`
    /// the pivot that failed.
    pub(crate) fn unidentified(
        iterations: u32,
        scales: Option<Vec<(f64, f64)>>,
        pivot: f64,
    ) -> Self {
        Self {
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
        Solve::Unidentified { pivot } => return Ok(ProblemSolve::unidentified(0, None, pivot)),
    };
    let Loss::Huber {
        multiple,
        floor,
        burn_in,
    } = loss
    else {
        return Ok(ProblemSolve::converged(start, 0, None));
    };

    // Each block's scale with the threshold it gives.
    let with_thresholds = |scales: &[f64]| -> Result<Vec<(f64, f64)>> {
        scales
            .iter()
            .map(|scale| {
                let cutoff = multiple * scale;
                if !cutoff.is_finite() {
                    return Err(Error::Internal(
                        "Huber threshold cannot be reported in binary64".into(),
                    ));
                }
                Ok((*scale, floor.max(cutoff)))
            })
            .collect()
    };
    let block_scales = |coefficients: &[f64]| -> Vec<f64> {
        system
            .residuals(coefficients)
            .iter_mut()
            .zip(system.blocks())
            .map(|(residuals, block)| residual_scale(residuals, block.weights))
            .collect()
    };
    let mut min_pivot = start.min_pivot;
    let mut current = start.coefficients;
    let mut scales = block_scales(&current);
    for iteration in 1..=control.max_iterations {
        let robust = robustness(system, &current, &with_thresholds(&scales)?)?;
        let solution = match system.solve(Some(&robust))? {
            Solve::Solved(solution) => solution,
            Solve::Unidentified { pivot } => {
                return Ok(ProblemSolve::unidentified(
                    iteration,
                    Some(with_thresholds(&scales)?),
                    pivot,
                ));
            }
        };
        min_pivot = min_pivot.min(solution.min_pivot);
        if iteration <= *burn_in {
            scales = block_scales(&solution.coefficients);
        } else if change(&current, &solution.coefficients) <= control.tolerance {
            let mut solve =
                ProblemSolve::converged(solution, iteration, Some(with_thresholds(&scales)?));
            solve.min_pivot = Some(min_pivot);
            return Ok(solve);
        }
        current = solution.coefficients;
    }
    Ok(ProblemSolve {
        outcome: Outcome::NotConverged {},
        solution: None,
        iterations: control.max_iterations,
        scales: Some(with_thresholds(&scales)?),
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
            let robust = robustness(system, &held.coefficients, &scales)?;
            solution = match system.solve(Some(&robust))? {
                Solve::Solved(solution) => solution,
                Solve::Unidentified { pivot } => {
                    let ended = ProblemSolve::unidentified(fit.iterations, Some(scales), pivot);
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
fn robustness(
    system: &System<'_>,
    coefficients: &[f64],
    scales: &[(f64, f64)],
) -> Result<Vec<Vec<f64>>> {
    // Residuals are needed only once. Keep the original block and row
    // order, replacing each residual with its IRLS weight in place.
    let mut weights = system.residuals(coefficients);
    for (block, (_, threshold)) in weights.iter_mut().zip(scales) {
        let threshold = ScaledFloat::new(*threshold);
        for value in block {
            *value = huber_weight(*value, threshold)?;
        }
    }
    Ok(weights)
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

#[cfg(test)]
mod tests {
    use super::super::fixtures::Sequence;
    use super::super::system::Block;
    use super::*;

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
    fn unreportable_frozen_threshold_fails() {
        // The lower median of absolute centered residuals is 2. A cutoff
        // of MAX times the consistent scale cannot be stored in this fit.
        let response = [-2., 0., 2.];
        let control = control(10);
        let system = System::new(
            dense(&[1.; 3], &response, &[1.; 3]),
            &[0.],
            control.min_pivot,
        )
        .unwrap()
        .unwrap();
        let loss = Loss::Huber {
            multiple: f64::MAX,
            floor: 0.1,
            burn_in: 0,
        };
        assert!(
            matches!(solve_problem(&system, &loss,&control,&[]),Err(Error::Internal(msg)) if msg.contains("threshold"))
        );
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
        // Weighted lower MAD and the root of the clipped score, offline.
        assert!((theta - 0.07125991428571551).abs() < 1e-9);
        assert!((scale - 0.29652).abs() < 1e-14);
        assert!((threshold - 0.3988194).abs() < 1e-15);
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
        for (block, response, theta, scale, limit) in [
            (0, quiet.as_slice(), 0.07125991428571551, 0.29652, 0.3988194),
            (1, loud.as_slice(), 14.125991428571552, 29.652, 39.88194),
        ] {
            let alone = location(response, &loss, &control);
            assert!((scales[block].0 - scale).abs() < 1e-12);
            assert!((scales[block].1 - limit).abs() < 1e-12);
            assert!((coefficients[block] - theta).abs() < 1e-8);
            assert!((constant(&alone) - theta).abs() < 1e-8);
            assert_eq!(scales[block], scale_and_threshold(&alone));
        }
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
    }
    fn close(actual: &[f64], expected: &[f64], tolerance: f64) {
        assert_eq!(actual.len(), expected.len());
        for (value, reference) in actual.iter().zip(expected) {
            assert!(
                (value - reference).abs() <= tolerance,
                "{value} vs {reference}, tolerance {tolerance}"
            );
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

    // SciPy natural cubic cardinal rows and exact span-wise curvature
    // integrals, separated from the low-level optimizer.
    #[derive(serde::Deserialize)]
    struct Inputs {
        design: Vec<f64>,
        response: Vec<f64>,
        penalty: Vec<f64>,
        rising: Vec<Vec<f64>>,
        caps: Vec<Vec<f64>>,
    }
    fn dipping(capped: bool) -> Held {
        let panel: Inputs =
            serde_json::from_str(include_str!("../../tests/data/checks/robust_spline.json"))
                .unwrap();
        let (rows, bound) = if capped {
            (panel.caps, -1e4)
        } else {
            (panel.rising, 0.)
        };
        Held {
            design: panel.design,
            response: panel.response,
            penalty: panel.penalty,
            weights: vec![1.; 60],
            rows: rows
                .into_iter()
                .map(|coefficients| Row {
                    coefficients,
                    bound,
                    equality: false,
                })
                .collect(),
        }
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
        let held = dipping(false);
        // Independent frozen-MAD Huber optima from NumPy weighted regression
        // with a SciPy nonnegative least-squares dual. Absolute envelopes account
        // for the requested relative stopping accuracy at a 150 bp scale.
        for (tolerance, amount_tol, dual_tol) in [
            (1e-6, 0.001, 0.01),
            (1e-8, 1e-5, 1e-4),
            (1e-10, 1e-7, 1e-6),
            (1e-12, 1e-9, 1e-8),
        ] {
            let control = solve_control(tolerance, 100, 1e-9);
            let (free, fit) = held.fits(&HUBER, &control);
            let fit = ended(fit);
            assert_eq!(free.outcome, Outcome::Converged {});
            assert_eq!(fit.outcome, Outcome::Converged {});
            let rows = fit.rows.as_ref().expect("rows");
            assert!(rows.slacks.iter().all(|s| *s >= -1e-9));
            assert!(rows.multipliers.iter().all(|m| *m >= 0.));
            assert!(fit.iterations > free.iterations && fit.iterations < 100);
            for outcome in [&free, &fit] {
                let (s, t) = scale_and_threshold(outcome);
                assert!((s - 7.056121812793414).abs() < 1e-9);
                assert!((t - 9.490483838207142).abs() < 1e-9);
            }
            close(
                &free.solution.unwrap().coefficients,
                &[
                    88.27642098881866,
                    111.17716917015089,
                    89.74687121341367,
                    107.19905514965487,
                    135.97572127970025,
                ],
                amount_tol,
            );
            close(
                &fit.solution.unwrap().coefficients,
                &[
                    91.15208341495025,
                    101.51118424442753,
                    102.79548175156503,
                    111.53200188308949,
                    135.5066832660955,
                ],
                amount_tol,
            );
            close(
                &rows.slacks,
                &[
                    2.4598506291809166,
                    2.4452374423701855,
                    2.3429610338424176,
                    2.130241666564075,
                    1.8070718585834928,
                    1.3734516099007328,
                    0.8382732909822543,
                    0.3611727364438231,
                    0.08023067489008895,
                    0.0,
                    0.1204807117734994,
                    0.4414051505295191,
                    0.893678575555124,
                    1.3165831253871794,
                    1.687318477752516,
                    2.0058846326511244,
                    2.272281590082944,
                    2.4889234213219993,
                    2.6728267442880647,
                    2.831307228765797,
                    2.9643932142471003,
                    3.0720847007319425,
                    3.1543816882204236,
                    3.211284176712457,
                    3.242792166207998,
                    3.2507581587238086,
                    3.250817211072599,
                    3.2508172110726044,
                    3.250817211072606,
                ],
                amount_tol,
            );
            close(
                &rows.multipliers,
                &[
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    354.5012589531633,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ],
                dual_tol,
            );
        }
    }

    #[test]
    fn rows_the_fit_already_satisfies_leave_it_unchanged_to_the_bit() {
        let held = dipping(true);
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
        let held = dipping(false);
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
        let held = dipping(false);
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
        let row = |coefficients: Vec<f64>, bound: f64, equality: bool| Row {
            coefficients,
            bound,
            equality,
        };
        let mut held = dipping(false);

        // At least 10 and at most 0 at one point.
        held.rows = vec![
            row(
                vec![
                    0.39964788732394363,
                    0.7271126760563381,
                    -0.15845070422535212,
                    0.0352112676056338,
                    -0.0035211267605633804,
                ],
                10.0,
                false,
            ),
            row(
                vec![
                    -0.39964788732394363,
                    -0.7271126760563381,
                    0.15845070422535212,
                    -0.0352112676056338,
                    0.0035211267605633804,
                ],
                0.0,
                false,
            ),
        ];
        let (_, fit) = held.fits(&HUBER, &solve_control(1e-8, 100, 1e-9));
        assert!(matches!(
            fit.expect("finishes"),
            Fit::Refused(Refusal::Infeasible { row: 0 | 1 })
        ));

        // Equal to 10 and equal to 20 at one point.
        held.rows = vec![
            row(
                vec![
                    0.39964788732394363,
                    0.7271126760563381,
                    -0.15845070422535212,
                    0.0352112676056338,
                    -0.0035211267605633804,
                ],
                10.0,
                true,
            ),
            row(
                vec![
                    0.39964788732394363,
                    0.7271126760563381,
                    -0.15845070422535212,
                    0.0352112676056338,
                    -0.0035211267605633804,
                ],
                20.0,
                true,
            ),
        ];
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
