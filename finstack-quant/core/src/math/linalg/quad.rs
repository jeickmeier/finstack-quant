//! Checked scale-aware symmetric quadratic forms `wᵀ Σ w` and linear products `q = Σ w`.
//!
//! Keeps exposure/weight sums, `q = Σ w`, components `c_i = w_i * q_i`, and total
//! variance `v = wᵀ q` in unrestricted binary exponent representation ([`ScaledFloat`])
//! until a caller materializes a requested risk measure or component. Resolves severe
//! cancellation directly from the original inputs using exact binary-rational
//! arithmetic without clamping negative variances or silently dropping small risk.

use crate::math::scaled::{ScaledFloat, scaled_float_sum};
use crate::math::stats::exact;
use crate::math::stats::exact::rational_to_scaled_float;
use crate::{Error, InputError, NonFiniteKind, Result};
use num_rational::BigRational;
use num_traits::{Signed, Zero};

/// Conservative workspace charge in bytes per quadratic-form coordinate,
/// excluding the input covariance matrix. With score exponents bounded by
/// ±4096, each exact dyadic product spans fewer than 20,000 bits. This
/// reserves space for simultaneous score, component, marginal, share and
/// reduction buffers, including limb capacity and division scratch space.
pub const QUADRATIC_BYTES_PER_AXIS: usize = 64 * 1024;
const CANCELLATION_RATIO: f64 = 1e-6;

/// Symmetric quadratic form `v = wᵀ Σ w` paired with marginal gradient `q = Σ w`
/// and Euler variance components `c_i = w_i * q_i`.
///
/// Intermediate quantities retain binary64 significands and separate binary
/// exponents, so volatility, VaR, ES, and scale-free shares can remain
/// representable even when `v` itself overflows or underflows `f64`.
#[derive(Clone, Debug, PartialEq)]
pub struct SymmetricQuadraticForm {
    q: Vec<ScaledFloat>,
    components: Vec<ScaledFloat>,
    variance: ScaledFloat,
}

fn validate_finite_value(value: f64) -> Result<()> {
    if !value.is_finite() {
        return Err(InputError::NonFiniteValue {
            kind: NonFiniteKind::classify(value),
        }
        .into());
    }
    Ok(())
}

/// Check a square matrix and worst-case exact workspace before allocating any scratch.
pub(super) fn validate_quadratic_shape(entries: usize, n: usize) -> Result<()> {
    if super::square_len(n) != Some(entries) {
        return Err(InputError::DimensionMismatch.into());
    }
    let bytes = n
        .checked_mul(QUADRATIC_BYTES_PER_AXIS)
        .and_then(|scratch| scratch.checked_add(entries.checked_mul(size_of::<f64>())?));
    if bytes.is_none_or(|b| b > crate::math::MAX_WORKSPACE_BYTES) {
        return Err(Error::Validation(
            "quadratic form exceeds numerical workspace".into(),
        ));
    }
    Ok(())
}

fn validate_scores(covariance: &[f64], scores: &[ScaledFloat]) -> Result<()> {
    validate_quadratic_shape(covariance.len(), scores.len())?;
    for &score in scores {
        score.validate_exact()?;
    }
    for &entry in covariance {
        validate_finite_value(entry)?;
    }
    Ok(())
}

fn scaled_to_f64_checked(value: ScaledFloat, label: &str) -> Result<f64> {
    value.checked_value().map_err(|_| {
        Error::Internal(format!(
            "{label}: requested finite value is outside the nonzero binary64 range"
        ))
    })
}

