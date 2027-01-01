//! Exponent-separated arithmetic for checked products, quotients and reductions.

use crate::math::stats::{frexp, ldexp};
use crate::math::summation::NeumaierAccumulator;
use crate::{Error, InputError, Result};

/// Finite significand and unrestricted binary exponent for intermediate values.
///
/// Keeps cancellation and extreme unit conversions out of IEEE binary64
/// overflow/underflow until a caller materializes a final value via [`to_f64`](Self::to_f64).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaledFloat {
    /// Binary64 significand in `0.0` or `[0.5, 1.0)` (signed).
    pub(crate) significand: f64,
    /// Unbounded binary power-of-two exponent `exp` such that value equals `significand * 2^exp`.
    pub(crate) exponent: i32,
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
                significand: value,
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
        if result.significand != 0.0 && result.significand.is_finite() {
            result.exponent = result.exponent.saturating_add(exponent);
        }
        result
    }

    /// Whether the represented value is zero.
    #[must_use]
    pub fn is_zero(self) -> bool {
        self.significand == 0.0
    }

    // Includes every direct binary64 product or ratio. Bounding the shift
    // before exact reconstruction also bounds scratch space on wasm32.
    pub(crate) fn validate_exact(self) -> Result<()> {
        if (!self.is_zero() && !(0.5..1.0).contains(&self.significand.abs()))
            || !(-4096..=4096).contains(&self.exponent)
        {
            return Err(Error::Validation(
                "expected a normalized finite significand with binary exponent in [-4096, 4096]"
                    .into(),
            ));
        }
        Ok(())
    }

    /// Recover the exact signed binary fraction represented by this scaled value.
    ///
    /// This preserves the full score before normalization, even outside the
    /// binary64 range. It cannot recover precision already lost in the significand.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the significand is neither zero nor
    /// normalized or the exponent falls outside −4096 through 4096 inclusive.
    pub fn to_rational(self) -> Result<num_rational::BigRational> {
        self.validate_exact()?;
        let sig = crate::math::stats::exact::rational(self.significand)?;
        let scale = num_bigint::BigInt::from(1) << self.exponent.unsigned_abs() as usize;
        Ok(if self.exponent < 0 {
            sig / scale
        } else {
            sig * scale
        })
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

    /// Multiply two scaled values without losing the rounding error.
    ///
    /// Returns the rounded product and its exact error, which sum to the
    /// product. Both belong in one compensated sum when products cancel.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Right-hand factor.
    #[must_use]
    pub fn mul_exact(self, rhs: Self) -> [Self; 2] {
        let product = self.significand * rhs.significand;
        let error = self.significand.mul_add(rhs.significand, -product);
        let exponent = self.exponent.saturating_add(rhs.exponent);
        [product, error].map(|part| Self::normalize(part, exponent))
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

    /// Add two signed values at a common binary exponent without allocating.
    ///
    /// Comparable magnitudes align exactly before cancellation. For longer
    /// reductions use [`scaled_float_sum`] to preserve low-order terms.
    ///
    /// # Arguments
    ///
    /// * `rhs` - Signed finite addend in its own binary scale.
    #[must_use]
    pub fn add_scaled(self, rhs: Self) -> Self {
        if self.is_zero() && rhs.is_zero() {
            return Self::new(self.significand + rhs.significand);
        }
        if self.is_zero() {
            return rhs;
        }
        if rhs.is_zero() {
            return self;
        }
        let exponent = self.exponent.max(rhs.exponent);
        Self::normalize(
            self.at_exponent(exponent) + rhs.at_exponent(exponent),
            exponent,
        )
    }

    /// Take the nonnegative square root before restoring the binary exponent.
    ///
    /// # Errors
    ///
    /// Rejects negative or nonfinite significands.
    pub fn sqrt(self) -> Result<Self> {
        if !self.significand.is_finite() || self.significand < 0.0 {
            return Err(Error::Validation(
                "scaled square root requires a finite nonnegative operand".into(),
            ));
        }
        let half = self.exponent.div_euclid(2);
        Ok(Self::normalize(self.at_exponent(2 * half).sqrt(), half))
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

    /// Restore the original units and preserve the nonzero status.
    ///
    /// # Errors
    ///
    /// Returns a calculation error on overflow or rounding a nonzero result to zero.
    pub fn checked_value(self) -> Result<f64> {
        let value = self.to_f64()?;
        if value == 0.0 && !self.is_zero() {
            return Err(Error::Internal(
                "nonzero scaled value underflowed binary64".into(),
            ));
        }
        Ok(value)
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
                "scaled value is outside finite binary64 range".to_string(),
            ));
        }
        Ok(value)
    }
}

