//! Shared SVD least-squares solver for LSMC regression.

use crate::monte_carlo::rng::fbm::dot_product;
use finstack_quant_core::Result;
use nalgebra::{DMatrix, DVector, SMatrix, SVector};

/// Exact IEEE-754 power of two `2^512` (~1.34e154) for zero-rounding extreme-scale normalization.
const POW2_512: f64 = f64::from_bits((1023 + 512) << 52);
/// Exact IEEE-754 power of two `2^-512` (~7.46e-155) for zero-rounding extreme-scale normalization.
const POW2_NEG_512: f64 = f64::from_bits((1023 - 512) << 52);

#[inline]
fn svd_failed_err() -> finstack_quant_core::Error {
    tracing::warn!("LSMC regression failed (singular matrix)");
    finstack_quant_core::Error::Internal(
        "LSMC regression SVD solve failed for the design matrix".into(),
    )
}

#[inline]
fn needs_extreme_rescale(max_abs: f64) -> bool {
    max_abs > 1.0e140 || (max_abs > 0.0 && max_abs < 1.0e-140)
}

/// Compute `max(|v|)` across `slice` while propagating any `NaN` or `±Inf` as a
/// non-finite result.
///
/// For IEEE-754 binary64 values with the sign bit cleared (`v.to_bits() & ABS_MASK`),
/// unsigned integer order matches magnitude order across all finite values
/// (`0x0000_0000_0000_0000..=0x7FEF_FFFF_FFFF_FFFF`), while `±Inf`
/// (`0x7FF0_0000_0000_0000`) and every `NaN` (`> 0x7FF0_0000_0000_0000`) sort
/// strictly above `f64::MAX`.
#[inline]
fn max_abs_or_nonfinite(slice: &[f64]) -> f64 {
    const ABS_MASK: u64 = 0x7FFF_FFFF_FFFF_FFFF;
    let mut m0 = 0_u64;
    let mut m1 = 0_u64;
    let mut m2 = 0_u64;
    let mut m3 = 0_u64;
    let chunks = slice.chunks_exact(4);
    let rem = chunks.remainder();
    for c in chunks {
        m0 = m0.max(c[0].to_bits() & ABS_MASK);
        m1 = m1.max(c[1].to_bits() & ABS_MASK);
        m2 = m2.max(c[2].to_bits() & ABS_MASK);
        m3 = m3.max(c[3].to_bits() & ABS_MASK);
    }
    let mut max_bits = m0.max(m1).max(m2.max(m3));
    for &v in rem {
        max_bits = max_bits.max(v.to_bits() & ABS_MASK);
    }
    f64::from_bits(max_bits)
}

/// Rescale a slice by an exact power of `2^512` (zero mantissa rounding error)
/// when `max_abs` lies outside `[1e-140, 1e140]`. Returns the integer exponent
/// `p` such that `slice_new = slice_old * (2^512)^p`.
#[cold]
#[inline(never)]
fn rescale_power_of_two(slice: &mut [f64], max_abs: f64) -> i32 {
    if max_abs > 1.0e280 {
        for v in slice {
            *v = (*v * POW2_NEG_512) * POW2_NEG_512;
        }
        -2
    } else if max_abs > 1.0e140 {
        for v in slice {
            *v *= POW2_NEG_512;
        }
        -1
    } else if max_abs > 0.0 && max_abs < 1.0e-280 {
        for v in slice {
            *v = (*v * POW2_512) * POW2_512;
        }
        2
    } else if max_abs > 0.0 && max_abs < 1.0e-140 {
        for v in slice {
            *v *= POW2_512;
        }
        1
    } else {
        0
    }
}

#[cold]
#[inline(never)]
fn apply_pow512_scale(values: &mut [f64], pow512: i32) {
    let factor = if pow512 > 0 { POW2_512 } else { POW2_NEG_512 };
    for _ in 0..pow512.unsigned_abs() {
        for v in values.iter_mut() {
            *v *= factor;
        }
    }
}

