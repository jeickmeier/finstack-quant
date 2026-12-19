//! The natural cubic spline in its knot-value (cardinal) form.
//!
//! The coefficients of the spline are its values at the knots. Following
//! Green and Silverman (1994, chapter 2), with knot spacings `h`, the banded
//! matrices `Q` (knots by interior knots) and `R` (interior knots squared)
//! give the second derivatives at the interior knots as `R^-1 Q' g` and the
//! integral of the squared second derivative as `g' Q R^-1 Q' g`. The second
//! derivative is zero at both boundary knots, so the curve is a straight
//! line beyond them.

use finstack_quant_core::math::interp::validate_knots;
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
        validate_knots(knots).map_err(|_| {
            Error::Validation("spline knots must be finite and strictly increasing".to_string())
        })?;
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

    fn close(actual: &[f64], expected: &[f64], tolerance: f64) {
        assert_eq!(actual.len(), expected.len());
        for (value, reference) in actual.iter().zip(expected) {
            assert!(
                (value - reference).abs() <= tolerance,
                "{value} vs {reference}, tolerance {tolerance}"
            );
        }
    }
    // Natural cardinal functions tabulated independently with SciPy
    // CubicSpline, including both sides of knots and linear tangent tails.
    // Penalty integrated exactly on each piece by two-node Gauss quadrature.
    #[derive(serde::Deserialize)]
    struct Reference {
        rows: Vec<(f64, [f64; 6])>,
        penalty: Vec<f64>,
        second: Vec<f64>,
    }
    fn reference() -> Reference {
        serde_json::from_str(include_str!("../../tests/data/checks/natural_basis.json")).unwrap()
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
    fn cardinal_rows_cover_interiors_knots_and_linear_tails() {
        let spline = basis();
        let data = reference();
        assert_eq!(data.rows.len(), 303);
        for (x, row) in data.rows {
            close(&row_at(&spline, x), &row, 1e-12);
        }
    }
    #[test]
    fn interior_second_derivatives_and_integrated_penalty_match_natural_basis() {
        let spline = basis();
        let data = reference();
        close(&spline.second, &data.second, 1e-12);
        close(&spline.penalty(), &data.penalty, 1e-12);
        let penalty = spline.penalty();
        for i in 0..6 {
            for j in 0..6 {
                assert_eq!(penalty[6 * i + j].to_bits(), penalty[6 * j + i].to_bits());
            }
        }
    }
    #[test]
    fn the_state_clamps_to_the_supported_range() {
        let state = SplineState::new(basis(), 2.5, 12.0);
        assert_eq!(state.range(), (2.5, 12.0));
        let mut row = [0.; 6];
        for (x, expected) in [
            (
                -5.0,
                [
                    -0.14267015706806283,
                    0.8511246848943184,
                    0.3569904983517549,
                    -0.07635253054101221,
                    0.01211944929222416,
                    -0.0012119449292224162,
                ],
            ),
            (
                1.0,
                [
                    -0.14267015706806283,
                    0.8511246848943184,
                    0.3569904983517549,
                    -0.07635253054101221,
                    0.01211944929222416,
                    -0.0012119449292224162,
                ],
            ),
            (
                2.5,
                [
                    -0.14267015706806283,
                    0.8511246848943184,
                    0.3569904983517549,
                    -0.07635253054101221,
                    0.01211944929222416,
                    -0.0012119449292224162,
                ],
            ),
            (
                4.2,
                [
                    0.03870157068062827,
                    -0.15050610820244328,
                    0.6677246461120806,
                    0.5011549350397518,
                    -0.06341671514446386,
                    0.006341671514446386,
                ],
            ),
            (10.0, [0.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
            (
                11.0,
                [
                    -0.00785340314136125,
                    0.030541012216404873,
                    -0.10471204188481652,
                    0.29013961605584654,
                    -0.6479057591623034,
                    1.4397905759162302,
                ],
            ),
            (
                12.0,
                [
                    -0.0157068062827225,
                    0.06108202443280976,
                    -0.2094240837696331,
                    0.5802792321116931,
                    -1.295811518324607,
                    1.8795811518324608,
                ],
            ),
            (
                40.0,
                [
                    -0.0157068062827225,
                    0.06108202443280976,
                    -0.2094240837696331,
                    0.5802792321116931,
                    -1.295811518324607,
                    1.8795811518324608,
                ],
            ),
        ] {
            state.row(x, &mut row);
            close(&row, &expected, 1e-12);
        }
        let bits = |x: f64| {
            let mut r = [0.; 6];
            state.row(x, &mut r);
            r.map(f64::to_bits)
        };
        assert_eq!(bits(-5.0), bits(2.5));
        assert_eq!(bits(1.0), bits(2.5));
        assert_eq!(bits(40.0), bits(12.0));
        let interior: Vec<u64> = row_at(&state.basis, 4.2)
            .into_iter()
            .map(f64::to_bits)
            .collect();
        assert_eq!(bits(4.2).as_slice(), interior.as_slice());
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
        close(&row_at(&basis, 1.), &[0.0, 1.0, 0.0], 1e-14);
        close(
            &row_at(&basis, 2.2),
            &[-0.22400000000000003, 0.7359999999999999, 0.4880000000000001],
            1e-14,
        );
    }
}
