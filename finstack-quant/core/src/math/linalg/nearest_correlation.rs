//! Higham (2002) nearest correlation matrix projection.
//!
//! Given a symmetric matrix `A` that is *approximately* a correlation matrix
//! (e.g. a sample correlation corrupted by estimation noise or a user-supplied
//! matrix with small PSD violations), this module finds a nearby valid
//! correlation matrix:
//!
//! ```text
//! X s.t. X = Xᵀ, diag(X) = 1, λ_min(X) ≥ 1e-8,   ‖X − A‖_F small.
//! ```
//!
//! Higham's alternating-projections algorithm iteratively projects onto the
//! PSD cone (eigenvalues floored at `1e-8`, so a strict Cholesky accepts the
//! result) and the "unit diagonal" hyperplane until convergence. This
//! implementation carries a Dykstra correction term only for the PSD-cone
//! projection; the unit-diagonal projection step needs no correction term
//! because the unit-diagonal set is *affine*, and Dykstra increments are
//! provably unnecessary for affine sets (Boyle & Dykstra 1986). This is
//! exactly Higham (2002) Algorithm 3.3, which converges to the
//! Frobenius-nearest valid correlation matrix (up to the configured
//! tolerance). It is the standard remedy for real-world correlation matrices
//! that fail Cholesky by a small margin.
//!
//! # References
//!
//! - Higham, N. J. (2002). "Computing the nearest correlation matrix — A
//!   problem from finance." *IMA Journal of Numerical Analysis*, 22(3), 329–343.
//!   Algorithm 3.3. `docs/REFERENCES.md#higham-accuracy-and-stability`
//! - Boyle, J. P., & Dykstra, R. L. (1986). "A method for finding projections
//!   onto the intersection of convex sets in Hilbert spaces." *Advances in
//!   Order Restricted Statistical Inference*, Lecture Notes in Statistics 37,
//!   28–47.
//!
//! # When to use
//!
//! Use `nearest_correlation` when an upstream pipeline produces a matrix
//! that *should* be a correlation matrix but has small numerical defects
//! (typical causes: thresholded sample estimates, shrinkage, missing-data
//! imputation, user-edited blocks). When the input is wildly off — e.g.
//! asymmetric by more than rounding, diagonal very far from 1, or the target
//! application rejects any silent modification — validate first and let the
//! caller decide.

use super::CorrelationError;

/// Smallest eigenvalue the PSD projection keeps.
///
/// The exact nearest correlation matrix sits on the boundary of the PSD cone,
/// where rounding leaves its smallest eigenvalue on either side of zero
/// (`-2.7e-11` for `[[1, .9, .7], [.9, 1, .3], [.7, .3, 1]]`). Flooring the
/// projected spectrum at `1e-8` puts the repair a rounding-proof distance
/// inside the cone, so [`cholesky_correlation`](super::cholesky_correlation)
/// with a zero pivot tolerance factors it. On a unit-diagonal matrix the
/// floor moves entries by `O(1e-8)`; the 3×3 equicorrelation optimum at
/// `-1/2` becomes `-(1 - 1e-8) / 2`.
const EIGENVALUE_FLOOR: f64 = 1e-8;

/// Convergence parameters for [`nearest_correlation()`].
///
/// The defaults (`max_iter = 200`, `tol = 1e-10`) are a conservative balance
/// between runtime and accuracy for correlation matrices up to ~50×50 that
/// typically arise in credit and rates applications.
#[derive(Debug, Clone, Copy)]
pub struct NearestCorrelationOpts {
    /// Maximum number of alternating projection iterations.
    pub max_iter: usize,
    /// Frobenius-norm tolerance on the change between successive iterates.
    pub tol: f64,
}

impl Default for NearestCorrelationOpts {
    fn default() -> Self {
        Self {
            max_iter: 200,
            tol: 1e-10,
        }
    }
}

