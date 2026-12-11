//! Early-exercise constraints for the 1D PDE solver.
//!
//! American exercise is enforced inside every implicit solve by the penalty
//! method of Forsyth and Vetzal (2002, "Quadratic convergence for valuing
//! American options using a penalty method", SIAM J. Sci. Comput. 23(6)).
//! Each step solves
//!
//! ```text
//! (I - alpha*A + P) u = rhs + P * payoff,   P = diag(alpha / tol where u < payoff)
//! ```
//!
//! and repeats with the penalty set taken from the new solution until that set
//! stops changing, so the constraint holds at the new time level of the
//! implicit step. Projecting the unconstrained solution onto the payoff after
//! each step instead (an explicit operator split) is only first order in time.
//!
//! Bermudan exercise is a maximum against the payoff on each exercise date,
//! which is the contract itself rather than an approximation of it.

use super::operator::{PenalizedSolveParams, TridiagOperator};
use finstack_quant_core::{Error, Result};

/// Penalty per unit of implicit weight, Forsyth and Vetzal's `1/tol`: a node
/// below the payoff gets `alpha / PENALTY_TOLERANCE` on its diagonal. The
/// residual of a step grows with `alpha`, so the constraint error it leaves
/// (residual over penalty, about rate x strike x tolerance) does not depend
/// on the step, and the residual's sign, which decides when a node leaves the
/// exercise region, stays well clear of rounding. A fixed penalty large
/// enough to clamp exactly hides that sign: nodes then never leave the
/// exercise region as the boundary moves.
const PENALTY_TOLERANCE: f64 = 1e-8;

/// Iteration cap for the penalized solve; the exercise set usually settles in
/// two or three solves (Forsyth and Vetzal report finite termination).
const MAX_PENALTY_ITERATIONS: usize = 50;

/// Largest change between successive penalized solves, relative to
/// `max(1, |u|)`, that counts as settled. A node sitting on the payoff to
/// within the penalty residual can flip in and out of the penalized set
/// without moving the solution; this stops the iteration there, as Forsyth
/// and Vetzal's change test does.
const PENALTY_CHANGE_TOLERANCE: f64 = 1e-11;

/// Band above the payoff, relative to `max(1, |payoff|)`, within which a
/// penalized node stays penalized, so a node sitting on the free boundary to
/// within rounding does not toggle.
const PENALTY_TIE: f64 = 1e-12;

/// Reusable scratch buffers for [`EarlyExercise::penalized_solve_with_scratch`].
#[derive(Debug, Clone)]
pub(crate) struct PenaltyScratch {
    active: Vec<bool>,
    previous: Vec<f64>,
    inv_d: Vec<f64>,
    y_fwd: Vec<f64>,
}

impl PenaltyScratch {
    /// Allocate scratch sized for `n` interior nodes.
    pub(crate) fn new(n: usize) -> Self {
        Self {
            active: vec![false; n],
            previous: vec![0.0; n],
            inv_d: vec![0.0; n],
            y_fwd: vec![0.0; n],
        }
    }

    fn ensure_len(&mut self, n: usize) {
        if self.active.len() != n {
            self.active.resize(n, false);
            self.previous.resize(n, 0.0);
            self.inv_d.resize(n, 0.0);
            self.y_fwd.resize(n, 0.0);
        }
    }
}

/// Early-exercise constraint for the 1D solver.
#[derive(Debug, Clone)]
pub(crate) struct EarlyExercise {
    /// Intrinsic payoff value at each interior grid node.
    payoff_values: Vec<f64>,
    /// Exercise schedule (American = every time level, Bermudan = listed times).
    pub(crate) exercise_type: ExerciseType,
}

/// Exercise schedule type.
#[derive(Debug, Clone)]
pub(crate) enum ExerciseType {
    /// Exercisable at every time level, enforced inside each implicit solve.
    American,
    /// Exercisable only at specified times (must align with time grid).
    Bermudan {
        /// Exercise times (year fractions from valuation date).
        exercise_times: Vec<f64>,
    },
}

impl EarlyExercise {
    /// Create an American exercise constraint.
    ///
    /// # Arguments
    ///
    /// * `payoff_values` — intrinsic value at each interior grid node
    pub(crate) fn american(payoff_values: Vec<f64>) -> Self {
        Self {
            payoff_values,
            exercise_type: ExerciseType::American,
        }
    }