/// Compensated sum of [`ScaledFloat`] terms with cancellation rebasing.
///
/// Aligns nonzero terms to the largest binary exponent and revisits any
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
    ScaledSum::default().sum(values)
}

/// Request-local storage for repeated exponent-separated reductions.
///
/// Retains capacity for the largest active reduction, compacting deferred
/// terms in place when cancellation requires a lower exponent band.
#[derive(Default)]
pub struct ScaledSum {
    terms: Vec<ScaledFloat>,
}

impl ScaledSum {
    /// Replace the previous terms and return their compensated sum.
    ///
    /// # Arguments
    ///
    /// * `values` - Normalized finite terms in summation order. Empty and
    ///   all-zero sequences give zero. Reuse after an error starts fresh.
    ///
    /// # Errors
    ///
    /// Rejects unnormalized or nonfinite terms and compensation overflow.
    pub fn sum(&mut self, values: impl IntoIterator<Item = ScaledFloat>) -> Result<ScaledFloat> {
        self.terms.clear();
        let mut exponent = i32::MIN;
        for v in values {
            if v.is_zero() {
                continue;
            }
            if !(0.5..1.0).contains(&v.significand.abs()) {
                return Err(Error::Validation(
                    "expected finite normalized scaled terms".into(),
                ));
            }
            exponent = exponent.max(v.exponent);
            self.terms.push(v);
        }
        loop {
            let mut lower = 0;
            let mut next_exponent = i32::MIN;
            let mut sum = NeumaierAccumulator::new();
            for i in 0..self.terms.len() {
                let value = self.terms[i];
                let normalized = value.at_exponent(exponent);
                // Alignment can lose low bits even if the sign survives.
                // Preserve original terms, in order, for the next band.
                if normalized.abs() < f64::MIN_POSITIVE {
                    self.terms[lower] = value;
                    lower += 1;
                    next_exponent = next_exponent.max(value.exponent);
                } else {
                    sum.add(normalized)?;
                }
            }
            let result = ScaledFloat::normalize(sum.get_total()?, exponent);
            if lower == 0 || (!result.is_zero() && result.exponent >= exponent) {
                return Ok(result);
            }
            self.terms.truncate(lower);
            if !result.is_zero() {
                self.terms.push(result);
                next_exponent = next_exponent.max(result.exponent);
            }
            exponent = next_exponent;
        }
    }
}

/// Compensated dot product between a binary64 slice and a [`ScaledFloat`] slice.
///
/// Each product includes its rounding error. Severe cancellation triggers
/// exact dyadic reduction of the original pairs before final rounding.
///
/// # Arguments
///
/// * `lhs` - Left slice in binary64 units (must match `rhs` length).
/// * `rhs` - Right slice in [`ScaledFloat`] units. Exact cancellation recovery
///   requires nonzero exponents in the inclusive range −4096 to 4096.
///
/// # Errors
///
/// Returns [`Error::Input`] on mismatched lengths or nonfinite `lhs` values.
/// Invalid scaled terms or unsupported exact-reduction exponents cause
/// [`Error::Validation`]. Summation failures yield [`Error::Internal`].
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
    // Positive magnitudes only set the threshold for exact refinement.
    // Keep their exponent separate even if the gross scale exceeds f64.
    let mut gross = ScaledFloat::new(0.);
    let sum = scaled_float_sum(
        lhs.iter()
            .zip(rhs)
            .flat_map(|(&a, &b)| ScaledFloat::new(a).mul_exact(b))
            .inspect(|part| gross = gross.add_scaled(part.abs())),
    )?;
    if gross.is_zero()
        || sum.abs().at_exponent(gross.exponent()) > f64::EPSILON.sqrt() * gross.significand()
    {
        return Ok(sum);
    }
    // More than one scale of cancellation can also erase the correction
    // term. Bound all shifts before allocating exact product units.
    for &value in rhs {
        value.validate_exact()?;
    }
    let exact = super::stats::exact::exact_scaled_dot(lhs, rhs);
    super::stats::exact::rational_to_scaled_float(&exact)
}

