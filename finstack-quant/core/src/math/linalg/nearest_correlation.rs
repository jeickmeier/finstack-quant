//! Explicit unweighted Higham projection with a source-relative distance budget.

use super::{
    CorrelationError,
    errors::{square_len, zeros},
    symmetric_eigen, validate_correlation_matrix,
};
use crate::math::summation::{ScaledSumOfSquares, scaled_dot};

/// Validated controls for an explicit correlation repair.
#[derive(Clone, Copy, Debug)]
pub struct NearestCorrelationOpts {
    tolerance: f64,
    max_iterations: usize,
    eigen_epsilon: f64,
    eigen_max_iterations: usize,
    pivot_tolerance: f64,
    max_distance: f64,
}

impl NearestCorrelationOpts {
    /// Check all controls, including when projecting an empty matrix.
    ///
    /// # Arguments
    ///
    /// * `tolerance` - Relative Frobenius stopping threshold strictly between zero and one.
    /// * `max_iterations` - Positive number of permitted projection steps.
    /// * `eigen_epsilon` - QR deflation control strictly between zero and one.
    /// * `eigen_max_iterations` - Positive iteration cap for each eigensolve.
    /// * `pivot_tolerance` - Relative PSD residual threshold in `[0,1)`.
    /// * `max_distance` - Finite nonnegative absolute Frobenius displacement limit from the full original matrix.
    pub fn new(
        tolerance: f64,
        max_iterations: usize,
        eigen_epsilon: f64,
        eigen_max_iterations: usize,
        pivot_tolerance: f64,
        max_distance: f64,
    ) -> Result<Self, CorrelationError> {
        if !(tolerance > 0.0
            && tolerance < 1.0
            && eigen_epsilon > 0.0
            && eigen_epsilon < 1.0
            && max_iterations > 0
            && eigen_max_iterations > 0
            && (0.0..1.0).contains(&pivot_tolerance)
            && max_distance.is_finite()
            && max_distance >= 0.0)
        {
            return Err(CorrelationError::InvalidOptions { reason:"require tolerance and eigen_epsilon in (0,1), positive iteration budgets, pivot_tolerance in [0,1) and finite nonnegative max_distance".into() });
        }
        Ok(Self {
            tolerance,
            max_iterations,
            eigen_epsilon,
            eigen_max_iterations,
            pivot_tolerance,
            max_distance,
        })
    }
}