    /// Create a Bermudan exercise constraint.
    ///
    /// # Arguments
    ///
    /// * `payoff_values` — intrinsic value at each interior grid node
    /// * `exercise_times` — times at which exercise is allowed
    pub(crate) fn bermudan(payoff_values: Vec<f64>, exercise_times: Vec<f64>) -> Self {
        Self {
            payoff_values,
            exercise_type: ExerciseType::Bermudan { exercise_times },
        }
    }

    /// Whether exercise is enforced inside every implicit solve.
    pub(crate) fn is_american(&self) -> bool {
        matches!(self.exercise_type, ExerciseType::American)
    }

    /// Check whether a Bermudan exercise date falls on time `t`.
    pub(crate) fn is_exercise_time(&self, t: f64) -> bool {
        match &self.exercise_type {
            ExerciseType::American => true,
            ExerciseType::Bermudan { exercise_times } => {
                exercise_times.iter().any(|&et| (et - t).abs() < 1e-10)
            }
        }
    }

    /// Check the obstacle shape before any state is changed.
    pub(crate) fn validate(&self, interior_nodes: usize) -> Result<()> {
        if self.payoff_values.len() != interior_nodes {
            return Err(Error::Validation(format!(
                "exercise payoff length {} does not match {interior_nodes} interior nodes",
                self.payoff_values.len()
            )));
        }
        if let Some(index) = self
            .payoff_values
            .iter()
            .position(|value| !value.is_finite())
        {
            return Err(Error::Validation(format!(
                "non-finite exercise payoff at interior node {index}"
            )));
        }
        Ok(())
    }

    /// Exercise on a Bermudan date: replace each value by the larger of it and
    /// the payoff.
    pub(crate) fn project(&self, u: &mut [f64]) -> Result<()> {
        self.validate(u.len())?;
        if let Some(index) = u.iter().position(|value| !value.is_finite()) {
            return Err(Error::Validation(format!(
                "non-finite exercise continuation at interior node {index}"
            )));
        }
        for (value, &payoff) in u.iter_mut().zip(&self.payoff_values) {
            *value = value.max(payoff);
        }
        Ok(())
    }

    /// Every transition between exercise (`u <= payoff`) and continuation
    /// (`u > payoff`). Each index is the higher-coordinate node of the adjacent
    /// pair straddling a transition; a grid entirely in one region has none.
    #[cfg(test)]
    pub(crate) fn boundaries(&self, u: &[f64]) -> Vec<usize> {
        (1..u.len())
            .filter(|&i| (u[i - 1] > self.payoff_values[i - 1]) != (u[i] > self.payoff_values[i]))
            .collect()
    }

    /// Record every transition between exercise (`u <= payoff`) and continuation
    /// (`u > payoff`) directly into `out` without allocating an intermediate `Vec`.
    pub(crate) fn record_boundaries(
        &self,
        u: &[f64],
        grid_points: &[f64],
        t: f64,
        out: &mut Vec<(f64, f64)>,
    ) {
        if u.len() < 2 {
            return;
        }
        let mut prev_cont = u[0] > self.payoff_values[0];
        for i in 1..u.len() {
            let curr_cont = u[i] > self.payoff_values[i];
            if prev_cont != curr_cont {
                out.push((t, grid_points[i + 1]));
            }
            prev_cont = curr_cont;
        }
    }

    /// Solve one implicit step under the American constraint using pre-validated
    /// obstacle inputs and caller-owned [`PenaltyScratch`].
    pub(crate) fn penalized_solve_with_scratch(
        &self,
        op: &TridiagOperator,
        alpha: f64,
        rhs: &[f64],
        u: &mut [f64],
        scratch: &mut PenaltyScratch,
    ) -> Result<()> {
        let n = u.len();
        debug_assert_eq!(self.payoff_values.len(), n);
        scratch.ensure_len(n);

        for ((act, &value), &payoff) in scratch
            .active
            .iter_mut()
            .zip(u.iter())
            .zip(&self.payoff_values)
        {
            *act = value < payoff;
        }

        let penalty = alpha / PENALTY_TOLERANCE;
        let mut start_row = 0_usize;

        for iteration in 0..MAX_PENALTY_ITERATIONS {
            op.solve_penalized_into(
                PenalizedSolveParams {
                    alpha,
                    penalty,
                    active: &scratch.active,
                    payoff: &self.payoff_values,
                    rhs,
                    start_row,
                },
                u,
                &mut scratch.inv_d,
                &mut scratch.y_fwd,
            )?;

            let mut first_diff: Option<usize> = None;
            for (i, ((&val, &payoff), active_slot)) in u
                .iter()
                .zip(&self.payoff_values)
                .zip(scratch.active.iter_mut())
                .enumerate()
            {
                let tie = PENALTY_TIE * payoff.abs().max(1.0);
                let was_active = *active_slot;
                let below = val < payoff || (was_active && val <= payoff + tie);
                if below != was_active {
                    if first_diff.is_none() {
                        first_diff = Some(i);
                    }
                    *active_slot = below;
                }
            }

            if first_diff.is_none() {
                return Ok(());
            }

            if iteration > 0 {
                let settled = u.iter().zip(&scratch.previous).all(|(&cur, &prev)| {
                    (cur - prev).abs() <= PENALTY_CHANGE_TOLERANCE * cur.abs().max(1.0)
                });
                if settled {
                    return Ok(());
                }
            }

            scratch.previous.copy_from_slice(u);
            if let Some(row) = first_diff {
                start_row = row;
            }
        }

        Err(Error::Internal(format!(
            "American exercise penalty set did not settle within {MAX_PENALTY_ITERATIONS} solves"
        )))
    }