/// Solve `min || R β - c1 ||²` via stack-allocated `K × K` SVD for concrete
/// `K ∈ 1..=6`, preserving the original `n.max(K)` relative singular-value cutoff.
macro_rules! solve_small_r_svd {
    ($k:literal, $scratch:expr, $n:expr, $x_pow512:expr, $y_pow512:expr) => {{
        let n: usize = $n;
        let scratch: &[f64] = $scratch;
        let mut r_mat = SMatrix::<f64, $k, $k>::zeros();
        let mut r_max = 0.0_f64;
        for c in 0..$k {
            let col = &scratch[c * n..(c + 1) * n];
            for r in 0..=c {
                let v = col[r];
                if !v.is_finite() {
                    return Err(svd_failed_err());
                }
                r_max = r_max.max(v.abs());
                r_mat[(r, c)] = v;
            }
        }
        let rhs_col = &scratch[$k * n..($k + 1) * n];
        let mut c1 = SVector::<f64, $k>::zeros();
        let mut c1_max = 0.0_f64;
        for r in 0..$k {
            let v = rhs_col[r];
            if !v.is_finite() {
                return Err(svd_failed_err());
            }
            c1_max = c1_max.max(v.abs());
            c1[r] = v;
        }

        let r_pow512 = if needs_extreme_rescale(r_max) {
            rescale_power_of_two(r_mat.as_mut_slice(), r_max)
        } else {
            0
        };
        let c1_pow512 = if needs_extreme_rescale(c1_max) {
            rescale_power_of_two(c1.as_mut_slice(), c1_max)
        } else {
            0
        };

        let svd = r_mat.svd(true, true);
        let sigma_max = svd.singular_values.iter().copied().fold(0.0_f64, f64::max);
        let eps = sigma_max * f64::EPSILON * n.max($k) as f64;
        match svd.solve(&c1, eps) {
            Ok(beta) => {
                let mut out = beta.as_slice().to_vec();
                let net_pow512 = ($x_pow512 + r_pow512) - ($y_pow512 + c1_pow512);
                if net_pow512 != 0 {
                    apply_pow512_scale(&mut out, net_pow512);
                }
                if out.iter().all(|v| v.is_finite()) {
                    Ok(out)
                } else {
                    Err(svd_failed_err())
                }
            }
            Err(_) => Err(svd_failed_err()),
        }
    }};
}

/// Extract the `k × k` upper-triangular factor `R` and top-`k` rotated RHS `c1`
/// from a column-major `[X | y]` buffer reduced by [`reduce_thin_qr_in_place`].
pub(crate) fn extract_upper_triangular_and_rhs(
    scratch: &[f64],
    n: usize,
    k: usize,
) -> Result<(DMatrix<f64>, DVector<f64>)> {
    let mut r_mat = DMatrix::<f64>::zeros(k, k);
    for c in 0..k {
        let col = &scratch[c * n..(c + 1) * n];
        for r in 0..=c {
            let v = col[r];
            if !v.is_finite() {
                return Err(svd_failed_err());
            }
            r_mat[(r, c)] = v;
        }
    }
    let rhs_col = &scratch[k * n..(k + 1) * n];
    let mut c1 = DVector::<f64>::zeros(k);
    for r in 0..k {
        let v = rhs_col[r];
        if !v.is_finite() {
            return Err(svd_failed_err());
        }
        c1[r] = v;
    }
    Ok((r_mat, c1))
}