fn scaled_dot_terms(row: &[f64], weights: &[ScaledFloat]) -> Result<ScaledFloat> {
    let terms: Vec<_> = row
        .iter()
        .zip(weights)
        .filter(|&(&a, &b)| a != 0.0 && !b.is_zero())
        .map(|(&a, &b)| ScaledFloat::new(a).mul_scaled(b))
        .collect();
    if terms.is_empty() {
        return Ok(ScaledFloat::new(0.0));
    }
    let (sum, abs_sum) = sum_scaled_with_abs(&terms)?;
    if sum.is_zero() || sum.abs().div_scaled(abs_sum).to_f64()? < CANCELLATION_RATIO {
        return rational_to_scaled_float(&exact::exact_scaled_dot(row, weights));
    }
    Ok(sum)
}

fn sum_scaled_with_abs(values: &[ScaledFloat]) -> Result<(ScaledFloat, ScaledFloat)> {
    let total = scaled_float_sum(values.iter().copied())?;
    let abs_total = scaled_float_sum(values.iter().copied().map(ScaledFloat::abs))?;
    Ok((total, abs_total))
}

struct ExactQuadraticForm {
    q: Vec<BigRational>,
    components: Vec<BigRational>,
    variance: BigRational,
}

const MAX_EXACT_QUADRATIC_DIM: usize = 512;

fn exact_refine_quadratic(
    covariance: &[f64],
    weights: &[ScaledFloat],
) -> Result<ExactQuadraticForm> {
    let n = weights.len();
    if n > MAX_EXACT_QUADRATIC_DIM {
        return Err(Error::Validation(format!(
            "exact quadratic refinement dimension {n} exceeds limit {MAX_EXACT_QUADRATIC_DIM}"
        )));
    }
    let mut q = Vec::with_capacity(n);
    let mut components = Vec::with_capacity(n);
    let mut variance = BigRational::zero();
    for (row, &weight) in covariance.chunks_exact(n).zip(weights) {
        let qi = exact::exact_scaled_dot(row, weights);
        let ci = weight.to_rational()? * &qi;
        variance += &ci;
        q.push(qi);
        components.push(ci);
    }
    if variance.is_negative() {
        return Err(Error::Validation(
            "Portfolio variance must be non-negative".into(),
        ));
    }
    Ok(ExactQuadraticForm {
        q,
        components,
        variance,
    })
}

fn build_quadratic_form(
    covariance: &[f64],
    weights: &[f64],
    exclude_idx: Option<usize>,
) -> Result<SymmetricQuadraticForm> {
    let n = weights.len();
    validate_quadratic_shape(covariance.len(), n)?;
    if let Some(idx) = exclude_idx
        && idx >= n
    {
        return Err(Error::Validation(format!(
            "excluded index {idx} out of bounds for dimension {n}"
        )));
    }
    let mut scores = Vec::with_capacity(n);
    for (idx, &weight) in weights.iter().enumerate() {
        validate_finite_value(weight)?;
        scores.push(ScaledFloat::new(if exclude_idx == Some(idx) {
            0.0
        } else {
            weight
        }));
    }
    symmetric_quadratic_form_scaled(covariance, &scores)
}

