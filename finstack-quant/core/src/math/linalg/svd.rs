//! Bounded thin SVD, numerical rank and condition-number estimation.

use crate::math::elementary::hypot;
use crate::math::stats::{frexp, ldexp};
use crate::math::summation::neumaier_sum;
use crate::{Error, InputError, Result};
use nalgebra::DMatrix;
use nalgebra::linalg::givens::GivensRotation;
use serde::{Deserialize, Serialize};

/// Conservative workspace element limit covering 64-bit native and 32-bit WASM targets.
const MAX_SVD_ELEMENTS: usize = 16_000_000;

/// Norm below which a column counts as zero beside entries near one. Its square is still
/// a normal binary64 number.
const NEGLIGIBLE_NORM: f64 = 1e-140;

/// Rank threshold rule evaluated against the SVD singular spectrum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RankCutoff {
    /// `factor * f64::EPSILON * max(nrows, ncols) * sigma_max`.
    MaxDimEps {
        /// Multiplier on machine epsilon (typically `1.0` or `8.0`).
        factor: f64,
    },
    /// `factor * f64::EPSILON * nrows * max(sigma_max, floor)`.
    RowsEps {
        /// Multiplier on machine epsilon (typically `8.0`).
        factor: f64,
        /// Optional minimum scale floor applied to `sigma_max` (typically `0.0` or `1.0`).
        floor: f64,
    },
    /// Direct relative threshold `tau * sigma_max` with `0.0 < tau < 1.0`.
    Relative(f64),
}

impl RankCutoff {
    /// Compute the scalar cutoff from matrix dimensions and `sigma_max`.
    ///
    /// # Arguments
    ///
    /// * `nrows` - Number of matrix rows.
    /// * `ncols` - Number of matrix columns.
    /// * `sigma_max` - Largest singular value (in the decomposition's scaled coordinates).
    #[must_use]
    pub fn threshold(self, nrows: usize, ncols: usize, sigma_max: f64) -> f64 {
        match self {
            Self::MaxDimEps { factor } => {
                factor * f64::EPSILON * nrows.max(ncols) as f64 * sigma_max
            }
            Self::RowsEps { factor, floor } => {
                factor * f64::EPSILON * nrows as f64 * sigma_max.max(floor)
            }
            Self::Relative(tau) => tau * sigma_max,
        }
    }
}

/// Options controlling bounded thin SVD computation and scaling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SvdOptions {
    /// Whether to compute and retain left singular vectors `U`.
    pub compute_u: bool,
    /// Whether to compute and retain transposed right singular vectors `Vᵀ`.
    pub compute_v_t: bool,
    /// Convergence tolerance passed to nalgebra's bounded SVD.
    pub eps: f64,
    /// Maximum number of SVD iterations, and of the orthogonalization sweeps that follow
    /// them, before failing with [`Error::Internal`].
    pub max_iters: usize,
    /// Whether to scale the input matrix by a common power of two before factorizing.
    pub common_scale: bool,
}

impl SvdOptions {
    /// Default full thin SVD (`U` and `Vᵀ`) using `f64::EPSILON` and 1,000 iterations.
    #[must_use]
    pub const fn thin() -> Self {
        Self {
            compute_u: true,
            compute_v_t: true,
            eps: f64::EPSILON,
            max_iters: 1000,
            common_scale: false,
        }
    }

    /// Analytics-profile thin SVD using `5 * f64::EPSILON` convergence and 1,000 iterations.
    #[must_use]
    pub const fn thin_analytics() -> Self {
        Self {
            compute_u: true,
            compute_v_t: true,
            eps: 5.0 * f64::EPSILON,
            max_iters: 1000,
            common_scale: false,
        }
    }

    /// Singular-values-only configuration omitting both `U` and `Vᵀ`.
    ///
    /// # Arguments
    ///
    /// * `eps` - Convergence tolerance passed to the SVD solver.
    /// * `common_scale` - Scale the matrix by its max-magnitude binary exponent first.
    #[must_use]
    pub const fn singular_values_only(eps: f64, common_scale: bool) -> Self {
        Self {
            compute_u: false,
            compute_v_t: false,
            eps,
            max_iters: 1000,
            common_scale,
        }
    }
}

/// Typed conditioning outcome from a direct SVD of a matrix `A`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SvdConditioning {
    /// Matrix has full column rank under the declared relative singular-value cutoff.
    FullRank {
        /// Ratio `sigma_max / sigma_min` in `[1, ∞)`.
        condition_number: f64,
        /// Numerical rank (equal to the column count).
        rank: usize,
        /// Largest singular value in original matrix units.
        sigma_max: f64,
        /// Smallest singular value in original matrix units.
        sigma_min: f64,
    },
    /// Matrix has fewer rows than columns (`nrows < ncols`).
    Underdetermined {
        /// Row count.
        nrows: usize,
        /// Column count.
        ncols: usize,
    },
    /// Every entry in the matrix is zero (`sigma_max == 0.0`).
    ZeroMatrix,
    /// Matrix has numerical rank strictly less than its column count.
    RankDeficient {
        /// Resolved numerical rank under the cutoff.
        rank: usize,
        /// Expected full column rank (`ncols`).
        expected_rank: usize,
    },
}

fn not_converged() -> Error {
    Error::Internal("bounded SVD did not converge".to_string())
}

