//! The penalized normal equations of one problem and their checked solve.
//!
//! A problem is the rows of one cohort, or of every fitted cohort of a joint
//! fit. The system is `(H' W Omega H + P) theta = H' W Omega z`, with `H`
//! the design, `W` the observation weights, `Omega` the robustness weights
//! and `P` the penalty with its hyperparameters applied. `H` is stored as
//! one dense [`Block`] per cohort: a row of a block has an entry for each
//! coefficient the cohort's rows reach, and the block names the position of
//! each of those coefficients in the system. The system is scaled
//! symmetrically by the diagonal of the penalized matrix at unit robustness
//! weights, once per problem, and factored by core's Cholesky with complete
//! diagonal pivoting, `cholesky_pivoted`. No jitter and no pseudo-inverse
//! are applied: a matrix the data cannot identify is reported, not repaired.
//!
//! That routine eliminates the coefficients in the order of diagonal
//! pivoting: at each step the largest remaining diagonal (Higham 2002,
//! Algorithm 10.2), the lowest index winning a tie. In that order the pivots
//! do not increase, and a matrix that is singular ends in pivots at rounding
//! level. In the order the coefficients are declared they need not: a small
//! pivot met early amplifies the rounding in every later one, so a singular
//! matrix can show a last pivot of either sign and almost any size. The
//! factor, the right-hand side and the constraint rows stay in elimination
//! order until a result is returned.

use finstack_quant_core::math::linalg::{
    CholeskyError, PivotedCholesky, cholesky_pivoted, cholesky_solve, solve_lower_triangular,
    solve_lower_triangular_transpose,
};
use finstack_quant_core::{Error, Result};

/// The rows of one cohort in a [`System`].
#[derive(Debug)]
pub(crate) struct Block<'a> {
    /// Design, row-major: one row per observation, with one entry per
    /// coefficient the cohort's rows reach.
    pub(crate) design: &'a [f64],
    /// Response on the fitting scale, one per observation.
    pub(crate) response: &'a [f64],
    /// Observation weights, one per observation.
    pub(crate) weights: &'a [f64],
    /// Position in the system of each column of `design`: at least one, and
    /// none repeated.
    pub(crate) columns: Vec<usize>,
}

/// The penalized least-squares problem of the cohorts solved together.
#[derive(Debug)]
pub(crate) struct System<'a> {
    /// The rows, one block per cohort.
    blocks: Vec<Block<'a>>,
    /// Penalty with hyperparameters applied, row-major and symmetric.
    penalty: &'a [f64],
    /// Number of coefficients.
    width: usize,
    /// `1 / sqrt` of the diagonal of the penalized matrix at unit robustness
    /// weights. Kept for every later solve of the problem.
    scaling: Vec<f64>,
    /// Smallest scaled pivot the problem accepts.
    min_pivot: f64,
}

