//! Correlation factor representation and correlation Cholesky factorization.

use crate::math::interp::exact_f64_eq;
use crate::math::stats::exact::product_magnitude;
use crate::math::stats::{MAX_EXACT_COUNT, frexp_exp, ldexp, pow2_normal};
use crate::math::summation::neumaier_sum;

use super::cholesky::validate_correlation_matrix;
use super::errors::{
    CholeskyError, SINGULAR_THRESHOLD, check_square_finite, check_symmetric, square_len,
};

/// Precomputed internal multiply plan for [`CorrelationFactor::apply`].
///
/// Both variants preserve exact left-to-right per-row summation order on finite
/// inputs (100% bit-identical to naive `factor * z`).
#[derive(Debug, Clone)]
enum ApplyPlan {
    /// Small lower-triangular factor read directly from `CorrelationFactor::factor` (0 extra alloc).
    DirectLower,
    /// Packed lower triangle: row `i` holds `i + 1` entries at offset `i * (i + 1) / 2`.
    PackedLower(Vec<f64>),
    /// Small dense/pivoted factor read directly from `CorrelationFactor::factor` (0 extra alloc).
    DirectDense,
    /// Compressed sparse rows of exact non-zero `(col, val)` pairs in ascending column order.
    SparseRows {
        row_ends: smallvec::SmallVec<[u32; 16]>,
        entries: Vec<(u32, f64)>,
    },
}

/// Cholesky factor for a correlation or covariance matrix, computed with complete
/// diagonal pivoting for numerical robustness.
///
/// The factor is stored in the **original variable ordering** — the permutation that
/// was applied internally during factorisation is inverted before storage so that
/// callers do not need to think about pivot order. In particular, [`apply`] and
/// [`factor_matrix`] produce outputs aligned with the input variable indices.
///
/// # Near-singular and semidefinite matrices
///
/// [`cholesky_correlation`] can truncate a residual block when its entries are
/// within the caller's relative cutoff. With zero cutoff all positive pivots
/// are attempted. If further elimination amplifies roundoff into a negative
/// residual, a previously verified roundoff-sized block can represent a null space.
///
/// # References
///
/// - Higham, N. J. (2002). *Accuracy and Stability of Numerical Algorithms* (2nd ed.).
///   SIAM. Algorithm 10.2 (Cholesky with complete pivoting). `docs/REFERENCES.md#higham-accuracy-and-stability`
///
/// [`apply`]: CorrelationFactor::apply
/// [`factor_matrix`]: CorrelationFactor::factor_matrix
#[derive(Debug, Clone)]
pub struct CorrelationFactor {
    /// Factor matrix in original variable order (n×n, row-major).
    ///
    /// Its product with its transpose reconstructs the input in original variable
    /// order to the accuracy of the chosen cutoff and floating-point arithmetic.
    pub(super) factor: Vec<f64>,
    /// Matrix dimension.
    pub(super) n: usize,
    /// Compact cache-friendly multiply layout derived from `factor`.
    apply_plan: ApplyPlan,
}

impl CorrelationFactor {
    /// Factor matrix in original variable order (n×n, row-major).
    ///
    /// Its product with its transpose gives the covariance represented by the
    /// retained directions. Pivoting can place nonzero entries above the diagonal.
    #[must_use]
    pub fn factor_matrix(&self) -> &[f64] {
        &self.factor
    }