/// Apply Chan's in-place thin Householder QR reduction `Q^T [X | y] = [R | c1; 0 | c2]`
/// directly on a column-major `n × (k + 1)` augmented buffer without allocating `Q`.
pub(crate) fn reduce_thin_qr_in_place(scratch: &mut [f64], n: usize, k: usize) -> Result<()> {
    if k == 0 || n < k || scratch.len() != n * (k + 1) {
        return Err(svd_failed_err());
    }
    for j in 0..k {
        let col_start = j * n;
        let tail_start = col_start + j + 1;
        let col_end = col_start + n;
        if tail_start == col_end {
            continue;
        }

        let alpha = scratch[col_start + j];
        let tail_sq = dot_product(&scratch[tail_start..col_end], &scratch[tail_start..col_end]);
        let norm_sq = alpha * alpha + tail_sq;
        let fast_ok = norm_sq.is_finite() && norm_sq > 1.0e-200;

        let (col_j, remaining) = scratch[col_start..].split_at_mut(n);
        let (diag_slot, tail) = col_j[j..n].split_at_mut(1);
        let tau = if fast_ok {
            if tail_sq == 0.0 {
                continue;
            }
            let norm = norm_sq.sqrt();
            let beta = if alpha >= 0.0 { -norm } else { norm };
            let v0 = alpha - beta;
            let inv_v0 = 1.0 / v0;
            for v in tail.iter_mut() {
                *v *= inv_v0;
            }
            diag_slot[0] = beta;
            -v0 / beta
        } else {
            if !alpha.is_finite() {
                return Err(svd_failed_err());
            }
            let mut tail_max = 0.0_f64;
            for &v in tail.iter() {
                if !v.is_finite() {
                    return Err(svd_failed_err());
                }
                tail_max = tail_max.max(v.abs());
            }
            if tail_max == 0.0 {
                continue;
            }
            let max_abs = alpha.abs().max(tail_max);
            let s_alpha = alpha / max_abs;
            let mut s_tail_sq = 0.0_f64;
            for &v in tail.iter() {
                let s = v / max_abs;
                s_tail_sq += s * s;
            }
            let s_norm = (s_alpha * s_alpha + s_tail_sq).sqrt();
            let s_beta = if s_alpha >= 0.0 { -s_norm } else { s_norm };
            let beta = s_beta * max_abs;
            if !beta.is_finite() {
                return Err(svd_failed_err());
            }
            let s_v0 = s_alpha - s_beta;
            for v in tail.iter_mut() {
                *v = (*v / max_abs) / s_v0;
            }
            diag_slot[0] = beta;
            -s_v0 / s_beta
        };

        for col in remaining.chunks_exact_mut(n) {
            let (c0, c_tail) = col[j..n].split_at_mut(1);
            let dot = c0[0] + dot_product(tail, c_tail);
            let factor = tau * dot;
            c0[0] -= factor;
            for (&u_i, c_i) in tail.iter().zip(c_tail.iter_mut()) {
                *c_i -= factor * u_i;
            }
        }
    }
    Ok(())
}

/// Dynamic `k × k` SVD fallback for `k > 6`.
fn solve_dynamic_r_svd(
    scratch: &[f64],
    n: usize,
    k: usize,
    x_pow512: i32,
    y_pow512: i32,
) -> Result<Vec<f64>> {
    let (mut r_mat, mut c1) = extract_upper_triangular_and_rhs(scratch, n, k)?;
    let r_max = max_abs_or_nonfinite(r_mat.as_slice());
    let c1_max = max_abs_or_nonfinite(c1.as_slice());

    let r_pow512 = if needs_extreme_rescale(r_max) {
        rescale_power_of_two(r_mat.as_mut_slice(), r_max)
    } else {
        0
    };
    let c1_pow512 = if needs_extreme_rescale(c1_max) {
        rescale_power_of_two(c1.as_mut_slice(), c1_max)
    } else {
        0
    };

    let svd = r_mat.svd(true, true);
    let sigma_max = svd.singular_values.iter().copied().fold(0.0_f64, f64::max);
    let eps = sigma_max * f64::EPSILON * n.max(k) as f64;
    match svd.solve(&c1, eps) {
        Ok(beta) => {
            let mut out = beta.as_slice().to_vec();
            let net_pow512 = (x_pow512 + r_pow512) - (y_pow512 + c1_pow512);
            if net_pow512 != 0 {
                apply_pow512_scale(&mut out, net_pow512);
            }
            if out.iter().all(|v| v.is_finite()) {
                Ok(out)
            } else {
                Err(svd_failed_err())
            }
        }
        Err(_) => Err(svd_failed_err()),
    }
}