/// Align vectors to a common binary exponent while keeping every nonzero entry.
///
/// Normally the largest magnitude determines the scale. If that choice
/// would erase a smaller entry, move the scale towards the lower end until
/// the smallest significand fits, preferring full precision where possible.
///
/// # Arguments
///
/// * `groups` - Ordered slices of finite normalized values. Empty groups are retained.
///
/// # Errors
///
/// Returns an error when no shared exponent preserves every finite nonzero magnitude.
pub fn common_exponent_values(groups: &[&[ScaledFloat]]) -> Result<(i32, Vec<Vec<f64>>)> {
    let mut lo = i32::MAX;
    let mut hi = i32::MIN;
    for value in groups
        .iter()
        .flat_map(|g| g.iter())
        .filter(|v| !v.is_zero())
    {
        lo = lo.min(value.exponent);
        hi = hi.max(value.exponent);
    }
    let exponent = if lo > hi {
        0
    } else {
        // Normal exponents for the [0.5,1) convention are -1021..=1024.
        hi.min(lo.saturating_add(1021)).max(hi.saturating_sub(1024))
    };
    let projected = groups
        .iter()
        .map(|g| {
            g.iter()
                .map(|v| {
                    let x = v.at_exponent(exponent);
                    if !x.is_finite() || (x == 0.0 && !v.is_zero()) {
                        return Err(Error::Internal(
                            "common exponent overflowed or underflowed a nonzero coordinate".into(),
                        ));
                    }
                    Ok(x)
                })
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((exponent, projected))
}

/// Huber weight at a supplied cutoff. The cutoff may exceed binary64 range.
///
/// # Arguments
///
/// * `residual` - Finite signed residual, in the same units as the cutoff.
/// * `threshold` - Positive normalized clipping cutoff with exponent in
///   −4096 through 4096. The caller selects the scale and tuning policy.
pub fn huber_weight(residual: f64, threshold: ScaledFloat) -> Result<f64> {
    threshold.validate_exact()?;
    if !residual.is_finite() || threshold.significand <= 0.0 {
        return Err(Error::Validation(
            "Huber clipping needs a finite residual and positive cutoff".into(),
        ));
    }
    let size = ScaledFloat::new(residual.abs());
    if size.is_zero()
        || (size.exponent, size.significand) <= (threshold.exponent, threshold.significand)
    {
        return Ok(1.0);
    }
    threshold.div_scaled(size).checked_value()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_products_survive_cancellation_in_a_dot_product() {
        // (1 + 2^-30)^2 = 1 + 2^-29 + 2^-60; the last term does not fit.
        let x = 1.0 + 2f64.powi(-30);
        let [product, error] = ScaledFloat::new(x).mul_exact(ScaledFloat::new(x));
        assert_eq!(product.to_f64().unwrap(), 1.0 + 2f64.powi(-29));
        assert_eq!(error.to_f64().unwrap(), 2f64.powi(-60));
        let [_, none] = ScaledFloat::new(3.0).mul_exact(ScaledFloat::new(-0.5));
        assert!(none.is_zero());

        let rhs = [x, 1.0, 2f64.powi(-29)].map(ScaledFloat::new);
        let dot = scaled_float_dot(&[x, -1.0, -1.0], &rhs).unwrap();
        assert_eq!(dot.to_f64().unwrap(), 2f64.powi(-60));
    }

    #[test]
    fn scaled_dot_preserves_a_residual_between_two_offsetting_pairs() -> Result<()> {
        // Outer terms ±2^61 and inner terms ±2 leave exactly 2^-59.
        // A single compensation term rounds away the intervening residual.
        let rhs = [
            2.305843009213694e18,
            2.,
            1.734723475976807e-18,
            -2.,
            -2.305843009213694e18,
        ]
        .map(ScaledFloat::new);
        let dot = scaled_float_dot(&[1.; 5], &rhs)?;
        assert_eq!(dot.checked_value()?, 1.734723475976807e-18);
        // Excessive shifts must fail before exact allocation.
        let large = ScaledFloat::normalize(0.5, 4097);
        assert!(scaled_float_dot(&[1., -1.], &[large, large]).is_err());
        Ok(())
    }

    #[test]
    fn invalid_scaled_values_never_become_zero() {
        let invalid = ScaledFloat::new(f64::INFINITY);
        assert!(invalid.checked_value().is_err());
        assert!(scaled_float_sum([invalid]).is_err());
        assert!(
            ScaledFloat::new(1.0)
                .div_scaled(ScaledFloat::new(0.0))
                .checked_value()
                .is_err()
        );
    }

    #[test]
    fn scaled_sum_recovers_partially_shifted_subnormal() -> Result<()> {
        let largest = ScaledFloat::new(f64::MAX);
        let lower = ScaledFloat::new(0.123456789);
        assert_eq!(
            scaled_float_sum([largest, lower, largest.neg_scaled()])?,
            lower
        );
        Ok(())
    }

    #[test]
    fn repeated_sum_compacts_multiple_bands_and_resets_after_error() -> Result<()> {
        let mut scratch = ScaledSum::default();
        let high = ScaledFloat::normalize(0.5, 3000);
        let middle = ScaledFloat::normalize(0.5, 1200);
        // Equal opposite powers at two distinct scales cancel exactly.
        assert_eq!(
            scratch
                .sum([
                    high,
                    middle,
                    ScaledFloat::new(-3.),
                    high.neg_scaled(),
                    middle.neg_scaled()
                ])?
                .checked_value()?,
            -3.
        );
        assert!(scratch.sum([high, ScaledFloat::new(f64::NAN)]).is_err());
        assert_eq!(scratch.sum([])?.checked_value()?, 0.);
        assert_eq!(scratch.sum([ScaledFloat::new(2.)])?.checked_value()?, 2.);
        Ok(())
    }

    #[test]
    fn common_scale_preserves_binary64_endpoints() -> Result<()> {
        let small = ScaledFloat::new(f64::from_bits(1));
        let large = ScaledFloat::new(f64::MAX);
        let (scale, aligned) = common_exponent_values(&[&[small], &[large]])?;
        assert_eq!(scale, 0);
        assert_eq!(aligned, [vec![f64::from_bits(1)], vec![f64::MAX]]);
        assert!(common_exponent_values(&[&[ScaledFloat::normalize(0.5, -1074), large]]).is_err());
        Ok(())
    }

    #[test]
    fn signed_addition_handles_cancellation_outside_binary64() -> Result<()> {
        let positive = ScaledFloat::normalize(0.5, 1025);
        assert!(
            positive
                .add_scaled(ScaledFloat::normalize(-0.5, 1025))
                .is_zero()
        );
        // 2^1024 - 2^1023 leaves exactly 2^1023.
        assert_eq!(
            positive.add_scaled(ScaledFloat::normalize(-0.5, 1024)),
            ScaledFloat::normalize(0.5, 1024)
        );
        assert_eq!(
            ScaledFloat::new(-2.5)
                .add_scaled(ScaledFloat::new(1.25))
                .checked_value()?,
            -1.25
        );
        assert_eq!(
            ScaledFloat::normalize(-0.5, -1074)
                .add_scaled(ScaledFloat::normalize(-0.5, -1074))
                .checked_value()?,
            -f64::from_bits(1)
        );
        Ok(())
    }

    #[test]
    fn huber_cutoff_preserves_range() -> Result<()> {
        // Exact powers of two. The last two cutoffs are 2^1024 and 2^-1075.
        assert_eq!(huber_weight(0.0, ScaledFloat::new(2.0))?, 1.0);
        assert_eq!(huber_weight(-2.0, ScaledFloat::new(2.0))?, 1.0);
        assert_eq!(huber_weight(4.0, ScaledFloat::new(2.0))?, 0.5);
        assert_eq!(
            huber_weight(f64::MAX, ScaledFloat::normalize(0.5, 1025))?,
            1.0
        );
        assert_eq!(
            huber_weight(f64::from_bits(1), ScaledFloat::normalize(0.5, -1074))?,
            0.5
        );
        assert!(huber_weight(f64::MAX, ScaledFloat::new(f64::from_bits(1))).is_err());
        assert!(huber_weight(0.0, ScaledFloat::new(f64::INFINITY)).is_err());
        Ok(())
    }

    #[test]
    fn normalize_preserves_zero_exponent_for_non_finite_and_add_normalizes_zero() {
        let nan = ScaledFloat::normalize(f64::NAN, 10);
        assert!(nan.significand().is_nan());
        assert_eq!(nan.exponent(), 0);
        let inf = ScaledFloat::normalize(f64::INFINITY, -7);
        assert_eq!(inf.significand(), f64::INFINITY);
        assert_eq!(inf.exponent(), 0);
        let sum = ScaledFloat::new(0.0).add_scaled(ScaledFloat::new(-0.0));
        assert_eq!(sum.significand().to_bits(), 0.0_f64.to_bits());
    }
}