    /// Apply the stored factor to independent N(0,1) shocks to produce
    /// correlated shocks.
    ///
    /// Computes `z_corr = factor * z_indep` in original variable order. Both
    /// slices must have length `n`.
    ///
    /// # Errors
    ///
    /// Returns [`CholeskyError::DimensionMismatch`] if either slice length differs from `n`,
    /// [`CholeskyError::NonFiniteInput`] if `independent` contains a non-finite entry (leaving
    /// `correlated` untouched), or [`CholeskyError::NonFiniteOutput`] if any computed shock
    /// overflows to a non-finite value.
    ///
    /// # Arguments
    ///
    /// * `independent` - Independent standard-normal samples to transform in place.
    /// * `correlated` - Output buffer receiving correlated normal samples.
    pub fn apply(
        &self,
        independent: &[f64],
        correlated: &mut [f64],
    ) -> std::result::Result<(), CholeskyError> {
        if independent.len() != self.n {
            return Err(CholeskyError::DimensionMismatch {
                expected: self.n,
                actual: independent.len(),
            });
        }
        if correlated.len() != self.n {
            return Err(CholeskyError::DimensionMismatch {
                expected: self.n,
                actual: correlated.len(),
            });
        }
        if !independent.iter().all(|v| v.is_finite()) {
            for (i, &z_i) in independent.iter().enumerate() {
                if !z_i.is_finite() {
                    return Err(CholeskyError::NonFiniteInput {
                        row: i,
                        col: 0,
                        value: z_i,
                    });
                }
            }
        }
        let n = self.n;
        match &self.apply_plan {
            ApplyPlan::DirectLower => {
                let mut i = 0;
                while i + 4 <= n {
                    let r0 = &self.factor[i * n..=i * n + i];
                    let r1 = &self.factor[(i + 1) * n..=(i + 1) * n + i + 1];
                    let r2 = &self.factor[(i + 2) * n..=(i + 2) * n + i + 2];
                    let r3 = &self.factor[(i + 3) * n..=(i + 3) * n + i + 3];
                    let mut s0 = 0.0_f64;
                    let mut s1 = 0.0_f64;
                    let mut s2 = 0.0_f64;
                    let mut s3 = 0.0_f64;
                    for j in 0..=i {
                        let zj = independent[j];
                        s0 += r0[j] * zj;
                        s1 += r1[j] * zj;
                        s2 += r2[j] * zj;
                        s3 += r3[j] * zj;
                    }
                    let z1 = independent[i + 1];
                    s1 += r1[i + 1] * z1;
                    s2 += r2[i + 1] * z1;
                    s3 += r3[i + 1] * z1;

                    let z2 = independent[i + 2];
                    s2 += r2[i + 2] * z2;
                    s3 += r3[i + 2] * z2;

                    s3 += r3[i + 3] * independent[i + 3];

                    if !(s0.is_finite() && s1.is_finite() && s2.is_finite() && s3.is_finite()) {
                        for (k, val) in [s0, s1, s2, s3].into_iter().enumerate() {
                            if !val.is_finite() {
                                return Err(CholeskyError::NonFiniteOutput {
                                    value: val,
                                    row: i + k,
                                });
                            }
                        }
                    }
                    correlated[i] = s0;
                    correlated[i + 1] = s1;
                    correlated[i + 2] = s2;
                    correlated[i + 3] = s3;
                    i += 4;
                }
                while i < n {
                    let row = &self.factor[i * n..=i * n + i];
                    let mut sum = 0.0_f64;
                    for (&l_j, &z_j) in row.iter().zip(&independent[..=i]) {
                        sum += l_j * z_j;
                    }
                    if !sum.is_finite() {
                        return Err(CholeskyError::NonFiniteOutput { value: sum, row: i });
                    }
                    correlated[i] = sum;
                    i += 1;
                }
            }
            ApplyPlan::PackedLower(packed) => {
                // 4-row tiled bit-exact lower-triangular multiply: each row
                // accumulates `j = 0..=i` in exact ascending order while
                // sharing `z[j]` across 4 independent accumulators.
                let mut i = 0;
                let mut offset = 0usize;
                while i + 4 <= n {
                    let len0 = i + 1;
                    let len1 = i + 2;
                    let len2 = i + 3;
                    let len3 = i + 4;
                    let off0 = offset;
                    let off1 = off0 + len0;
                    let off2 = off1 + len1;
                    let off3 = off2 + len2;
                    offset = off3 + len3;

                    let r0 = &packed[off0..off1];
                    let r1 = &packed[off1..off2];
                    let r2 = &packed[off2..off3];
                    let r3 = &packed[off3..offset];

                    let mut s0 = 0.0_f64;
                    let mut s1 = 0.0_f64;
                    let mut s2 = 0.0_f64;
                    let mut s3 = 0.0_f64;
                    for j in 0..len0 {
                        let zj = independent[j];
                        s0 += r0[j] * zj;
                        s1 += r1[j] * zj;
                        s2 += r2[j] * zj;
                        s3 += r3[j] * zj;
                    }
                    let z1 = independent[i + 1];
                    s1 += r1[i + 1] * z1;
                    s2 += r2[i + 1] * z1;
                    s3 += r3[i + 1] * z1;

                    let z2 = independent[i + 2];
                    s2 += r2[i + 2] * z2;
                    s3 += r3[i + 2] * z2;

                    s3 += r3[i + 3] * independent[i + 3];

                    if !(s0.is_finite() && s1.is_finite() && s2.is_finite() && s3.is_finite()) {
                        for (k, val) in [s0, s1, s2, s3].into_iter().enumerate() {
                            if !val.is_finite() {
                                return Err(CholeskyError::NonFiniteOutput {
                                    value: val,
                                    row: i + k,
                                });
                            }
                        }
                    }
                    correlated[i] = s0;
                    correlated[i + 1] = s1;
                    correlated[i + 2] = s2;
                    correlated[i + 3] = s3;
                    i += 4;
                }
                while i < n {
                    let len = i + 1;
                    let row = &packed[offset..offset + len];
                    offset += len;
                    let mut sum = 0.0_f64;
                    for (&l_j, &z_j) in row.iter().zip(&independent[..len]) {
                        sum += l_j * z_j;
                    }
                    if !sum.is_finite() {
                        return Err(CholeskyError::NonFiniteOutput { value: sum, row: i });
                    }
                    correlated[i] = sum;
                    i += 1;
                }
            }
            ApplyPlan::DirectDense => {
                for (i, out) in correlated.iter_mut().enumerate() {
                    let row = &self.factor[i * n..(i + 1) * n];
                    let mut sum = 0.0_f64;
                    for (&l_j, &z_j) in row.iter().zip(independent) {
                        sum += l_j * z_j;
                    }
                    if !sum.is_finite() {
                        return Err(CholeskyError::NonFiniteOutput { value: sum, row: i });
                    }
                    *out = sum;
                }
            }
            ApplyPlan::SparseRows { row_ends, entries } => {
                let mut start = 0usize;
                for (i, (out, &end_u32)) in correlated.iter_mut().zip(row_ends.iter()).enumerate() {
                    let end = end_u32 as usize;
                    let mut sum = 0.0_f64;
                    for &(col, val) in &entries[start..end] {
                        sum += val * independent[col as usize];
                    }
                    start = end;
                    if !sum.is_finite() {
                        return Err(CholeskyError::NonFiniteOutput { value: sum, row: i });
                    }
                    *out = sum;
                }
            }
        }
        Ok(())
    }

    /// Construct a factor from an `n × n` row-major matrix.
    ///
    /// Exact lower-triangular matrices (every entry above the diagonal is
    /// `+0.0`) use the half-matrix [`Self::apply`] path. Any non-zero above
    /// the diagonal uses the dense path. Callers may pass a Cholesky factor
    /// or an arbitrary dense matrix.
    ///
    /// # Arguments
    ///
    /// * `factor` - Finite row-major `n × n` factor; length must be exactly `n * n`.
    /// * `n` - Matrix dimension; zero accepts only an empty factor.
    ///
    /// # Errors
    ///
    /// Returns [`CholeskyError::DimensionMismatch`] if `n * n` overflows or
    /// differs from the buffer length, or [`CholeskyError::NonFiniteInput`]
    /// for the first NaN or infinite entry. Dense finite matrices are valid.
    pub(crate) fn from_parts(
        factor: Vec<f64>,
        n: usize,
    ) -> std::result::Result<Self, CholeskyError> {
        check_square_finite(&factor, n)?;
        let triangular = is_exactly_lower_triangular(&factor, n);
        let apply_plan = build_apply_plan(&factor, n, triangular);
        Ok(Self {
            factor,
            n,
            apply_plan,
        })
    }

    #[cfg(test)]
    pub(super) fn is_triangular(&self) -> bool {
        matches!(
            self.apply_plan,
            ApplyPlan::DirectLower | ApplyPlan::PackedLower(_)
        )
    }
}

fn build_apply_plan(factor: &[f64], n: usize, triangular: bool) -> ApplyPlan {
    if triangular {
        if n <= 12 {
            return ApplyPlan::DirectLower;
        }
        let mut packed = Vec::with_capacity(n * (n + 1) / 2);
        for i in 0..n {
            let row = i * n;
            packed.extend_from_slice(&factor[row..=row + i]);
        }
        ApplyPlan::PackedLower(packed)
    } else if n <= 4 {
        ApplyPlan::DirectDense
    } else {
        let mut row_ends = smallvec::SmallVec::<[u32; 16]>::with_capacity(n);
        let mut entries = Vec::with_capacity(factor.len() / 2);
        for i in 0..n {
            let row = &factor[i * n..(i + 1) * n];
            for (j, &v) in row.iter().enumerate() {
                if v != 0.0 {
                    entries.push((j as u32, v));
                }
            }
            row_ends.push(entries.len() as u32);
        }
        ApplyPlan::SparseRows { row_ends, entries }
    }
}

/// True when every strictly-upper-triangular entry is exactly `+0.0`.
pub(super) fn is_exactly_lower_triangular(factor: &[f64], n: usize) -> bool {
    (0..n).all(|row| {
        factor[row * n + row + 1..row * n + n]
            .iter()
            .all(|&v| v == 0.0)
    })
}