/// Evaluate a symmetric quadratic form without rounding scaled model scores
/// to binary64 weights. All products use the supplied, unnormalized scores.
/// Relative risk shares are invariant to a common scaling. Divide the
/// returned scaled volatility by the positive sum of scores to obtain
/// volatility at unit total weight.
///
/// # Arguments
///
/// * `covariance` - Finite symmetric row-major covariance matrix in squared
///   return units, with both axes in the score order.
/// * `scores` - One signed, normalized binary significand and exponent per
///   axis. Nonzero scores require an exponent between −4096 and 4096.
///
/// # Errors
///
/// Rejects inconsistent dimensions, nonfinite values, invalid scores,
/// excessive numerical workspace and negative quadratic forms.
pub(super) fn symmetric_quadratic_form_scaled(
    covariance: &[f64],
    scores: &[ScaledFloat],
) -> Result<SymmetricQuadraticForm> {
    validate_scores(covariance, scores)?;
    let n = scores.len();
    if scores.iter().all(|s| s.is_zero()) {
        return Ok(SymmetricQuadraticForm {
            q: vec![ScaledFloat::new(0.0); n],
            components: vec![ScaledFloat::new(0.0); n],
            variance: ScaledFloat::new(0.0),
        });
    }
    let mut q = Vec::with_capacity(n);
    let mut components = Vec::with_capacity(n);
    for (row, &score) in covariance.chunks_exact(n).zip(scores) {
        let qi = scaled_dot_terms(row, scores)?;
        q.push(qi);
        components.push(score.mul_scaled(qi));
    }
    let (variance, abs_total) = sum_scaled_with_abs(&components)?;
    let needs_exact = variance.is_zero()
        || variance.significand() < 0.0
        || variance.abs().div_scaled(abs_total).to_f64()? < CANCELLATION_RATIO;

    if needs_exact {
        let refined = exact_refine_quadratic(covariance, scores)?;
        let scaled = |values: &[BigRational]| {
            values
                .iter()
                .map(rational_to_scaled_float)
                .collect::<Result<Vec<_>>>()
        };
        return Ok(SymmetricQuadraticForm {
            q: scaled(&refined.q)?,
            components: if refined.variance.is_zero() {
                vec![ScaledFloat::new(0.0); n]
            } else {
                scaled(&refined.components)?
            },
            variance: rational_to_scaled_float(&refined.variance)?,
        });
    }
    Ok(SymmetricQuadraticForm {
        q,
        components,
        variance,
    })
}

/// Certify the exact relative Euler contributions of binary model scores.
///
/// Returns `None` for zero total variance. Otherwise returns the signed
/// rational shares `sᵢ(Σs)ᵢ / (sᵀΣs)` in input order and the unnormalized
/// exact variance `sᵀΣs`. This preserves differences from decimal
/// targets smaller than one binary64 rounding step. Divide variance
/// by the squared score sum before taking the square root when reporting
/// volatility for a fully invested portfolio.
///
/// # Arguments
///
/// * `covariance` - Finite symmetric row-major covariance matrix in squared
///   return units, with both axes in the score order.
/// * `scores` - Unnormalized signed binary scores with normalized
///   significands and exponents in the inclusive range −4096 to 4096.
///
/// # Errors
///
/// Rejects inconsistent dimensions, nonfinite values, invalid scores,
/// excessive numerical workspace and negative quadratic forms.
pub fn exact_risk_shares(
    covariance: &[f64],
    scores: &[ScaledFloat],
) -> Result<Option<(Vec<BigRational>, BigRational)>> {
    validate_scores(covariance, scores)?;
    if scores.is_empty() {
        return Ok(None);
    }
    let ExactQuadraticForm {
        components,
        variance,
        ..
    } = exact_refine_quadratic(covariance, scores)?;
    if variance.is_zero() {
        return Ok(None);
    }
    let shares = components.into_iter().map(|c| c / &variance).collect();
    Ok(Some((shares, variance)))
}

/// Evaluate `q = Σ w`, Euler variance components `c_i = w_i * q_i`, and
/// `v = wᵀ Σ w` for a row-major `n × n` covariance matrix and finite weights.
///
/// Uses unrestricted binary exponent scaling and exact rational reconstruction on
/// cancellation so `volatility = sqrt(v)` and scale-free shares stay accurate even
/// when `v` would overflow/underflow `f64` or suffer catastrophic cancellation.
///
/// # Arguments
///
/// * `covariance` - Row-major `n × n` finite symmetric covariance matrix.
/// * `weights` - Length-`n` finite exposure or weight vector.
///
/// # Errors
///
/// Returns [`Error::Input`] for dimension mismatch or non-finite values, and
/// [`Error::Validation`] if the quadratic form evaluates to a strictly negative variance.
pub fn symmetric_quadratic_form(
    covariance: &[f64],
    weights: &[f64],
) -> Result<SymmetricQuadraticForm> {
    build_quadratic_form(covariance, weights, None)
}