/// Rotate the columns of `image`, and those of `right` with them, until every pair in
/// `image` is orthogonal (one-sided Jacobi).
fn orthogonalize_columns(
    image: &mut DMatrix<f64>,
    right: &mut DMatrix<f64>,
    max_sweeps: usize,
) -> Result<()> {
    let tolerance = f64::EPSILON * (image.nrows() as f64).sqrt();
    for _ in 0..max_sweeps {
        let mut settled = true;
        for i in 0..image.ncols() {
            for j in i + 1..image.ncols() {
                let (a, b) = (image.column(i), image.column(j));
                let (norm_a, norm_b, overlap) = (a.norm(), b.norm(), a.dot(&b));
                let scale = norm_a.max(NEGLIGIBLE_NORM) * norm_b.max(NEGLIGIBLE_NORM);
                if overlap.abs() <= tolerance * scale {
                    continue;
                }
                settled = false;
                let zeta = (norm_b - norm_a) * (norm_b + norm_a) / (2.0 * overlap);
                let tan = zeta.signum() / (zeta.abs() + hypot(zeta, 1.0));
                let cos = 1.0 / hypot(tan, 1.0);
                let rotation = GivensRotation::new_unchecked(cos, -cos * tan);
                for matrix in [&mut *image, &mut *right] {
                    rotation
                        .rotate_rows(&mut matrix.fixed_columns_with_step_mut::<2>(i, j - i - 1));
                }
            }
        }
        if settled {
            return Ok(());
        }
    }
    Err(not_converged())
}

/// Thin factors of a matrix `left diag(singular_values) rightᵀ`, with the singular values
/// in nonincreasing order.
struct TallFactors {
    left: Option<DMatrix<f64>>,
    singular_values: Vec<f64>,
    right: DMatrix<f64>,
}

/// Factorize a matrix with `nrows >= ncols` and entries near one. The left factor is
/// computed only when `with_left` is set.
///
/// nalgebra 0.35 rotates its last 2×2 blocks inaccurately: `U diag(s) Vᵀ` can miss the
/// matrix by 1e-8 when the columns are well conditioned, and by the size of the matrix
/// when they are rank deficient (nalgebra issues 1612 and 1650). Its `V` is orthogonal
/// all the same, so rotating the columns of `A V` completes the diagonalization.
fn tall_factors(
    matrix: &DMatrix<f64>,
    with_left: bool,
    options: SvdOptions,
) -> Result<TallFactors> {
    let mut right = matrix
        .clone()
        .try_svd(false, true, options.eps, options.max_iters)
        .and_then(|svd| svd.v_t)
        .ok_or_else(not_converged)?
        .transpose();
    let mut image = matrix * &right;
    orthogonalize_columns(&mut image, &mut right, options.max_iters)?;
    let norms: Vec<f64> = image.column_iter().map(|column| column.norm()).collect();
    let mut order: Vec<usize> = (0..norms.len()).collect();
    order.sort_by(|&i, &j| norms[j].total_cmp(&norms[i]));
    let singular_values: Vec<f64> = order.iter().map(|&i| norms[i]).collect();
    // The rotated `image` is `U diag(s)`.
    let left = with_left.then(|| {
        let mut left = image.select_columns(&order);
        if singular_values.iter().any(|&s| s < NEGLIGIBLE_NORM) {
            // A zero column has no direction of its own. QR completes the basis.
            return left.qr().q();
        }
        for (mut column, &s) in left.column_iter_mut().zip(&singular_values) {
            column /= s;
        }
        left
    });
    Ok(TallFactors {
        left,
        singular_values,
        right: right.select_columns(&order),
    })
}

/// Bounded thin singular value decomposition of a finite rectangular matrix.
#[derive(Clone, Debug)]
pub struct BoundedSvd {
    nrows: usize,
    ncols: usize,
    exponent: i32,
    singular_values: Vec<f64>,
    u: Option<DMatrix<f64>>,
    v_t: Option<DMatrix<f64>>,
}

impl BoundedSvd {
    /// Check the matrix size before allocating a dense SVD input.
    ///
    /// # Arguments
    ///
    /// * `nrows` - Number of active observations after filtering.
    /// * `ncols` - Number of columns passed to the decomposition, including
    ///   any explicit intercept or categorical effects.
    ///
    /// # Errors
    ///
    /// Rejects zero dimensions, product overflow and requests above the
    /// portable SVD workspace limit. Returns the validated element count.
    pub fn checked_elements(nrows: usize, ncols: usize) -> Result<usize> {
        if nrows == 0 || ncols == 0 {
            return Err(InputError::DimensionMismatch.into());
        }
        let Some(total_elems) = nrows.checked_mul(ncols) else {
            return Err(Error::Validation(
                "matrix dimensions overflow element count".into(),
            ));
        };
        if total_elems > MAX_SVD_ELEMENTS {
            return Err(Error::Validation(format!(
                "matrix element count {total_elems} exceeds workspace bound {MAX_SVD_ELEMENTS}"
            )));
        }
        Ok(total_elems)
    }