/// Compute a covariance from two variances and a correlation. When nearest
/// rounding would exceed the exact Cauchy–Schwarz bound, round inward.
///
/// # Arguments
///
/// * `rho` - Finite correlation in [-1, 1]. A zero variance forces zero covariance.
/// * `var_i` - First finite nonnegative marginal variance.
/// * `var_j` - Second finite nonnegative marginal variance in compatible units.
///
/// # Errors
///
/// Rejects invalid inputs and nonzero covariance that cannot be represented.
pub fn covariance_from_correlation(rho: f64, var_i: f64, var_j: f64) -> crate::Result<f64> {
    use crate::math::scaled::ScaledFloat;
    if !(-1.0..=1.0).contains(&rho)
        || !var_i.is_finite()
        || !var_j.is_finite()
        || var_i < 0.0
        || var_j < 0.0
    {
        return Err(crate::Error::Validation(
            "expected a correlation in [-1,1] and finite nonnegative variances".into(),
        ));
    }
    if rho == 0.0 || var_i == 0.0 || var_j == 0.0 {
        return Ok(0.0);
    }
    if exact_f64_eq(var_i, var_j) {
        return ScaledFloat::new(var_i)
            .mul_scaled(ScaledFloat::new(rho))
            .checked_value();
    }
    let scale = ScaledFloat::new(var_i)
        .mul_scaled(ScaledFloat::new(var_j))
        .sqrt()?;
    let mut magnitude = scale
        .mul_scaled(ScaledFloat::new(rho.abs()))
        .checked_value()?;
    // Only rounding at the unit boundary (product, root, rescaling) or
    // into subnormal units can cross the exact bound.
    if rho.abs() >= 1.0 - 4.0 * f64::EPSILON || magnitude.is_subnormal() {
        let bound = product_magnitude(var_i, var_j);
        while product_magnitude(magnitude, magnitude) > bound {
            magnitude = magnitude.next_down();
        }
    }
    Ok(magnitude.copysign(rho))
}

/// Convert a single covariance entry `(cov, var_i, var_j)` into its Pearson correlation
/// without forming the raw variance product `var_i * var_j`.
///
/// Returns `Ok(None)` when either axis has zero variance and `cov == 0.0`. Rejects
/// non-finite inputs, negative variances, nonzero covariance on a zero-variance axis,
/// Cauchy–Schwarz violations (`cov^2 > var_i * var_j`), and nonzero correlations that
/// underflow to `0.0`.
///
/// # Arguments
///
/// * `cov` - Covariance between variables `i` and `j`.
/// * `var_i` - Non-negative finite variance of variable `i`.
/// * `var_j` - Non-negative finite variance of variable `j`.
///
/// # Errors
///
/// - Returns [`crate::Error::Validation`] if any input is non-finite, a variance is negative,
///   a zero-variance axis has nonzero covariance, or `cov^2 > var_i * var_j`.
/// - Returns [`crate::Error::Internal`] if a nonzero covariance underflows during normalization.
pub fn covariance_pair_correlation(cov: f64, var_i: f64, var_j: f64) -> crate::Result<Option<f64>> {
    if !cov.is_finite() || !var_i.is_finite() || !var_j.is_finite() || var_i < 0.0 || var_j < 0.0 {
        return Err(crate::Error::Validation(
            "covariance_pair_correlation requires finite covariance and non-negative variances"
                .into(),
        ));
    }
    if var_i == 0.0 || var_j == 0.0 {
        if cov == 0.0 {
            return Ok(None);
        }
        return Err(crate::Error::Validation(
            "Covariance matrix has nonzero covariance on a zero-variance axis".into(),
        ));
    }
    if cov == 0.0 {
        return Ok(Some(0.0));
    }
    let equal = exact_f64_eq(var_i, var_j);
    let mut rho = if equal {
        cov / var_i
    } else {
        let sd_i = var_i.sqrt();
        let sd_j = var_j.sqrt();
        let scale = sd_i * sd_j;
        if scale.is_normal() {
            cov / scale
        } else {
            (cov / sd_i.min(sd_j)) / sd_i.max(sd_j)
        }
    };
    // The rounded root product and division can hide an invalid covariance
    // even when the quotient is exactly ±1 or just inside the unit interval.
    let exceeds_bound = if equal {
        cov.abs() > var_i
    } else {
        rho.abs() >= 1.0 - 4.0 * f64::EPSILON
            && product_magnitude(cov, cov) > product_magnitude(var_i, var_j)
    };
    if exceeds_bound {
        return Err(crate::Error::Validation(format!(
            "Covariance violates Cauchy-Schwarz: {cov} for variances {var_i} and {var_j}"
        )));
    }
    if !(-1.0..=1.0).contains(&rho) {
        use crate::math::stats::exact::{rational, rational_sqrt};
        let covariance = rational(cov)?;
        let squared = &covariance * &covariance;
        let variance_product = rational(var_i)? * rational(var_j)?;
        rho = rational_sqrt(&(squared / variance_product))?.copysign(cov);
    }
    if rho == 0.0 {
        return Err(crate::Error::Internal(
            "Nonzero covariance underflowed during correlation normalization".into(),
        ));
    }
    Ok(Some(rho))
}

/// Convert a symmetric finite `n × n` covariance matrix into `Option<f64>` correlations.
///
/// Diagonal entries are `Some(1.0)` for positive variances and `None` for zero-variance
/// axes. Off-diagonal entries touching a zero-variance axis return `None` when their
/// covariance is `0.0` (and fail validation otherwise); positive-variance pairs use
/// [`covariance_pair_correlation`].
///
/// # Arguments
///
/// * `matrix` - Row-major `n × n` symmetric covariance matrix.
/// * `n` - Matrix dimension.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] for non-square, non-finite, asymmetric, negative-variance,
/// or Cauchy–Schwarz-violating matrices, and [`crate::Error::Internal`] if a nonzero entry
/// underflows or workspace allocation fails.
pub fn covariance_to_correlation(matrix: &[f64], n: usize) -> crate::Result<Vec<Option<f64>>> {
    check_square_finite(matrix, n)?;
    let total = square_len(n).ok_or_else(|| {
        crate::Error::Validation("Correlation matrix dimensions overflow usize".into())
    })?;
    let mut out = Vec::new();
    out.try_reserve_exact(total).map_err(|_| {
        crate::Error::Validation("Correlation matrix exceeds storage budget".into())
    })?;
    out.resize(total, None);

    for i in 0..n {
        let var_i = matrix[i * n + i];
        if var_i < 0.0 {
            return Err(crate::Error::Validation(format!(
                "Covariance matrix has negative variance {var_i} at ({i}, {i})"
            )));
        }
        if var_i > 0.0 {
            out[i * n + i] = Some(1.0);
        }
        for j in 0..i {
            let value = matrix[i * n + j];
            if !exact_f64_eq(value, matrix[j * n + i]) {
                return Err(crate::Error::Validation(format!(
                    "Covariance matrix must be symmetric at ({i}, {j})"
                )));
            }
            if let Some(rho) = covariance_pair_correlation(value, var_i, matrix[j * n + j])? {
                out[i * n + j] = Some(rho);
                out[j * n + i] = Some(rho);
            }
        }
    }
    Ok(out)
}

#[inline]
fn sum_4way(values: &[f64]) -> f64 {
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let (chunks, rem) = values.as_chunks::<4>();
    for c in chunks {
        s0 += c[0];
        s1 += c[1];
        s2 += c[2];
        s3 += c[3];
    }
    for &v in rem {
        s0 += v;
    }
    (s0 + s1) + (s2 + s3)
}

