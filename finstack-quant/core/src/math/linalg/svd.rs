//! Bounded thin SVD, exponent-separated scaling, and numerical rank checks.
//!
//! Provides shared SVD decomposition, unrestricted-exponent arithmetic for
//! extreme-scale projections, and condition-number estimation over nalgebra's
//! bounded thin SVD without forming normal equations (`XᵀX`).

use crate::math::stats::{frexp, ldexp};
use crate::math::summation::neumaier_sum;
use crate::{Error, InputError, Result};
use nalgebra::DMatrix;
use serde::{Deserialize, Serialize};

/// Conservative workspace element limit covering 64-bit native and 32-bit WASM targets.
const MAX_SVD_ELEMENTS: usize = 16_000_000;

/// Finite significand and unrestricted binary exponent for intermediate values.
///
/// Keeps cancellation and extreme unit conversions out of IEEE binary64
/// overflow/underflow until a caller materializes a final value via [`to_f64`](Self::to_f64).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaledFloat {
    /// Binary64 significand in `0.0` or `[0.5, 1.0)` (signed).
    pub significand: f64,
    /// Unbounded binary power-of-two exponent `exp` such that value equals `significand * 2^exp`.
    pub exponent: i32,
}

impl ScaledFloat {
    /// Decompose a binary64 value into normalized `(significand, exponent)`.
    ///
    /// Subnormal inputs are scaled up first so `significand` always has full
    /// 53-bit normal magnitude in `[0.5, 1.0)`.
    ///
    /// # Arguments
    ///
    /// * `value` - Binary64 number (`±0.0` preserves zero significand and `0` exponent).
    #[must_use]
    pub fn new(value: f64) -> Self {
        if value == 0.0 || !value.is_finite() {
            return Self {
                significand: if value == 0.0 { value } else { 0.0 },
                exponent: 0,
            };
        }
        let (significand, exponent) = frexp(value);
        Self {
            significand,
            exponent,
        }
    }

    /// Construct a normalized scaled float from an unnormalized significand and exponent offset.
    ///
    /// # Arguments
    ///
    /// * `significand` - Unnormalized finite binary64 value.
    /// * `exponent` - Base-2 exponent shift applied on top of `significand`'s own exponent.
    #[must_use]
    pub fn normalize(significand: f64, exponent: i32) -> Self {
        let mut result = Self::new(significand);
        if result.significand != 0.0 {
            result.exponent = result.exponent.saturating_add(exponent);
        }
        result
    }

    /// Whether the represented value is zero.
    #[must_use]
    pub fn is_zero(self) -> bool {
        self.significand == 0.0
    }

    /// Return the underlying significand (`0.0` or `|significand| in [0.5, 1.0)`).
    #[must_use]
    pub const fn significand(self) -> f64 {
        self.significand
    }

    /// Return the unrestricted base-2 exponent.
    #[must_use]
    pub const fn exponent(self) -> i32 {
        self.exponent
    }

    /// Multiply two scaled values in exponent-separated form.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Right-hand factor.
    #[must_use]
    pub fn mul_scaled(self, rhs: Self) -> Self {
        Self::normalize(
            self.significand * rhs.significand,
            self.exponent.saturating_add(rhs.exponent),
        )
    }

    /// Divide `self` by `rhs` in exponent-separated form.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Nonzero divisor in scaled representation.
    #[must_use]
    pub fn div_scaled(self, rhs: Self) -> Self {
        Self::normalize(
            self.significand / rhs.significand,
            self.exponent.saturating_sub(rhs.exponent),
        )
    }

    /// Return the negated scaled value.
    #[must_use]
    pub fn neg_scaled(self) -> Self {
        Self {
            significand: -self.significand,
            ..self
        }
    }

    /// Return the absolute value in scaled form.
    #[must_use]
    pub fn abs(self) -> Self {
        Self {
            significand: self.significand.abs(),
            ..self
        }
    }

    /// Materialize this value scaled relative to a reference binary exponent `exponent`.
    ///
    /// # Arguments
    ///
    /// * `exponent` - Reference base-2 exponent; returns `value * 2^(-exponent)`.
    #[must_use]
    pub fn at_exponent(self, exponent: i32) -> f64 {
        if self.significand == 0.0 {
            return self.significand;
        }
        ldexp(self.significand, self.exponent.saturating_sub(exponent))
    }

    /// Materialize the value as a finite binary64 in original units.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if the value overflows binary64 (`±inf` or nonfinite).
    pub fn to_f64(self) -> Result<f64> {
        let value = if self.significand == 0.0 {
            self.significand
        } else {
            ldexp(self.significand, self.exponent)
        };
        if !value.is_finite() {
            return Err(Error::Internal(
                "least-squares calculation failed: requested finite value is not representable"
                    .to_string(),
            ));
        }
        Ok(value)
    }
}