/// Evaluate the leave-one-out symmetric quadratic form obtained by setting
/// `weights[exclude_idx] = 0.0` without renormalizing remaining weights.
///
/// # Arguments
///
/// * `covariance` - Row-major `n × n` finite symmetric covariance matrix.
/// * `weights` - Length-`n` finite exposure or weight vector.
/// * `exclude_idx` - Zero-based index of the excluded element (`< weights.len()`).
///
/// # Errors
///
/// Returns [`Error::Input`] for dimension mismatch or non-finite values, and
/// [`Error::Validation`] for out-of-bounds index or strictly negative reduced variance.
pub fn symmetric_quadratic_form_excluding(
    covariance: &[f64],
    weights: &[f64],
    exclude_idx: usize,
) -> Result<SymmetricQuadraticForm> {
    build_quadratic_form(covariance, weights, Some(exclude_idx))
}

impl SymmetricQuadraticForm {
    /// Number of coordinates in the quadratic form.
    #[must_use]
    pub fn len(&self) -> usize {
        self.q.len()
    }

    /// Whether the dimension is zero.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.q.is_empty()
    }

    /// Whether the quadratic form has been verified to be identically zero (`v == 0`).
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.variance.is_zero()
    }

    /// Unmaterialized variance `v = wᵀ Σ w` in scaled floating-point representation.
    #[must_use]
    pub fn variance_scaled(&self) -> ScaledFloat {
        self.variance
    }

    /// Materialize total variance `v = wᵀ Σ w` as a finite binary64 value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if a positive variance overflows or underflows `f64`.
    pub fn variance_f64(&self) -> Result<f64> {
        scaled_to_f64_checked(self.variance, "variance")
    }

    /// Unmaterialized volatility `σ = sqrt(wᵀ Σ w)` in scaled representation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the stored variance is negative.
    pub fn volatility_scaled(&self) -> Result<ScaledFloat> {
        self.variance.sqrt()
    }

    /// Materialize volatility `σ = sqrt(wᵀ Σ w)` directly without squaring overflow/underflow.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if a positive volatility overflows or underflows `f64`.
    pub fn volatility_f64(&self) -> Result<f64> {
        let sigma = self.volatility_scaled()?;
        scaled_to_f64_checked(sigma, "volatility")
    }

    /// Materialize a sigma-homogeneous total (`multiplier * σ`), returning `0.0` at zero risk.
    ///
    /// # Arguments
    ///
    /// * `multiplier` - Finite scalar multiplier (for example `1.0` for volatility,
    ///   `-Φ⁻¹(c)` for loss-signed normal VaR, or `-φ(z)/(1-c)` for normal ES).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Input`] if `multiplier` is non-finite or [`Error::Internal`] if the
    /// scaled product overflows/underflows `f64`.
    pub fn scaled_total(&self, multiplier: f64) -> Result<f64> {
        validate_finite_value(multiplier)?;
        if self.is_zero() || multiplier == 0.0 {
            return Ok(0.0);
        }
        let sigma = self.volatility_scaled()?;
        let total = sigma.mul_scaled(ScaledFloat::new(multiplier));
        scaled_to_f64_checked(total, "scaled total risk")
    }

    /// Materialize the signed Euler variance allocation `c_i = w_i * q_i` for coordinate `idx`.
    ///
    /// # Arguments
    ///
    /// * `idx` - Zero-based coordinate index (`< self.len()`).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on out-of-bounds index or [`Error::Internal`] if a
    /// nonzero component overflows/underflows `f64`.
    pub fn variance_component(&self, idx: usize) -> Result<f64> {
        let comp = *self
            .components
            .get(idx)
            .ok_or_else(|| Error::Validation(format!("index {idx} out of bounds")))?;
        if self.is_zero() {
            return Ok(0.0);
        }
        scaled_to_f64_checked(comp, "variance component")
    }

    /// Materialize a sigma-homogeneous Euler allocation `(w_i * q_i / σ) * multiplier`.
    ///
    /// Returns `0.0` when total risk is verified zero.
    ///
    /// # Arguments
    ///
    /// * `idx` - Zero-based coordinate index (`< self.len()`).
    /// * `multiplier` - Finite risk multiplier matching [`Self::scaled_total`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Input`] if `multiplier` is non-finite, [`Error::Validation`] on
    /// out-of-bounds index, or [`Error::Internal`] if a nonzero component overflows/underflows `f64`.
    pub fn scaled_component(&self, idx: usize, multiplier: f64) -> Result<f64> {
        validate_finite_value(multiplier)?;
        let comp = *self
            .components
            .get(idx)
            .ok_or_else(|| Error::Validation(format!("index {idx} out of bounds")))?;
        if self.is_zero() || comp.is_zero() || multiplier == 0.0 {
            return Ok(0.0);
        }
        let sigma = self.volatility_scaled()?;
        let val = comp
            .div_scaled(sigma)
            .mul_scaled(ScaledFloat::new(multiplier));
        scaled_to_f64_checked(val, "scaled component")
    }

    /// Materialize the relative Euler risk share `c_i / v` (scale-invariant across variance and
    /// all sigma-homogeneous measures). Returns `None` when total risk is verified zero.
    ///
    /// # Arguments
    ///
    /// * `idx` - Zero-based coordinate index (`< self.len()`).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on out-of-bounds index or [`Error::Internal`] if a nonzero
    /// ratio overflows/underflows `f64`.
    pub fn relative_share(&self, idx: usize) -> Result<Option<f64>> {
        let comp = *self
            .components
            .get(idx)
            .ok_or_else(|| Error::Validation(format!("index {idx} out of bounds")))?;
        if self.is_zero() {
            return Ok(None);
        }
        if comp.is_zero() {
            return Ok(Some(0.0));
        }
        let share = comp.div_scaled(self.variance);
        Ok(Some(scaled_to_f64_checked(share, "relative risk share")?))
    }

    /// Materialize the variance derivative `∂v/∂w_i = 2 * q_i` for coordinate `idx`.
    ///
    /// Remains defined (finite) even when `wᵀ Σ w == 0`.
    ///
    /// # Arguments
    ///
    /// * `idx` - Zero-based coordinate index (`< self.len()`).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on out-of-bounds index or [`Error::Internal`] if a nonzero
    /// derivative overflows/underflows `f64`.
    pub fn variance_marginal(&self, idx: usize) -> Result<f64> {
        let qi = *self
            .q
            .get(idx)
            .ok_or_else(|| Error::Validation(format!("index {idx} out of bounds")))?;
        if qi.is_zero() {
            return Ok(0.0);
        }
        let deriv = ScaledFloat::normalize(qi.significand(), qi.exponent().saturating_add(1));
        scaled_to_f64_checked(deriv, "variance marginal")
    }

    /// Materialize a sigma-homogeneous marginal risk `(q_i / σ) * multiplier`.
    ///
    /// Returns `None` when total risk is verified zero (derivative of `σ` at zero is undefined).
    ///
    /// # Arguments
    ///
    /// * `idx` - Zero-based coordinate index (`< self.len()`).
    /// * `multiplier` - Finite risk multiplier matching [`Self::scaled_total`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Input`] if `multiplier` is non-finite, [`Error::Validation`] on
    /// out-of-bounds index, or [`Error::Internal`] if a nonzero marginal overflows/underflows `f64`.
    pub fn scaled_marginal(&self, idx: usize, multiplier: f64) -> Result<Option<f64>> {
        validate_finite_value(multiplier)?;
        let qi = *self
            .q
            .get(idx)
            .ok_or_else(|| Error::Validation(format!("index {idx} out of bounds")))?;
        if self.is_zero() {
            return Ok(None);
        }
        if qi.is_zero() || multiplier == 0.0 {
            return Ok(Some(0.0));
        }
        let sigma = self.volatility_scaled()?;
        let marginal = qi
            .div_scaled(sigma)
            .mul_scaled(ScaledFloat::new(multiplier));
        Ok(Some(scaled_to_f64_checked(marginal, "scaled marginal")?))
    }

    /// Materialize a sub-exposure variance contribution `delta * q[factor_idx]`.
    ///
    /// # Arguments
    ///
    /// * `delta` - Individual position sensitivity to `factor_idx`.
    /// * `factor_idx` - Zero-based factor index (`< self.len()`).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Input`] if `delta` is non-finite, [`Error::Validation`] on out-of-bounds
    /// `factor_idx`, or [`Error::Internal`] if a nonzero contribution overflows/underflows `f64`.
    pub fn position_variance_contribution(&self, delta: f64, factor_idx: usize) -> Result<f64> {
        validate_finite_value(delta)?;
        let qi = *self
            .q
            .get(factor_idx)
            .ok_or_else(|| Error::Validation(format!("factor index {factor_idx} out of bounds")))?;
        if self.is_zero() || delta == 0.0 || qi.is_zero() {
            return Ok(0.0);
        }
        let prod = ScaledFloat::new(delta).mul_scaled(qi);
        scaled_to_f64_checked(prod, "position variance contribution")
    }

    /// Materialize a sub-exposure sigma-homogeneous contribution `(delta * q[factor_idx] / σ) * multiplier`.
    ///
    /// Returns `0.0` when total risk is verified zero.
    ///
    /// # Arguments
    ///
    /// * `delta` - Individual position sensitivity to `factor_idx`.
    /// * `factor_idx` - Zero-based factor index (`< self.len()`).
    /// * `multiplier` - Finite risk multiplier matching [`Self::scaled_total`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Input`] on non-finite arguments, [`Error::Validation`] on out-of-bounds
    /// `factor_idx`, or [`Error::Internal`] if a nonzero contribution overflows/underflows `f64`.
    pub fn position_scaled_contribution(
        &self,
        delta: f64,
        factor_idx: usize,
        multiplier: f64,
    ) -> Result<f64> {
        validate_finite_value(delta)?;
        validate_finite_value(multiplier)?;
        let qi = *self
            .q
            .get(factor_idx)
            .ok_or_else(|| Error::Validation(format!("factor index {factor_idx} out of bounds")))?;
        if self.is_zero() || delta == 0.0 || qi.is_zero() || multiplier == 0.0 {
            return Ok(0.0);
        }
        let sigma = self.volatility_scaled()?;
        let val = ScaledFloat::new(delta)
            .mul_scaled(qi)
            .div_scaled(sigma)
            .mul_scaled(ScaledFloat::new(multiplier));
        scaled_to_f64_checked(val, "position scaled contribution")
    }

    /// Materialize the linear product vector `q = Σ w` in binary64.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Internal`] if any nonzero `q[i]` overflows or underflows `f64`.
    pub fn q_f64(&self) -> Result<Vec<f64>> {
        self.q
            .iter()
            .map(|&qi| scaled_to_f64_checked(qi, "q = Sigma * w"))
            .collect()
    }
}

