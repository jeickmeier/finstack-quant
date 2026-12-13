//! The penalized normal equations of one cohort and their checked solve.
//!
//! The system is `(H' W Omega H + P) theta = H' W Omega z`, with `H` the
//! dense design, `W` the observation weights, `Omega` the robustness weights
//! and `P` the penalty with its hyperparameters applied. It is scaled
//! symmetrically by the diagonal of the penalized matrix at unit robustness
//! weights, once per cohort, and factored with core's Cholesky routine. No
//! jitter and no pseudo-inverse are applied: a matrix the data cannot
//! identify is reported, not repaired.
//!
//! The coefficients are eliminated in the order of diagonal pivoting: at
//! each step the largest remaining diagonal (Higham 2002, Algorithm 10.2).
//! In that order the pivots do not increase, and a matrix that is singular
//! ends in pivots at rounding level. In the order the coefficients are
//! declared they need not: a small pivot met early amplifies the rounding in
//! every later one, so a singular matrix can show a last pivot of either
//! sign and almost any size.

use finstack_quant_core::math::linalg::{CholeskyError, cholesky_decomposition, cholesky_solve};
use finstack_quant_core::{Error, Result};

/// The penalized least-squares problem of one cohort.
#[derive(Debug)]
pub(crate) struct System<'a> {
    /// Design, row-major, one row per observation and `width` columns.
    design: &'a [f64],
    /// Response on the fitting scale, one per observation.
    response: &'a [f64],
    /// Observation weights, one per observation.
    weights: &'a [f64],
    /// Penalty with hyperparameters applied, row-major and symmetric.
    penalty: &'a [f64],
    /// Number of coefficients.
    width: usize,
    /// `1 / sqrt` of the diagonal of the penalized matrix at unit robustness
    /// weights. Kept for every later solve of the cohort.
    scaling: Vec<f64>,
    /// Smallest scaled pivot the cohort accepts.
    min_pivot: f64,
}

/// One solve of a [`System`].
#[derive(Debug)]
pub(crate) enum Solve {
    /// The matrix was factored and every pivot passed the threshold.
    Solved(Solution),
    /// The factorization was rejected, or a pivot fell below the threshold.
    Unidentified {
        /// The failing pivot of the scaled matrix; negative when the
        /// factorization met a negative diagonal.
        pivot: f64,
    },
}

/// The coefficients of one solve, with what is needed to describe it.
#[derive(Debug)]
pub(crate) struct Solution {
    /// Coefficients in original units.
    pub(crate) coefficients: Vec<f64>,
    /// Smallest pivot of the scaled matrix.
    pub(crate) min_pivot: f64,
    /// Cholesky factor of the scaled penalized matrix, row-major, with the
    /// coefficients in elimination order.
    factor: Vec<f64>,
    /// The scaled data part `D H' W Omega H D`, row-major, in the same
    /// order as `factor`.
    gram: Vec<f64>,
}

impl<'a> System<'a> {
    /// Assemble the system and fix its scaling.
    ///
    /// `design` holds one row of `width` entries per observation, and
    /// `penalty` is `width` by `width`, with `width` at least one.
    ///
    /// Returns `None` when a coefficient has neither data nor penalty behind
    /// it (a zero on the diagonal at unit robustness weights), which no
    /// scaling can express and no solve can identify. Fails when a diagonal
    /// entry is not finite, which validated input can produce by overflow
    /// alone.
    pub(crate) fn new(
        design: &'a [f64],
        response: &'a [f64],
        weights: &'a [f64],
        penalty: &'a [f64],
        min_pivot: f64,
    ) -> Result<Option<Self>> {
        let width = penalty.len().isqrt();
        let mut system = Self {
            design,
            response,
            weights,
            penalty,
            width,
            scaling: Vec::new(),
            min_pivot,
        };
        let (gram, _) = system.normal_equations(None);
        let mut scaling = Vec::with_capacity(width);
        for index in 0..width {
            let diagonal = gram[index * width + index] + penalty[index * width + index];
            if !diagonal.is_finite() {
                return Err(Error::from(CholeskyError::NonFiniteInput {
                    value: diagonal,
                    row: index,
                    col: index,
                }));
            }
            if diagonal <= 0.0 {
                return Ok(None);
            }
            scaling.push(1.0 / diagonal.sqrt());
        }
        system.scaling = scaling;
        Ok(Some(system))
    }