#[inline]
fn dot_4way(xs: &[f64], ys: &[f64]) -> f64 {
    let len = xs.len().min(ys.len());
    let xs = &xs[..len];
    let ys = &ys[..len];
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let (xc, x_rem) = xs.as_chunks::<4>();
    let (yc, y_rem) = ys.as_chunks::<4>();
    for (x, y) in xc.iter().zip(yc) {
        s0 += x[0] * y[0];
        s1 += x[1] * y[1];
        s2 += x[2] * y[2];
        s3 += x[3] * y[3];
    }
    for (&x, &y) in x_rem.iter().zip(y_rem) {
        s0 += x * y;
    }
    (s0 + s1) + (s2 + s3)
}

#[inline]
fn gram_4x4_tile(a: [&[f64]; 4], b: [&[f64]; 4], t: usize) -> [[f64; 4]; 4] {
    let a0 = &a[0][..t];
    let a1 = &a[1][..t];
    let a2 = &a[2][..t];
    let a3 = &a[3][..t];
    let b0 = &b[0][..t];
    let b1 = &b[1][..t];
    let b2 = &b[2][..t];
    let b3 = &b[3][..t];

    let mut c = [[0.0_f64; 4]; 4];
    let mut k = 0;
    while k + 4 <= t {
        let x0 = [a0[k], a0[k + 1], a0[k + 2], a0[k + 3]];
        let x1 = [a1[k], a1[k + 1], a1[k + 2], a1[k + 3]];
        let x2 = [a2[k], a2[k + 1], a2[k + 2], a2[k + 3]];
        let x3 = [a3[k], a3[k + 1], a3[k + 2], a3[k + 3]];
        let y0 = [b0[k], b0[k + 1], b0[k + 2], b0[k + 3]];
        let y1 = [b1[k], b1[k + 1], b1[k + 2], b1[k + 3]];
        let y2 = [b2[k], b2[k + 1], b2[k + 2], b2[k + 3]];
        let y3 = [b3[k], b3[k + 1], b3[k + 2], b3[k + 3]];
        for lane in 0..4 {
            let y0l = y0[lane];
            let y1l = y1[lane];
            let y2l = y2[lane];
            let y3l = y3[lane];
            c[0][0] += x0[lane] * y0l;
            c[0][1] += x0[lane] * y1l;
            c[0][2] += x0[lane] * y2l;
            c[0][3] += x0[lane] * y3l;
            c[1][0] += x1[lane] * y0l;
            c[1][1] += x1[lane] * y1l;
            c[1][2] += x1[lane] * y2l;
            c[1][3] += x1[lane] * y3l;
            c[2][0] += x2[lane] * y0l;
            c[2][1] += x2[lane] * y1l;
            c[2][2] += x2[lane] * y2l;
            c[2][3] += x2[lane] * y3l;
            c[3][0] += x3[lane] * y0l;
            c[3][1] += x3[lane] * y1l;
            c[3][2] += x3[lane] * y2l;
            c[3][3] += x3[lane] * y3l;
        }
        k += 4;
    }
    while k < t {
        let (x0, x1, x2, x3) = (a0[k], a1[k], a2[k], a3[k]);
        let (y0, y1, y2, y3) = (b0[k], b1[k], b2[k], b3[k]);
        c[0][0] += x0 * y0;
        c[0][1] += x0 * y1;
        c[0][2] += x0 * y2;
        c[0][3] += x0 * y3;
        c[1][0] += x1 * y0;
        c[1][1] += x1 * y1;
        c[1][2] += x1 * y2;
        c[1][3] += x1 * y3;
        c[2][0] += x2 * y0;
        c[2][1] += x2 * y1;
        c[2][2] += x2 * y2;
        c[2][3] += x2 * y3;
        c[3][0] += x3 * y0;
        c[3][1] += x3 * y1;
        c[3][2] += x3 * y2;
        c[3][3] += x3 * y3;
        k += 1;
    }
    c
}

fn unit_centered_into(values: &[f64], out: &mut [f64]) -> crate::Result<()> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &value in values {
        if !value.is_finite() {
            return Err(crate::Error::Validation(
                "correlation requires finite common-sample columns".into(),
            ));
        }
        if value < lo {
            lo = value;
        }
        if value > hi {
            hi = value;
        }
    }
    let origin = 0.0_f64.clamp(lo, hi);
    let spread = (lo - origin).abs().max((hi - origin).abs());
    if spread <= 0.0 {
        return Err(crate::Error::Validation(
            "correlation is undefined for a constant common-sample column".into(),
        ));
    }
    if !spread.is_finite() {
        return Err(crate::Error::Internal(
            "correlation centering exceeded the numeric range".into(),
        ));
    }
    let exp = frexp_exp(spread);
    let inv_scale = pow2_normal(-exp);
    for (dst, &value) in out.iter_mut().zip(values) {
        let diff = value - origin;
        *dst = match inv_scale {
            Some(inv) => diff * inv,
            None => ldexp(diff, -exp),
        };
    }
    let inv_t = 1.0 / (values.len() as f64);
    let mean = sum_4way(out) * inv_t;
    let mut ss0 = 0.0_f64;
    let mut ss1 = 0.0_f64;
    let mut ss2 = 0.0_f64;
    let mut ss3 = 0.0_f64;
    let (chunks, rem) = out.as_chunks_mut::<4>();
    for c in chunks {
        let d0 = c[0] - mean;
        let d1 = c[1] - mean;
        let d2 = c[2] - mean;
        let d3 = c[3] - mean;
        c[0] = d0;
        c[1] = d1;
        c[2] = d2;
        c[3] = d3;
        ss0 += d0 * d0;
        ss1 += d1 * d1;
        ss2 += d2 * d2;
        ss3 += d3 * d3;
    }
    for c in rem {
        let d = *c - mean;
        *c = d;
        ss0 += d * d;
    }
    let norm = ((ss0 + ss1) + (ss2 + ss3)).sqrt();
    if !norm.is_finite() || norm <= 0.0 {
        return Err(crate::Error::Internal(
            "correlation normalization failed for a varying column".into(),
        ));
    }
    let inv_norm = 1.0 / norm;
    for value in out.iter_mut() {
        *value *= inv_norm;
    }
    Ok(())
}