/// Compute the nearest valid correlation matrix to `input` using Higham's
/// alternating-projection algorithm (Higham 2002, Algorithm 3.3).
///
/// The returned matrix is symmetric, has unit diagonal, and is positive
/// definite: [`validate_correlation_matrix`](super::validate_correlation_matrix)
/// and [`cholesky_correlation`](super::cholesky_correlation) with a zero pivot
/// tolerance both accept it. An input that already passes both is returned
/// with its diagonal set to one. Otherwise the iteration converges to the
/// Frobenius-nearest correlation matrix whose eigenvalues are at least `1e-8`,
/// up to the configured tolerance: the Dykstra correction is carried on the
/// PSD-cone projection only, which suffices because the unit-diagonal set is
/// affine (Boyle & Dykstra 1986). Convergence is declared only once the
/// iterate passes both checks.
///
/// The input is expected to be nearly symmetric with a diagonal close to 1.
/// Gross violations (asymmetry beyond 1e-6, diagonal entries far from 1, etc.)
/// are rejected with an error rather than silently "fixed", because those
/// usually indicate upstream data corruption rather than numerical noise.
///
/// # Arguments
///
/// * `input` — Flattened `n × n` matrix in row-major order.
/// * `n`     — Matrix dimension.
/// * `opts`  — Convergence settings (use `NearestCorrelationOpts::default()`).
///
/// # Returns
///
/// A new `n × n` matrix (row-major) that is symmetric, has unit diagonal, and
/// factors by strict Cholesky.
///
/// # Errors
///
/// * [`CorrelationError::InvalidSize`] if `n * n` overflows or `input.len() != n * n`.
/// * [`CorrelationError::NotSymmetric`] if the input deviates from symmetry by more than
///   `1e-6` at any off-diagonal entry.
/// * [`CorrelationError::DiagonalNotOne`] if any diagonal entry is further than `1e-3`
///   from `1.0`.
/// * [`CorrelationError::OutOfBounds`] if `input` contains a non-finite entry.
/// * [`CorrelationError::EigenDecompositionFailed`] if a PSD projection cannot decompose its
///   symmetric input or its reconstruction overflows.
/// * [`CorrelationError::InvalidOptions`] if `opts.max_iter == 0` or `opts.tol` is
///   non-finite, non-positive, or `>= 1.0`.
/// * [`CorrelationError::DidNotConverge`] if the algorithm fails to converge within
///   `opts.max_iter` iterations.
pub fn nearest_correlation(
    input: &[f64],
    n: usize,
    opts: NearestCorrelationOpts,
) -> Result<Vec<f64>, CorrelationError> {
    if opts.max_iter == 0 || !opts.tol.is_finite() || opts.tol <= 0.0 || opts.tol >= 1.0 {
        return Err(CorrelationError::InvalidOptions {
            max_iter: opts.max_iter,
            tol: opts.tol,
        });
    }
    let size = n.checked_mul(n).filter(|&size| size == input.len());
    let Some(size) = size else {
        return Err(CorrelationError::InvalidSize {
            expected: n,
            actual: input.len(),
        });
    };
    if n == 0 {
        return Ok(Vec::new());
    }
    if let Some((idx, &value)) = input
        .iter()
        .enumerate()
        .find(|(_, value)| !value.is_finite())
    {
        return Err(CorrelationError::OutOfBounds {
            i: idx / n,
            j: idx % n,
            value,
        });
    }

    // Sanity gates: reject pathological inputs. Small defects are fine —
    // those are precisely what the projection is designed to repair — but a
    // diagonal of 0.5 or a blatantly asymmetric entry is almost certainly a
    // data bug that must be surfaced, not silently reshaped.
    const SYMMETRY_GATE: f64 = 1e-6;
    const DIAGONAL_GATE: f64 = 1e-3;
    for i in 0..n {
        let diag = input[i * n + i];
        if (diag - 1.0).abs() > DIAGONAL_GATE {
            return Err(CorrelationError::DiagonalNotOne {
                index: i,
                value: diag,
            });
        }
        for j in (i + 1)..n {
            let diff = (input[i * n + j] - input[j * n + i]).abs();
            if diff > SYMMETRY_GATE {
                return Err(CorrelationError::NotSymmetric { i, j, diff });
            }
        }
    }

    // Preserve the original off-diagonal objective. Projecting the diagonal
    // to one is the exact solution whenever that matrix is already a valid
    // correlation matrix; congruence rescaling would change the target.
    let mut unit_diagonal = symmetrize(input, n);
    for i in 0..n {
        unit_diagonal[i * n + i] = 1.0;
    }
    if is_factorable_correlation(&unit_diagonal, n) {
        return Ok(unit_diagonal);
    }

    // Dykstra-projection iteration. Pre-allocate all scratch buffers outside the loop.
    let mut s = vec![0.0_f64; size];
    let mut r = vec![0.0_f64; size];
    let mut x = vec![0.0_f64; size];
    let mut w_buf = Vec::with_capacity(size);
    let mut prev_x = unit_diagonal.clone();
    let mut prev = unit_diagonal;
    let mut next = vec![0.0_f64; size];
    for _ in 0..opts.max_iter {
        // Dykstra correction: r = prev - s
        for ((rk, &pk), &sk) in r.iter_mut().zip(&prev).zip(&s) {
            *rk = pk - sk;
        }

        project_psd_into(&r, n, &mut x, &mut w_buf)?;

        for ((sk, &xk), &rk) in s.iter_mut().zip(&x).zip(&r) {
            *sk = xk - rk;
        }

        // Project onto unit diagonal into `next`.
        next.copy_from_slice(&x);
        for i in 0..n {
            next[i * n + i] = 1.0;
        }

        let converged = relative_frobenius_diff(&x, &prev_x, &x).is_some_and(|dx| dx <= opts.tol)
            && relative_frobenius_diff(&next, &prev, &next).is_some_and(|dy| dy <= opts.tol)
            && relative_frobenius_diff(&next, &x, &next).is_some_and(|dxy| dxy <= opts.tol);
        if converged && is_factorable_correlation(&next, n) {
            return Ok(next);
        }
        std::mem::swap(&mut prev_x, &mut x);
        std::mem::swap(&mut prev, &mut next);
    }

    Err(CorrelationError::DidNotConverge {
        max_iter: opts.max_iter,
        tol: opts.tol,
    })
}

