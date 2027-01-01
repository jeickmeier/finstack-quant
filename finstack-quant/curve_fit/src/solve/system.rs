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
    CholeskyError, PivotedCholesky, cholesky_pivoted, cholesky_solve, cholesky_solve_many,
    solve_lower_triangular, solve_lower_triangular_transpose,
};
use finstack_quant_core::math::scaled::ScaledFloat;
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
    /// Exact powers of two taken out of `scaling` and applied to the
    /// design before forming products. The penalty uses the same units.
    units: Vec<f64>,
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
            units: Vec::with_capacity(width),
            min_pivot,
        };
        let data = system.data_diagonal();
        let mut scaling = Vec::with_capacity(width);
        for index in 0..width {
            let diagonal = data[index].add_scaled(ScaledFloat::new(penalty[index * width + index]));
            if !diagonal.significand().is_finite() {
                return Err(Error::from(CholeskyError::NonFiniteInput {
                    value: diagonal.significand(),
                    row: index,
                    col: index,
                }));
            }
            if diagonal.significand() <= 0.0 {
                return Ok(None);
            }
            let factor = ScaledFloat::new(1.)
                .div_scaled(diagonal.sqrt()?)
                .checked_value()?;
            // Forming w*h*z before scaling can lose an entire response
            // for subnormal weights. Likewise D_i*D_j can overflow even
            // for a zero Gram entry. Leave ordinary columns untouched
            // and split extreme D at an exact power of two, keeping the
            // product of two remaining factors in the normal range.
            let exponent = ScaledFloat::new(factor).exponent() - 1;
            system.units.push(if exponent.abs() >= 256 {
                ScaledFloat::normalize(1., exponent).at_exponent(0)
            } else {
                1.
            });
            scaling.push(factor);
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
        let remaining = |i: usize| self.scaling[i] / self.units[i];
        let scaled = |row, column, value| remaining(row) * remaining(column) * value;
        let mut matrix = vec![0.0; width * width];
        for row in 0..width {
            for column in 0..=row {
                let index = row * width + column;
                // Under unit robustness weights D A D has unit diagonal by
                // construction. Reciprocal rounding must not break pivot ties.
                let mut value = if row == column && robust.is_none() {
                    1.0
                } else {
                    let penalty = self.penalty[index] * self.units[row] * self.units[column];
                    scaled(row, column, gram[index] + penalty)
                };
                // At unit weights, unpenalized columns are unit vectors.
                // Near collinearity recover their cosine from their distance
                // before rounding, rather than subtracting rounded moments.
                if robust.is_none()
                    && row != column
                    && value.is_finite()
                    && value.abs() >= 1.0 - f64::EPSILON.sqrt()
                    && self.penalty[row * width + row] == 0.0
                    && self.penalty[column * width + column] == 0.0
                {
                    value = self.column_cosine(row, column, value.signum());
                }
                matrix[index] = value;
                matrix[column * width + row] = value;
            }
        }
        // Core chooses the elimination order and leaves the factor in it.
        // Preserve the largest stopped diagonal as the diagnostic when an
        // entire residual block is at roundoff. Never discard a pivot the
        // problem's own identification threshold would accept.
        let cutoff = (2.0 * width as f64 * f64::EPSILON).min(self.min_pivot.next_down());
        let pivoted = match cholesky_pivoted(&matrix, width, cutoff) {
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
                let index = from_row * width + from_column;
                ordered_gram[row * width + column] = if self.penalty[index] == 0.0 {
                    matrix[index]
                } else {
                    scaled(*from_row, *from_column, gram[index])
                };
            }
        }
        let ordered_moment: Vec<f64> = order
            .iter()
            .map(|from| moment[*from] * remaining(*from))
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

    /// For normalized, unpenalized columns u and v, u'v = s (1 - ||u - s v||² / 2)
    /// where s is the sign of their inner product.
    fn column_cosine(&self, i: usize, j: usize, sign: f64) -> f64 {
        let mut squared = 0.;
        for block in &self.blocks {
            let left = block.columns.iter().position(|&c| c == i);
            let right = block.columns.iter().position(|&c| c == j);
            if left.is_none() && right.is_none() {
                continue;
            }
            for (row, weight) in block
                .design
                .chunks_exact(block.columns.len())
                .zip(block.weights)
            {
                let u = left.map_or(0., |c| row[c] * self.scaling[i]);
                let v = right.map_or(0., |c| row[c] * self.scaling[j]);
                let difference = u - sign * v;
                squared += weight * difference * difference;
            }
        }
        sign * (1. - 0.5 * squared)
    }

    /// The diagonal of `H' W H`, the data part of the matrix at unit
    /// robustness weights, without the rest of the matrix.
    ///
    /// Each entry is the sum [`normal_equations`](Self::normal_equations)
    /// leaves on the diagonal at unit robustness weights, formed from the
    /// same products in the same order: a block's rows in row order, then
    /// the blocks in block order.
    fn data_diagonal(&self) -> Vec<ScaledFloat> {
        let mut diagonal = vec![ScaledFloat::new(0.); self.width];
        for block in &self.blocks {
            let columns = &block.columns;
            let mut own = vec![ScaledFloat::new(0.); columns.len()];
            for (observation, row) in block.design.chunks_exact(columns.len()).enumerate() {
                let weight = ScaledFloat::new(block.weights[observation]);
                for (sum, entry) in own.iter_mut().zip(row) {
                    let entry = ScaledFloat::new(*entry);
                    *sum = sum.add_scaled(weight.mul_scaled(entry).mul_scaled(entry));
                }
            }
            for (sum, column) in own.iter().zip(columns) {
                diagonal[*column] = diagonal[*column].add_scaled(*sum);
            }
        }
        diagonal
    }

    /// `H' W Omega H` (row-major, symmetric) and `H' W Omega z` in column units.
    ///
    /// Each block is summed on its own, over its rows in row order, into a
    /// matrix of the coefficients its rows reach. The blocks are then added
    /// to the system in block order, each sum at the place its two
    /// coefficients have there. A coefficient more than one block reaches
    /// is therefore the sum of the blocks' own sums, not one running sum
    /// over every row.
    fn normal_equations(&self, robust: Option<&[Vec<f64>]>) -> (Vec<f64>, Vec<f64>) {
        let width = self.width;
        let mut gram = vec![0.0; width * width];
        let mut moment = vec![0.0; width];
        for (position, block) in self.blocks.iter().enumerate() {
            let columns = &block.columns;
            let count = columns.len();
            // The block's own upper triangle and right-hand side.
            let mut own = vec![0.0; count * count];
            let mut own_moment = vec![0.0; count];
            let mut scaled_row = vec![0.0; count];
            let adjust = columns
                .iter()
                .any(|&column| self.units[column].to_bits() != 1_f64.to_bits());
            for (observation, row) in block.design.chunks_exact(count).enumerate() {
                let mass = block.weights[observation];
                let omega = robust.map_or(1.0, |robust| robust[position][observation]);
                let weight = mass * omega;
                let response = block.response[observation];
                let row = if adjust {
                    for ((out, &entry), &column) in scaled_row.iter_mut().zip(row).zip(columns) {
                        *out = entry * self.units[column];
                    }
                    &scaled_row[..]
                } else {
                    row
                };
                for (index, entry) in row.iter().enumerate() {
                    // A subnormal mass times the robust weight can round
                    // to zero before the column units take effect.
                    let weighted = if weight < f64::MIN_POSITIVE {
                        ScaledFloat::new(mass)
                            .mul_scaled(ScaledFloat::new(omega))
                            .mul_scaled(ScaledFloat::new(*entry))
                            .at_exponent(0)
                    } else {
                        weight * entry
                    };
                    own_moment[index] += weighted * response;
                    let sums = &mut own[index * count + index..(index + 1) * count];
                    for (sum, value) in sums.iter_mut().zip(&row[index..]) {
                        *sum += weighted * value;
                    }
                }
            }
            for (index, column) in columns.iter().enumerate() {
                moment[*column] += own_moment[index];
                for (other, other_column) in columns.iter().enumerate().skip(index) {
                    // The upper triangle, wherever the two coefficients
                    // sit in the system.
                    let low = (*column).min(*other_column);
                    let high = (*column).max(*other_column);
                    gram[low * width + high] += own[index * count + other];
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
    /// One solve per coefficient against the factor, all of them together
    /// by core's `cholesky_solve_many`: column `j` of the solution is the
    /// scaled penalized matrix solved against column `j` of the scaled data
    /// part, and entry `j` of that column is the diagonal. No inverse is
    /// formed. The diagonal does not depend on the scaling or on the
    /// elimination order.
    ///
    /// Fails when a solve overflows.
    pub(crate) fn degrees_of_freedom(&self, owners: &[usize], parts: usize) -> Result<Vec<f64>> {
        let width = self.coefficients.len();
        let solved = cholesky_solve_many(&self.factor, width, &self.gram)?;
        let mut trace = vec![0.0; parts];
        for (index, coefficient) in self.order.iter().enumerate() {
            trace[owners[*coefficient]] += solved[index * width + index];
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
    fn close(actual: &[f64], expected: &[f64], tolerance: f64) {
        assert_eq!(actual.len(), expected.len());
        for (value, reference) in actual.iter().zip(expected) {
            assert!(
                (value - reference).abs() <= tolerance,
                "{value} vs {reference}, tolerance {tolerance}"
            );
        }
    }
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
        // Offline NumPy least squares with three second-difference
        // pseudo-observations of weight 0.7. Allow 1e-9 for the quartic design.
        let design = [
            1.0,
            -1.0,
            1.0,
            -1.0,
            1.0,
            1.0,
            -0.83,
            0.6889,
            -0.5717869999999999,
            0.4745832099999999,
            1.0,
            -0.6599999999999999,
            0.4355999999999999,
            -0.28749599999999986,
            0.1897473599999999,
            1.0,
            -0.49,
            0.24009999999999998,
            -0.11764899999999999,
            0.05764800999999999,
            1.0,
            -0.31999999999999995,
            0.10239999999999996,
            -0.032767999999999985,
            0.010485759999999993,
            1.0,
            -0.1499999999999999,
            0.022499999999999975,
            -0.0033749999999999943,
            0.0005062499999999989,
            1.0,
            0.020000000000000018,
            0.0004000000000000007,
            8.000000000000022e-06,
            1.6000000000000059e-07,
            1.0,
            0.19000000000000017,
            0.03610000000000006,
            0.006859000000000018,
            0.0013032100000000045,
            1.0,
            0.3600000000000001,
            0.12960000000000008,
            0.04665600000000004,
            0.01679616000000002,
            1.0,
            0.53,
            0.28090000000000004,
            0.14887700000000004,
            0.07890481000000002,
            1.0,
            0.7000000000000002,
            0.49000000000000027,
            0.34300000000000025,
            0.24010000000000023,
            1.0,
            0.8700000000000001,
            0.7569000000000002,
            0.6585030000000003,
            0.5728976100000003,
        ];
        let weights = [0.5, 1.5, 2.5, 3.5, 0.5, 1.5, 2.5, 3.5, 0.5, 1.5, 2.5, 3.5];
        let response = [
            0.0588799919401328,
            -0.706453523378315,
            -1.01743795528181,
            -0.7949243497775809,
            -0.9191915683009981,
            -0.5349655341112299,
            0.2599640064794447,
            0.43963204873396966,
            0.7819578068849476,
            1.199815615134291,
            0.7632093666488735,
            0.4069068522480531,
        ];
        let penalty = [
            0.7, -1.4, 0.7, 0.0, 0.0, -1.4, 3.5, -2.8, 0.7, 0.0, 0.7, -2.8, 4.2, -2.8, 0.7, 0.0,
            0.7, -2.8, 3.5, -1.4, 0.0, 0.0, 0.7, -1.4, 0.7,
        ];
        let system = System::new(dense(&design, &response, &weights), &penalty, 1e-12)
            .expect("finite")
            .expect("scaled");
        let solution = solved(system.solve(None).expect("finite"));

        close(
            &solution.coefficients,
            &[
                -0.005502990013094391,
                0.9216484759854687,
                0.5485586330134266,
                -0.15684843138573806,
                -0.8723909813513668,
            ],
            1e-09,
        );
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
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|row| [row[0], row[1] * 1e6])
            .collect();
        let other = solved(
            System::new(dense(&rescaled, &response, &weights), &penalty, 1e-10)
                .expect("finite")
                .expect("scaled")
                .solve(None)
                .expect("finite"),
        );
        close(&base.coefficients, &[2., 0.5], 1e-12);
        assert!((other.coefficients[0] - 2.).abs() < 1e-10);
        assert!((other.coefficients[1] - 5e-7).abs() < 1e-16);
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
        // Exact duplicate columns remain unidentified even when the
        // specification accepts every positive representable normal pivot.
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
        let first_response = [1., 1.6, 2.4, 3.4];
        let second_response = [4., 4.5, 4.6, 4.3];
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

        // Independent NumPy solve of the eight-row system, including
        // the diagonal of the penalized inverse times the data Gram matrix.
        close(
            &joint.coefficients,
            &[1.341551335693596, 3.7246218216929528, 0.41145799806887606],
            1e-12,
        );
        let residuals = system.residuals(&joint.coefficients);
        assert_eq!(residuals.len(), 2);
        close(
            &residuals[0],
            &[
                -0.34155133569359597,
                -0.15300933376247183,
                0.2355326681686516,
                0.8240746700997756,
            ],
            1e-12,
        );
        close(
            &residuals[1],
            &[
                0.27537817830704725,
                0.3639201802381713,
                0.05246218216929499,
                -0.6589958158995808,
            ],
            1e-12,
        );
        close(
            &joint.degrees_of_freedom(&[0, 1, 2], 3).unwrap(),
            &[1.0, 1.0, 0.9681364660444158],
            1e-12,
        );
    }

    /// The rows of one block, owned by a test.
    struct Rows {
        design: Vec<f64>,
        response: Vec<f64>,
        weights: Vec<f64>,
        columns: Vec<usize>,
    }

    impl Rows {
        fn block(&self) -> Block<'_> {
            Block {
                design: &self.design,
                response: &self.response,
                weights: &self.weights,
                columns: self.columns.clone(),
            }
        }
    }

    /// Two blocks of rows with weights that are not sums of powers of two,
    /// so that the order of a sum shows in its last digit. Both reach
    /// coefficient 1; the second names it first. Every entry comes from
    /// additions, products and quotients alone, so it is the same number on
    /// every platform.
    fn shared_blocks() -> [Rows; 2] {
        let rows = |count: usize, shift: f64, columns: Vec<usize>| Rows {
            design: (0..count)
                .flat_map(|row| {
                    let x = shift + 0.37 * row as f64;
                    [0.1 + 0.05 * x * x, 1.0 / (1.0 + x)]
                })
                .collect(),
            response: (0..count)
                .map(|row| 1.0 / (2.0 + 0.7 * row as f64))
                .collect(),
            weights: (0..count).map(|row| 0.1 + 0.3 * (row % 7) as f64).collect(),
            columns,
        };
        [rows(23, 0.2, vec![0, 1]), rows(31, 0.9, vec![1, 2])]
    }

    #[test]
    fn a_shared_coefficient_holds_the_sum_of_the_blocks_own_sums() {
        let parts = shared_blocks();
        let penalty = vec![0.0; 9];
        let blocks = parts.iter().map(Rows::block).collect();
        let system = System::new(blocks, &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        let (gram, moment) = system.normal_equations(None);

        // Each block summed on its own, in row order: the entry of its
        // coefficients `left` and `right`, and its right-hand side.
        // Explicit IEEE binary64 block-wise sums, formed independently in
        // row order per cohort. One rolling sum gives a different shared diagonal.
        assert_eq!(
            gram,
            [
                60.70638944821252,
                4.437776758326029,
                0.0,
                4.437776758326029,
                345.31524703830837,
                8.843927840825494,
                0.0,
                8.843927840825494,
                1.0121948827139378
            ]
        );
        assert_eq!(
            moment,
            [2.408380641821342, 6.097607396732222, 0.6970673255299092]
        );
    }

    #[test]
    fn the_scaling_is_read_from_the_diagonal_the_assembled_matrix_has() {
        let parts = shared_blocks();
        let penalty = vec![0.5, 0.0, 0.0, 0.0, 0.3, 0.0, 0.0, 0.0, 0.0];
        let blocks = parts.iter().map(Rows::block).collect();
        let system = System::new(blocks, &penalty, 1e-10)
            .expect("finite")
            .expect("scaled");
        assert_eq!(
            system.scaling,
            [0.12782082589260027, 0.05379024882906852, 0.9939577660726969]
        );
        let solution = solved(system.solve(None).expect("finite"));
        assert!(solution.min_pivot <= 1.0 + 2.0 * f64::EPSILON);
    }
}