    /// Factorize `matrix` using bounded SVD iterations and explicit finiteness checks.
    ///
    /// # Arguments
    ///
    /// * `matrix` - Rectangular matrix of finite entries.
    /// * `options` - Factor retention, tolerance, iteration budget, and scaling policy.
    ///
    /// # Errors
    ///
    /// - Returns [`Error::Validation`] or [`Error::Input`] if `matrix` has zero size,
    ///   exceeds workspace element bounds, or contains nonfinite entries.
    /// - Returns [`Error::Internal`] if the bounded SVD fails to converge, produces
    ///   nonfinite/negative singular values, or produces nonfinite singular vectors.
    pub fn compute(mut matrix: DMatrix<f64>, options: SvdOptions) -> Result<Self> {
        let (nrows, ncols) = matrix.shape();
        Self::checked_elements(nrows, ncols)?;
        for &v in matrix.as_slice() {
            if !v.is_finite() {
                return Err(InputError::NonFiniteValue {
                    kind: crate::NonFiniteKind::classify(v),
                }
                .into());
            }
        }
        if !options.eps.is_finite() || options.eps < 0.0 || options.max_iters == 0 {
            return Err(Error::Validation(
                "SVD options require finite nonnegative eps and positive max_iters".into(),
            ));
        }

        // Work near unit scale so that products of columns stay in range.
        let max_abs = matrix.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        let scale_exponent = if max_abs > 0.0 { frexp(max_abs).1 } else { 0 };
        matrix.apply(|v| *v = ldexp(*v, -scale_exponent));

        let (u, mut singular_values, v_t) = if options.compute_u || options.compute_v_t {
            if nrows < ncols {
                let factors = tall_factors(&matrix.transpose(), options.compute_v_t, options)?;
                let v_t = factors.left.map(|left| left.transpose());
                (Some(factors.right), factors.singular_values, v_t)
            } else {
                let factors = tall_factors(&matrix, options.compute_u, options)?;
                let v_t = factors.right.transpose();
                (factors.left, factors.singular_values, Some(v_t))
            }
        } else {
            let svd = matrix
                .try_svd(false, false, options.eps, options.max_iters)
                .ok_or_else(not_converged)?;
            (None, svd.singular_values.as_slice().to_vec(), None)
        };
        let exponent = if options.common_scale {
            scale_exponent
        } else {
            for s in &mut singular_values {
                *s = ldexp(*s, scale_exponent);
            }
            0
        };

        if singular_values.iter().any(|s| !s.is_finite() || *s < 0.0) {
            return Err(Error::Internal(
                "bounded SVD produced nonfinite or negative singular value".to_string(),
            ));
        }
        let finite = |factor: &Option<DMatrix<f64>>| factor.iter().flatten().all(|v| v.is_finite());
        if !finite(&u) || !finite(&v_t) {
            return Err(Error::Internal(
                "bounded SVD produced nonfinite singular vectors".into(),
            ));
        }

        Ok(Self {
            nrows,
            ncols,
            exponent,
            singular_values,
            u: u.filter(|_| options.compute_u),
            v_t: v_t.filter(|_| options.compute_v_t),
        })
    }

    /// Number of rows in the decomposed matrix.
    #[must_use]
    pub const fn nrows(&self) -> usize {
        self.nrows
    }

    /// Number of columns in the decomposed matrix.
    #[must_use]
    pub const fn ncols(&self) -> usize {
        self.ncols
    }

    /// Common binary exponent factored out when [`SvdOptions::common_scale`] was enabled.
    #[must_use]
    pub const fn exponent(&self) -> i32 {
        self.exponent
    }

    /// Singular values in nonincreasing order (in the decomposition's scaled coordinates).
    #[must_use]
    pub fn singular_values(&self) -> &[f64] {
        &self.singular_values
    }

    /// Left singular vectors `U`, if requested via [`SvdOptions::compute_u`].
    #[must_use]
    pub fn u(&self) -> Option<&DMatrix<f64>> {
        self.u.as_ref()
    }

    /// Transposed right singular vectors `Vᵀ`, if requested via [`SvdOptions::compute_v_t`].
    #[must_use]
    pub fn v_t(&self) -> Option<&DMatrix<f64>> {
        self.v_t.as_ref()
    }

    /// Evaluate the numerical rank cutoff under `policy`.
    ///
    /// # Arguments
    ///
    /// * `policy` - Relative singular-value threshold rule.
    #[must_use]
    pub fn cutoff(&self, policy: RankCutoff) -> f64 {
        let sigma_max = self.singular_values.iter().copied().fold(0.0_f64, f64::max);
        policy.threshold(self.nrows, self.ncols, sigma_max)
    }

    /// Count singular values strictly exceeding `self.cutoff(policy)`.
    ///
    /// When `sigma_max == 0.0`, returns `0`.
    ///
    /// # Arguments
    ///
    /// * `policy` - Relative singular-value threshold rule.
    #[must_use]
    pub fn rank(&self, policy: RankCutoff) -> usize {
        let sigma_max = self.singular_values.iter().copied().fold(0.0_f64, f64::max);
        if sigma_max <= 0.0 {
            return 0;
        }
        let cutoff = policy.threshold(self.nrows, self.ncols, sigma_max);
        self.singular_values.iter().filter(|&&s| s > cutoff).count()
    }