/// Compensated sum of [`ScaledFloat`] terms with cancellation rebasing.
///
/// Aligns nonzero terms to the largest binary exponent and recurses on any
/// lower-exponent terms that underflowed the leading scale whenever top-scale
/// cancellation lowers the magnitude.
///
/// # Arguments
///
/// * `values` - Sequence of [`ScaledFloat`] terms to sum.
///
/// # Errors
///
/// Returns [`Error::Internal`] if compensated summation overflows or fails.
pub fn scaled_float_sum(values: impl IntoIterator<Item = ScaledFloat>) -> Result<ScaledFloat> {
    let values: Vec<ScaledFloat> = values.into_iter().filter(|v| !v.is_zero()).collect();
    let exponent = values.iter().map(|v| v.exponent).max().unwrap_or(0);
    let mut lower = Vec::new();
    let sum = neumaier_sum(values.iter().filter_map(|v| {
        let normalized = v.at_exponent(exponent);
        if normalized == 0.0 {
            lower.push(*v);
            None
        } else {
            Some(normalized)
        }
    }))?;
    let result = ScaledFloat::normalize(sum, exponent);
    if !lower.is_empty() && (result.is_zero() || result.exponent < exponent) {
        lower.push(result);
        return scaled_float_sum(lower);
    }
    Ok(result)
}

/// Compensated dot product between a binary64 slice and a [`ScaledFloat`] slice.
///
/// # Arguments
///
/// * `lhs` - Left slice in binary64 units (must match `rhs` length).
/// * `rhs` - Right slice in [`ScaledFloat`] units.
///
/// # Errors
///
/// Returns [`Error::Validation`] on mismatched slice lengths or nonfinite `lhs` values,
/// and [`Error::Internal`] if scaled summation fails.
pub fn scaled_float_dot(lhs: &[f64], rhs: &[ScaledFloat]) -> Result<ScaledFloat> {
    if lhs.len() != rhs.len() {
        return Err(InputError::DimensionMismatch.into());
    }
    for &x in lhs {
        if !x.is_finite() {
            return Err(InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
    }
    scaled_float_sum(
        lhs.iter()
            .zip(rhs)
            .map(|(&a, &b)| ScaledFloat::new(a).mul_scaled(b)),
    )
}

/// Project multiple groups of [`ScaledFloat`] values onto a single common exponent.
///
/// # Arguments
///
/// * `groups` - Slices of [`ScaledFloat`] values to align to their shared maximum exponent.
#[must_use]
pub fn common_exponent_values(groups: &[&[ScaledFloat]]) -> (i32, Vec<Vec<f64>>) {
    let exponent = groups
        .iter()
        .flat_map(|g| g.iter())
        .filter(|v| !v.is_zero())
        .map(|v| v.exponent)
        .max()
        .unwrap_or(0);
    let projected = groups
        .iter()
        .map(|g| g.iter().map(|v| v.at_exponent(exponent)).collect())
        .collect();
    (exponent, projected)
}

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
    /// Maximum number of SVD iterations before failing with [`Error::Internal`].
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
    ///   nonfinite/negative singular values, or drops requested singular vectors.
    pub fn compute(mut matrix: DMatrix<f64>, options: SvdOptions) -> Result<Self> {
        let (nrows, ncols) = matrix.shape();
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

        let exponent = if options.common_scale {
            let max_abs = matrix.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
            if max_abs > 0.0 {
                let (_, exp) = frexp(max_abs);
                for v in matrix.iter_mut() {
                    *v = ldexp(*v, -exp);
                }
                exp
            } else {
                0
            }
        } else {
            0
        };

        let svd = matrix
            .try_svd(
                options.compute_u,
                options.compute_v_t,
                options.eps,
                options.max_iters,
            )
            .ok_or_else(|| Error::Internal("bounded SVD did not converge".to_string()))?;

        for &s in svd.singular_values.as_slice() {
            if !s.is_finite() || s < 0.0 {
                return Err(Error::Internal(
                    "bounded SVD produced nonfinite or negative singular value".to_string(),
                ));
            }
        }

        let u = if options.compute_u {
            let factor = svd
                .u
                .ok_or_else(|| Error::Internal("bounded SVD lost left singular vectors".into()))?;
            if factor.iter().any(|v| !v.is_finite()) {
                return Err(Error::Internal(
                    "bounded SVD produced nonfinite left singular vectors".into(),
                ));
            }
            Some(factor)
        } else {
            None
        };

        let v_t = if options.compute_v_t {
            let factor = svd
                .v_t
                .ok_or_else(|| Error::Internal("bounded SVD lost right singular vectors".into()))?;
            if factor.iter().any(|v| !v.is_finite()) {
                return Err(Error::Internal(
                    "bounded SVD produced nonfinite right singular vectors".into(),
                ));
            }
            Some(factor)
        } else {
            None
        };

        Ok(Self {
            nrows,
            ncols,
            exponent,
            singular_values: svd.singular_values.as_slice().to_vec(),
            u,
            v_t,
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

    let total_elems = active_nrows
        .checked_mul(ncols)
        .ok_or_else(|| Error::Validation("matrix dimensions overflow element count".into()))?;
    if total_elems > MAX_SVD_ELEMENTS {
        return Err(Error::Validation(format!(
            "matrix element count {total_elems} exceeds workspace bound {MAX_SVD_ELEMENTS}"
        )));
    }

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
