//! The natural cubic spline in its knot-value (cardinal) form.
//!
//! The coefficients of the spline are its values at the knots. Following
//! Green and Silverman (1994, chapter 2), with knot spacings `h`, the banded
//! matrices `Q` (knots by interior knots) and `R` (interior knots squared)
//! give the second derivatives at the interior knots as `R^-1 Q' g` and the
//! integral of the squared second derivative as `g' Q R^-1 Q' g`. The second
//! derivative is zero at both boundary knots, so the curve is a straight
//! line beyond them.

use finstack_quant_core::math::linalg::{cholesky_decomposition, cholesky_solve};
use finstack_quant_core::{Error, Result};

/// A natural cubic spline basis on fixed knots.
#[derive(Debug, Clone)]
pub(crate) struct NaturalCubic {
    /// Knot positions: finite, strictly increasing, at least three.
    knots: Vec<f64>,
    /// `R^-1 Q'`, row-major with one row per interior knot and one column per
    /// knot: row `j` gives the second derivative at knot `j + 1` as a linear
    /// function of the knot values.
    second: Vec<f64>,
}

impl NaturalCubic {
    /// Build the basis on `knots`.
    ///
    /// Fails with a validation error when there are fewer than three knots,
    /// one is not finite, they are not strictly increasing, or the spacings
    /// are so unequal that `R` cannot be factored.
    pub(crate) fn new(knots: &[f64]) -> Result<Self> {
        let count = knots.len();
        if count < 3 {
            return Err(Error::Validation(format!(
                "a natural cubic spline needs at least three knots, found {count}"
            )));
        }
        if knots.iter().any(|knot| !knot.is_finite())
            || knots.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(Error::Validation(
                "spline knots must be finite and strictly increasing".to_string(),
            ));
        }
        let interior = count - 2;
        let mut r = vec![0.0; interior * interior];
        for column in 0..interior {
            let (left, right) = spacings(knots, column);
            r[column * interior + column] = (left + right) / 3.0;
            if column + 1 < interior {
                r[column * interior + column + 1] = right / 6.0;
                r[(column + 1) * interior + column] = right / 6.0;
            }
        }
        let factor = cholesky_decomposition(&r, interior).map_err(|error| {
            Error::Validation(format!(
                "spline knots are too unevenly spaced to build the basis: {error}"
            ))
        })?;
        let mut second = vec![0.0; interior * count];
        let mut rhs = vec![0.0; interior];
        let mut solution = vec![0.0; interior];
        for knot in 0..count {
            for (column, entry) in rhs.iter_mut().enumerate() {
                *entry = q_entry(knots, knot, column);
            }
            cholesky_solve(&factor, &rhs, &mut solution)?;
            for (row, value) in solution.iter().enumerate() {
                second[row * count + knot] = *value;
            }
        }
        Ok(Self {
            knots: knots.to_vec(),
            second,
        })
    }

    /// The knots.
    #[cfg(test)]
    pub(crate) fn knots(&self) -> &[f64] {
        &self.knots
    }

    /// Number of knots, which is the number of coefficients.
    pub(crate) fn width(&self) -> usize {
        self.knots.len()
    }

    /// Write the basis row at `x` into `row`, which has one entry per knot:
    /// the dot product of the row with the knot values is the spline at `x`.
    ///
    /// Beyond a boundary knot the row is the straight line that continues
    /// the spline. This function does not clamp; the caller does.
    pub(crate) fn row(&self, x: f64, row: &mut [f64]) {
        let count = self.knots.len();
        row.fill(0.0);
        let first = self.knots[0];
        let last = self.knots[count - 1];
        if x <= first {
            let spacing = self.knots[1] - first;
            let step = x - first;
            row[0] = 1.0 - step / spacing;
            row[1] = step / spacing;
            self.add_second(1, -step * spacing / 6.0, row);
            return;
        }
        if x >= last {
            let spacing = last - self.knots[count - 2];
            let step = x - last;
            row[count - 1] = 1.0 + step / spacing;
            row[count - 2] = -step / spacing;
            self.add_second(count - 2, step * spacing / 6.0, row);
            return;
        }
        // `first < x < last`, so the first knot above `x` has an index in
        // `1..count`.
        let upper = self.knots.partition_point(|knot| *knot <= x);
        let lower = upper - 1;
        let spacing = self.knots[upper] - self.knots[lower];
        let above = x - self.knots[lower];
        let below = self.knots[upper] - x;
        row[lower] = below / spacing;
        row[upper] = above / spacing;
        let cross = above * below / 6.0;
        self.add_second(lower, -cross * (1.0 + below / spacing), row);
        self.add_second(upper, -cross * (1.0 + above / spacing), row);
    }

    /// The curvature penalty `Q R^-1 Q'`, row-major and exactly symmetric:
    /// `g' P g` is the integral of the squared second derivative of the
    /// spline with knot values `g`.
    pub(crate) fn penalty(&self) -> Vec<f64> {
        let count = self.knots.len();
        let interior = count - 2;
        let mut penalty = vec![0.0; count * count];
        for knot in 0..count {
            for column in knot.saturating_sub(2)..=knot.min(interior - 1) {
                let q = q_entry(&self.knots, knot, column);
                let second = &self.second[column * count..(column + 1) * count];
                for (out, value) in penalty[knot * count..(knot + 1) * count]
                    .iter_mut()
                    .zip(second)
                {
                    *out += q * value;
                }
            }
        }
        for row in 0..count {
            for column in 0..row {
                let mean = 0.5 * (penalty[row * count + column] + penalty[column * count + row]);
                penalty[row * count + column] = mean;
                penalty[column * count + row] = mean;
            }
        }
        penalty
    }

    /// Add `scale` times the second derivative at `knot`, as a linear
    /// function of the knot values, to `row`. It is zero at a boundary knot.
    fn add_second(&self, knot: usize, scale: f64, row: &mut [f64]) {
        let count = self.knots.len();
        if knot == 0 || knot + 1 == count {
            return;
        }
        let start = (knot - 1) * count;
        for (out, value) in row.iter_mut().zip(&self.second[start..start + count]) {
            *out += scale * value;
        }
    }
}