    /// Verify that the decomposed matrix has full column rank (`rank == ncols`) and return the cutoff.
    ///
    /// # Arguments
    ///
    /// * `policy` - Relative singular-value threshold rule.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `nrows < ncols` or `self.rank(policy) < self.ncols`.
    pub fn check_full_column_rank(&self, policy: RankCutoff) -> Result<f64> {
        if self.nrows < self.ncols {
            return Err(Error::Validation(format!(
                "design matrix has fewer rows ({}) than columns ({})",
                self.nrows, self.ncols
            )));
        }
        let cutoff = self.cutoff(policy);
        let rank = self.rank(policy);
        if rank < self.ncols {
            return Err(Error::Validation(format!(
                "design matrix is rank deficient (rank {rank} < {})",
                self.ncols
            )));
        }
        Ok(cutoff)
    }

    fn solve_unshifted(&self, rhs: &DMatrix<f64>, cutoff: f64) -> Result<(Vec<i32>, DMatrix<f64>)> {
        if rhs.nrows() != self.nrows {
            return Err(InputError::DimensionMismatch.into());
        }
        if !cutoff.is_finite() || cutoff < 0.0 {
            return Err(Error::Validation(
                "SVD solve cutoff must be finite and nonnegative".into(),
            ));
        }
        for &v in rhs.as_slice() {
            if !v.is_finite() {
                return Err(InputError::NonFiniteValue {
                    kind: crate::NonFiniteKind::classify(v),
                }
                .into());
            }
        }
        let u = self.u.as_ref().ok_or_else(|| {
            Error::Internal("bounded SVD solve requires left singular vectors U".to_string())
        })?;
        let v_t = self.v_t.as_ref().ok_or_else(|| {
            Error::Internal("bounded SVD solve requires right singular vectors Vᵀ".to_string())
        })?;

        let k = self.singular_values.len();
        let mut exponents = Vec::with_capacity(rhs.ncols());
        let mut unshifted = DMatrix::zeros(self.ncols, rhs.ncols());
        let mut coords = vec![0.0_f64; k];
        let mut inv_sigma = vec![0.0_f64; k];

        for col_idx in 0..rhs.ncols() {
            let col = rhs.column(col_idx);
            let max_abs = col.amax();
            let b_exp = if max_abs > 0.0 { frexp(max_abs).1 } else { 0 };
            exponents.push(b_exp);
            if max_abs == 0.0 {
                continue;
            }
            for i in 0..k {
                let c = neumaier_sum((0..self.nrows).map(|r| u[(r, i)] * ldexp(col[r], -b_exp)))?;
                coords[i] = c;
                inv_sigma[i] = if self.singular_values[i] > cutoff {
                    let ratio = c / self.singular_values[i];
                    if !ratio.is_finite() {
                        return Err(Error::Internal(
                            "SVD solve coefficient overflows scaled range".into(),
                        ));
                    }
                    ratio
                } else {
                    0.0
                };
            }
            for row_idx in 0..self.ncols {
                unshifted[(row_idx, col_idx)] =
                    neumaier_sum((0..k).map(|i| v_t[(i, row_idx)] * inv_sigma[i]))?;
            }
        }
        Ok((exponents, unshifted))
    }

    /// Solve `A X ≈ rhs` in the minimum-norm least-squares sense across multiple right-hand sides.
    ///
    /// Scales each column of `rhs` independently by its power-of-two magnitude before
    /// projecting onto `U` and restores original units on final output.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Rectangular right-hand-side matrix with `self.nrows()` rows.
    /// * `cutoff` - Nonnegative singular-value threshold; components with `σ_i <= cutoff` are suppressed.
    ///
    /// # Errors
    ///
    /// - Returns [`Error::Validation`] or [`Error::Input`] if dimensions mismatch, `cutoff` is
    ///   invalid, or `rhs` contains nonfinite entries.
    /// - Returns [`Error::Internal`] if `U` or `Vᵀ` were not retained or if solutions overflow binary64.
    pub fn solve(&self, rhs: &DMatrix<f64>, cutoff: f64) -> Result<DMatrix<f64>> {
        let (exponents, mut solution) = self.solve_unshifted(rhs, cutoff)?;
        for (col_idx, b_exp) in exponents.into_iter().enumerate() {
            let shift = b_exp.saturating_sub(self.exponent);
            for row_idx in 0..self.ncols {
                let raw = solution[(row_idx, col_idx)];
                let val = if raw == 0.0 { 0.0 } else { ldexp(raw, shift) };
                if !val.is_finite() {
                    return Err(Error::Internal(
                        "least-squares solution exceeds finite binary64 range".into(),
                    ));
                }
                solution[(row_idx, col_idx)] = val;
            }
        }
        Ok(solution)
    }
}

/// Full-rank column-L2-normalized design matrix factorized once for multi-response solves.
///
/// Scales each predictor column by its binary exponent and Euclidean norm before bounded
/// thin SVD, keeping predictor and response scales separated until final coefficients
/// are materialized.
#[derive(Clone, Debug)]
pub struct ColumnScaledDesign {
    svd: BoundedSvd,
    col_scales: Vec<(i32, f64)>,
}