/// Approximate the unweighted Frobenius projection onto PSD matrices with unit diagonal.
///
/// Each Higham iteration projects onto the full PSD cone using a Dykstra correction,
/// then restores the diagonal. Return the first stopped, numerically admissible
/// iterate within budget. No positive eigenvalue floor is imposed. A positive
/// pivot tolerance can admit a slightly indefinite iterate.
///
/// # Arguments
///
/// * `input` - Finite dimensionless coefficients in row-major order. Skew and diagonal changes count towards displacement.
/// * `n` - Number of rows and columns, zero for empty input.
/// * `opts` - Explicit solver budgets and caller's permitted displacement.
pub fn nearest_correlation(
    input: &[f64],
    n: usize,
    opts: NearestCorrelationOpts,
) -> Result<Vec<f64>, CorrelationError> {
    if square_len(n) != Some(input.len()) {
        return Err(CorrelationError::InvalidSize {
            expected: n,
            actual: input.len(),
        });
    }
    if n == 0 {
        return Ok(vec![]);
    }
    for (idx, &value) in input.iter().enumerate() {
        if !value.is_finite() {
            return Err(CorrelationError::OutOfBounds {
                i: idx / n,
                j: idx % n,
                value,
            });
        }
    }
    let allocate = || zeros(input.len()).map_err(computation);
    let mut y = allocate()?;
    for i in 0..n {
        y[i * n + i] = 1.0;
        for j in i + 1..n {
            let avg = input[i * n + j].midpoint(input[j * n + i]);
            y[i * n + j] = avg;
            y[j * n + i] = avg;
        }
    }
    let mut previous_x = allocate()?;
    previous_x.copy_from_slice(&y);
    let mut correction = allocate()?;
    let mut r = allocate()?;
    let mut x = allocate()?;
    let mut next = allocate()?;
    let mut residuals = [None; 3];
    for _ in 0..opts.max_iterations {
        subtract(&y, &correction, &mut r)?;
        let (values, mut vectors) =
            symmetric_eigen(&r, n, opts.eigen_epsilon, opts.eigen_max_iterations)
                .map_err(computation)?;
        for (entry, &eigenvalue) in vectors.iter_mut().zip(values.iter().cycle()) {
            *entry = super::errors::checked_scale(
                if eigenvalue > 0.0 { *entry } else { 0.0 },
                *entry * eigenvalue.max(0.0).sqrt(),
            )
            .map_err(computation)?;
        }
        for i in 0..n {
            for j in i..n {
                let entry = scaled_dot(&vectors[i * n..(i + 1) * n], &vectors[j * n..(j + 1) * n])
                    .map_err(computation)?;
                x[i * n + j] = entry;
                x[j * n + i] = entry;
            }
        }
        subtract(&x, &r, &mut correction)?;
        next.copy_from_slice(&x);
        for i in 0..n {
            next[i * n + i] = 1.0;
        }
        residuals = [
            relative_frobenius_diff(&x, &previous_x, &x),
            relative_frobenius_diff(&next, &y, &next),
            relative_frobenius_diff(&next, &x, &next),
        ];
        if residuals
            .iter()
            .all(|r| r.is_some_and(|v| v <= opts.tolerance))
        {
            match validate_correlation_matrix(&next, n, opts.pivot_tolerance) {
                Ok(()) => {
                    let distance = ScaledSumOfSquares::try_from_iter(
                        next.iter().zip(input).map(|(&a, &b)| a - b),
                    )
                    .and_then(|s| s.norm())
                    .ok();
                    if !distance.is_some_and(|d| d <= opts.max_distance) {
                        return Err(CorrelationError::DistanceExceeded {
                            distance,
                            max_distance: opts.max_distance,
                        });
                    }
                    return Ok(next);
                }
                Err(
                    CorrelationError::OutOfBounds { .. }
                    | CorrelationError::NotPositiveSemiDefinite { .. },
                ) => {}
                Err(e) => return Err(computation(e)),
            }
        }
        std::mem::swap(&mut previous_x, &mut x);
        std::mem::swap(&mut y, &mut next);
    }
    Err(CorrelationError::DidNotConverge {
        max_iter: opts.max_iterations,
        tol: opts.tolerance,
        residuals,
    })
}

fn computation(err: impl std::fmt::Display) -> CorrelationError {
    CorrelationError::Computation {
        reason: err.to_string(),
    }
}

fn subtract(left: &[f64], right: &[f64], out: &mut [f64]) -> Result<(), CorrelationError> {
    for ((dst, &a), &b) in out.iter_mut().zip(left).zip(right) {
        *dst = a - b;
        if !dst.is_finite() {
            return Err(computation("Dykstra correction out of range"));
        }
    }
    Ok(())
}

