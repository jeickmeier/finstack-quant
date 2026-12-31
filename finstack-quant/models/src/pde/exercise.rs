//! Early-exercise constraints for the 1D PDE solver.
//!
//! Each layer computes theta continuation and then compares it with the
//! immediate payoff at eligible receiving knots. The American layers
//! approximate continuous exercise. Bermudan exercise uses only the
//! contract's exact receiving dates.

use finstack_quant_core::{Error, Result};

/// Early-exercise constraint for the 1D solver.
#[derive(Debug, Clone)]
pub(crate) struct EarlyExercise {
    /// Intrinsic payoff value at each interior grid node.
    payoff_values: Vec<f64>,
    /// Exercise schedule (American = every time level, Bermudan = listed times).
    exercise_type: ExerciseType,
}

/// Exercise schedule type.
#[derive(Debug, Clone)]
enum ExerciseType {
    /// Exercisable at every time level, after each continuation step.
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

    /// Whether every receiving knot admits exercise.
    pub(crate) fn is_american(&self) -> bool {
        matches!(self.exercise_type, ExerciseType::American)
    }

    /// Mark the receiving steps once, using exact equality on the descending
    /// time grid. Maturity is the initial payoff, never a receiving step.
    pub(super) fn exercise_steps(&self, levels: &[f64]) -> Result<Vec<bool>> {
        let ExerciseType::Bermudan { exercise_times } = &self.exercise_type else {
            return Ok(vec![true; levels.len() - 1]);
        };
        if exercise_times.is_empty() {
            return Err(Error::Validation(
                "Bermudan exercise requires at least one receiving time".into(),
            ));
        }
        let receiving = &levels[1..];
        let mut selected = vec![false; receiving.len()];
        for &time in exercise_times {
            let index = receiving.partition_point(|&level| level > time);
            if !time.is_finite()
                || !(0.0..levels[0]).contains(&time)
                || receiving.get(index) != Some(&time)
                || selected[index]
            {
                return Err(Error::Validation(format!(
                    "Bermudan exercise time {time} must be a distinct exact PDE time grid knot in [0, maturity)"
                )));
            }
            selected[index] = true;
        }
        Ok(selected)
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

    pub(super) fn prefers(&self, i: usize, continuation: f64) -> bool {
        self.payoff_values[i] > continuation
    }

    /// At an eligible knot, replace each value by the larger of it and
    /// the payoff.
    pub(crate) fn project(&self, u: &mut [f64]) -> Result<()> {
        self.validate(u.len())?;
        if let Some(index) = u.iter().position(|value| !value.is_finite()) {
            return Err(Error::Validation(format!(
                "non-finite exercise continuation at interior node {index}"
            )));
        }
        for (value, &payoff) in u.iter_mut().zip(&self.payoff_values) {
            if payoff > *value {
                *value = payoff;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pde::{BlackScholesPde, Grid1D, PdeProblem1D, Solver1D};

    #[test]
    fn bermudan_respects_schedule() {
        let exercise = EarlyExercise::bermudan(vec![1.0, 1.0, 1.0], vec![0.5, 1.0]);
        assert_eq!(
            exercise
                .exercise_steps(&[1.25, 1.0, 0.75, 0.5, 0.0])
                .unwrap(),
            [true, false, true, false]
        );
    }

    #[test]
    fn bermudan_projection_takes_the_larger_value() {
        let exercise = EarlyExercise::bermudan(vec![5.0, 3.0, 1.0, 0.0], vec![1.0]);
        let mut u = vec![4.0, 3.5, 0.5, 1.0];
        exercise.project(&mut u).expect("valid values");
        assert_eq!(u, vec![5.0, 3.5, 1.0, 1.0]);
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

    /// The complete American solve should retain the exact obstacle
    /// and preserve a region of strict continuation.
    #[test]
    fn american_extrapolation_obeys_the_exact_payoff_floor() {
        let strike = 100.0_f64;
        let pde = BlackScholesPde::new(0.2, 0.04, 0.0, strike, false).expect("valid model");
        let grid = Grid1D::uniform(3.605_170_185_988_092, 5.605_170_185_988_092, 41).expect("grid");
        let payoff: Vec<f64> = grid.points()[1..grid.n() - 1]
            .iter()
            .map(|&x| pde.terminal_condition(x))
            .collect();
        let solution = Solver1D::builder()
            .grid(grid)
            .implicit(1)
            .american(payoff.clone())
            .build()
            .expect("solver")
            .solve(&pde, 0.25)
            .expect("projected American solve");
        let u = &solution.get_values()[1..40];
        for (i, (&value, &floor)) in u.iter().zip(&payoff).enumerate() {
            assert!(
                value >= floor,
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
    fn american_receiving_knots_and_signed_zero_tie() {
        let exercise = EarlyExercise::american(vec![0., -1., 4.]);
        assert_eq!(
            exercise.exercise_steps(&[1., 0.75, 0.5, 0.25, 0.]).unwrap(),
            [true; 4]
        );
        let mut u = [-0., -2., 5.];
        exercise.project(&mut u).expect("projection");
        assert_eq!(u[0].to_bits(), (-0f64).to_bits());
        assert_eq!(u, [-0., -1., 5.]);
    }
}