/// Least squares `min || Xβ - y ||²` via Chan's thin Householder QR + `k × k` SVD,
/// reusing a caller-owned workspace buffer across regressions.
pub(crate) fn solve_least_squares_with_scratch(
    design: &[f64],
    y: &[f64],
    n: usize,
    k: usize,
    scratch: &mut Vec<f64>,
) -> Result<Vec<f64>> {
    if n < k {
        return Err(finstack_quant_core::Error::Internal(
            "LSMC regression requires at least as many observations as basis functions".into(),
        ));
    }
    let Some(expected_len) = n.checked_mul(k) else {
        return Err(finstack_quant_core::Error::Validation(
            "LSMC design matrix dimensions overflow".into(),
        ));
    };
    if design.len() != expected_len || y.len() != n {
        return Err(finstack_quant_core::Error::Validation(format!(
            "LSMC least-squares dimension mismatch: expected design len {expected_len} and y len {n}, got {} and {}",
            design.len(),
            y.len()
        )));
    }
    let y_max = max_abs_or_nonfinite(y);
    if !y_max.is_finite() {
        return Err(svd_failed_err());
    }
    if k == 0 {
        return Ok(Vec::new());
    }
    let x_max = max_abs_or_nonfinite(design);
    if !x_max.is_finite() {
        return Err(svd_failed_err());
    }
    let Some(total_len) = n.checked_mul(k + 1) else {
        return Err(finstack_quant_core::Error::Validation(
            "LSMC least-squares workspace size overflow".into(),
        ));
    };

    // Column-major layout: columns `0..k` hold X, column `k` holds y.
    scratch.resize(total_len, 0.0);
    let (cols_buf, rhs_buf) = scratch.split_at_mut(expected_len);
    rhs_buf.copy_from_slice(y);
    let y_pow512 = if needs_extreme_rescale(y_max) {
        rescale_power_of_two(rhs_buf, y_max)
    } else {
        0
    };
    for (col_idx, col) in cols_buf.chunks_exact_mut(n).enumerate() {
        for (dst, row) in col.iter_mut().zip(design.chunks_exact(k)) {
            *dst = row[col_idx];
        }
    }
    let x_pow512 = if needs_extreme_rescale(x_max) {
        rescale_power_of_two(cols_buf, x_max)
    } else {
        0
    };

    // In-place thin Householder QR: Q^T [X | y] = [R | c1; 0 | c2] without
    // materializing Q.
    reduce_thin_qr_in_place(scratch, n, k)?;

    match k {
        1 => solve_small_r_svd!(1, scratch, n, x_pow512, y_pow512),
        2 => solve_small_r_svd!(2, scratch, n, x_pow512, y_pow512),
        3 => solve_small_r_svd!(3, scratch, n, x_pow512, y_pow512),
        4 => solve_small_r_svd!(4, scratch, n, x_pow512, y_pow512),
        5 => solve_small_r_svd!(5, scratch, n, x_pow512, y_pow512),
        6 => solve_small_r_svd!(6, scratch, n, x_pow512, y_pow512),
        _ => solve_dynamic_r_svd(scratch, n, k, x_pow512, y_pow512),
    }
}

