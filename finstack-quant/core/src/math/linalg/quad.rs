//! Checked scale-aware symmetric quadratic forms `wᵀ Σ w` and linear products `q = Σ w`.
//!
//! Keeps exposure/weight sums, `q = Σ w`, components `c_i = w_i * q_i`, and total
//! variance `v = wᵀ q` in unrestricted binary exponent representation ([`ScaledFloat`])
//! until a caller materializes a requested risk measure or component. Resolves severe
//! cancellation directly from the original inputs using exact binary-rational
//! arithmetic without clamping negative variances or silently dropping small risk.

use super::svd::{ScaledFloat, scaled_float_sum};
use crate::math::stats::{exact, ldexp};
use crate::{Error, InputError, NonFiniteKind, Result};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

const MAX_EXACT_QUADRATIC_DIM: usize = 512;
const CANCELLATION_RATIO: f64 = 1e-6;

/// Symmetric quadratic form `v = wᵀ Σ w` paired with marginal gradient `q = Σ w`
/// and Euler variance components `c_i = w_i * q_i`.
///
/// Intermediate quantities retain full significand precision and unrestricted
/// binary exponents so risk measures such as `volatility = sqrt(v)`, VaR, ES, and
/// scale-free shares remain exact even when `v` itself overflows or underflows `f64`.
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

fn validate_inputs(
    covariance: &[f64],
    weights: &[f64],
    exclude_idx: Option<usize>,
) -> Result<usize> {
    let n = weights.len();
    let expected = n
        .checked_mul(n)
        .ok_or_else(|| Error::Validation("quadratic form dimension overflows usize".into()))?;
    if covariance.len() != expected {
        return Err(InputError::DimensionMismatch.into());
    }
    if let Some(idx) = exclude_idx
        && idx >= n
    {
        return Err(Error::Validation(format!(
            "excluded index {idx} out of bounds for dimension {n}"
        )));
    }
    for &w in weights {
        validate_finite_value(w)?;
    }
    for &entry in covariance {
        validate_finite_value(entry)?;
    }
    Ok(n)
}

fn rational_to_scaled_float(value: &BigRational) -> Result<ScaledFloat> {
    if value.is_zero() {
        return Ok(ScaledFloat::new(0.0));
    }
    let exp = (value.numer().bits() as i128 - value.denom().bits() as i128) as i32;
    let shifted = if exp < 0 {
        value * BigRational::from_integer(BigInt::one() << ((-exp) as usize))
    } else {
        value / BigRational::from_integer(BigInt::one() << (exp as usize))
    };
    let sig = exact::rational_to_f64(&shifted)?;
    Ok(ScaledFloat::normalize(sig, exp))
}

fn scaled_to_f64_checked(value: ScaledFloat, label: &str) -> Result<f64> {
    if value.is_zero() {
        return Ok(0.0);
    }
    let out = ldexp(value.significand(), value.exponent());
    if !out.is_finite() || out == 0.0 {
        return Err(Error::Internal(format!(
            "{label}: requested finite value is outside the nonzero binary64 range"
        )));
    }
    Ok(out)
}

fn scaled_sqrt(value: ScaledFloat) -> Result<ScaledFloat> {
    if value.is_zero() {
        return Ok(ScaledFloat::new(0.0));
    }
    if value.significand() < 0.0 {
        return Err(Error::Validation(
            "quadratic form variance must be non-negative".into(),
        ));
    }
    let exp = value.exponent();
    let half = exp.div_euclid(2);
    let sig = if exp.rem_euclid(2) == 0 {
        value.significand().sqrt()
    } else {
        (value.significand() * 2.0).sqrt()
    };
    Ok(ScaledFloat::normalize(sig, half))
}

fn scaled_dot_terms(
    row: &[f64],
    weights: &[f64],
    exclude_idx: Option<usize>,
) -> Result<ScaledFloat> {
    let mut terms = Vec::with_capacity(weights.len());
    let mut abs_terms = Vec::with_capacity(weights.len());
    for (j, (&a, &b)) in row.iter().zip(weights).enumerate() {
        if exclude_idx == Some(j) || a == 0.0 || b == 0.0 {
            continue;
        }
        let term = ScaledFloat::new(a).mul_scaled(ScaledFloat::new(b));
        abs_terms.push(term.abs());
        terms.push(term);
    }
    if terms.is_empty() {
        return Ok(ScaledFloat::new(0.0));
    }
    let sum = scaled_float_sum(terms)?;
    let abs_sum = scaled_float_sum(abs_terms)?;
    let abs_val = sum.abs();
    let cancelled = abs_val.is_zero()
        || (!abs_sum.is_zero() && abs_val.div_scaled(abs_sum).to_f64()? < CANCELLATION_RATIO);
    if cancelled {
        let masked_weights: Vec<f64> = weights
            .iter()
            .enumerate()
            .map(|(j, &w)| if exclude_idx == Some(j) { 0.0 } else { w })
            .collect();
        let exact_sum = exact::exact_dot(row, &masked_weights)?;
        return rational_to_scaled_float(&exact_sum);
    }
    Ok(sum)
}