/// Compute the row-major `n × n` Pearson correlation matrix over aligned finite columns.
///
/// Centers and unit-normalizes each column using power-of-two shifted scaling,
/// accumulates the 4×4 blocked upper-triangular Gram matrix, refines near-cancelled
/// entries via compensated summation and exact rational Pearson correlation, and
/// verifies PSD admissibility without implicit projection.
///
/// # Arguments
///
/// * `columns` - Nonempty slice of equal-length variable columns, each with `>= 2`
///   finite non-constant observations.
///
/// # Errors
///
/// - Returns [`crate::Error::Validation`] if `columns` is empty, lengths differ or are `< 2`,
///   any observation is non-finite, any column is constant, dimensions exceed storage bounds,
///   or the resulting matrix fails PSD validation.
/// - Returns [`crate::Error::Internal`] if normalization or bound checks fail numerically.
pub fn pearson_correlation_matrix(columns: &[&[f64]]) -> crate::Result<Vec<f64>> {
    let n = columns.len();
    if n == 0 {
        return Err(crate::Error::Validation(
            "correlation requires at least one column".into(),
        ));
    }
    let t = columns[0].len();
    if !(2..=MAX_EXACT_COUNT).contains(&t) || n > MAX_EXACT_COUNT {
        return Err(crate::Error::Validation(
            "correlation requires at least two observations within exact count limits".into(),
        ));
    }
    if columns.iter().any(|col| col.len() != t) {
        return Err(crate::Error::Validation(
            "correlation requires matched column lengths".into(),
        ));
    }
    let buf_len = n
        .checked_mul(t)
        .ok_or_else(|| crate::Error::Validation("correlation workspace overflows usize".into()))?;
    let mat_len = square_len(n)
        .ok_or_else(|| crate::Error::Validation("correlation matrix overflows usize".into()))?;

    let mut unit_buf = Vec::new();
    unit_buf
        .try_reserve_exact(buf_len)
        .map_err(|_| crate::Error::Validation("correlation workspace exceeds storage".into()))?;
    unit_buf.resize(buf_len, 0.0);
    for (i, column) in columns.iter().enumerate() {
        unit_centered_into(column, &mut unit_buf[i * t..(i + 1) * t])?;
    }

    let mut flat = Vec::new();
    flat.try_reserve_exact(mat_len)
        .map_err(|_| crate::Error::Validation("correlation matrix exceeds storage".into()))?;
    flat.resize(mat_len, 0.0);

    let mut bi = 0;
    while bi + 4 <= n {
        let i0 = bi;
        let i1 = bi + 1;
        let i2 = bi + 2;
        let i3 = bi + 3;
        let a0 = &unit_buf[i0 * t..(i0 + 1) * t];
        let a1 = &unit_buf[i1 * t..(i1 + 1) * t];
        let a2 = &unit_buf[i2 * t..(i2 + 1) * t];
        let a3 = &unit_buf[i3 * t..(i3 + 1) * t];
        flat[i0 * n + i1] = dot_4way(a0, a1);
        flat[i0 * n + i2] = dot_4way(a0, a2);
        flat[i0 * n + i3] = dot_4way(a0, a3);
        flat[i1 * n + i2] = dot_4way(a1, a2);
        flat[i1 * n + i3] = dot_4way(a1, a3);
        flat[i2 * n + i3] = dot_4way(a2, a3);

        let mut bj = bi + 4;
        while bj + 4 <= n {
            let b0 = &unit_buf[bj * t..(bj + 1) * t];
            let b1 = &unit_buf[(bj + 1) * t..(bj + 2) * t];
            let b2 = &unit_buf[(bj + 2) * t..(bj + 3) * t];
            let b3 = &unit_buf[(bj + 3) * t..(bj + 4) * t];
            let tile = gram_4x4_tile([a0, a1, a2, a3], [b0, b1, b2, b3], t);
            for (di, tile_row) in tile.iter().enumerate() {
                let row = (bi + di) * n + bj;
                flat[row] = tile_row[0];
                flat[row + 1] = tile_row[1];
                flat[row + 2] = tile_row[2];
                flat[row + 3] = tile_row[3];
            }
            bj += 4;
        }
        for j in bj..n {
            let col = &unit_buf[j * t..(j + 1) * t];
            flat[i0 * n + j] = dot_4way(a0, col);
            flat[i1 * n + j] = dot_4way(a1, col);
            flat[i2 * n + j] = dot_4way(a2, col);
            flat[i3 * n + j] = dot_4way(a3, col);
        }
        bi += 4;
    }
    for i in bi..n {
        let a = &unit_buf[i * t..(i + 1) * t];
        for j in i + 1..n {
            flat[i * n + j] = dot_4way(a, &unit_buf[j * t..(j + 1) * t]);
        }
    }

    let cancel_gate = 2.0 * f64::EPSILON.sqrt();
    for i in 0..n {
        flat[i * n + i] = 1.0;
        let ui = &unit_buf[i * t..(i + 1) * t];
        for j in i + 1..n {
            let mut coefficient = flat[i * n + j];
            if coefficient.abs() <= cancel_gate {
                let uj = &unit_buf[j * t..(j + 1) * t];
                coefficient = neumaier_sum(ui.iter().zip(uj).map(|(x, y)| x * y))?;
                let absolute_products =
                    neumaier_sum(ui.iter().zip(uj).map(|(x, y)| (x * y).abs()))?;
                if coefficient.abs() <= f64::EPSILON.sqrt() * absolute_products {
                    coefficient = crate::math::stats::exact::pearson(columns[i], columns[j])?
                        .ok_or_else(|| {
                            crate::Error::Validation(
                                "correlation is undefined for a constant common-sample column"
                                    .into(),
                            )
                        })?;
                }
            }
            if !coefficient.is_finite() || coefficient.abs() > 1.0 + 1e-12 {
                return Err(crate::Error::Internal(
                    "Pearson coefficient failed numerical bounds".into(),
                ));
            }
            if coefficient.abs() > 1.0 {
                coefficient = coefficient.signum();
            }
            flat[i * n + j] = coefficient;
            flat[j * n + i] = coefficient;
        }
    }

    if validate_correlation_matrix(&flat, n).is_ok() {
        return Ok(flat);
    }

    for i in 0..n {
        flat[i * n + i] = 1.0;
        for j in i + 1..n {
            let coefficient = crate::math::stats::exact::pearson(columns[i], columns[j])?
                .ok_or_else(|| {
                    crate::Error::Validation(
                        "correlation is undefined for a constant common-sample column".into(),
                    )
                })?;
            flat[i * n + j] = coefficient;
            flat[j * n + i] = coefficient;
        }
    }
    validate_correlation_matrix(&flat, n).map_err(|error| {
        crate::Error::Validation(format!("common-sample Pearson validation failed: {error}"))
    })?;
    Ok(flat)
}

/// Validate a financial covariance matrix in the units of its individual axes.
///
/// Checks finite entries, exact symmetry, nonnegative variances and zero covariance
/// for deterministic axes. The positive-variance block is tested on a unit-diagonal
/// basis with zero pivot cutoff. A null space can have a roundoff-sized
/// residual after elimination. The input is never altered or repaired.
///
/// # Arguments
///
/// * `matrix` - Covariances in row-major order, with common observation periods
///   and each entry in the product of its axes' units.
/// * `n` - Number of variables. An empty matrix is valid for zero variables.
///
/// # Errors
///
/// Returns a validation error for malformed, nonfinite, asymmetric or
/// numerically indefinite covariance, and a computation error when a nonzero
/// covariance cannot be represented on the unit-diagonal basis.
pub fn validate_covariance_matrix(matrix: &[f64], n: usize) -> crate::Result<()> {
    normalized_covariance(matrix, n).map(drop)
}