    /// Number of coefficients.
    #[cfg(test)]
    pub(crate) fn width(&self) -> usize {
        self.width
    }

    /// Residuals `z - H theta`, one per observation.
    pub(crate) fn residuals(&self, coefficients: &[f64]) -> Vec<f64> {
        self.response
            .iter()
            .zip(self.design.chunks_exact(self.width))
            .map(|(response, row)| {
                let fitted: f64 = row
                    .iter()
                    .zip(coefficients)
                    .map(|(entry, coefficient)| entry * coefficient)
                    .sum();
                response - fitted
            })
            .collect()
    }

    /// The observation weights.
    pub(crate) fn weights(&self) -> &[f64] {
        self.weights
    }

    /// Solve at the robustness weights `robust`, or at unit robustness
    /// weights when it is `None`.
    ///
    /// Fails only when the matrix holds a non-finite entry, which validated
    /// input can produce by overflow alone.
    pub(crate) fn solve(&self, robust: Option<&[f64]>) -> Result<Solve> {
        let width = self.width;
        let (gram, moment) = self.normal_equations(robust);
        let scaled = |row: usize, column: usize, value: f64| {
            self.scaling[row] * self.scaling[column] * value
        };
        let mut matrix = vec![0.0; width * width];
        for row in 0..width {
            for column in 0..width {
                let index = row * width + column;
                matrix[index] = scaled(row, column, gram[index] + self.penalty[index]);
            }
        }
        // Everything core factors and solves is in elimination order.
        let order = pivot_order(&matrix, width);
        let mut ordered_gram = vec![0.0; width * width];
        let mut ordered_matrix = vec![0.0; width * width];
        for (row, from_row) in order.iter().enumerate() {
            for (column, from_column) in order.iter().enumerate() {
                let from = from_row * width + from_column;
                ordered_gram[row * width + column] = scaled(*from_row, *from_column, gram[from]);
                ordered_matrix[row * width + column] = matrix[from];
            }
        }
        let factor = match cholesky_decomposition(&ordered_matrix, width) {
            Ok(factor) => factor,
            Err(CholeskyError::NotPositiveDefinite { diag, .. }) => {
                return Ok(Solve::Unidentified { pivot: diag });
            }
            Err(CholeskyError::Singular { value, .. }) => {
                return Ok(Solve::Unidentified {
                    pivot: value * value,
                });
            }
            Err(other) => return Err(Error::from(other)),
        };
        let min_pivot = (0..width)
            .map(|index| factor[index * width + index].powi(2))
            .fold(f64::INFINITY, f64::min);
        if min_pivot < self.min_pivot {
            return Ok(Solve::Unidentified { pivot: min_pivot });
        }
        let ordered_moment: Vec<f64> = order
            .iter()
            .map(|from| moment[*from] * self.scaling[*from])
            .collect();
        let mut solution = vec![0.0; width];
        cholesky_solve(&factor, &ordered_moment, &mut solution)?;
        let mut coefficients = vec![0.0; width];
        for (value, to) in solution.iter().zip(&order) {
            coefficients[*to] = value * self.scaling[*to];
        }
        Ok(Solve::Solved(Solution {
            coefficients,
            min_pivot,
            factor,
            gram: ordered_gram,
        }))
    }

    /// `H' W Omega H` (row-major, symmetric) and `H' W Omega z`.
    fn normal_equations(&self, robust: Option<&[f64]>) -> (Vec<f64>, Vec<f64>) {
        let width = self.width;
        let mut gram = vec![0.0; width * width];
        let mut moment = vec![0.0; width];
        for (observation, row) in self.design.chunks_exact(width).enumerate() {
            let weight =
                self.weights[observation] * robust.map_or(1.0, |robust| robust[observation]);
            let response = self.response[observation];
            for (index, entry) in row.iter().enumerate() {
                let weighted = weight * entry;
                moment[index] += weighted * response;
                for (other, value) in row.iter().enumerate().skip(index) {
                    gram[index * width + other] += weighted * value;
                }
            }
        }
        for row in 0..width {
            for column in 0..row {
                gram[row * width + column] = gram[column * width + row];
            }
        }
        (gram, moment)
    }
}

