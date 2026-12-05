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

use super::operator::TridiagOperator;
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
    pub(crate) fn boundaries(&self, u: &[f64]) -> Vec<usize> {
        (1..u.len())
            .filter(|&i| (u[i - 1] > self.payoff_values[i - 1]) != (u[i] > self.payoff_values[i]))
            .collect()
    }

    /// Solve one implicit step under the American constraint.
    ///
    /// Solves `(I - alpha*A + P) u = rhs + P*payoff`, with `P` the penalty on
    /// the nodes below the payoff, and repeats from the new solution until
    /// the penalized set is unchanged or the solution stops moving.
    ///
    /// # Arguments
    ///
    /// * `op` - Operator at the new time level.
    /// * `alpha` - Implicit weight `theta * dt`.
    /// * `rhs` - Right-hand side of the unconstrained implicit system.
    /// * `u` - Values at the previous time level on entry, which seed the
    ///   penalized set; the constrained solution on return.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for a length mismatch or non-finite
    /// values, and [`Error::Internal`] for a degenerate pivot or a penalized
    /// set that does not settle within the iteration cap.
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
        let n = u.len();
        let mut active: Vec<bool> = u
            .iter()
            .zip(&self.payoff_values)
            .map(|(&value, &payoff)| value < payoff)
            .collect();
        let mut shift = vec![0.0; n];
        let mut penalized_rhs = vec![0.0; n];
        let mut scratch = vec![0.0; n];
        let mut previous = vec![0.0; n];
        let penalty = alpha / PENALTY_TOLERANCE;
        for iteration in 0..MAX_PENALTY_ITERATIONS {
            for i in 0..n {
                shift[i] = if active[i] { penalty } else { 0.0 };
                penalized_rhs[i] = rhs[i] + shift[i] * self.payoff_values[i];
            }
            previous.copy_from_slice(u);
            op.solve_thomas_shifted_into(alpha, &shift, &penalized_rhs, u, &mut scratch)?;
            let mut same_set = true;
            let mut change: f64 = 0.0;
            for i in 0..n {
                // A penalized node lands on the payoff to within the penalty
                // residual, so it stays penalized until it rises clear of it.
                let tie = PENALTY_TIE * self.payoff_values[i].abs().max(1.0);
                let below = u[i] < self.payoff_values[i]
                    || (active[i] && u[i] <= self.payoff_values[i] + tie);
                same_set &= below == active[i];
                active[i] = below;
                change = change.max((u[i] - previous[i]).abs() / u[i].abs().max(1.0));
            }
            // The first solve starts from the previous time level, so only a
            // repeat solve can show the change test is met.
            if same_set || (iteration > 0 && change <= PENALTY_CHANGE_TOLERANCE) {
                return Ok(());
            }
        }
        Err(Error::Internal(format!(
            "American exercise penalty set did not settle within {MAX_PENALTY_ITERATIONS} solves"
        )))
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
}