/// The spacings to the left and right of interior knot `column + 1`.
fn spacings(knots: &[f64], column: usize) -> (f64, f64) {
    (
        knots[column + 1] - knots[column],
        knots[column + 2] - knots[column + 1],
    )
}

/// Entry of `Q` for `knot` and interior column `column`: zero unless
/// `column <= knot <= column + 2`.
fn q_entry(knots: &[f64], knot: usize, column: usize) -> f64 {
    let (left, right) = spacings(knots, column);
    match knot.checked_sub(column) {
        Some(0) => 1.0 / left,
        Some(1) => -1.0 / left - 1.0 / right,
        Some(2) => 1.0 / right,
        _ => 0.0,
    }
}

/// A spline term prepared for one cohort: the basis and the range of `x` the
/// cohort's training rows cover.
#[derive(Debug, Clone)]
pub(crate) struct SplineState {
    basis: NaturalCubic,
    x_min: f64,
    x_max: f64,
}

impl SplineState {
    /// Freeze the basis with the supported range `[x_min, x_max]`.
    pub(crate) fn new(basis: NaturalCubic, x_min: f64, x_max: f64) -> Self {
        Self {
            basis,
            x_min,
            x_max,
        }
    }

    /// The basis.
    pub(crate) fn basis(&self) -> &NaturalCubic {
        &self.basis
    }

    /// The supported range, smallest `x` first.
    #[cfg(test)]
    pub(crate) fn range(&self) -> (f64, f64) {
        (self.x_min, self.x_max)
    }