impl Solution {
    /// Effective degrees of freedom `trace((H' W~ H + P)^-1 H' W~ H)` at the
    /// weights of this solve, by one triangular solve per coefficient
    /// against the factor; no inverse is formed.
    pub(crate) fn degrees_of_freedom(&self) -> Result<f64> {
        let width = self.coefficients.len();
        let mut column = vec![0.0; width];
        let mut solved = vec![0.0; width];
        let mut trace = 0.0;
        for index in 0..width {
            for (row, value) in column.iter_mut().enumerate() {
                *value = self.gram[row * width + index];
            }
            cholesky_solve(&self.factor, &column, &mut solved)?;
            trace += solved[index];
        }
        Ok(trace)
    }
}

/// The order in which diagonal pivoting eliminates the coefficients of the
/// symmetric `matrix` (row-major, `width` square): at each step the largest
/// remaining diagonal of what the earlier steps left, the lowest index
/// winning a tie.
///
/// Once no positive diagonal remains there is nothing left to order, and the
/// rest follow in index order.
fn pivot_order(matrix: &[f64], width: usize) -> Vec<usize> {
    let mut work = matrix.to_vec();
    let mut remaining: Vec<usize> = (0..width).collect();
    let mut order = Vec::with_capacity(width);
    while !remaining.is_empty() {
        let diagonal = |index: usize| work[index * width + index];
        let mut best = 0;
        for (position, index) in remaining.iter().enumerate() {
            if diagonal(*index) > diagonal(remaining[best]) {
                best = position;
            }
        }
        let chosen = remaining.remove(best);
        order.push(chosen);
        let pivot = diagonal(chosen);
        if pivot <= 0.0 {
            order.append(&mut remaining);
            break;
        }
        for row in &remaining {
            for column in &remaining {
                let update = work[row * width + chosen] * work[chosen * width + column] / pivot;
                work[row * width + column] -= update;
            }
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A design of a constant and a slope over five points.
    fn line_design() -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let x = [0.0, 1.0, 2.0, 3.0, 4.0];
        let design: Vec<f64> = x.iter().flat_map(|x| [1.0, *x]).collect();
        let response: Vec<f64> = x.iter().map(|x| 2.0 + 0.5 * x).collect();
        (design, response, vec![1.0; 5])
    }

    fn solved(solve: Solve) -> Solution {
        match solve {
            Solve::Solved(solution) => solution,
            Solve::Unidentified { pivot } => panic!("unidentified with pivot {pivot}"),
        }
    }

    #[test]
    fn an_exact_line_is_recovered_with_two_degrees_of_freedom() {
        let (design, response, weights) = line_design();
        let penalty = vec![0.0; 4];
        let system = System::new(&design, &response, &weights, &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        assert_eq!(system.width(), 2);
        let solution = solved(system.solve(None).expect("finite"));
        assert!((solution.coefficients[0] - 2.0).abs() < 1e-12);
        assert!((solution.coefficients[1] - 0.5).abs() < 1e-12);
        assert!((solution.degrees_of_freedom().expect("finite") - 2.0).abs() < 1e-12);
        assert!(
            system
                .residuals(&solution.coefficients)
                .iter()
                .all(|r| r.abs() < 1e-12)
        );
        assert!(solution.min_pivot > 0.1 && solution.min_pivot <= 1.0 + 1e-12);
    }

    #[test]
    fn a_penalty_lowers_the_degrees_of_freedom() {
        let (design, response, weights) = line_design();
        let penalty = vec![0.0, 0.0, 0.0, 50.0];
        let system = System::new(&design, &response, &weights, &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        let edf = solved(system.solve(None).expect("finite"))
            .degrees_of_freedom()
            .expect("finite");
        assert!(edf > 1.0 && edf < 2.0, "{edf}");
    }

    #[test]
    fn the_penalized_weighted_solve_equals_an_augmented_least_squares_reference() {
        use nalgebra::{DMatrix, DVector};

        // Twelve points, a quartic design, uneven weights and a
        // second-difference penalty `lambda D'D`.
        let width = 5;
        let x: Vec<f64> = (0..12)
            .map(|index| -1.0 + f64::from(index) * 0.17)
            .collect();
        let design: Vec<f64> = x
            .iter()
            .flat_map(|x| (0..width).map(move |power| x.powi(power)))
            .collect();
        let response: Vec<f64> = x
            .iter()
            .enumerate()
            .map(|(index, x)| (3.0 * x).sin() + if index % 3 == 0 { 0.2 } else { -0.1 })
            .collect();
        let weights: Vec<f64> = (0..12).map(|index| 0.5 + f64::from(index % 4)).collect();
        let lambda: f64 = 0.7;
        let mut difference = DMatrix::<f64>::zeros(width as usize - 2, width as usize);
        for row in 0..width as usize - 2 {
            difference[(row, row)] = 1.0;
            difference[(row, row + 1)] = -2.0;
            difference[(row, row + 2)] = 1.0;
        }
        let penalty_matrix = difference.transpose() * &difference * lambda;
        let penalty: Vec<f64> = penalty_matrix.transpose().iter().copied().collect();

        let system = System::new(&design, &response, &weights, &penalty, 1e-12)
            .expect("finite")
            .expect("scaled");
        let solution = solved(system.solve(None).expect("finite"));

        // The same problem as ordinary least squares on stacked rows:
        // sqrt(w) H over sqrt(lambda) D, against sqrt(w) z over zero.
        let rows = x.len() + width as usize - 2;
        let mut stacked = DMatrix::<f64>::zeros(rows, width as usize);
        let mut target = DVector::<f64>::zeros(rows);
        for (index, row) in design.chunks_exact(width as usize).enumerate() {
            let root = weights[index].sqrt();
            for (column, entry) in row.iter().enumerate() {
                stacked[(index, column)] = root * entry;
            }
            target[index] = root * response[index];
        }
        for row in 0..width as usize - 2 {
            for column in 0..width as usize {
                stacked[(x.len() + row, column)] = lambda.sqrt() * difference[(row, column)];
            }
        }
        let reference = stacked
            .svd(true, true)
            .solve(&target, 1e-14)
            .expect("least squares");
        for (ours, theirs) in solution.coefficients.iter().zip(reference.iter()) {
            assert!(
                (ours - theirs).abs() < 1e-9 * theirs.abs().max(1.0),
                "{ours} {theirs}"
            );
        }
    }

    #[test]
    fn rescaling_a_column_rescales_its_coefficient_and_nothing_else() {
        let (design, response, weights) = line_design();
        let penalty = vec![0.0; 4];
        let base = solved(
            System::new(&design, &response, &weights, &penalty, 1e-10)
                .expect("finite")
                .expect("scaled")
                .solve(None)
                .expect("finite"),
        );
        // The slope column in units a million times smaller.
        let rescaled: Vec<f64> = design
            .chunks_exact(2)
            .flat_map(|row| [row[0], row[1] * 1e6])
            .collect();
        let other = solved(
            System::new(&rescaled, &response, &weights, &penalty, 1e-10)
                .expect("finite")
                .expect("scaled")
                .solve(None)
                .expect("finite"),
        );
        assert!((other.coefficients[0] - base.coefficients[0]).abs() < 1e-10);
        assert!((other.coefficients[1] * 1e6 - base.coefficients[1]).abs() < 1e-10);
        // The scaled matrix, and so its pivots, are the same.
        assert!((other.min_pivot - base.min_pivot).abs() < 1e-12);
    }

    #[test]
    fn duplicate_columns_fall_below_the_pivot_threshold() {
        let x = [0.0, 1.0, 2.0, 3.0];
        let design: Vec<f64> = x.iter().flat_map(|x| [*x + 1.0, *x + 1.0]).collect();
        let response = vec![1.0, 2.0, 3.0, 4.0];
        let weights = vec![1.0; 4];
        let penalty = vec![0.0; 4];
        let system = System::new(&design, &response, &weights, &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        match system.solve(None).expect("finite") {
            Solve::Unidentified { pivot } => assert!(pivot < 1e-10, "{pivot}"),
            Solve::Solved(solution) => panic!("solved: {:?}", solution.coefficients),
        }
    }

    #[test]
    fn a_column_with_no_data_and_no_penalty_cannot_be_scaled() {
        let design = vec![1.0, 0.0, 1.0, 0.0, 1.0, 0.0];
        let response = vec![1.0, 2.0, 3.0];
        let weights = vec![1.0; 3];
        let penalty = vec![0.0; 4];
        assert!(
            System::new(&design, &response, &weights, &penalty, 1e-10)
                .expect("finite")
                .is_none()
        );
        // A penalty on that coefficient identifies it.
        let penalty = vec![0.0, 0.0, 0.0, 1.0];
        let system = System::new(&design, &response, &weights, &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        let solution = solved(system.solve(None).expect("finite"));
        assert!((solution.coefficients[0] - 2.0).abs() < 1e-12);
        assert!(solution.coefficients[1].abs() < 1e-12);
    }

    #[test]
    fn elimination_takes_the_largest_remaining_diagonal_and_the_lowest_index_on_a_tie() {
        // Equal diagonals: the declared order.
        let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        assert_eq!(pivot_order(&identity, 3), vec![0, 1, 2]);
        // The largest diagonal first; eliminating it leaves 1 - 0.9^2 for the
        // first coefficient and 1 for the second, so the second follows.
        let coupled = [1.0, 0.0, 1.8, 0.0, 1.0, 0.0, 1.8, 0.0, 4.0];
        assert_eq!(pivot_order(&coupled, 3), vec![2, 1, 0]);
        // Two equal columns: once one is eliminated nothing is left of the
        // other, and the rest follow in index order.
        let dependent = [1.0, 1.0, 0.5, 1.0, 1.0, 0.5, 0.5, 0.5, 1.0];
        assert_eq!(pivot_order(&dependent, 3), vec![0, 2, 1]);
    }

    #[test]
    fn a_singular_matrix_behind_small_pivots_is_still_reported_at_rounding_level() {
        // Ten columns of a polynomial design on four distinct points have
        // rank four. In the declared order the pivots fall gradually and the
        // rounding they amplify can leave a last pivot of either sign and
        // almost any size; in pivoting order the fifth is at rounding level.
        let points = [0.1, 0.4, 0.7, 1.0];
        let width = 10;
        let design: Vec<f64> = (0..40)
            .flat_map(|row| {
                let x: f64 = points[row % points.len()];
                (0..width).map(move |power| x.powi(power as i32))
            })
            .collect();
        let response: Vec<f64> = (0..40).map(|row| f64::from(row % 7)).collect();
        let weights = vec![1.0; 40];
        let penalty = vec![0.0; width * width];
        let system = System::new(&design, &response, &weights, &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        match system.solve(None).expect("finite") {
            Solve::Unidentified { pivot } => assert!(pivot.abs() < 1e-13, "{pivot:e}"),
            Solve::Solved(solution) => panic!("solved with pivot {:e}", solution.min_pivot),
        }
    }

    #[test]
    fn robustness_weights_enter_the_data_term_only() {
        let (design, mut response, weights) = line_design();
        response[4] += 100.0;
        let penalty = vec![0.0; 4];
        let system = System::new(&design, &response, &weights, &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        // Removing the outlier through a zero robustness weight recovers the
        // line the other four points lie on.
        let robust = [1.0, 1.0, 1.0, 1.0, 0.0];
        let solution = solved(system.solve(Some(&robust)).expect("finite"));
        assert!((solution.coefficients[0] - 2.0).abs() < 1e-10);
        assert!((solution.coefficients[1] - 0.5).abs() < 1e-10);
        assert_eq!(system.weights(), &[1.0; 5]);
    }
}