/// Least squares `min || Xβ - y ||²` via SVD.
///
/// `X` is an `n × k` design matrix in row-major order. Uses Chan's thin
/// Householder QR reduction followed by `k × k` SVD, avoiding `X'X` (which
/// squares the condition number) and truncating near-rank-deficient directions
/// — important for high-degree LSMC polynomials.
///
/// # Arguments
///
/// * `design` - Design matrix X in row-major order (n x k)
/// * `y` - Response vector (n elements)
/// * `n` - Number of observations (rows)
/// * `k` - Number of basis functions (columns)
///
/// # Returns
///
/// Coefficient vector β (k elements)
///
/// The SVD cutoff is relative to the largest singular value and matrix size,
/// so near-rank-deficient directions are truncated rather than amplified. The
/// returned coefficients are in the units implied by `y` per basis-function
/// unit.
///
/// # Errors
///
/// Returns an error if `n < k`, the input slice lengths do not match `n` and
/// `k`, any entry is non-finite, or the SVD solver cannot produce a finite
/// least-squares solution.
pub fn solve_least_squares(design: &[f64], y: &[f64], n: usize, k: usize) -> Result<Vec<f64>> {
    let mut scratch = Vec::new();
    solve_least_squares_with_scratch(design, y, n, k, &mut scratch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::pricer::basis::{BasisFunctions, PolynomialBasis};

    #[test]
    fn test_solve_least_squares_simple() {
        let design = vec![1.0, 1.0, 1.0, 2.0, 1.0, 3.0];
        let y = vec![5.0, 8.0, 11.0];

        let solution = solve_least_squares(&design, &y, 3, 2).expect("should succeed");

        assert!((solution[0] - 2.0).abs() < 1e-10);
        assert!((solution[1] - 3.0).abs() < 1e-10);
    }

    #[test]
    fn test_solve_least_squares_singular() {
        let design = vec![1.0, 1.0, 2.0, 1.0, 2.0, 4.0, 1.0, 3.0, 6.0];
        let y = vec![1.0, 2.0, 3.0];

        let solution = solve_least_squares(&design, &y, 3, 3).expect("should succeed");

        // Minimum Euclidean norm for duplicate slopes in a 1:2 ratio.
        assert_eq!(solution.len(), 3);
        for (actual, expected) in solution.into_iter().zip([0., 0.2, 0.4]) {
            assert!((actual - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn test_solve_least_squares_ill_conditioned() {
        let design = [
            [1.0, 1.0, 1.0, 1.0],
            [1.0, 1.1, 1.2100000000000002, 1.3310000000000004],
            [1.0, 1.2, 1.44, 1.728],
            [1.0, 1.3, 1.6900000000000002, 2.1970000000000005],
            [1.0, 1.4, 1.9599999999999997, 2.7439999999999993],
        ];
        let y = [1.0, 1.2, 1.5, 1.8, 2.0];
        // LAPACK least-squares solution of this narrow Vandermonde system.
        // The condition number exceeds 10,000, so allow 1e-9 in the slopes.
        let beta = solve_least_squares(design.as_flattened(), &y, 5, 4).unwrap();
        assert_eq!(beta.len(), 4);
        for (actual, expected) in
            beta.into_iter()
                .zip([26.5, -68.83333333333333, 60., -16.666666666666668])
        {
            assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
        }
    }

    // Exercise the production basis and solver separately. Fixed design
    // rows make a wrong basis visible even if fitting could compensate.
    fn assert_fit<const K: usize>(design: &[[f64; K]], y: &[f64], expected: [f64; K], tol: f64) {
        let basis = PolynomialBasis::new(K - 1).expect("valid regression basis");
        for row in design {
            let mut actual = [0.; K];
            basis.evaluate(row[1], &mut actual);
            assert_eq!(&actual, row);
        }
        let coeffs = solve_least_squares(design.as_flattened(), y, design.len(), K).unwrap();
        assert_eq!(coeffs.len(), K);
        for (actual, reference) in coeffs.into_iter().zip(expected) {
            assert!((actual - reference).abs() < tol, "{actual} vs {reference}");
        }
    }

    #[test]
    fn test_regression_coefficients_polynomial() {
        assert_fit(
            &[[1., 1.], [1., 2.], [1., 3.], [1., 4.], [1., 5.]],
            &[3., 5., 7., 9., 11.],
            [1., 2.],
            1e-12,
        );
    }

    #[test]
    fn test_regression_coefficients_quadratic() {
        assert_fit(
            &[
                [1., 0., 0.],
                [1., 1., 1.],
                [1., 2., 4.],
                [1., 3., 9.],
                [1., 4., 16.],
            ],
            &[1., 6., 17., 34., 57.],
            [1., 2., 3.],
            1e-12,
        );
    }

    #[test]
    fn test_regression_coefficients_stability() {
        // NumPy lstsq on raw columns spanning nine orders of magnitude.
        assert_fit(
            &[
                [1., 10., 100., 1000.],
                [1., 50., 2500., 125000.],
                [1., 100., 10000., 1000000.],
                [1., 200., 40000., 8000000.],
                [1., 500., 250000., 125000000.],
                [1., 1000., 1000000., 1000000000.],
            ],
            &[1., 2., 3., 4., 5., 6.],
            [
                0.8481569333338462,
                0.024335254493033413,
                -4.509854579201469e-5,
                2.591674188236035e-8,
            ],
            1e-8,
        );
    }

    #[test]
    fn chan_qr_svd_matches_lapack_across_shapes_and_ranks() {
        #[derive(serde::Deserialize)]
        struct Case {
            design: Vec<Vec<f64>>,
            responses: Vec<f64>,
            coefficients: Vec<f64>,
        }
        // Offline NumPy lstsq (LAPACK). Four tall cosine designs with
        // sinusoidal residuals, a rank-two design with four columns and a
        // zero middle column. Retain every row including the non-SIMD tail.
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("references/least_squares.json")).unwrap();
        let shapes = [(500, 3), (2000, 5), (40, 1), (120, 8), (200, 4), (30, 3)];
        assert_eq!(cases.len(), shapes.len());
        for (case, (n, k)) in cases.into_iter().zip(shapes) {
            assert_eq!(case.design.len(), n);
            assert!(case.design.iter().all(|row| row.len() == k));
            assert_eq!(case.responses.len(), n);
            assert_eq!(case.coefficients.len(), k);
            let design = case.design.into_iter().flatten().collect::<Vec<_>>();
            let actual = solve_least_squares(&design, &case.responses, n, k).unwrap();
            assert_eq!(actual.len(), k);
            for (got, expected) in actual.into_iter().zip(case.coefficients) {
                let tol = if n == 30 {
                    1e-12
                } else {
                    1e-11 * expected.abs().max(1.)
                };
                assert!(
                    (got - expected).abs() < tol,
                    "n={n}, k={k}: {got} vs {expected}"
                );
            }
        }
    }

    #[test]
    fn chan_qr_svd_validates_shapes_and_preserves_extreme_scales() {
        // All-zero matrix -> exact zero vector.
        let zeros = vec![0.0; 12];
        let y_z = vec![1.0, 2.0, 3.0, 4.0];
        let got_zero = solve_least_squares(&zeros, &y_z, 4, 3).expect("all-zero");
        assert_eq!(got_zero, vec![0.0; 3]);

        // k == 0 (n == 0 and n == 5).
        assert!(
            solve_least_squares(&[], &[], 0, 0)
                .expect("k=0 n=0")
                .is_empty()
        );
        assert!(
            solve_least_squares(&[], &[1.0; 5], 5, 0)
                .expect("k=0 n=5")
                .is_empty()
        );

        // Error contracts: n < k, dimension mismatch, non-finite inputs.
        assert!(solve_least_squares(&[1.0, 2.0], &[1.0], 1, 2).is_err());
        assert!(solve_least_squares(&[1.0; 5], &[1.0; 3], 3, 2).is_err());
        assert!(solve_least_squares(&[1.0; 6], &[1.0; 2], 3, 2).is_err());
        assert!(
            solve_least_squares(&[1.0, f64::NAN, 1.0, 2.0, 1.0, 3.0], &[1.0, 2.0, 3.0], 3, 2)
                .is_err()
        );
        assert!(
            solve_least_squares(
                &[1.0, 1.0, 1.0, 2.0, 1.0, 3.0],
                &[1.0, 2.0, f64::INFINITY],
                3,
                2
            )
            .is_err()
        );
        // Non-finite y in tail row even when X has zero tail.
        assert!(solve_least_squares(&[1.0, 0.0, 0.0], &[1.0, 2.0, f64::NAN], 3, 1).is_err());

        // Extreme scales (1e300, 1e160, 1e-160, and 1e-315 subnormal) must stay finite
        // and retain full 53-bit precision via zero-rounding power-of-2 pre-scaling.
        for (d, rhs) in [
            (
                [1e300, 1e300, 1e300, 2e300, 1e300, 3e300],
                [5e300, 8e300, 1.1e301],
            ),
            (
                [1e160, 1e160, 1e160, 2e160, 1e160, 3e160],
                [5e160, 8e160, 1.1e161],
            ),
            (
                [1e-160, 1e-160, 1e-160, 2e-160, 1e-160, 3e-160],
                [5e-160, 8e-160, 1.1e-159],
            ),
            (
                [
                    1e-315,
                    1e-315,
                    1e-315,
                    1.999999997e-315,
                    1e-315,
                    2.999999995e-315,
                ],
                [4.99999999e-315, 7.99999999e-315, 1.0999999983e-314],
            ),
        ] {
            let beta = solve_least_squares(&d, &rhs, 3, 2).expect("extreme scale solve");
            assert!(
                (beta[0] - 2.0).abs() < 1e-12 && (beta[1] - 3.0).abs() < 1e-12,
                "design={d:?}: beta={beta:?}"
            );
        }

        // Mixed extreme scales (X = 1e160, y = 1.0 => beta = [2e-160, 3e-160]) and
        // 1x1 subnormal (n == k == 1).
        let d_hi = vec![1e160, 1e160, 1e160, 2e160, 1e160, 3e160];
        let rhs_unit = vec![5.0, 8.0, 11.0];
        let beta_mixed = solve_least_squares(&d_hi, &rhs_unit, 3, 2).expect("mixed scale");
        assert!((beta_mixed[0] - 2e-160).abs() < 1e-172);
        assert!((beta_mixed[1] - 3e-160).abs() < 1e-172);

        let s = 1e-315_f64;
        let beta_1x1_exact =
            solve_least_squares(&[s], &[4.99999999e-315], 1, 1).expect("1x1 subnormal");
        assert!((beta_1x1_exact[0] - 5.0).abs() < 1e-12);
        let beta_1x1_lit =
            solve_least_squares(&[1e-315], &[5e-315], 1, 1).expect("1x1 subnormal literals");
        assert!((beta_1x1_lit[0] - 5.000000009881313).abs() < 1e-12);
    }

    #[test]
    fn chan_qr_svd_extreme_column_order_symmetry_extreme_y_and_zero_basis_validation() {
        // k == 0 must still reject non-finite y (including -NaN alongside f64::MAX).
        assert!(solve_least_squares(&[], &[1.0, 2.0, f64::NAN], 3, 0).is_err());
        assert!(solve_least_squares(&[], &[f64::MAX, -f64::NAN, 1.0], 3, 0).is_err());
        assert!(solve_least_squares(&[], &[1.0, 2.0, f64::INFINITY], 3, 0).is_err());
        assert!(solve_least_squares(&[], &[1.0, 2.0, f64::NEG_INFINITY], 3, 0).is_err());

        // Column-order symmetry with extreme column magnitudes (n = 3 and n = 400).
        let big_small_y = vec![1e308, 1e308, 1.5e308];
        let d_big_first = vec![1e308, 1.0, 1e308, 1.0, 1.5e308, 1.0];
        let d_big_second = vec![1.0, 1e308, 1.0, 1e308, 1.0, 1.5e308];
        let b_first = solve_least_squares(&d_big_first, &big_small_y, 3, 2).expect("big col 0");
        let b_second = solve_least_squares(&d_big_second, &big_small_y, 3, 2).expect("big col 1");
        assert!((b_first[0] - 1.0).abs() < 1e-12 && b_first[1].abs() < 1e-12);
        assert!((b_second[1] - 1.0).abs() < 1e-12 && b_second[0].abs() < 1e-12);
        assert!((b_first[0] - b_second[1]).abs() < 1e-12);
        assert!((b_first[1] - b_second[0]).abs() < 1e-12);

        let n_tall = 400usize;
        let y_tall: Vec<f64> =
            serde_json::from_str(include_str!("references/large_column.json")).unwrap();
        assert_eq!(y_tall.len(), n_tall);
        let d_tall_first: Vec<_> = y_tall.iter().flat_map(|&value| [value, 1.]).collect();
        let d_tall_second: Vec<_> = y_tall.iter().flat_map(|&value| [1., value]).collect();
        let bt_first = solve_least_squares(&d_tall_first, &y_tall, n_tall, 2).expect("tall col 0");
        let bt_second =
            solve_least_squares(&d_tall_second, &y_tall, n_tall, 2).expect("tall col 1");
        assert!((bt_first[0] - 1.0).abs() < 1e-12 && bt_first[1].abs() < 1e-12);
        assert!((bt_second[1] - 1.0).abs() < 1e-12 && bt_second[0].abs() < 1e-12);
        assert!((bt_first[0] - bt_second[1]).abs() < 1e-12);
        assert!((bt_first[1] - bt_second[0]).abs() < 1e-12);

        // O(1) design matrix with extreme y = 1e308 must not overflow during H_0 y.
        let d_unit = vec![1.0, 1.0, 1.0, 2.0, 1.0, 3.0];
        let y_extreme = vec![5e307, 8e307, 1.1e308];
        let b_y_ext = solve_least_squares(&d_unit, &y_extreme, 3, 2).expect("extreme y");
        assert!((b_y_ext[0] - 2e307).abs() < 1e295, "beta={b_y_ext:?}");
        assert!((b_y_ext[1] - 3e307).abs() < 1e295, "beta={b_y_ext:?}");
    }

    #[test]
    fn shared_thin_qr_matches_direct_svd_across_tall_and_rank_deficient_designs() {
        // Tall full-rank 8x3 design.
        let n = 8;
        let k = 3;
        let mut design = Vec::with_capacity(n * k);
        let mut y = Vec::with_capacity(n);
        for i in 0..n {
            let x = (i as f64 + 1.0) * 0.25;
            design.extend_from_slice(&[1.0, x, x * x]);
            y.push(2.0 - 0.5 * x + 1.5 * x * x + if i % 2 == 0 { 0.01 } else { -0.01 });
        }
        let beta_qr = solve_least_squares(&design, &y, n, k).unwrap();
        let mat = DMatrix::from_row_slice(n, k, &design);
        let rhs = DVector::from_column_slice(&y);
        let svd = mat.try_svd(true, true, f64::EPSILON, 1000).unwrap();
        let cutoff = svd.singular_values.amax() * f64::EPSILON * n.max(k) as f64;
        let beta_svd = svd.solve(&rhs, cutoff).unwrap();
        for (a, b) in beta_qr.iter().zip(beta_svd.iter()) {
            assert!((a - b).abs() < 1e-12, "qr={a} vs svd={b}");
        }

        // Exact rank-deficient 5x3 design (col 2 = 2 * col 1).
        let rank_def = vec![
            1.0, 1.0, 2.0, 1.0, 2.0, 4.0, 1.0, 3.0, 6.0, 1.0, 4.0, 8.0, 1.0, 5.0, 10.0,
        ];
        let y_def = vec![3.0, 5.0, 7.0, 9.0, 11.0];
        let beta_qr_def = solve_least_squares(&rank_def, &y_def, 5, 3).unwrap();
        let svd_def = DMatrix::from_row_slice(5, 3, &rank_def)
            .try_svd(true, true, f64::EPSILON, 1000)
            .unwrap();
        let cutoff_def = svd_def.singular_values.amax() * f64::EPSILON * 5.0;
        let beta_svd_def = svd_def
            .solve(&DVector::from_column_slice(&y_def), cutoff_def)
            .unwrap();
        for (a, b) in beta_qr_def.iter().zip(beta_svd_def.iter()) {
            assert!((a - b).abs() < 1e-12, "qr_def={a} vs svd_def={b}");
        }
    }
}