/// One solve of a [`System`].
#[derive(Debug)]
pub(crate) enum Solve {
    /// The matrix was factored and every pivot passed the threshold.
    Solved(Solution),
    /// The factorization stopped before the last coefficient, or a pivot
    /// fell below the threshold.
    Unidentified {
        /// The diagonal of the scaled matrix at which the factorization
        /// stopped, which is zero, negative or positive at rounding level;
        /// or the smallest pivot, when that is below the threshold.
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
    /// The coefficient eliminated at each step.
    order: Vec<usize>,
    /// The problem's scaling, `1 / sqrt` of the diagonal the penalized
    /// matrix has at unit robustness weights, in declared order.
    scaling: Vec<f64>,
}

impl<'a> System<'a> {
    /// Assemble the system and fix its scaling.
    ///
    /// `penalty` is `width` by `width`, with `width` at least one, and every
    /// column a block names is below `width`.
    ///
    /// Returns `None` when a coefficient has neither data nor penalty behind
    /// it (a zero on the diagonal at unit robustness weights), which no
    /// scaling can express and no solve can identify. Fails when a diagonal
    /// entry is not finite, which validated input can produce by overflow
    /// alone.
    pub(crate) fn new(
        blocks: Vec<Block<'a>>,
        penalty: &'a [f64],
        min_pivot: f64,
    ) -> Result<Option<Self>> {
        let width = penalty.len().isqrt();
        let mut system = Self {
            blocks,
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

    /// The rows, one block per cohort.
    pub(crate) fn blocks(&self) -> &[Block<'a>] {
        &self.blocks
    }

    /// Residuals `z - H theta`: for each block, one per observation.
    pub(crate) fn residuals(&self, coefficients: &[f64]) -> Vec<Vec<f64>> {
        self.blocks
            .iter()
            .map(|block| {
                block
                    .response
                    .iter()
                    .zip(block.design.chunks_exact(block.columns.len()))
                    .map(|(response, row)| {
                        let fitted: f64 = row
                            .iter()
                            .zip(&block.columns)
                            .map(|(entry, column)| entry * coefficients[*column])
                            .sum();
                        response - fitted
                    })
                    .collect()
            })
            .collect()
    }

    /// Solve at the robustness weights `robust`, one vector per block, or at
    /// unit robustness weights when it is `None`.
    ///
    /// Fails only when the matrix holds a non-finite entry, which validated
    /// input can produce by overflow alone.
    pub(crate) fn solve(&self, robust: Option<&[Vec<f64>]>) -> Result<Solve> {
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
        // Core chooses the elimination order and leaves the factor in it.
        let pivoted = match cholesky_pivoted(&matrix, width) {
            Ok(pivoted) => pivoted,
            Err(CholeskyError::NotPositiveDefinite { diag, .. }) => {
                return Ok(Solve::Unidentified { pivot: diag });
            }
            Err(other) => return Err(Error::from(other)),
        };
        if pivoted.rank < width {
            return Ok(Solve::Unidentified {
                pivot: pivoted.pivots[pivoted.rank],
            });
        }
        let min_pivot = pivoted.pivots.iter().copied().fold(f64::INFINITY, f64::min);
        if min_pivot < self.min_pivot {
            return Ok(Solve::Unidentified { pivot: min_pivot });
        }
        let PivotedCholesky { factor, order, .. } = pivoted;
        // Everything solved against the factor is in elimination order.
        let mut ordered_gram = vec![0.0; width * width];
        for (row, from_row) in order.iter().enumerate() {
            for (column, from_column) in order.iter().enumerate() {
                ordered_gram[row * width + column] = scaled(
                    *from_row,
                    *from_column,
                    gram[from_row * width + from_column],
                );
            }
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
            order,
            scaling: self.scaling.clone(),
        }))
    }