/// Validate a covariance matrix and return the dimensionless matrix used for the PSD check.
///
/// Positive-variance axes have unit diagonal. A deterministic axis has a
/// zero row and column, including its diagonal, so it contributes nothing to
/// quadratic forms or simulated shocks. For nullable correlations without a
/// positive-semidefiniteness check use [`covariance_to_correlation`].
///
/// # Arguments
///
/// * `matrix` - Symmetric row-major covariance matrix for a common observation
///   period, with each entry in the product of the two axes' units.
/// * `n` - Number of variables. Zero requires an empty matrix.
///
/// # Errors
///
/// Returns the same errors as [`validate_covariance_matrix`] for invalid dimensions,
/// non-finite values, asymmetric or indefinite inputs, or unrepresentable correlations.
pub fn normalized_covariance(matrix: &[f64], n: usize) -> crate::Result<Vec<f64>> {
    let normalized = covariance_to_correlation(matrix, n)?;
    let correlation: Vec<f64> = normalized
        .into_iter()
        .map(|entry| entry.unwrap_or(0.0))
        .collect();
    cholesky_correlation(&correlation, n, 0.0)
        .map(|_| correlation)
        .map_err(|error| {
            crate::Error::Validation(format!(
                "Covariance matrix is not positive semi-definite: {error}"
            ))
        })
}

/// Compute the Cholesky factorisation of a correlation or covariance matrix using
/// complete diagonal pivoting for numerical robustness.
///
/// This is the **recommended function for correlation-matrix consumers** (Monte Carlo,
/// factor models, copulas). For solver normal equations use [`cholesky_decomposition`](super::cholesky_decomposition)
/// and [`cholesky_solve`](super::cholesky_solve) instead.
///
/// # Algorithm
///
/// At each step the largest remaining diagonal element is selected as the pivot
/// (Higham's Algorithm 10.2). If it is below
/// `pivot_tolerance * max_diagonal` factorisation stops only when the
/// entire remaining block is numerically zero. Residual entries are compared
/// with the larger of the caller's cutoff and a roundoff bound in each pair's
/// covariance units. A roundoff-sized residual is retained when its positive
/// pivots can be factored. If further elimination fails, the last prefix that
/// represents the input within this entrywise bound can be returned.
///
/// The permutation is inverted before storage so the returned factor is in the
/// **original variable ordering** of the input matrix.
///
/// # Arguments
///
/// * `matrix` — Symmetric positive-semidefinite matrix (n×n, row-major)
/// * `n` — Matrix dimension.
/// * `pivot_tolerance` — Relative truncation threshold in `[0, 1)` against the
///   largest absolute diagonal. Zero attempts every positive computed pivot.
///   A positive tolerance can discard small positive or negative directions.
///
/// # Returns
///
/// [`CorrelationFactor`] in original variable order. The product `L Lᵀ`
/// reconstructs the input up to floating-point roundoff and any discarded
/// residual block. Apply the factor with [`CorrelationFactor::apply`], which
/// supports the dense ordering produced by pivoting.
///
/// # Errors
///
/// - [`CholeskyError::DimensionMismatch`] if `matrix.len() != n * n`
/// - [`CholeskyError::InvalidPivotTolerance`] if the cutoff is outside `[0, 1)` or nonfinite
/// - [`CholeskyError::NonFiniteInput`] if any entry is NaN or infinite
/// - [`CholeskyError::NotSymmetric`] if the matrix violates symmetry beyond relative tolerance
/// - [`CholeskyError::NotPositiveDefinite`] if a diagonal or pivot is significantly negative
///
/// # Example
///
/// ```
/// use finstack_quant_core::math::linalg::cholesky_correlation;
///
/// // Well-conditioned 2×2
/// let corr = vec![1.0, 0.5, 0.5, 1.0];
/// let f = cholesky_correlation(&corr, 2, 0.0).unwrap();
/// assert_eq!(f.factor_matrix().len(), 4);
///
/// // Near-singular (rho ≈ 1): pivoted Cholesky handles it gracefully
/// let near_singular = vec![1.0, 0.9999999, 0.9999999, 1.0];
/// assert!(cholesky_correlation(&near_singular, 2, 0.0).is_ok());
/// ```
pub fn cholesky_correlation(
    matrix: &[f64],
    n: usize,
    pivot_tolerance: f64,
) -> std::result::Result<CorrelationFactor, CholeskyError> {
    if !(0.0..1.0).contains(&pivot_tolerance) {
        return Err(CholeskyError::InvalidPivotTolerance {
            value: pivot_tolerance,
        });
    }
    factor_with_tolerances(matrix, n, pivot_tolerance, pivot_tolerance)
}

/// Cholesky factorization with complete diagonal pivoting, kept in the order
/// of elimination.
///
/// [`cholesky_pivoted`] returns it. With `P` the reordering that `order`
/// describes, the first `rank` columns of `factor` satisfy `P A Pᵀ ≈ L Lᵀ`
/// up to rounding and, when `rank < n`, the block the factorization left.
///
/// To solve `A x = b` against a factor of full rank, put the right-hand side
/// in elimination order (entry `k` is `b[order[k]]`), call
/// [`cholesky_solve`](super::cholesky_solve), and write entry `k` of the
/// result to `x[order[k]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct PivotedCholesky {
    /// Lower-triangular factor, row-major `n × n`, with rows and columns in
    /// elimination order: entry `(i, j)` belongs to the input variables
    /// `order[i]` and `order[j]`. Columns from `rank` on are zero.
    pub factor: Vec<f64>,
    /// The input index of the variable at each position: `order[k]` was
    /// eliminated at step `k`. A permutation of `0..n`. From `rank` on it
    /// lists the variables that were not eliminated, in no stated order.
    pub order: Vec<usize>,
    /// The diagonal chosen at each step, which is the largest then
    /// remaining: the `rank` pivots of the factor in the order taken and,
    /// when `rank < n`, one more entry, the diagonal at which the
    /// factorization stopped. That last entry can be zero, negative, or
    /// positive at rounding level.
    pub pivots: Vec<f64>,
    /// Number of steps the factor holds: `n` when the whole matrix was
    /// factored.
    pub rank: usize,
}