/// Whether the library's validator and its strict (zero pivot tolerance)
/// Cholesky both accept `matrix`.
fn is_factorable_correlation(matrix: &[f64], n: usize) -> bool {
    super::validate_correlation_matrix(matrix, n).is_ok()
        && super::cholesky_correlation(matrix, n, 0.0).is_ok()
}

/// Project a symmetric matrix onto the set of matrices whose eigenvalues are
/// at least [`EIGENVALUE_FLOOR`] (the Higham projection step), writing into
/// `out`.
///
/// Pre-scales every eigenpair into contiguous row-major
/// `W[i, k] = sqrt(max(λ_k, floor)) * V[i, k]` so `X = W Wᵀ` uses branch-free
/// contiguous dot products.
fn project_psd_into(
    matrix: &[f64],
    n: usize,
    out: &mut [f64],
    w_buf: &mut Vec<f64>,
) -> Result<(), CorrelationError> {
    if n == 0 {
        return Ok(());
    }

    let (eigenvalues, eigenvectors) = super::symmetric_eigen(matrix, n)
        .map_err(|_| CorrelationError::EigenDecompositionFailed)?;

    let roots: Vec<f64> = eigenvalues
        .iter()
        .map(|&lam| lam.max(EIGENVALUE_FLOOR).sqrt())
        .collect();
    let p = n;

    w_buf.clear();
    w_buf.reserve(n * p);
    for i in 0..n {
        let v_row = &eigenvectors[i * n..(i + 1) * n];
        for (&v, &root) in v_row.iter().zip(&roots) {
            w_buf.push(v * root);
        }
    }

    for i in 0..n {
        let wi = &w_buf[i * p..(i + 1) * p];
        for j in i..n {
            let wj = &w_buf[j * p..(j + 1) * p];
            let mut acc = crate::math::summation::NeumaierAccumulator::new();
            for (&a, &b) in wi.iter().zip(wj) {
                acc.add(a * b)
                    .map_err(|_| CorrelationError::EigenDecompositionFailed)?;
            }
            let sum = acc
                .get_total()
                .map_err(|_| CorrelationError::EigenDecompositionFailed)?;
            out[i * n + j] = sum;
            out[j * n + i] = sum;
        }
    }
    Ok(())
}