impl ColumnScaledDesign {
    /// Normalize each column of `x`, compute bounded thin SVD, and verify full column rank.
    ///
    /// # Arguments
    ///
    /// * `x` - Rectangular predictor matrix (`nrows >= ncols >= 1`) with finite entries.
    /// * `options` - SVD options; must retain both `compute_u` and `compute_v_t`.
    /// * `policy` - Singular-value rank cutoff rule enforced across all columns.
    ///
    /// # Errors
    ///
    /// - Returns [`Error::Validation`] or [`Error::Input`] if `x` is empty, underdetermined,
    ///   nonfinite, rank-deficient, or contains a zero column, or if SVD options omit factors.
    /// - Returns [`Error::Internal`] if the bounded SVD fails to converge.
    pub fn new(mut x: DMatrix<f64>, options: SvdOptions, policy: RankCutoff) -> Result<Self> {
        let (rows, cols) = x.shape();
        if !options.compute_u || !options.compute_v_t {
            return Err(Error::Validation(
                "ColumnScaledDesign requires both U and Vᵀ singular vectors".into(),
            ));
        }
        if cols == 0 || rows < cols {
            return Err(Error::Validation(
                "ColumnScaledDesign requires a nonempty design with rows >= cols".into(),
            ));
        }
        for &v in x.as_slice() {
            if !v.is_finite() {
                return Err(InputError::NonFiniteValue {
                    kind: crate::NonFiniteKind::classify(v),
                }
                .into());
            }
        }
        let mut col_scales = Vec::with_capacity(cols);
        for mut col in x.column_iter_mut() {
            let max = col.amax();
            if max == 0.0 {
                return Err(Error::Validation(
                    "ColumnScaledDesign matrix is rank deficient".into(),
                ));
            }
            let (_, exponent) = frexp(max);
            col.apply(|v| *v = ldexp(*v, -exponent));
            let norm = neumaier_sum(col.iter().map(|&v| v * v))?.sqrt();
            if !norm.is_finite() || norm <= 0.0 {
                return Err(Error::Validation(
                    "ColumnScaledDesign column norm is not positive".into(),
                ));
            }
            col /= norm;
            col_scales.push((exponent, norm));
        }
        let svd = BoundedSvd::compute(x, options)?;
        svd.check_full_column_rank(policy)?;
        Ok(Self { svd, col_scales })
    }

    /// Number of observation rows in the prepared design.
    #[must_use]
    pub const fn nrows(&self) -> usize {
        self.svd.nrows()
    }

    /// Number of predictor columns in the prepared design.
    #[must_use]
    pub const fn ncols(&self) -> usize {
        self.svd.ncols()
    }

    /// Singular values of the column-normalized design in descending order.
    #[must_use]
    pub fn singular_values(&self) -> &[f64] {
        self.svd.singular_values()
    }

    /// Solve least squares against multiple right-hand-side columns in `rhs`.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Right-hand-side matrix with [`nrows`](Self::nrows) rows and one column per target.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] or [`Error::Input`] on row mismatch or nonfinite `rhs`,
    /// and [`Error::Internal`] if reconstructed coefficients overflow binary64.
    pub fn solve(&self, rhs: &DMatrix<f64>) -> Result<DMatrix<f64>> {
        let (exponents, mut beta) = self.svd.solve_unshifted(rhs, 0.0)?;
        for (col_idx, y_exp) in exponents.into_iter().enumerate() {
            for (row_idx, &(x_exp, norm)) in self.col_scales.iter().enumerate() {
                let raw = beta[(row_idx, col_idx)] / norm;
                let restored = if raw == 0.0 {
                    0.0
                } else {
                    ldexp(
                        raw,
                        y_exp
                            .saturating_sub(self.svd.exponent())
                            .saturating_sub(x_exp),
                    )
                };
                if !restored.is_finite() {
                    return Err(Error::Internal(
                        "least-squares coefficient exceeds finite binary64 range".into(),
                    ));
                }
                beta[(row_idx, col_idx)] = restored;
            }
        }
        Ok(beta)
    }
}

/// Solve a whitened moment system `J β ≈ M` via bounded thin SVD without rescaling columns of `J`.
///
/// Used by GMM and dynamic-panel estimators where automatic column scaling must not
/// manufacture identification on numerically zero weighted moments.
///
/// # Arguments
///
/// * `jacobian` - Whitened moment Jacobian `J` (`q × p`).
/// * `map` - Whitening map `M` (`q × r`) matching `jacobian.nrows()`.
/// * `eps_factor` - Multiplier applied to machine epsilon in `eps_factor * ε * scale_rows * max(σ₁, sigma_floor)`.
/// * `scale_rows` - Observation or moment count entering the rank cutoff.
/// * `sigma_floor` - Minimum scale floor on `σ₁` (e.g., `||M||_max`).
///
/// # Errors
///
/// - Returns [`Error::Validation`] or [`Error::Input`] on incompatible shapes, nonfinite inputs,
///   empty spectrum, or singular-value rank deficiency.
/// - Returns [`Error::Internal`] if the SVD fails to converge or the solution overflows binary64.
pub fn whitened_derivative_solve(
    jacobian: DMatrix<f64>,
    map: &DMatrix<f64>,
    eps_factor: f64,
    scale_rows: usize,
    sigma_floor: f64,
) -> Result<DMatrix<f64>> {
    if !eps_factor.is_finite() || eps_factor <= 0.0 || !sigma_floor.is_finite() || sigma_floor < 0.0
    {
        return Err(Error::Validation(
            "whitened derivative solve requires positive finite eps_factor and nonnegative sigma_floor"
                .into(),
        ));
    }
    if jacobian.nrows() != map.nrows() {
        return Err(InputError::DimensionMismatch.into());
    }
    let svd = BoundedSvd::compute(jacobian, SvdOptions::thin())?;
    let sigma_max = svd.singular_values().first().copied().unwrap_or(0.0);
    let cutoff = RankCutoff::RowsEps {
        factor: eps_factor,
        floor: sigma_floor,
    }
    .threshold(scale_rows, svd.ncols(), sigma_max);
    if svd.singular_values().is_empty()
        || svd
            .singular_values()
            .iter()
            .any(|&s| !s.is_finite() || s <= cutoff)
    {
        return Err(Error::Validation(
            "whitened moment Jacobian is rank deficient".into(),
        ));
    }
    svd.solve(map, cutoff)
}