/// Factor a symmetric positive semidefinite matrix by Cholesky with complete
/// diagonal pivoting and return the factor in elimination order, with the
/// order and the pivots.
///
/// This is the elimination of [`cholesky_correlation`] at a zero cutoff: at
/// each step the largest remaining diagonal is the pivot, the lowest input
/// index winning a tie, and every positive pivot is attempted. That function
/// puts the factor back in input order for applying shocks. This one returns
/// what a solver needs to judge the matrix and to use the factor: the pivots,
/// which do not increase beyond rounding, so the last is the smallest and a
/// singular matrix ends at rounding level; and a triangular factor for
/// [`cholesky_solve`](super::cholesky_solve).
///
/// # Rank
///
/// `rank` is below `n` when the factorization stopped before the last step:
///
/// - the largest remaining diagonal was zero or negative and the rest of the
///   matrix was at rounding level, the ordinary end for a singular matrix;
/// - steps after a pivot at rounding level failed and were taken back to it;
/// - or a pivot's root was below `1e-10` times the largest root. That is
///   the threshold at which [`cholesky_solve`](super::cholesky_solve)
///   rejects a factor, so every diagonal of a factor of full rank passes it.
///
/// `pivots[rank]` is then the diagonal at which it stopped.
///
/// # Arguments
///
/// * `matrix` - Symmetric positive semidefinite matrix, `n × n` in row-major
///   order, in any units. Symmetry is checked to a relative `1e-10`; the
///   lower triangle is the one factored.
/// * `n` - Dimension used to read `matrix`. Zero returns an empty result.
///
/// # Returns
///
/// The factor in elimination order, the order, the pivots and the rank.
///
/// # Errors
///
/// - [`CholeskyError::DimensionMismatch`] if `matrix.len() != n * n`.
/// - [`CholeskyError::NonFiniteInput`] if any entry is NaN or infinite.
/// - [`CholeskyError::NotSymmetric`] if the matrix is not symmetric within
///   the relative tolerance.
/// - [`CholeskyError::NotPositiveDefinite`] if no positive diagonal remains
///   while the rest of the matrix holds an entry above rounding level: the
///   matrix is indefinite. `diag` is then a diagonal of that rest, or the
///   size of its negative direction, and need not be the pivot.
///
/// # Example
///
/// ```
/// use finstack_quant_core::math::linalg::{cholesky_pivoted, cholesky_solve};
///
/// // The larger diagonal is eliminated first.
/// let matrix = [1.0, 1.0, 1.0, 4.0];
/// let pivoted = cholesky_pivoted(&matrix, 2).expect("positive definite");
/// assert_eq!(pivoted.order, vec![1, 0]);
/// assert_eq!(pivoted.pivots, vec![4.0, 0.75]);
/// assert_eq!(pivoted.rank, 2);
///
/// // Solve A x = b with b = (3, 9): reorder, solve, put back.
/// let b = [3.0, 9.0];
/// let ordered: Vec<f64> = pivoted.order.iter().map(|&from| b[from]).collect();
/// let mut solved = [0.0; 2];
/// cholesky_solve(&pivoted.factor, &ordered, &mut solved).expect("full rank");
/// let mut x = [0.0; 2];
/// for (value, &to) in solved.iter().zip(&pivoted.order) {
///     x[to] = *value;
/// }
/// assert!((x[0] - 1.0).abs() < 1e-12 && (x[1] - 2.0).abs() < 1e-12);
///
/// // A singular matrix stops at the pivot that is left.
/// let singular = [1.0, 1.0, 1.0, 1.0];
/// let stopped = cholesky_pivoted(&singular, 2).expect("positive semidefinite");
/// assert_eq!(stopped.rank, 1);
/// assert_eq!(stopped.pivots, vec![1.0, 0.0]);
/// ```
pub fn cholesky_pivoted(
    matrix: &[f64],
    n: usize,
) -> std::result::Result<PivotedCholesky, CholeskyError> {
    let Elimination {
        mut factor,
        order,
        mut pivots,
        mut rank,
        ..
    } = eliminate(matrix, n, 0.0, 0.0)?;

    // The substitution rejects a diagonal below this fraction of the largest
    // one, so the factor ends at the first such step.
    let largest = (0..rank)
        .map(|step| factor[step * n + step])
        .fold(0.0_f64, f64::max);
    let threshold = SINGULAR_THRESHOLD * largest.max(f64::MIN_POSITIVE);
    if let Some(step) = (0..rank).find(|&step| {
        let root = factor[step * n + step];
        root.is_nan() || root < threshold
    }) {
        rank = step;
    }

    pivots.truncate(rank + 1);
    for row in rank..n {
        factor[row * n + rank..=row * n + row].fill(0.0);
    }
    Ok(PivotedCholesky {
        factor,
        order: order.into_vec(),
        pivots: pivots.into_vec(),
        rank,
    })
}

// The checked correlation path can continue factoring a residual block after
// it satisfies its admission tolerance. A smaller pivot tolerance retains more
// positive risk directions in its returned factor.
pub(super) fn factor_with_tolerances(
    matrix: &[f64],
    n: usize,
    pivot_tolerance: f64,
    admission_tolerance: f64,
) -> std::result::Result<CorrelationFactor, CholeskyError> {
    let Elimination {
        factor: l_piv,
        order: perm,
        rank: effective_rank,
        exchanged: did_pivot,
        ..
    } = eliminate(matrix, n, pivot_tolerance, admission_tolerance)?;

    if !did_pivot && effective_rank == n {
        return CorrelationFactor::from_parts(l_piv, n);
    }

    // Unpermute: place L_piv columns/rows back in original variable order.
    // perm[k] = original variable index placed at pivot position k.
    //
    // For the active pivots (k < effective_rank): L_orig[perm[i], perm[j]] = L_piv[i, j].
    // For the truncated rows (k >= effective_rank): only the j < effective_rank
    // sub-diagonal entries are non-trivial; the diagonal and entries beyond are zero.
    let mut l_orig = vec![0.0_f64; n * n];
    for i in 0..n {
        let orig_row = perm[i];
        for j in 0..i.min(effective_rank) {
            l_orig[orig_row * n + perm[j]] = l_piv[i * n + j];
        }
        // Diagonal entry only if within active rank.
        if i < effective_rank {
            l_orig[orig_row * n + perm[i]] = l_piv[i * n + i];
        }
    }

    // `from_parts` inspects the unpermuted factor. Equal-diagonal correlation
    // inputs preserve index order at step 0, whereas larger later pivots place
    // non-zero entries above the diagonal.
    CorrelationFactor::from_parts(l_orig, n)
}

/// What [`eliminate`] leaves, with rows and columns in elimination order.
struct Elimination {
    /// Lower-triangular factor, row-major `n × n`. Columns from `rank` on
    /// are not part of it: they hold whatever steps that were taken back
    /// wrote.
    factor: Vec<f64>,
    /// `order[k]` is the input index of the variable at position `k`.
    order: smallvec::SmallVec<[usize; 16]>,
    /// The largest remaining diagonal met at each step, the step the loop
    /// stopped at included, so `pivots[rank]` exists whenever `rank < n`.
    pivots: smallvec::SmallVec<[f64; 16]>,
    /// Number of leading columns the factor holds.
    rank: usize,
    /// Whether any step exchanged two variables.
    exchanged: bool,
}