/// Evaluate the Euler sum of squares / residuals in cancellation-aware Neumaier order
/// when materializing `σ` or `v` directly alongside `q`. Helper for combining two
/// nonnegative scaled variances cleanly via `a + b`.
///
/// # Arguments
///
/// * `v1` - First nonnegative variance in scaled representation.
/// * `v2` - Second nonnegative variance in scaled representation.
///
/// # Errors
///
/// Returns [`Error::Validation`] if either input is negative or [`Error::Internal`] on overflow.
pub fn combine_scaled_variances(v1: ScaledFloat, v2: ScaledFloat) -> Result<ScaledFloat> {
    if v1.significand() < 0.0 || v2.significand() < 0.0 {
        return Err(Error::Validation(
            "variances to combine must be non-negative".into(),
        ));
    }
    scaled_float_sum([v1, v2])
}

/// Convert a finite risk figure into its implied scaled variance without squaring overflow/underflow.
///
/// # Arguments
///
/// * `total` - Materialized finite risk figure (variance, volatility, VaR, or ES).
/// * `multiplier` - `None` when `total` is already a variance, or `Some(m)` when `total = m * σ`.
///
/// # Errors
///
/// Returns [`Error::Input`] on non-finite inputs.
pub fn implied_scaled_variance(total: f64, multiplier: Option<f64>) -> Result<ScaledFloat> {
    validate_finite_value(total)?;
    if let Some(m) = multiplier {
        validate_finite_value(m)?;
        if total == 0.0 || m == 0.0 {
            return Ok(ScaledFloat::new(0.0));
        }
        let sigma = ScaledFloat::new(total).div_scaled(ScaledFloat::new(m));
        Ok(sigma.mul_scaled(sigma))
    } else {
        Ok(ScaledFloat::new(total.max(0.0)))
    }
}