/// Estimate numerical rank and Euclidean condition number `σ_max / σ_min` via direct SVD.
///
/// Uses common binary scaling and singular-values-only decomposition so ill-conditioned
/// weighted Jacobians are not squared via normal equations (`AᵀA`).
///
/// # Arguments
///
/// * `matrix` - Rectangular matrix `A` with finite entries.
/// * `relative_cutoff` - Relative threshold `τ` in `(0, 1)`; singular values with
///   `σ_i / σ_max > τ` count toward the numerical rank.
///
/// # Errors
///
/// - Returns [`Error::Validation`] or [`Error::Input`] if `relative_cutoff` is not
///   in `(0, 1)`, matrix dimensions are empty, or entries are nonfinite.
/// - Returns [`Error::Internal`] if the bounded SVD fails or the full-rank condition
///   number cannot be represented as a finite binary64 value.
pub fn condition_svd(matrix: DMatrix<f64>, relative_cutoff: f64) -> Result<SvdConditioning> {
    if !relative_cutoff.is_finite() || relative_cutoff <= 0.0 || relative_cutoff >= 1.0 {
        return Err(Error::Validation(
            "relative singular-value cutoff must lie strictly inside (0, 1)".into(),
        ));
    }
    let (nrows, ncols) = matrix.shape();
    if nrows == 0 || ncols == 0 {
        return Err(InputError::DimensionMismatch.into());
    }
    for &v in matrix.as_slice() {
        if !v.is_finite() {
            return Err(InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(v),
            }
            .into());
        }
    }
    if nrows < ncols {
        return Ok(SvdConditioning::Underdetermined { nrows, ncols });
    }
    let svd = BoundedSvd::compute(matrix, SvdOptions::singular_values_only(f64::EPSILON, true))?;
    let sigma_max_scaled = svd.singular_values().first().copied().unwrap_or(0.0);
    if sigma_max_scaled <= 0.0 {
        return Ok(SvdConditioning::ZeroMatrix);
    }
    let rank = svd.rank(RankCutoff::Relative(relative_cutoff));
    if rank < ncols {
        return Ok(SvdConditioning::RankDeficient {
            rank,
            expected_rank: ncols,
        });
    }
    let sigma_min_scaled = svd.singular_values()[ncols - 1];
    let condition_number = sigma_max_scaled / sigma_min_scaled;
    let sigma_max = ldexp(sigma_max_scaled, svd.exponent());
    let sigma_min = ldexp(sigma_min_scaled, svd.exponent());
    if !condition_number.is_finite() {
        return Err(Error::Internal(
            "condition number overflows finite binary64 precision".to_string(),
        ));
    }
    Ok(SvdConditioning::FullRank {
        condition_number,
        rank,
        sigma_max,
        sigma_min,
    })
}