fn sum_scaled_with_abs(values: &[ScaledFloat]) -> Result<(ScaledFloat, ScaledFloat)> {
    let mut abs_values = Vec::with_capacity(values.len());
    for &v in values {
        if !v.is_zero() {
            abs_values.push(v.abs());
        }
    }
    if abs_values.is_empty() {
        return Ok((ScaledFloat::new(0.0), ScaledFloat::new(0.0)));
    }
    let total = scaled_float_sum(values.iter().copied())?;
    let abs_total = scaled_float_sum(abs_values)?;
    Ok((total, abs_total))
}

fn exact_refine_quadratic(
    covariance: &[f64],
    weights: &[f64],
    exclude_idx: Option<usize>,
) -> Result<(Vec<ScaledFloat>, Vec<ScaledFloat>, ScaledFloat)> {
    let n = weights.len();
    let masked_weights: Vec<f64> = weights
        .iter()
        .enumerate()
        .map(|(j, &w)| if exclude_idx == Some(j) { 0.0 } else { w })
        .collect();

    let mut q_exact = Vec::with_capacity(n);
    let mut v_exact = BigRational::zero();
    for (i, row) in covariance.chunks_exact(n).enumerate() {
        let qi = exact::exact_dot(row, &masked_weights)?;
        if masked_weights[i] != 0.0 && !qi.is_zero() {
            v_exact += exact::rational(masked_weights[i])? * &qi;
        }
        q_exact.push(qi);
    }

    if v_exact.is_negative() {
        let approx = v_exact.to_f64_or_inf();
        return Err(Error::Validation(format!(
            "Portfolio variance must be non-negative, got {approx}"
        )));
    }

    let q: Vec<ScaledFloat> = q_exact
        .iter()
        .map(rational_to_scaled_float)
        .collect::<Result<_>>()?;
    if v_exact.is_zero() {
        return Ok((q, vec![ScaledFloat::new(0.0); n], ScaledFloat::new(0.0)));
    }

    let mut components = Vec::with_capacity(n);
    for (i, qi) in q_exact.iter().enumerate() {
        if masked_weights[i] == 0.0 || qi.is_zero() {
            components.push(ScaledFloat::new(0.0));
        } else {
            let ci = exact::rational(masked_weights[i])? * qi;
            components.push(rational_to_scaled_float(&ci)?);
        }
    }
    let variance = rational_to_scaled_float(&v_exact)?;
    Ok((q, components, variance))
}

trait RationalDisplayFallback {
    fn to_f64_or_inf(&self) -> f64;
}

impl RationalDisplayFallback for BigRational {
    fn to_f64_or_inf(&self) -> f64 {
        use num_traits::ToPrimitive;
        self.to_f64().unwrap_or_else(|| {
            if self.is_negative() {
                -f64::INFINITY
            } else {
                f64::INFINITY
            }
        })
    }
}

fn build_quadratic_form(
    covariance: &[f64],
    weights: &[f64],
    exclude_idx: Option<usize>,
) -> Result<SymmetricQuadraticForm> {
    let n = validate_inputs(covariance, weights, exclude_idx)?;
    if n == 0
        || weights
            .iter()
            .enumerate()
            .all(|(i, &w)| exclude_idx == Some(i) || w == 0.0)
    {
        return Ok(SymmetricQuadraticForm {
            q: vec![ScaledFloat::new(0.0); n],
            components: vec![ScaledFloat::new(0.0); n],
            variance: ScaledFloat::new(0.0),
        });
    }

    let mut q = Vec::with_capacity(n);
    let mut components = Vec::with_capacity(n);
    for (i, row) in covariance.chunks_exact(n).enumerate() {
        let qi = scaled_dot_terms(row, weights, exclude_idx)?;
        let wi = if exclude_idx == Some(i) {
            0.0
        } else {
            weights[i]
        };
        let ci = if wi == 0.0 || qi.is_zero() {
            ScaledFloat::new(0.0)
        } else {
            ScaledFloat::new(wi).mul_scaled(qi)
        };
        q.push(qi);
        components.push(ci);
    }

    let (variance, abs_total) = sum_scaled_with_abs(&components)?;
    let needs_exact = variance.is_zero()
        || variance.significand() < 0.0
        || (!abs_total.is_zero()
            && variance.abs().div_scaled(abs_total).to_f64()? < CANCELLATION_RATIO);

    if needs_exact {
        if n <= MAX_EXACT_QUADRATIC_DIM {
            let (q_exact, c_exact, v_exact) =
                exact_refine_quadratic(covariance, weights, exclude_idx)?;
            return Ok(SymmetricQuadraticForm {
                q: q_exact,
                components: c_exact,
                variance: v_exact,
            });
        }
        if variance.significand() < 0.0 {
            let approx = variance.at_exponent(0);
            return Err(Error::Validation(format!(
                "Portfolio variance must be non-negative, got {approx}"
            )));
        }
    }

    Ok(SymmetricQuadraticForm {
        q,
        components,
        variance,
    })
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
/// `weights[exclude_idx] = 0.0` without renormalizing remaining weights or copying inputs.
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
        scaled_sqrt(self.variance)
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
        let sys_sigma = scaled_sqrt(sys_var)?;
        let comb_sigma = scaled_sqrt(combined_var)?;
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