/// Combine systematic risk and additive residual variance in scaled representation.
///
/// Returns `(combined_total, factor_rescale, residual_variance_scale)` where:
/// - `combined_total` is the merged portfolio risk under the measure,
/// - `factor_rescale` is `sigma_sys / sigma_combined` for sigma-homogeneous measures
///   (`1.0` for `Variance`, `None` when systematic risk was zero), and
/// - `residual_variance_scale` multiplies variance-unit contributions into measure units.
///
/// # Arguments
///
/// * `systematic_total` - Materialized finite systematic risk in measure units.
/// * `residual_variance` - Finite non-negative aggregate residual variance.
/// * `multiplier` - `None` for `Variance`, or `Some(m)` for sigma-homogeneous measures (`total = m * σ`).
///
/// # Errors
///
/// Returns [`Error::Input`] on non-finite inputs, [`Error::Validation`] for negative
/// `residual_variance`, or [`Error::Internal`] if combined outputs cannot be represented.
pub fn combine_risk_with_residual(
    systematic_total: f64,
    residual_variance: f64,
    multiplier: Option<f64>,
) -> Result<(f64, Option<f64>, f64)> {
    validate_finite_value(systematic_total)?;
    validate_finite_value(residual_variance)?;
    if residual_variance < 0.0 {
        return Err(Error::Validation(
            "aggregate residual variance must be non-negative".into(),
        ));
    }
    let sys_var = implied_scaled_variance(systematic_total, multiplier)?;
    let res_var = ScaledFloat::new(residual_variance);
    let combined_var = combine_scaled_variances(sys_var, res_var)?;
    if let Some(m) = multiplier {
        validate_finite_value(m)?;
        let m_sf = ScaledFloat::new(m);
        if combined_var.is_zero() || m == 0.0 {
            return Ok((0.0, None, 0.0));
        }
        let sys_sigma = sys_var.sqrt()?;
        let comb_sigma = combined_var.sqrt()?;
        let combined_total = scaled_to_f64_checked(comb_sigma.mul_scaled(m_sf), "combined risk")?;
        let residual_scale = scaled_to_f64_checked(m_sf.div_scaled(comb_sigma), "residual scale")?;
        let factor_rescale = if sys_sigma.is_zero() {
            None
        } else {
            Some(scaled_to_f64_checked(
                sys_sigma.div_scaled(comb_sigma),
                "factor rescale",
            )?)
        };
        Ok((combined_total, factor_rescale, residual_scale))
    } else {
        let combined_total = scaled_to_f64_checked(combined_var, "combined variance")?;
        Ok((combined_total, Some(1.0), 1.0))
    }
}