/// Estimate numerical rank and Euclidean condition number `σ_max / σ_min` of `diag(row_scales) * rows`.
///
/// Filters to strictly positive `row_scales` and extracts common binary exponents from every
/// product `row_scales[i] * rows[i][j]` using exact exponent addition (`frexp` / `ldexp`) so
/// extreme or opposing row/matrix scales never overflow or underflow before entering [`condition_svd`].
///
/// # Arguments
///
/// * `rows` - Row-major finite rectangular matrix entries (`rows[i][j]`).
/// * `row_scales` - Non-negative finite row scaling factors aligned with `rows` (for example
///   `sqrt(weight)`). Zero-scale rows are excluded from active conditioning.
/// * `relative_cutoff` - Relative threshold `τ` in `(0, 1)` forwarded to [`condition_svd`].
///
/// # Errors
///
/// - Returns [`Error::Validation`] or [`Error::Input`] if `rows.len() != row_scales.len()`,
///   matrix dimensions are empty or ragged, `relative_cutoff` lies outside `(0, 1)`, any
///   `row_scale` is negative/non-finite, or any entry in a positive-scale row is non-finite.
/// - Returns [`Error::Internal`] if the bounded SVD fails or the full-rank condition number
///   overflows finite binary64 precision.
pub fn condition_weighted_matrix(
    rows: &[Vec<f64>],
    row_scales: &[f64],
    relative_cutoff: f64,
) -> Result<SvdConditioning> {
    if !relative_cutoff.is_finite() || relative_cutoff <= 0.0 || relative_cutoff >= 1.0 {
        return Err(Error::Validation(
            "relative singular-value cutoff must lie strictly inside (0, 1)".into(),
        ));
    }
    if rows.len() != row_scales.len() || rows.is_empty() {
        return Err(InputError::DimensionMismatch.into());
    }
    let ncols = rows[0].len();
    if ncols == 0 || rows.iter().any(|row| row.len() != ncols) {
        return Err(InputError::DimensionMismatch.into());
    }
    for &w in row_scales {
        if !w.is_finite() || w < 0.0 {
            return Err(Error::Validation(
                "row scales for weighted SVD conditioning must be finite and non-negative".into(),
            ));
        }
    }

    let mut active_indices = Vec::new();
    for (i, &w) in row_scales.iter().enumerate() {
        if w > 0.0 {
            for &v in &rows[i] {
                if !v.is_finite() {
                    return Err(InputError::NonFiniteValue {
                        kind: crate::NonFiniteKind::classify(v),
                    }
                    .into());
                }
            }
            active_indices.push(i);
        }
    }

    let active_nrows = active_indices.len();
    if active_nrows < ncols {
        return Ok(SvdConditioning::Underdetermined {
            nrows: active_nrows,
            ncols,
        });
    }

    let total_elems = BoundedSvd::checked_elements(active_nrows, ncols)?;

    let mut max_exp: Option<i64> = None;
    let mut factored = vec![(0.0_f64, 0_i64); total_elems];
    for (col_idx, &row_idx) in active_indices.iter().enumerate() {
        let (wm, we) = frexp(row_scales[row_idx]);
        let row = &rows[row_idx];
        for (j, &val) in row.iter().enumerate() {
            if val == 0.0 {
                continue;
            }
            let (vm, ve) = frexp(val);
            let mut prod_m = wm * vm;
            let mut prod_e = i64::from(we) + i64::from(ve);
            let (nm, ne) = frexp(prod_m);
            prod_m = nm;
            prod_e += i64::from(ne);
            factored[j * active_nrows + col_idx] = (prod_m, prod_e);
            max_exp = Some(match max_exp {
                Some(prev) => prev.max(prod_e),
                None => prod_e,
            });
        }
    }

    let Some(ref_exp) = max_exp else {
        return Ok(SvdConditioning::ZeroMatrix);
    };

    let mut scaled_data = vec![0.0_f64; total_elems];
    for (idx, &(m, exp)) in factored.iter().enumerate() {
        if m == 0.0 {
            continue;
        }
        let shift = exp - ref_exp;
        if shift >= -1074 {
            scaled_data[idx] = ldexp(m, shift as i32);
        }
    }

    let matrix = DMatrix::from_vec(active_nrows, ncols, scaled_data);
    match condition_svd(matrix, relative_cutoff)? {
        SvdConditioning::FullRank {
            condition_number,
            rank,
            sigma_max,
            sigma_min,
        } => {
            let unscaled_max = scale_by_exp_i64(sigma_max, ref_exp);
            let unscaled_min = scale_by_exp_i64(sigma_min, ref_exp);
            Ok(SvdConditioning::FullRank {
                condition_number,
                rank,
                sigma_max: unscaled_max,
                sigma_min: unscaled_min,
            })
        }
        other => Ok(other),
    }
}

