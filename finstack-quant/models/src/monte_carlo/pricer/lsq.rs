//! Shared SVD least-squares solver for LSMC regression.

#[cfg(test)]
use crate::monte_carlo::pricer::basis::BasisFunctions;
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

/// Fit basis-function regression coefficients (no prediction loop).
#[cfg(test)]
pub(crate) fn regression_coefficients_with_basis<B>(
    x: &[f64],
    y: &[f64],
    basis: &B,
) -> Result<Vec<f64>>
where
    B: BasisFunctions + ?Sized,
{
    let n = x.len();
    let k = basis.num_basis();

    let mut design = vec![0.0; n * k];
    let mut basis_vals = vec![0.0; k];

    for (i, &x_val) in x.iter().enumerate() {
        basis.evaluate(x_val, &mut basis_vals);
        let row_start = i * k;
        design[row_start..row_start + k].copy_from_slice(&basis_vals);
    }

    solve_least_squares(&design, y, n, k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::pricer::basis::PolynomialBasis;

    fn reference_full_svd(design: &[f64], y: &[f64], n: usize, k: usize) -> Vec<f64> {
        let x_matrix = DMatrix::from_row_slice(n, k, design);
        let y_vector = DVector::from_column_slice(y);
        let svd = x_matrix.svd(true, true);
        let sigma_max = svd.singular_values.iter().copied().fold(0.0_f64, f64::max);
        let eps = sigma_max * f64::EPSILON * n.max(k) as f64;
        svd.solve(&y_vector, eps)
            .expect("reference full SVD solve")
            .as_slice()
            .to_vec()
    }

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

        assert!(solution.len() == 3);
        assert!(solution.iter().all(|&x| x.is_finite()));
    }

    #[test]
    fn test_solve_least_squares_ill_conditioned() {
        let x_values = vec![1.0, 1.1, 1.2, 1.3, 1.4];
        let mut design = Vec::new();

        for &x in &x_values {
            design.push(1.0);
            design.push(x);
            design.push(x * x);
            design.push(x * x * x);
        }

        let y = vec![1.0, 1.2, 1.5, 1.8, 2.0];

        let solution = solve_least_squares(&design, &y, 5, 4);

        assert!(solution.is_ok());
        let beta = solution.expect("should succeed");
        assert_eq!(beta.len(), 4);
        assert!(beta.iter().all(|&x| x.is_finite()));
    }

    fn assert_fit_reproduces(x: &[f64], y: &[f64], basis: &PolynomialBasis) {
        let coeffs = regression_coefficients_with_basis(x, y, basis).expect("should succeed");
        let mut basis_vals = vec![0.0; basis.num_basis()];
        for (i, &x_val) in x.iter().enumerate() {
            basis.evaluate(x_val, &mut basis_vals);
            let pred: f64 = coeffs.iter().zip(&basis_vals).map(|(c, b)| c * b).sum();
            assert!(
                (pred - y[i]).abs() < 1e-6,
                "Prediction {} differs from y[{}]: {} vs {}",
                i,
                i,
                pred,
                y[i]
            );
        }
    }

    #[test]
    fn test_regression_coefficients_polynomial() {
        let x = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let y = vec![3.0, 5.0, 7.0, 9.0, 11.0];

        let basis = PolynomialBasis::new(1).expect("valid regression basis");

        assert_fit_reproduces(&x, &y, &basis);
    }

    #[test]
    fn test_regression_coefficients_quadratic() {
        let x = vec![0.0, 1.0, 2.0, 3.0, 4.0];
        let y = vec![1.0, 6.0, 17.0, 34.0, 57.0];

        let basis = PolynomialBasis::new(2).expect("valid regression basis");

        assert_fit_reproduces(&x, &y, &basis);
    }

    #[test]
    fn test_regression_coefficients_stability() {
        let x = vec![10.0, 50.0, 100.0, 200.0, 500.0, 1000.0];
        let y = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0];

        let basis = PolynomialBasis::new(3).expect("valid regression basis");

        let coeffs = regression_coefficients_with_basis(&x, &y, &basis).expect("should succeed");

        assert_eq!(coeffs.len(), basis.num_basis());
        assert!(coeffs.iter().all(|c| c.is_finite()));
    }

    #[test]
    fn chan_qr_svd_matches_full_svd_across_shapes_ranks_and_edge_cases() {
        // Tall well-conditioned: (500, 3), (2000, 5), (40, 1), and dynamic k = 8.
        for (n, k) in [(500usize, 3usize), (2000, 5), (40, 1), (120, 8)] {
            let mut design = Vec::with_capacity(n * k);
            let mut y = Vec::with_capacity(n);
            for i in 0..n {
                let t = (i as f64 + 0.5) / n as f64;
                let mut val = 0.0;
                for c in 0..k {
                    let entry = (t * (c as f64 + 1.0) * 1.7 + 0.13 * c as f64).cos();
                    design.push(entry);
                    val += (c as f64 + 1.0) * 0.5 * entry;
                }
                y.push(val + 0.01 * (t * 17.0).sin());
            }
            let got = solve_least_squares(&design, &y, n, k).expect("solve");
            let expected = reference_full_svd(&design, &y, n, k);
            assert_eq!(got.len(), k);
            for (g, e) in got.iter().zip(&expected) {
                assert!(
                    (g - e).abs() < 1e-11 * e.abs().max(1.0),
                    "n={n}, k={k}: got={g}, expected={e}"
                );
            }
        }

        // Rank-deficient tall (n = 200, k = 4, rank 2).
        let (n, k) = (200usize, 4usize);
        let mut design = Vec::with_capacity(n * k);
        let mut y = Vec::with_capacity(n);
        for i in 0..n {
            let a = (i as f64 * 0.07).sin();
            let b = (i as f64 * 0.13).cos();
            design.extend_from_slice(&[a, b, 2.0 * a - 3.0 * b, -a + 0.5 * b]);
            y.push(1.5 * a - 0.7 * b + 0.02 * (i as f64).sin());
        }
        let got = solve_least_squares(&design, &y, n, k).expect("rank-deficient");
        let expected = reference_full_svd(&design, &y, n, k);
        for (g, e) in got.iter().zip(&expected) {
            assert!((g - e).abs() < 1e-11, "rank-deficient: {g} vs {e}");
        }

        // Zero column (col 1 == 0).
        let mut design_zc = Vec::with_capacity(30 * 3);
        let mut y_zc = Vec::with_capacity(30);
        for i in 0..30 {
            let t = i as f64 * 0.1;
            design_zc.extend_from_slice(&[1.0, 0.0, t]);
            y_zc.push(2.0 + 3.0 * t);
        }
        let got_zc = solve_least_squares(&design_zc, &y_zc, 30, 3).expect("zero col");
        assert!((got_zc[0] - 2.0).abs() < 1e-12);
        assert!(got_zc[1].abs() < 1e-12);
        assert!((got_zc[2] - 3.0).abs() < 1e-12);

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
        for scale in [1e300_f64, 1e160_f64, 1e-160_f64, 1e-315_f64] {
            let d = vec![scale, scale, scale, 2.0 * scale, scale, 3.0 * scale];
            let rhs = vec![5.0 * scale, 8.0 * scale, 11.0 * scale];
            let beta = solve_least_squares(&d, &rhs, 3, 2).expect("extreme scale solve");
            assert!(
                (beta[0] - 2.0).abs() < 1e-12 && (beta[1] - 3.0).abs() < 1e-12,
                "scale={scale:e}: beta={beta:?}"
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
        let beta_1x1_exact = solve_least_squares(&[s], &[5.0 * s], 1, 1).expect("1x1 subnormal");
        assert!((beta_1x1_exact[0] - 5.0).abs() < 1e-12);
        let beta_1x1_lit =
            solve_least_squares(&[1e-315], &[5e-315], 1, 1).expect("1x1 subnormal literals");
        assert!((beta_1x1_lit[0] - (5e-315_f64 / 1e-315_f64)).abs() < 1e-12);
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
        let mut d_tall_first = Vec::with_capacity(n_tall * 2);
        let mut d_tall_second = Vec::with_capacity(n_tall * 2);
        let mut y_tall = Vec::with_capacity(n_tall);
        for i in 0..n_tall {
            let v = 1e307 * (1.0 + 1e-4 * i as f64);
            d_tall_first.extend_from_slice(&[v, 1.0]);
            d_tall_second.extend_from_slice(&[1.0, v]);
            y_tall.push(v);
        }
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