// Cholesky elimination with complete diagonal pivoting: the one loop behind
// `cholesky_correlation`, which returns its factor in input order, and
// `cholesky_pivoted`, which returns it as it is left here.
fn eliminate(
    matrix: &[f64],
    n: usize,
    pivot_tolerance: f64,
    admission_tolerance: f64,
) -> std::result::Result<Elimination, CholeskyError> {
    // Reject non-finite inputs up front: NaN otherwise propagates through the
    // pivot selection (`total_cmp` orders NaN above all numbers) and would be
    // absorbed into an Ok(NaN factor).
    check_square_finite(matrix, n)?;
    if n == 0 {
        return Ok(Elimination {
            factor: vec![],
            order: smallvec::SmallVec::new(),
            pivots: smallvec::SmallVec::new(),
            rank: 0,
            exchanged: false,
        });
    }
    check_symmetric(matrix, n)?;

    // Maximum diagonal magnitude — used to set scale-relative tolerance.
    let max_diag = (0..n)
        .map(|i| matrix[i * n + i].abs())
        .fold(0.0_f64, f64::max);
    let pivot_cutoff = pivot_tolerance * max_diag;
    let admission_cutoff = admission_tolerance * max_diag;

    for row in 0..n {
        let diag = matrix[row * n + row];
        if diag < -admission_cutoff {
            return Err(CholeskyError::NotPositiveDefinite { diag, row });
        }
    }

    // Work copy of the matrix that we reduce in-place (Schur complement updates).
    let mut a: Vec<f64> = matrix.to_vec();

    // perm[k] holds the original variable index placed at pivot position k.
    let mut perm: smallvec::SmallVec<[usize; 16]> = (0..n).collect();

    // Lower-triangular factor in pivoted order (unpermuted before return).
    let mut l_piv = vec![0.0_f64; n * n];
    // For larger matrices, cache `L_piv[row, step]` contiguously for unit-stride Schur updates.
    let mut col_buf = if n > 16 { vec![0.0_f64; n] } else { Vec::new() };

    // The diagonal chosen at each step, the one the loop stops at included.
    let mut pivots: smallvec::SmallVec<[f64; 16]> = smallvec::SmallVec::with_capacity(n);

    let mut effective_rank = 0usize;
    let mut admissible_rank = None;
    let mut did_pivot = false;

    for step in 0..n {
        // Complete diagonal pivoting: find largest remaining diagonal, breaking
        // equal-pivot ties toward the smallest original index so identity/equicorrelation
        // inputs preserve index order `[0..n]`.
        let pivot_idx = (step..n)
            .max_by(|&ai, &bi| {
                a[ai * n + ai]
                    .total_cmp(&a[bi * n + bi])
                    .then_with(|| perm[bi].cmp(&perm[ai]))
            })
            .unwrap_or(step);

        let pivot_val = a[pivot_idx * n + pivot_idx];
        pivots.push(pivot_val);

        let cutoff = if admissible_rank.is_some() {
            pivot_cutoff
        } else {
            admission_cutoff
        };
        // The Cholesky backward-error scale for entry (i,j) after the Schur
        // updates is O(step * eps) * sqrt(Aii) * sqrt(Ajj) by Cauchy-Schwarz.
        // Before any elimination the residual is exact.
        let roundoff = 2.0 * step as f64 * f64::EPSILON;
        let original = perm[pivot_idx];
        if pivot_val <= cutoff.max(roundoff * matrix[original * n + original].abs()) {
            match check_residual_block(matrix, &a, &perm, step, cutoff, roundoff) {
                Ok(()) if pivot_val <= pivot_cutoff => break,
                Ok(()) => admissible_rank = Some(step),
                Err(error) if pivot_val <= cutoff => {
                    // A tiny positive pivot can amplify rounding. Restore only
                    // a prefix whose entire residual already met the bound.
                    if let Some(rank) = admissible_rank {
                        effective_rank = rank;
                        break;
                    }
                    return Err(error);
                }
                Err(_) => {} // Positive pivot and a material residual: continue.
            }
        }

        effective_rank += 1;

        // Symmetric row/column swap on the active lower-triangular block `[step..n, step..n]`
        // (all downstream reads — pivot selection, residual check, L column, Schur update —
        // access only the active lower triangle).
        if pivot_idx != step {
            did_pivot = true;
            perm.swap(step, pivot_idx);
            a.swap(step * n + step, pivot_idx * n + pivot_idx);
            for k in (step + 1)..pivot_idx {
                a.swap(k * n + step, pivot_idx * n + k);
            }
            for row in (pivot_idx + 1)..n {
                a.swap(row * n + step, row * n + pivot_idx);
            }
            if step > 0 {
                let (head, tail) = l_piv.split_at_mut(pivot_idx * n);
                head[step * n..step * n + step].swap_with_slice(&mut tail[..step]);
            }
        }

        // Diagonal entry of L.
        let l_kk = pivot_val.sqrt();
        l_piv[step * n + step] = l_kk;

        if n > 16 {
            // Sub-diagonal column of L (stored both in `l_piv` and contiguously in `col_buf`).
            for row in (step + 1)..n {
                let val = a[row * n + step] / l_kk;
                l_piv[row * n + step] = val;
                col_buf[row] = val;
            }

            // Schur complement update (lower-triangle rank-1 downdate with contiguous row slices).
            let col_slice = &col_buf[..n];
            for row in (step + 1)..n {
                let l_row_step = col_slice[row];
                let row_off = row * n;
                let a_row = &mut a[row_off + step + 1..=row_off + row];
                let l_cols = &col_slice[step + 1..=row];
                for (dst, &l_col_step) in a_row.iter_mut().zip(l_cols) {
                    *dst -= l_row_step * l_col_step;
                }
            }
        } else {
            for row in (step + 1)..n {
                l_piv[row * n + step] = a[row * n + step] / l_kk;
            }
            for row in (step + 1)..n {
                let l_row_step = l_piv[row * n + step];
                for col in (step + 1)..=row {
                    a[row * n + col] -= l_row_step * l_piv[col * n + step];
                }
            }
        }
    }

    Ok(Elimination {
        factor: l_piv,
        order: perm,
        pivots,
        rank: effective_rank,
        exchanged: did_pivot,
    })
}

// A nonpositive largest diagonal cannot establish PSD on its own: a coupled
// zero-diagonal block has a negative direction.
fn check_residual_block(
    input: &[f64],
    residual: &[f64],
    perm: &[usize],
    step: usize,
    cutoff: f64,
    roundoff: f64,
) -> std::result::Result<(), CholeskyError> {
    let n = perm.len();
    let input_variance = |k: usize| input[perm[k] * n + perm[k]].abs();
    for row in step..n {
        let diagonal = residual[row * n + row];
        let row_variance = input_variance(row);
        if !diagonal.is_finite() || diagonal.abs() > cutoff.max(roundoff * row_variance) {
            return Err(CholeskyError::NotPositiveDefinite {
                diag: diagonal,
                row: perm[row],
            });
        }
        let row_sd = row_variance.sqrt();
        for col in step..row {
            let coupling = residual[row * n + col];
            let scale = row_sd * input_variance(col).sqrt();
            if !coupling.is_finite() || coupling.abs() > cutoff.max(roundoff * scale) {
                // Rayleigh quotient for the signed two-variable direction
                // opposing the residual coupling.
                let negative_direction =
                    0.5 * diagonal + 0.5 * residual[col * n + col] - coupling.abs();
                return Err(CholeskyError::NotPositiveDefinite {
                    diag: negative_direction,
                    row: perm[row],
                });
            }
        }
    }
    Ok(())
}

// ─── Symmetric eigendecomposition (shared helper) ──────────────────────────────