/// Scaled relative Frobenius difference `||a - b||_F / ||denom||_F`.
///
/// Returns `Some(0.0)` for `0 / 0`, `None` for nonzero numerator over zero
/// denominator or non-finite inputs, and `None` if the scaled ratio overflows.
fn relative_frobenius_diff(a: &[f64], b: &[f64], denom: &[f64]) -> Option<f64> {
    debug_assert_eq!(a.len(), b.len());
    debug_assert_eq!(a.len(), denom.len());

    let mut max_den = 0.0_f64;
    for &d in denom {
        if !d.is_finite() {
            return None;
        }
        max_den = max_den.max(d.abs());
    }

    let scale = if a.iter().zip(b).any(|(&x, &y)| !(x - y).is_finite()) {
        0.5
    } else {
        1.0
    };
    let mut max_half = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let half_d = scale * x - scale * y;
        if !half_d.is_finite() {
            return None;
        }
        max_half = max_half.max(half_d.abs());
    }
    if max_half == 0.0 {
        return Some(0.0);
    }
    if max_den == 0.0 {
        return None;
    }

    let mut num_ss = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let scaled = (scale * x - scale * y) / max_half;
        num_ss += scaled * scaled;
    }

    let mut den_ss = 0.0_f64;
    for &d in denom {
        let scaled = d / max_den;
        den_ss += scaled * scaled;
    }

    let ratio = (max_half / max_den) * (num_ss / den_ss).sqrt() / scale;
    if ratio.is_finite() { Some(ratio) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::linalg::validate_correlation_matrix;

    fn opts() -> NearestCorrelationOpts {
        NearestCorrelationOpts::new(1e-12, 200, f64::EPSILON, 1000, 1e-10, 1.0).unwrap()
    }

    fn max_abs_diff(a: &[f64], b: &[f64]) -> f64 {
        a.iter()
            .zip(b.iter())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0_f64, f64::max)
    }

    #[test]
    fn identity_is_fixed_point() {
        let input = vec![1.0, 0.0, 0.0, 1.0];
        let repaired = nearest_correlation(&input, 2, opts()).expect("ok");
        assert!(max_abs_diff(&input, &repaired) < 1e-12);
    }

    #[test]
    fn already_valid_matrix_is_unchanged() {
        let input = vec![1.0, 0.5, 0.3, 0.5, 1.0, 0.4, 0.3, 0.4, 1.0];
        let repaired = nearest_correlation(&input, 3, opts()).expect("ok");
        // Valid PSD correlation matrices are a fixed point of the projection.
        assert!(max_abs_diff(&input, &repaired) < 1e-8);
        validate_correlation_matrix(&repaired, 3, 1e-10).expect("repaired matrix is valid");
    }

    #[test]
    fn rejects_wrong_size() {
        let input = vec![1.0, 0.5, 0.5, 1.0];
        let err = nearest_correlation(&input, 3, opts()).expect_err("size mismatch");
        assert!(matches!(err, CorrelationError::InvalidSize { .. }));
    }

    #[test]
    fn rejects_overflowing_dimensions_without_panicking() {
        for n in [usize::MAX, 1usize << (usize::BITS / 2)] {
            let err = nearest_correlation(&[], n, opts())
                .expect_err("an overflowing dimension is invalid");
            assert!(
                matches!(err, CorrelationError::InvalidSize { expected, actual: 0 } if expected == n)
            );
            assert!(err.to_string().contains("Invalid matrix size"));
        }
    }

    #[test]
    fn original_skew_and_diagonal_count_toward_distance() {
        let input = [0., 1., -1., 1.];
        // The symmetric part has zero off-diagonals, distance sqrt(3).
        let err = nearest_correlation(&input, 2, opts()).unwrap_err();
        assert!(
            matches!(err,CorrelationError::DistanceExceeded{distance:Some(d),..} if (d-1.7320508075688772).abs()<1e-15)
        );
        let controls = NearestCorrelationOpts::new(1e-12, 1, f64::EPSILON, 1000, 0., 2.).unwrap();
        assert_eq!(
            nearest_correlation(&input, 2, controls).unwrap(),
            [1., 0., 0., 1.]
        );
    }

    #[test]
    fn non_finite_input_reports_out_of_bounds() {
        let input = vec![1.0, f64::NAN, f64::NAN, 1.0];
        let err = nearest_correlation(&input, 2, opts())
            .expect_err("non-finite off-diagonal must be reported");

        assert!(matches!(
            err,
            CorrelationError::OutOfBounds { i: 0, j: 1, value } if value.is_nan()
        ));
    }

    #[test]
    fn non_finite_diagonal_reports_out_of_bounds() {
        let err = nearest_correlation(&[f64::NAN], 1, opts())
            .expect_err("non-finite diagonal must be reported");

        assert!(matches!(
            err,
            CorrelationError::OutOfBounds { i: 0, j: 0, value } if value.is_nan()
        ));
    }

    /// The algorithm is Higham (2002) Algorithm 3.3: the Dykstra correction is
    /// carried on the PSD-cone projection only, which suffices for optimality
    /// because the unit-diagonal set is affine (Boyle & Dykstra 1986). It
    /// therefore converges to the Frobenius-nearest valid correlation matrix.
    ///
    /// For the 3×3 equicorrelation counter-example at ρ = −0.55, positive
    /// semidefiniteness requires ρ ≥ −1/2, and the unique nearest correlation
    /// matrix (which inherits the input's permutation symmetry) has all
    /// off-diagonals = −0.5 — Frobenius distance √(6·0.05²) ≈ 0.1225. This
    /// test locks in convergence to that analytic optimum.
    #[test]
    fn converges_to_frobenius_nearest_matrix() {
        // Higham (2002) canonical counter-example: symmetric, unit diagonal,
        // but not PSD (smallest eigenvalue is −0.1).
        let input = vec![
            1.0, -0.55, -0.55, //
            -0.55, 1.0, -0.55, //
            -0.55, -0.55, 1.0,
        ];
        assert!(validate_correlation_matrix(&input, 3, 1e-10).is_err());
        let repaired = nearest_correlation(&input, 3, opts()).expect("ok");

        // The repaired matrix must be a valid correlation matrix.
        validate_correlation_matrix(&repaired, 3, 1e-10)
            .expect("repaired is a valid correlation matrix");

        // All off-diagonals converge to the analytic Frobenius-nearest
        // optimum of −0.5 (the PSD boundary for 3×3 equicorrelation).
        let nearest_offdiag = -0.5_f64;
        for i in 0..3 {
            assert!((repaired[i * 3 + i] - 1.0).abs() < 1e-10, "diagonal {i}");
            for j in 0..3 {
                assert!(
                    (repaired[i * 3 + j] - repaired[j * 3 + i]).abs() < 1e-10,
                    "asymmetry at ({i}, {j})"
                );
                let expected = if i == j { 1.0 } else { nearest_offdiag };
                let diff = (repaired[i * 3 + j] - expected).abs();
                assert!(
                    diff < 1e-10,
                    "nearest-correlation regression: repaired[{i},{j}]={:.6} expected {expected:.6} (diff={diff:.2e})",
                    repaired[i * 3 + j]
                );
            }
        }
    }

    /// The iteration must repair a small diagonal defect. A PSD
    /// input with diagonals up to 1e-3 off must still come back with an exact
    /// unit diagonal that passes the strict validator.
    #[test]
    fn repairs_diagonal_defect() {
        let input = vec![
            1.0005, 0.2, 0.1, //
            0.2, 0.9995, 0.3, //
            0.1, 0.3, 1.0002,
        ];
        let repaired = nearest_correlation(&input, 3, opts()).expect("ok");
        for i in 0..3 {
            assert!(
                (repaired[i * 3 + i] - 1.0).abs() < 1e-15,
                "diag[{i}] = {}",
                repaired[i * 3 + i]
            );
        }
        validate_correlation_matrix(&repaired, 3, 1e-10)
            .expect("repaired matrix passes strict validator");
    }

    /// Iteration-budget exhaustion must surface as `DidNotConverge`, not as a
    /// (misleading) PSD-validation failure.
    #[test]
    fn iteration_exhaustion_reports_did_not_converge() {
        let input = vec![
            1.0, -0.55, -0.55, //
            -0.55, 1.0, -0.55, //
            -0.55, -0.55, 1.0,
        ];
        let opts = NearestCorrelationOpts::new(1e-16, 1, f64::EPSILON, 1000, 1e-10, 1.0).unwrap();
        let err = nearest_correlation(&input, 3, opts).expect_err("must not converge");
        assert!(matches!(
            err,
            CorrelationError::DidNotConverge { max_iter: 1, .. }
        ));
    }

    /// With a loose user tolerance the converged iterate alone is only PSD up
    /// to ~tol; the final feasibility check must still produce a matrix
    /// that passes the strict validator.
    #[test]
    fn loose_tolerance_output_still_passes_strict_validation() {
        let input = vec![
            1.0, -0.55, -0.55, //
            -0.55, 1.0, -0.55, //
            -0.55, -0.55, 1.0,
        ];
        let opts = NearestCorrelationOpts::new(1e-4, 200, f64::EPSILON, 1000, 1e-10, 1.0).unwrap();
        let repaired = nearest_correlation(&input, 3, opts).expect("converges");
        validate_correlation_matrix(&repaired, 3, 1e-10).expect("valid despite loose tolerance");
    }

    #[test]
    fn strict_coefficient_admission_after_metrics_pass() {
        let options = NearestCorrelationOpts::new(0.99, 1, f64::EPSILON, 1000, 0.99, 10.0).unwrap();
        assert!(matches!(
            nearest_correlation(&[1., 2., 2., 1.], 2, options),
            Err(CorrelationError::DidNotConverge { .. })
        ));
    }

    #[test]
    fn invalid_controls() {
        for controls in [
            NearestCorrelationOpts::new(0., 1, 0.1, 1, 0., 0.),
            NearestCorrelationOpts::new(0.1, 0, 0.1, 1, 0., 0.),
            NearestCorrelationOpts::new(0.1, 1, f64::NAN, 1, 0., 0.),
            NearestCorrelationOpts::new(0.1, 1, 0.1, 0, 0., 0.),
            NearestCorrelationOpts::new(0.1, 1, 0.1, 1, 1., 0.),
            NearestCorrelationOpts::new(0.1, 1, 0.1, 1, 0., f64::INFINITY),
            NearestCorrelationOpts::new(0.1, 1, 0.1, 1, 0., -1.),
        ] {
            assert!(matches!(
                controls,
                Err(CorrelationError::InvalidOptions { .. })
            ));
        }
    }

    #[test]
    fn relative_frobenius_diff_handles_extreme_scales_and_zero_denominators() {
        let big = [f64::MAX, 0.0];
        let neg_big = [-f64::MAX, 0.0];
        assert_eq!(relative_frobenius_diff(&big, &neg_big, &big), Some(2.0));
        assert_eq!(relative_frobenius_diff(&big, &big, &[0.0, 0.0]), Some(0.0));
        assert_eq!(
            relative_frobenius_diff(&big, &[0.0, 0.0], &[0.0, 0.0]),
            None
        );
        assert_eq!(relative_frobenius_diff(&big, &big, &[f64::NAN, 0.0]), None);
    }

    /// Smoke test for the `n > 40` regime: the divide-and-conquer
    /// `symmetric_eigen` path must produce a valid correlation matrix
    /// in fractions of a second.
    #[test]
    fn nearest_corr_scales_past_forty_dimensions() {
        let n = 60;
        // Construct a "near-correlation" matrix: identity plus a low-rank
        // perturbation that makes some eigenvalues mildly negative.
        let mut input = vec![0.0; n * n];
        for i in 0..n {
            input[i * n + i] = 1.0;
            for j in (i + 1)..n {
                let rho = 0.2 + 0.6 * ((i as f64 + 1.0) / (j as f64 + 1.0)); // off-diag > 1 sometimes
                let rho = rho.clamp(-0.9, 0.9);
                input[i * n + j] = rho;
                input[j * n + i] = rho;
            }
        }

        let opts = NearestCorrelationOpts::new(1e-9, 400, f64::EPSILON, 1000, 1e-10, 1.0).unwrap();
        let repaired = nearest_correlation(&input, n, opts).expect("converges");

        // Unit diagonal, symmetry, and PSD — the three invariants the
        // projection must restore.
        validate_correlation_matrix(&repaired, n, 1e-10).expect("valid correlation matrix");
        for i in 0..n {
            assert!(
                (repaired[i * n + i] - 1.0).abs() < 1e-9,
                "diag[{i}] = {}",
                repaired[i * n + i]
            );
            for j in (i + 1)..n {
                let d = (repaired[i * n + j] - repaired[j * n + i]).abs();
                assert!(d < 1e-10, "asym at ({i},{j}): {d}");
            }
        }
    }
}