fn symmetrize(matrix: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    for i in 0..n {
        out[i * n + i] = matrix[i * n + i];
        for j in (i + 1)..n {
            let val = 0.5 * matrix[i * n + j] + 0.5 * matrix[j * n + i];
            out[i * n + j] = val;
            out[j * n + i] = val;
        }
    }
    out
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

    let mut max_half = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let half_d = 0.5 * x - 0.5 * y;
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
        let scaled = (0.5 * x - 0.5 * y) / max_half;
        num_ss += scaled * scaled;
    }

    let mut den_ss = 0.0_f64;
    for &d in denom {
        let scaled = d / max_den;
        den_ss += scaled * scaled;
    }

    let ratio = 2.0 * (max_half / max_den) * (num_ss / den_ss).sqrt();
    if ratio.is_finite() { Some(ratio) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::linalg::validate_correlation_matrix;

    fn max_abs_diff(a: &[f64], b: &[f64]) -> f64 {
        a.iter()
            .zip(b.iter())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0_f64, f64::max)
    }

    #[test]
    fn identity_is_fixed_point() {
        let input = vec![1.0, 0.0, 0.0, 1.0];
        let repaired =
            nearest_correlation(&input, 2, NearestCorrelationOpts::default()).expect("ok");
        assert!(max_abs_diff(&input, &repaired) < 1e-12);
    }

    #[test]
    fn already_valid_matrix_is_unchanged() {
        let input = vec![1.0, 0.5, 0.3, 0.5, 1.0, 0.4, 0.3, 0.4, 1.0];
        let repaired =
            nearest_correlation(&input, 3, NearestCorrelationOpts::default()).expect("ok");
        // Valid PSD correlation matrices are a fixed point of the projection.
        assert!(max_abs_diff(&input, &repaired) < 1e-8);
        validate_correlation_matrix(&repaired, 3).expect("repaired matrix is valid");
    }

    #[test]
    fn rejects_wrong_size() {
        let input = vec![1.0, 0.5, 0.5, 1.0];
        let err = nearest_correlation(&input, 3, NearestCorrelationOpts::default())
            .expect_err("size mismatch");
        assert!(matches!(err, CorrelationError::InvalidSize { .. }));
    }

    #[test]
    fn rejects_overflowing_dimensions_without_panicking() {
        for n in [usize::MAX, 1usize << (usize::BITS / 2)] {
            let err = nearest_correlation(&[], n, NearestCorrelationOpts::default())
                .expect_err("an overflowing dimension is invalid");
            assert!(
                matches!(err, CorrelationError::InvalidSize { expected, actual: 0 } if expected == n)
            );
            assert!(err.to_string().contains("Invalid matrix size"));
        }
    }

    #[test]
    fn rejects_diagonal_far_from_one() {
        let input = vec![0.5, 0.1, 0.1, 1.0];
        let err = nearest_correlation(&input, 2, NearestCorrelationOpts::default())
            .expect_err("diagonal guard");
        assert!(matches!(err, CorrelationError::DiagonalNotOne { .. }));
    }

    #[test]
    fn rejects_gross_asymmetry() {
        let input = vec![1.0, 0.5, 0.3, 1.0];
        let err = nearest_correlation(&input, 2, NearestCorrelationOpts::default())
            .expect_err("symmetry guard");
        assert!(matches!(err, CorrelationError::NotSymmetric { .. }));
    }

    #[test]
    fn non_finite_input_reports_out_of_bounds() {
        let input = vec![1.0, f64::NAN, f64::NAN, 1.0];
        let err = nearest_correlation(&input, 2, NearestCorrelationOpts::default())
            .expect_err("non-finite off-diagonal must be reported");

        assert!(matches!(
            err,
            CorrelationError::OutOfBounds { i: 0, j: 1, value } if value.is_nan()
        ));
    }

    #[test]
    fn non_finite_diagonal_reports_out_of_bounds() {
        let err = nearest_correlation(&[f64::NAN], 1, NearestCorrelationOpts::default())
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
        assert!(validate_correlation_matrix(&input, 3).is_err());
        let repaired =
            nearest_correlation(&input, 3, NearestCorrelationOpts::default()).expect("ok");

        // The repaired matrix must be a valid correlation matrix.
        validate_correlation_matrix(&repaired, 3).expect("repaired is a valid correlation matrix");

        // It must be "nearby" — the Frobenius distance must be strictly less
        // than the input's own Frobenius norm (i.e. not a wild extrapolation).
        let rel_dist =
            relative_frobenius_diff(&input, &repaired, &input).expect("finite relative distance");
        assert!(
            rel_dist < 1.0,
            "Relative Frobenius distance to repaired ({rel_dist:.6}) should be less than 1.0"
        );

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
                    diff < 1e-6,
                    "nearest-correlation regression: repaired[{i},{j}]={:.6} expected {expected:.6} (diff={diff:.2e})",
                    repaired[i * 3 + j]
                );
            }
        }
    }

    /// The early-exit path must repair a within-gate diagonal defect: a PSD
    /// input with diagonals up to 1e-3 off must still come back with an exact
    /// unit diagonal that passes the strict validator.
    #[test]
    fn early_exit_repairs_within_gate_diagonal_defect() {
        let input = vec![
            1.0005, 0.2, 0.1, //
            0.2, 0.9995, 0.3, //
            0.1, 0.3, 1.0002,
        ];
        let repaired =
            nearest_correlation(&input, 3, NearestCorrelationOpts::default()).expect("ok");
        for i in 0..3 {
            assert!(
                (repaired[i * 3 + i] - 1.0).abs() < 1e-15,
                "diag[{i}] = {}",
                repaired[i * 3 + i]
            );
        }
        validate_correlation_matrix(&repaired, 3).expect("repaired matrix passes strict validator");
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
        let opts = NearestCorrelationOpts {
            max_iter: 1,
            tol: 1e-16,
        };
        let err = nearest_correlation(&input, 3, opts).expect_err("must not converge");
        assert!(matches!(
            err,
            CorrelationError::DidNotConverge { max_iter: 1, .. }
        ));
    }

    /// With a loose user tolerance the converged iterate alone is only PSD up
    /// to ~tol; the final projection + rescale must still produce a matrix
    /// that passes the strict validator.
    #[test]
    fn loose_tolerance_output_still_passes_strict_validation() {
        let input = vec![
            1.0, -0.55, -0.55, //
            -0.55, 1.0, -0.55, //
            -0.55, -0.55, 1.0,
        ];
        let opts = NearestCorrelationOpts {
            max_iter: 200,
            tol: 1e-4,
        };
        let repaired = nearest_correlation(&input, 3, opts).expect("converges");
        validate_correlation_matrix(&repaired, 3).expect("valid despite loose tolerance");
    }

    /// A repair lands on the boundary of the PSD cone. Its smallest
    /// eigenvalue must clear rounding, so the library's own strict Cholesky
    /// (zero pivot tolerance) accepts what `nearest_correlation` returns, not
    /// only the `1e-10`-admitting validator.
    ///
    /// The input `[[1, .9, .7], [.9, 1, .3], [.7, .3, 1]]` is indefinite: its
    /// determinant is `1 - .81 - .49 - .09 + 2 * .9 * .7 * .3 = -0.012 < 0`
    /// with every leading 2×2 minor positive, so exactly one eigenvalue is
    /// negative and the projection has work to do.
    #[test]
    fn repaired_matrix_factors_at_zero_pivot_tolerance() {
        let input = vec![
            1.0, 0.9, 0.7, //
            0.9, 1.0, 0.3, //
            0.7, 0.3, 1.0,
        ];
        assert!(validate_correlation_matrix(&input, 3).is_err());
        let repaired =
            nearest_correlation(&input, 3, NearestCorrelationOpts::default()).expect("repair");
        validate_correlation_matrix(&repaired, 3).expect("validator accepts the repair");
        crate::math::linalg::cholesky_correlation(&repaired, 3, 0.0)
            .expect("strict Cholesky accepts the repair");
    }

    #[test]
    fn rejects_invalid_options() {
        let input = vec![1.0, 0.5, 0.5, 1.0];
        for opts in [
            NearestCorrelationOpts {
                max_iter: 0,
                tol: 1e-8,
            },
            NearestCorrelationOpts {
                max_iter: 100,
                tol: 1.0,
            },
            NearestCorrelationOpts {
                max_iter: 100,
                tol: 1.5,
            },
            NearestCorrelationOpts {
                max_iter: 100,
                tol: 0.0,
            },
            NearestCorrelationOpts {
                max_iter: 100,
                tol: -1e-8,
            },
            NearestCorrelationOpts {
                max_iter: 100,
                tol: f64::NAN,
            },
            NearestCorrelationOpts {
                max_iter: 100,
                tol: f64::INFINITY,
            },
        ] {
            assert!(
                matches!(
                    nearest_correlation(&input, 2, opts),
                    Err(CorrelationError::InvalidOptions { .. })
                ),
                "expected InvalidOptions for {opts:?}"
            );
            assert!(
                matches!(
                    nearest_correlation(&[], 0, opts),
                    Err(CorrelationError::InvalidOptions { .. })
                ),
                "expected InvalidOptions even for n=0 with {opts:?}"
            );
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

        let opts = NearestCorrelationOpts {
            max_iter: 400,
            tol: 1e-9,
        };
        let repaired = nearest_correlation(&input, n, opts).expect("converges");

        // Unit diagonal, symmetry, and PSD — the three invariants the
        // projection must restore.
        validate_correlation_matrix(&repaired, n).expect("valid correlation matrix");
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