fn scale_by_exp_i64(val: f64, exp: i64) -> f64 {
    if val == 0.0 || exp == 0 {
        return val;
    }
    let shift = exp.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    ldexp(val, shift)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factors_rebuild_the_matrix() {
        // Singular values from their closed forms, evaluated outside this test: the norm of
        // the entries for the two rank-one matrices, and 60-digit arithmetic for the others.
        // nalgebra 0.35 alone misses these matrices by 3.0, 9.2, 9e-9 and 1e-6.
        let cases = [
            (
                DMatrix::from_fn(19, 2, |_, j| if j == 0 { 1.0 } else { 2.0 }),
                vec![9.746794344808963, 0.0],
            ),
            (
                DMatrix::from_element(84, 4, 1.0),
                vec![18.33030277982336, 0.0, 0.0, 0.0],
            ),
            (
                DMatrix::from_row_slice(2, 2, &[2.27, -2.5e-6, 0.0, 9.008]),
                vec![9.00800000000037, 2.2699999999999068],
            ),
            (
                DMatrix::from_row_slice(2, 2, &[0.087, -8.34, 0.0, -1.07e-8]),
                vec![8.340453764634152, 1.1161263239025139e-10],
            ),
        ];
        for (matrix, expected) in cases {
            let svd = BoundedSvd::compute(matrix.clone(), SvdOptions::thin()).unwrap();
            for (actual, expected) in svd.singular_values().iter().zip(&expected) {
                assert!((actual - expected).abs() < 2e-14, "{actual} {expected}");
            }
            for matrix in [matrix.transpose(), &matrix * 1.0e-200, matrix] {
                let svd = BoundedSvd::compute(matrix.clone(), SvdOptions::thin()).unwrap();
                let (u, v_t) = (svd.u().unwrap(), svd.v_t().unwrap());
                let singular = DMatrix::from_diagonal(&svd.singular_values().to_vec().into());
                let identity = DMatrix::identity(expected.len(), expected.len());
                assert!((u * singular * v_t - &matrix).amax() < 1e-14 * matrix.amax());
                assert!((u.tr_mul(u) - &identity).amax() < 1e-14);
                assert!((v_t * v_t.transpose() - &identity).amax() < 1e-14);
            }
        }
    }

    #[test]
    fn requested_factors_do_not_depend_on_the_other_side() {
        let tall = DMatrix::from_row_slice(3, 2, &[2.0, 1.0, 0.0, 3.0, -1.0, 1.0]);
        for matrix in [tall.transpose(), tall] {
            let both = BoundedSvd::compute(matrix.clone(), SvdOptions::thin()).unwrap();
            for (compute_u, compute_v_t) in [(true, false), (false, true)] {
                let options = SvdOptions {
                    compute_u,
                    compute_v_t,
                    ..SvdOptions::thin()
                };
                let one = BoundedSvd::compute(matrix.clone(), options).unwrap();
                assert_eq!(one.u(), both.u().filter(|_| compute_u));
                assert_eq!(one.v_t(), both.v_t().filter(|_| compute_v_t));
                assert_eq!(one.singular_values(), both.singular_values());
            }
        }
    }

    #[test]
    fn column_scaled_design_solves_extreme_scales_for_multiple_targets() {
        let x = DMatrix::from_column_slice(
            3,
            2,
            &[1.0e200, 1.0e200, 1.0e200, -1.0e-200, 0.0, 1.0e-200],
        );
        let y =
            DMatrix::from_column_slice(3, 2, &[2.0e100, 2.0e100, 2.0e100, -3.0e50, 0.0, 3.0e50]);
        let design = ColumnScaledDesign::new(
            x,
            SvdOptions::thin_analytics(),
            RankCutoff::RowsEps {
                factor: 1.0,
                floor: 0.0,
            },
        )
        .expect("full-rank design");
        let beta = design.solve(&y).expect("multi-rhs solve");
        assert!((beta[(0, 0)] / 2.0e-100 - 1.0).abs() < 1e-12);
        assert!(beta[(1, 0)].abs() <= 1e-12 * (2.0e100 / 1.0e-200));
        assert!(beta[(0, 1)].abs() <= 1e-12 * (3.0e50 / 1.0e200));
        assert!((beta[(1, 1)] / 3.0e250 - 1.0).abs() < 1e-12);
    }

    #[test]
    fn whitened_derivative_solve_detects_rank_deficiency_without_rescaling() {
        let jac = DMatrix::from_row_slice(2, 2, &[1.0, 0.0, 0.0, 1.0e-20]);
        let map = DMatrix::identity(2, 2);
        let err = whitened_derivative_solve(jac, &map, 8.0, 10, 1.0)
            .expect_err("near-zero whitened direction must be rejected");
        assert_eq!(err.kind(), crate::ErrorKind::Validation);

        let good_jac = DMatrix::from_row_slice(2, 2, &[2.0, 0.0, 0.0, 4.0]);
        let deriv = whitened_derivative_solve(good_jac, &map, 8.0, 10, 1.0).expect("valid solve");
        assert!((deriv[(0, 0)] - 0.5).abs() < 1e-14);
        assert!((deriv[(1, 1)] - 0.25).abs() < 1e-14);
    }

    #[test]
    fn condition_weighted_matrix_handles_ill_conditioned_and_extreme_scales() {
        let diag_2_6 = vec![vec![1.0, 0.0], vec![0.0, 1.0]];
        match condition_weighted_matrix(&diag_2_6, &[2.0, 6.0], 1e-12).expect("diag(2,6)") {
            SvdConditioning::FullRank {
                condition_number,
                rank,
                ..
            } => {
                assert_eq!(rank, 2);
                assert!((condition_number - 3.0).abs() < 1e-14);
            }
            other => panic!("expected FullRank, got {other:?}"),
        }

        // Direct SVD retains sigma_min = 2^-30 where normal equations (2^-60) lose rank.
        let ill = vec![vec![1.0, 0.0], vec![0.0, 2.0_f64.powi(-30)]];
        match condition_weighted_matrix(&ill, &[1.0, 1.0], 2.0_f64.powi(-40)).expect("(1, 2^-30)") {
            SvdConditioning::FullRank {
                condition_number,
                rank,
                ..
            } => {
                assert_eq!(rank, 2);
                assert!((condition_number - 2.0_f64.powi(30)).abs() < 1e-3);
            }
            other => panic!("expected FullRank, got {other:?}"),
        }

        // Opposing 1e200 * 1e-200 row weights and matrix magnitudes cannot overflow/underflow.
        let extreme = vec![vec![1.0e200, 0.0], vec![0.0, 1.0e-200]];
        match condition_weighted_matrix(&extreme, &[1.0e-200, 1.0e200], 1e-12)
            .expect("canceling extreme weights")
        {
            SvdConditioning::FullRank {
                condition_number,
                rank,
                sigma_max,
                sigma_min,
            } => {
                assert_eq!(rank, 2);
                assert!((condition_number - 1.0).abs() < 1e-14);
                assert!((sigma_max - 1.0).abs() < 1e-14);
                assert!((sigma_min - 1.0).abs() < 1e-14);
            }
            other => panic!("expected FullRank, got {other:?}"),
        }

        // Zero-weight row dropping below n_cols is underdetermined.
        assert_eq!(
            condition_weighted_matrix(&diag_2_6, &[1.0, 0.0], 1e-12).expect("underdet"),
            SvdConditioning::Underdetermined { nrows: 1, ncols: 2 }
        );
    }
}