    /// Solve one implicit step under the American constraint (standalone helper
    /// performing full input validation).
    #[cfg(test)]
    pub(crate) fn penalized_solve(
        &self,
        op: &TridiagOperator,
        alpha: f64,
        rhs: &[f64],
        u: &mut [f64],
    ) -> Result<()> {
        self.validate(u.len())?;
        if let Some(index) = u.iter().position(|value| !value.is_finite()) {
            return Err(Error::Validation(format!(
                "non-finite exercise continuation at interior node {index}"
            )));
        }
        let mut scratch = PenaltyScratch::new(u.len());
        self.penalized_solve_with_scratch(op, alpha, rhs, u, &mut scratch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pde::{BlackScholesPde, Grid1D};

    #[test]
    fn bermudan_respects_schedule() {
        let exercise = EarlyExercise::bermudan(vec![1.0, 1.0, 1.0], vec![0.5, 1.0]);
        assert!(exercise.is_exercise_time(0.5));
        assert!(exercise.is_exercise_time(1.0));
        assert!(!exercise.is_exercise_time(0.75));
    }

    #[test]
    fn bermudan_projection_takes_the_larger_value() {
        let exercise = EarlyExercise::bermudan(vec![5.0, 3.0, 1.0, 0.0], vec![1.0]);
        let mut u = vec![4.0, 3.5, 0.5, 1.0];
        exercise.project(&mut u).expect("valid values");
        assert_eq!(u, vec![5.0, 3.5, 1.0, 1.0]);
    }

    #[test]
    fn exercise_boundaries_cover_puts_calls_and_multiple_regions() {
        let put = EarlyExercise::american(vec![5.0, 4.0, 3.0, 2.0, 1.0, 0.0]);
        assert_eq!(put.boundaries(&[5.0, 4.0, 3.0, 2.5, 1.5, 0.5]), vec![3]);

        let call = EarlyExercise::american(vec![0.0, 0.0, 1.0, 2.0]);
        assert_eq!(call.boundaries(&[0.2, 0.5, 0.9, 1.8]), vec![2]);

        let multiple = EarlyExercise::american(vec![2.0; 5]);
        assert_eq!(multiple.boundaries(&[1.0, 3.0, 4.0, 1.0, 0.0]), vec![1, 3]);

        let payoff = EarlyExercise::american(vec![3.0, 2.0, 1.0]);
        assert!(payoff.boundaries(&[10.0, 9.0, 8.0]).is_empty());
        assert!(payoff.boundaries(&[0.1, 0.1, 0.1]).is_empty());
    }

    #[test]
    fn exercise_rejects_malformed_inputs_before_mutation() {
        let exercise = EarlyExercise::bermudan(vec![1.0, 2.0], vec![1.0]);
        let mut values = vec![0.0];
        assert!(matches!(
            exercise.project(&mut values),
            Err(Error::Validation(ref msg)) if msg.contains("payoff length 2") && msg.contains("1 interior")
        ));
        assert_eq!(values, vec![0.0]);

        let invalid = EarlyExercise::bermudan(vec![f64::NAN], vec![1.0]);
        assert!(matches!(
            invalid.project(&mut values),
            Err(Error::Validation(ref msg)) if msg.contains("non-finite exercise payoff at interior node 0")
        ));
        assert_eq!(values, vec![0.0]);
    }

    /// The penalized solve holds every node at or above the payoff up to the
    /// penalty residual, leaves continuation nodes on the unconstrained
    /// system, and settles.
    #[test]
    fn penalized_solve_enforces_the_payoff_floor() {
        let strike = 100.0_f64;
        let pde = BlackScholesPde {
            sigma: 0.2,
            rate: 0.04,
            dividend: 0.0,
            strike,
            is_call: false,
        };
        let grid = Grid1D::uniform(strike.ln() - 1.0, strike.ln() + 1.0, 41).expect("grid");
        let payoff: Vec<f64> = grid.points()[1..grid.n() - 1]
            .iter()
            .map(|&x| (strike - x.exp()).max(0.0))
            .collect();
        let op = TridiagOperator::assemble(&pde, &grid, 0.5);
        let exercise = EarlyExercise::american(payoff.clone());

        let alpha = 0.25;
        let mut rhs = op.apply_explicit(0.0, &payoff);
        op.add_implicit_corrections(alpha, &mut rhs);
        let mut u = payoff.clone();
        exercise
            .penalized_solve(&op, alpha, &rhs, &mut u)
            .expect("penalized solve settles");
        for (i, (&value, &floor)) in u.iter().zip(&payoff).enumerate() {
            assert!(
                value >= floor - 1e-6,
                "u[{i}] = {value} fell below the payoff {floor}"
            );
        }
        assert!(
            u.iter()
                .zip(&payoff)
                .any(|(&value, &floor)| value > floor + 1e-3),
            "deep out-of-the-money nodes keep continuation value"
        );
    }

    #[test]
    fn penalized_solve_prefix_reuse_matches_direct_shifted_thomas() {
        let strike = 100.0_f64;
        let pde = BlackScholesPde {
            sigma: 0.25,
            rate: 0.05,
            dividend: 0.01,
            strike,
            is_call: false,
        };
        let grid =
            Grid1D::sinh_concentrated(strike.ln() - 1.2, strike.ln() + 1.2, 51, strike.ln(), 0.15)
                .expect("grid");
        let n = grid.n_interior();
        let payoff: Vec<f64> = grid.points()[1..grid.n() - 1]
            .iter()
            .map(|&x| (strike - x.exp()).max(0.0))
            .collect();
        let op = TridiagOperator::assemble(&pde, &grid, 0.5);
        let alpha = 0.05;
        let penalty = alpha / PENALTY_TOLERANCE;
        let mut rhs = op.apply_explicit(0.0, &payoff);
        op.add_implicit_corrections(alpha, &mut rhs);

        // Two consecutive active sets that share a common prefix 0..18.
        let mut active1 = vec![false; n];
        for slot in active1.iter_mut().take(20) {
            *slot = true;
        }
        let mut active2 = active1.clone();
        active2[18] = false;
        active2[19] = false;
        active2[22] = true;

        let mut out_reused = vec![0.0; n];
        let mut inv_d = vec![0.0; n];
        let mut y_fwd = vec![0.0; n];
        op.solve_penalized_into(
            PenalizedSolveParams {
                alpha,
                penalty,
                active: &active1,
                payoff: &payoff,
                rhs: &rhs,
                start_row: 0,
            },
            &mut out_reused,
            &mut inv_d,
            &mut y_fwd,
        )
        .expect("first penalized solve");
        op.solve_penalized_into(
            PenalizedSolveParams {
                alpha,
                penalty,
                active: &active2,
                payoff: &payoff,
                rhs: &rhs,
                start_row: 18,
            },
            &mut out_reused,
            &mut inv_d,
            &mut y_fwd,
        )
        .expect("reused prefix penalized solve");

        let shift: Vec<f64> = active2
            .iter()
            .map(|&a| if a { penalty } else { 0.0 })
            .collect();
        let pen_rhs: Vec<f64> = rhs
            .iter()
            .zip(&shift)
            .zip(&payoff)
            .map(|((&r, &s), &p)| r + s * p)
            .collect();
        let mut out_direct = vec![0.0; n];
        let mut scratch = vec![0.0; n];
        op.solve_thomas_shifted_into(alpha, &shift, &pen_rhs, &mut out_direct, &mut scratch)
            .expect("direct shifted solve");

        for (i, (&got, &expected)) in out_reused.iter().zip(&out_direct).enumerate() {
            let tol = 1e-12 * expected.abs().max(1.0);
            assert!(
                (got - expected).abs() <= tol,
                "row {i}: reused={got} vs direct={expected}"
            );
        }
    }
}