    /// Write the design row at `x`, clamped to the supported range. This
    /// clamp is the only extrapolation rule: the curve is flat outside the
    /// range for every caller.
    pub(crate) fn row(&self, x: f64, row: &mut [f64]) {
        self.basis.row(x.clamp(self.x_min, self.x_max), row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOTS: [f64; 6] = [1.0, 2.0, 3.5, 5.0, 7.0, 10.0];

    fn basis() -> NaturalCubic {
        NaturalCubic::new(&KNOTS).expect("valid knots")
    }

    fn row_at(basis: &NaturalCubic, x: f64) -> Vec<f64> {
        let mut row = vec![0.0; basis.width()];
        basis.row(x, &mut row);
        row
    }

    fn value(basis: &NaturalCubic, values: &[f64], x: f64) -> f64 {
        row_at(basis, x)
            .iter()
            .zip(values)
            .map(|(weight, value)| weight * value)
            .sum()
    }

    #[test]
    fn the_basis_is_one_at_its_own_knot_and_zero_at_the_others() {
        let basis = basis();
        for (index, knot) in KNOTS.iter().enumerate() {
            let row = row_at(&basis, *knot);
            for (other, weight) in row.iter().enumerate() {
                let expected = if other == index { 1.0 } else { 0.0 };
                assert!(
                    (weight - expected).abs() < 1e-14,
                    "knot {index}, entry {other}"
                );
            }
        }
    }

    #[test]
    fn the_basis_sums_to_one_everywhere_tails_included() {
        let basis = basis();
        for step in 0..=260 {
            let x = -3.0 + 0.0625 * f64::from(step);
            let sum: f64 = row_at(&basis, x).iter().sum();
            assert!((sum - 1.0).abs() < 1e-12, "x = {x}: {sum}");
        }
    }

    #[test]
    fn the_spline_reproduces_a_straight_line() {
        let basis = basis();
        let values: Vec<f64> = KNOTS.iter().map(|knot| 2.0 - 0.75 * knot).collect();
        for x in [-4.0, 0.0, 1.0, 1.7, 4.2, 9.9, 10.0, 14.5] {
            assert!(
                (value(&basis, &values, x) - (2.0 - 0.75 * x)).abs() < 1e-12,
                "x = {x}"
            );
        }
    }

    #[test]
    fn the_spline_is_twice_continuously_differentiable_and_natural() {
        let basis = basis();
        let values = [3.0, 1.0, 4.0, 1.0, 5.0, 9.0];
        let step = 1e-4;
        let second = |x: f64| {
            (value(&basis, &values, x + step) - 2.0 * value(&basis, &values, x)
                + value(&basis, &values, x - step))
                / (step * step)
        };
        // The second derivative is continuous across an interior knot ...
        for knot in &KNOTS[1..5] {
            let left = second(knot - 2.0 * step);
            let right = second(knot + 2.0 * step);
            assert!(
                (left - right).abs() < 1e-2,
                "knot {knot}: {left} vs {right}"
            );
        }
        // ... and zero beyond the boundary knots, where the curve is a line.
        for x in [-2.0, 0.5, 10.5, 13.0] {
            assert!(second(x).abs() < 1e-5, "x = {x}: {}", second(x));
        }
    }

    #[test]
    fn the_curve_is_linear_beyond_a_boundary_knot() {
        let basis = basis();
        let values = [3.0, 1.0, 4.0, 1.0, 5.0, 9.0];
        for (near, mid, far) in [(1.0, 0.0, -1.0), (10.0, 11.5, 13.0)] {
            let slope_near =
                (value(&basis, &values, mid) - value(&basis, &values, near)) / (mid - near);
            let slope_far =
                (value(&basis, &values, far) - value(&basis, &values, mid)) / (far - mid);
            assert!((slope_near - slope_far).abs() < 1e-12);
        }
    }

    /// The second derivative of the spline at `x`, from the knot values.
    fn second_derivative(basis: &NaturalCubic, values: &[f64], x: f64) -> f64 {
        let count = basis.width();
        let at_knot = |knot: usize| {
            if knot == 0 || knot + 1 == count {
                return 0.0;
            }
            basis.second[(knot - 1) * count..knot * count]
                .iter()
                .zip(values)
                .map(|(weight, value)| weight * value)
                .sum::<f64>()
        };
        let upper = basis
            .knots
            .partition_point(|knot| *knot <= x)
            .clamp(1, count - 1);
        let lower = upper - 1;
        let spacing = basis.knots[upper] - basis.knots[lower];
        (at_knot(lower) * (basis.knots[upper] - x) + at_knot(upper) * (x - basis.knots[lower]))
            / spacing
    }

    #[test]
    fn the_penalty_equals_quadrature_of_the_squared_second_derivative() {
        let basis = basis();
        let penalty = basis.penalty();
        let count = basis.width();
        let values = [3.0, 1.0, 4.0, 1.0, 5.0, 9.0];
        let quadratic: f64 = (0..count)
            .flat_map(|row| (0..count).map(move |column| (row, column)))
            .map(|(row, column)| values[row] * penalty[row * count + column] * values[column])
            .sum();
        // The second derivative is piecewise linear, so its square is a
        // quadratic on each interval and Simpson's rule integrates it exactly.
        let mut integral = 0.0;
        for pair in KNOTS.windows(2) {
            let (left, right) = (pair[0], pair[1]);
            let mid = 0.5 * (left + right);
            let square = |x: f64| second_derivative(&basis, &values, x).powi(2);
            // Evaluate just inside the interval so the lookup stays in it.
            integral += (right - left) / 6.0
                * (square(left + 1e-12) + 4.0 * square(mid) + square(right - 1e-12));
        }
        assert!(
            (quadratic - integral).abs() < 1e-8 * integral,
            "{quadratic} vs {integral}"
        );
    }

    #[test]
    fn the_penalty_is_symmetric_and_spares_constants_and_lines() {
        let basis = basis();
        let penalty = basis.penalty();
        let count = basis.width();
        for row in 0..count {
            for column in 0..count {
                assert_eq!(
                    penalty[row * count + column].to_bits(),
                    penalty[column * count + row].to_bits()
                );
            }
        }
        let apply = |values: &[f64]| -> Vec<f64> {
            (0..count)
                .map(|row| {
                    (0..count)
                        .map(|column| penalty[row * count + column] * values[column])
                        .sum()
                })
                .collect()
        };
        let constant = vec![1.0; count];
        let line: Vec<f64> = KNOTS.to_vec();
        for unpenalized in [constant, line] {
            for entry in apply(&unpenalized) {
                assert!(entry.abs() < 1e-12, "{entry}");
            }
        }
    }

    #[test]
    fn the_penalty_has_rank_of_the_knot_count_minus_two() {
        let basis = basis();
        let count = basis.width();
        let penalty = nalgebra::DMatrix::from_row_slice(count, count, &basis.penalty());
        let eigenvalues = penalty.symmetric_eigenvalues();
        let largest = eigenvalues.iter().copied().fold(0.0_f64, f64::max);
        let positive = eigenvalues
            .iter()
            .filter(|value| **value > 1e-10 * largest)
            .count();
        assert_eq!(positive, count - 2);
        assert!(eigenvalues.iter().all(|value| *value > -1e-10 * largest));
    }

    #[test]
    fn the_state_clamps_to_the_supported_range() {
        // The data stops inside the knots on the left and beyond them on the
        // right.
        let state = SplineState::new(basis(), 2.5, 12.0);
        let values = [3.0, 1.0, 4.0, 1.0, 5.0, 9.0];
        let at = |x: f64| -> f64 {
            let mut row = vec![0.0; 6];
            state.row(x, &mut row);
            row.iter()
                .zip(values)
                .map(|(weight, value)| weight * value)
                .sum()
        };
        // Flat outside the range on both sides.
        assert_eq!(at(-5.0).to_bits(), at(2.5).to_bits());
        assert_eq!(at(1.0).to_bits(), at(2.5).to_bits());
        assert_eq!(at(40.0).to_bits(), at(12.0).to_bits());
        // Linear between the last knot and the range end beyond it.
        let slope_inner = (at(11.0) - at(10.0)) / 1.0;
        let slope_outer = (at(12.0) - at(11.0)) / 1.0;
        assert!((slope_inner - slope_outer).abs() < 1e-12);
        // Inside the range the clamp changes nothing.
        assert_eq!(
            at(4.2).to_bits(),
            value(state.basis(), &values, 4.2).to_bits()
        );
        assert_eq!(state.range(), (2.5, 12.0));
    }

    #[test]
    fn invalid_knots_are_rejected() {
        assert!(NaturalCubic::new(&[1.0, 2.0]).is_err());
        assert!(NaturalCubic::new(&[1.0, 2.0, 2.0]).is_err());
        assert!(NaturalCubic::new(&[1.0, f64::NAN, 3.0]).is_err());
        assert!(NaturalCubic::new(&[3.0, 2.0, 1.0]).is_err());
    }

    #[test]
    fn three_knots_give_one_interior_second_derivative() {
        let basis = NaturalCubic::new(&[0.0, 1.0, 3.0]).expect("valid");
        assert_eq!(basis.knots(), &[0.0, 1.0, 3.0]);
        let values = [0.0, 1.0, 0.0];
        // Interpolates the middle value.
        assert!((value(&basis, &values, 1.0) - 1.0).abs() < 1e-14);
        let sum: f64 = row_at(&basis, 2.2).iter().sum();
        assert!((sum - 1.0).abs() < 1e-14);
    }
}