    /// `H' W Omega H` (row-major, symmetric) and `H' W Omega z`, accumulated
    /// block by block and, within a block, in row order.
    fn normal_equations(&self, robust: Option<&[Vec<f64>]>) -> (Vec<f64>, Vec<f64>) {
        let width = self.width;
        let mut gram = vec![0.0; width * width];
        let mut moment = vec![0.0; width];
        for (position, block) in self.blocks.iter().enumerate() {
            let columns = &block.columns;
            for (observation, row) in block.design.chunks_exact(columns.len()).enumerate() {
                let weight = block.weights[observation]
                    * robust.map_or(1.0, |robust| robust[position][observation]);
                let response = block.response[observation];
                for (index, entry) in row.iter().enumerate() {
                    let weighted = weight * entry;
                    moment[columns[index]] += weighted * response;
                    for (other, value) in row.iter().enumerate().skip(index) {
                        // The upper triangle, wherever the two coefficients
                        // sit in the system.
                        let low = columns[index].min(columns[other]);
                        let high = columns[index].max(columns[other]);
                        gram[low * width + high] += weighted * value;
                    }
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
    /// weights of this solve, split by who owns each coefficient: entry `k`
    /// of the result is the sum of the trace's diagonal over the
    /// coefficients `owners` assigns to `k`, and the entries add up to the
    /// trace. `owners` has one entry per coefficient, each below `parts`.
    ///
    /// One triangular solve per coefficient against the factor; no inverse
    /// is formed. The diagonal does not depend on the scaling or on the
    /// elimination order.
    pub(crate) fn degrees_of_freedom(&self, owners: &[usize], parts: usize) -> Result<Vec<f64>> {
        let width = self.coefficients.len();
        let mut column = vec![0.0; width];
        let mut solved = vec![0.0; width];
        let mut trace = vec![0.0; parts];
        for (index, coefficient) in self.order.iter().enumerate() {
            for (row, value) in column.iter_mut().enumerate() {
                *value = self.gram[row * width + index];
            }
            cholesky_solve(&self.factor, &column, &mut solved)?;
            trace[owners[*coefficient]] += solved[index];
        }
        Ok(trace)
    }

    /// The linear function `row' theta` of the coefficients as a function
    /// `n' v` of the whitened coordinates, `n = L^-1 (D row)`.
    ///
    /// With `G = D^-1 L L' D^-1` the penalized matrix of this solve, in
    /// elimination order, the whitened coordinates are `v = L' D^-1 theta`.
    /// In them the objective `1/2 theta' G theta - b' theta` is
    /// `1/2 |v - v0|^2` up to a constant, with `v0` this solution.
    ///
    /// Fails when `row` holds a non-finite entry or the substitution
    /// overflows.
    pub(super) fn whiten(&self, row: &[f64]) -> Result<Vec<f64>> {
        let scaled: Vec<f64> = self
            .order
            .iter()
            .map(|from| self.scaling[*from] * row[*from])
            .collect();
        let mut normal = vec![0.0; scaled.len()];
        solve_lower_triangular(&self.factor, &scaled, &mut normal)?;
        Ok(normal)
    }

    /// The change of the coefficients, in original units, that a change
    /// `step` of the whitened coordinates of [`whiten`](Self::whiten) is:
    /// `D L^-T step`.
    ///
    /// Fails when `step` holds a non-finite entry or the substitution
    /// overflows.
    pub(super) fn unwhiten(&self, step: &[f64]) -> Result<Vec<f64>> {
        let mut ordered = vec![0.0; step.len()];
        solve_lower_triangular_transpose(&self.factor, step, &mut ordered)?;
        let mut change = vec![0.0; step.len()];
        for (value, to) in ordered.iter().zip(&self.order) {
            change[*to] = value * self.scaling[*to];
        }
        Ok(change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One block that reaches every coefficient of its system in order.
    fn dense<'a>(design: &'a [f64], response: &'a [f64], weights: &'a [f64]) -> Vec<Block<'a>> {
        vec![Block {
            design,
            response,
            weights,
            columns: (0..design.len() / response.len()).collect(),
        }]
    }

    /// The whole trace of a solve.
    fn trace(solution: &Solution) -> f64 {
        let owners = vec![0; solution.coefficients.len()];
        solution.degrees_of_freedom(&owners, 1).expect("finite")[0]
    }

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
        let system = System::new(dense(&design, &response, &weights), &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        assert_eq!(system.width(), 2);
        let solution = solved(system.solve(None).expect("finite"));
        assert!((solution.coefficients[0] - 2.0).abs() < 1e-12);
        assert!((solution.coefficients[1] - 0.5).abs() < 1e-12);
        assert!((trace(&solution) - 2.0).abs() < 1e-12);
        assert!(
            system.residuals(&solution.coefficients)[0]
                .iter()
                .all(|r| r.abs() < 1e-12)
        );
        assert!(solution.min_pivot > 0.1 && solution.min_pivot <= 1.0 + 1e-12);
    }

    #[test]
    fn a_penalty_lowers_the_degrees_of_freedom() {
        let (design, response, weights) = line_design();
        let penalty = vec![0.0, 0.0, 0.0, 50.0];
        let system = System::new(dense(&design, &response, &weights), &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        let edf = trace(&solved(system.solve(None).expect("finite")));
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

        let system = System::new(dense(&design, &response, &weights), &penalty, 1e-12)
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
            System::new(dense(&design, &response, &weights), &penalty, 1e-10)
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
            System::new(dense(&rescaled, &response, &weights), &penalty, 1e-10)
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
        let system = System::new(dense(&design, &response, &weights), &penalty, 1e-10)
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
            System::new(dense(&design, &response, &weights), &penalty, 1e-10)
                .expect("finite")
                .is_none()
        );
        // A penalty on that coefficient identifies it.
        let penalty = vec![0.0, 0.0, 0.0, 1.0];
        let system = System::new(dense(&design, &response, &weights), &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        let solution = solved(system.solve(None).expect("finite"));
        assert!((solution.coefficients[0] - 2.0).abs() < 1e-12);
        assert!(solution.coefficients[1].abs() < 1e-12);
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
        let system = System::new(dense(&design, &response, &weights), &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        match system.solve(None).expect("finite") {
            Solve::Unidentified { pivot } => assert!(pivot.abs() < 1e-13, "{pivot:e}"),
            Solve::Solved(solution) => panic!("solved with pivot {:e}", solution.min_pivot),
        }
    }

    #[test]
    fn at_the_lowest_threshold_a_spec_may_set_a_singular_system_is_still_an_outcome() {
        // The threshold of the spec lies in `(0, 1)`. Below it stands the
        // floor of core's factorization, which ends the elimination at a
        // pivot whose root its solve would reject: such a system is reported
        // by its rank and never reaches the solve as a failed call.
        let lowest = f64::MIN_POSITIVE;
        let x = [0.0, 1.0, 2.0, 3.0];
        let design: Vec<f64> = x.iter().flat_map(|x| [*x + 1.0, *x + 1.0]).collect();
        let response = vec![1.0, 2.0, 3.0, 4.0];
        let weights = vec![1.0; 4];
        let penalty = vec![0.0; 4];
        let system = System::new(dense(&design, &response, &weights), &penalty, lowest)
            .expect("finite")
            .expect("scaled");
        match system.solve(None).expect("an outcome, not an error") {
            Solve::Unidentified { pivot } => assert_eq!(pivot, 0.0),
            Solve::Solved(solution) => panic!("solved: {:?}", solution.coefficients),
        }

        // Rank four behind ten columns: what is left after four steps is
        // rounding of either sign. A remainder the floor lets through is
        // solved, as that threshold asks, and the solve accepts its factor.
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
        let system = System::new(dense(&design, &response, &weights), &penalty, lowest)
            .expect("finite")
            .expect("scaled");
        match system.solve(None).expect("an outcome, not an error") {
            Solve::Unidentified { pivot } => assert!(pivot.abs() < 1e-13, "{pivot:e}"),
            Solve::Solved(solution) => {
                assert!(solution.min_pivot >= 1e-20, "{:e}", solution.min_pivot);
                assert!(solution.coefficients.iter().all(|value| value.is_finite()));
            }
        }
    }

    #[test]
    fn robustness_weights_enter_the_data_term_only() {
        let (design, mut response, weights) = line_design();
        response[4] += 100.0;
        let penalty = vec![0.0; 4];
        let system = System::new(dense(&design, &response, &weights), &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        // Removing the outlier through a zero robustness weight recovers the
        // line the other four points lie on.
        let robust = vec![vec![1.0, 1.0, 1.0, 1.0, 0.0]];
        let solution = solved(system.solve(Some(&robust)).expect("finite"));
        assert!((solution.coefficients[0] - 2.0).abs() < 1e-10);
        assert!((solution.coefficients[1] - 0.5).abs() < 1e-10);
        assert_eq!(system.blocks()[0].weights, &[1.0; 5]);
    }

    #[test]
    fn two_blocks_that_share_a_coefficient_solve_as_the_stacked_rows_do() {
        // Two cohorts with a level each and one slope in common. As one
        // dense design the columns are (level 1, level 2, slope); as blocks
        // each cohort holds (its level, slope), and the second block names
        // the slope before its level.
        let x = [0.0, 1.0, 2.0, 3.0];
        let first: Vec<f64> = x.iter().flat_map(|x| [1.0, *x]).collect();
        let second: Vec<f64> = x.iter().flat_map(|x| [*x, 1.0]).collect();
        let first_response: Vec<f64> = x.iter().map(|x| 1.0 + 0.5 * x + 0.1 * x * x).collect();
        let second_response: Vec<f64> = x.iter().map(|x| 4.0 + 0.7 * x - 0.2 * x * x).collect();
        let first_weights = vec![1.0, 2.0, 1.0, 0.5];
        let second_weights = vec![0.5, 1.0, 3.0, 1.0];
        let penalty = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.25];
        let blocks = vec![
            Block {
                design: &first,
                response: &first_response,
                weights: &first_weights,
                columns: vec![0, 2],
            },
            Block {
                design: &second,
                response: &second_response,
                weights: &second_weights,
                columns: vec![2, 1],
            },
        ];
        let system = System::new(blocks, &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        let joint = solved(system.solve(None).expect("finite"));

        let stacked: Vec<f64> = x
            .iter()
            .flat_map(|x| [1.0, 0.0, *x])
            .chain(x.iter().flat_map(|x| [0.0, 1.0, *x]))
            .collect();
        let response: Vec<f64> = first_response
            .iter()
            .chain(&second_response)
            .copied()
            .collect();
        let weights: Vec<f64> = first_weights
            .iter()
            .chain(&second_weights)
            .copied()
            .collect();
        let dense_system = System::new(dense(&stacked, &response, &weights), &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        let reference = solved(dense_system.solve(None).expect("finite"));
        for (ours, theirs) in joint.coefficients.iter().zip(&reference.coefficients) {
            assert!((ours - theirs).abs() < 1e-12, "{ours} {theirs}");
        }
        let residuals = system.residuals(&joint.coefficients);
        let stacked_residuals = &dense_system.residuals(&reference.coefficients)[0];
        for (ours, theirs) in residuals.iter().flatten().zip(stacked_residuals) {
            assert!((ours - theirs).abs() < 1e-12, "{ours} {theirs}");
        }
        // The trace splits by owner and the parts add up to the whole. Only
        // the slope is penalized, so each level keeps a whole degree of
        // freedom and the slope less than one.
        let parts = joint.degrees_of_freedom(&[0, 1, 2], 3).expect("finite");
        assert!((parts.iter().sum::<f64>() - trace(&reference)).abs() < 1e-12);
        assert!((parts[0] - 1.0).abs() < 1e-12 && (parts[1] - 1.0).abs() < 1e-12);
        assert!(parts[2] > 0.0 && parts[2] < 1.0 - 1e-6, "{}", parts[2]);
    }
}
