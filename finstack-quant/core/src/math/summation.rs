//! Numerically stable summation algorithms.
//!
//! Implements compensated summation methods to minimize floating-point
//! rounding errors when summing large sequences. Critical for maintaining
//! deterministic results in financial calculations.
//!
//! # Algorithms
//!
//! - [`kahan_sum`]: Compensated summation with error tracking (best for same-sign values)
//! - [`neumaier_sum`]: Improved compensated summation (best for mixed-sign values)
//! - [`scaled_dot`] and [`scaled_dot_pairs`]: Exponent-retaining sums of products
//! - [`log_add_exp`] and [`log_sum_exp`]: Addition in natural-log coordinates
//! - [`NeumaierAccumulator`]: Incremental accumulator for streaming summation
//!
//! # Choosing an Algorithm
//!
//! For most use cases, prefer [`neumaier_sum`] or [`NeumaierAccumulator`] as they
//! handle both same-sign and mixed-sign values correctly.
//!
//! # References
//!
//! - Kahan, W. (1965). "Further Remarks on Reducing Truncation Errors."
//!   *Communications of the ACM*, 8(1), 40. `docs/REFERENCES.md#kahan-1965`
//! - Neumaier, A. (1974). "Rundungsfehleranalyse einiger Verfahren zur Summation
//!   endlicher Summen." *Zeitschrift für Angewandte Mathematik und Mechanik*, 54(1), 39-51.
//! - Higham, N. J. (1993). "The Accuracy of Floating Point Summation."
//!   *SIAM Journal on Scientific Computing*, 14(4), 783-799. `docs/REFERENCES.md#higham-accuracy-and-stability`

/// Rounded sum and its residual. Requires a finite sum and finite intermediates.
///
/// # Arguments
///
/// * `a` - First finite addend.
/// * `b` - Second finite addend, in either order of magnitude.
#[inline]
pub(crate) fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    let err = (a - (s - bb)) + (b - bb);
    (s, err)
}

/// Rounded product and its fused residual, exact when both are representable.
///
/// # Arguments
///
/// * `a` - First finite factor.
/// * `b` - Second finite factor. The caller checks for overflow and underflow.
#[inline]
pub(crate) fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    let err = a.mul_add(b, -p);
    (p, err)
}

/// Kahan compensated summation – improves numerical stability while preserving a fixed iteration order. `docs/REFERENCES.md#kahan-1965`
///
/// Best for sequences where all values have the same sign. For mixed-sign values,
/// prefer [`neumaier_sum`] which handles magnitude differences better.
///
/// # Arguments
///
/// * `iter` - Iterator yielding `f64` values to sum. All values must be finite.
///
/// # Returns
///
/// The finite sum of all values with reduced floating-point error (or `+0.0`
/// for an empty iterator).
///
/// # Errors
///
/// - Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any input element is `NaN` or infinite.
/// - Returns [`crate::Error::Internal`] when intermediate compensation or
///   running sum arithmetic overflows to a non-finite value.
///
/// # Complexity
///
/// - **Time**: O(n) where n is the number of elements
/// - **Space**: O(1) auxiliary space (single compensation variable)
///
/// # Algorithm
///
/// Maintains a running compensation `c` that tracks lost low-order bits:
/// ```text
/// for x in iter:
///     y = x - c          // Compensate for previous error
///     t = sum + y        // Add compensated value
///     c = (t - sum) - y  // New error term
///     sum = t
/// ```
///
/// # Example
///
/// ```rust
/// use finstack_quant_core::math::summation::kahan_sum;
///
/// // Summing many small values where naive summation loses precision
/// let values: Vec<f64> = (0..1_000_000).map(|_| 0.1).collect();
/// let sum = kahan_sum(values.iter().copied())?;
/// assert!((sum - 100_000.0).abs() < 0.01);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[inline]
pub fn kahan_sum<I>(iter: I) -> crate::Result<f64>
where
    I: IntoIterator<Item = f64>,
{
    let mut sum: f64 = 0.0;
    let mut c: f64 = 0.0; // compensation
    for x in iter {
        if !x.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
        let y = x - c;
        let t = sum + y;
        let next_c = (t - sum) - y;
        if !(y.is_finite() && t.is_finite() && next_c.is_finite()) {
            return Err(crate::Error::Internal(
                "kahan_sum overflowed to non-finite value".to_string(),
            ));
        }
        c = next_c;
        sum = t;
    }
    Ok(if sum == 0.0 { 0.0 } else { sum })
}

/// Neumaier compensated summation – handles both positive and negative values better than Kahan.
///
/// This algorithm improves upon Kahan summation by better handling cases where
/// the sum and the next value have similar magnitudes but opposite signs.
/// **Recommended for financial calculations with mixed-sign cashflows.**
///
/// # Arguments
///
/// * `iter` - Iterator yielding `f64` values to sum. All values must be finite.
///
/// # Returns
///
/// The finite sum of all values with reduced floating-point error (or `+0.0`
/// for an empty iterator).
///
/// # Errors
///
/// - Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any input element is `NaN` or infinite.
/// - Returns [`crate::Error::Internal`] when running accumulation or the final
///   compensated total overflows to a non-finite value.
///
/// # Complexity
///
/// - **Time**: O(n) where n is the number of elements
/// - **Space**: O(1) auxiliary space (single compensation variable)
///
/// # Algorithm
///
/// Improves on Kahan by adaptively tracking error based on relative magnitudes:
/// ```text
/// for x in iter:
///     t = sum + x
///     if |sum| >= |x|:
///         c += (sum - t) + x   // sum is bigger; track error from sum
///     else:
///         c += (x - t) + sum   // x is bigger; track error from x
///     sum = t
/// return sum + c
/// ```
///
/// # Example
///
/// ```rust
/// use finstack_quant_core::math::summation::neumaier_sum;
///
/// // Mixed-sign values where naive summation loses precision
/// let values = [1e16, 1.0, -1e16];
/// let sum = neumaier_sum(values.iter().copied())?;
/// assert!((sum - 1.0).abs() < 1e-10);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// - Neumaier, A. (1974). "Rundungsfehleranalyse einiger Verfahren zur Summation
///   endlicher Summen." *Zeitschrift für Angewandte Mathematik und Mechanik*, 54(1), 39-51.
#[inline]
pub fn neumaier_sum<I>(iter: I) -> crate::Result<f64>
where
    I: IntoIterator<Item = f64>,
{
    let mut acc = NeumaierAccumulator::new();
    for x in iter {
        acc.add(x)?;
    }
    acc.get_total()
}

/// Add two nonnegative quantities given their natural logarithms.
///
/// Evaluates `ln(exp(a) + exp(b))` without exponentiating the larger input.
/// A log of negative infinity represents zero mass. Positive infinity
/// dominates any non-NaN term and a NaN in either position propagates.
///
/// # Arguments
///
/// * `a` - Natural logarithm of the first quantity, including either infinity.
/// * `b` - Natural logarithm of the second quantity in the same units.
#[inline]
#[must_use]
pub fn log_add_exp(a: f64, b: f64) -> f64 {
    use super::elementary::{exp, log1p};
    // Equal infinities have no defined difference, but their sum in log
    // coordinates is the same infinity.
    if a.is_infinite() && b.is_infinite() {
        return a.max(b);
    }
    a.max(b) + log1p(exp(-(a - b).abs()))
}

/// Natural logarithm of the sum of nonnegative quantities given their logs.
///
/// An empty sequence or all negative infinities gives negative infinity.
/// Positive infinity dominates finite terms. Any NaN propagates, including
/// when another term is positive infinity.
///
/// # Arguments
///
/// * `values` - Natural logarithms of quantities in common units. A clone
///   must yield the same sequence. The first pass finds a largest term and
///   the second accumulates the remaining mass relative to it.
#[must_use]
pub fn log_sum_exp(values: impl Iterator<Item = f64> + Clone) -> f64 {
    use super::elementary::{exp, log1p};
    let mut peak = f64::NEG_INFINITY;
    let mut index = 0;
    for (i, value) in values.clone().enumerate() {
        if value.is_nan() {
            return f64::NAN;
        }
        if value > peak {
            peak = value;
            index = i;
        }
    }
    if !peak.is_finite() {
        return peak;
    }

    // Omit one maximum and restore its unit mass through log1p. Adding
    // it before taking the logarithm would discard tails smaller than one ulp.
    let tail = values
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, value)| exp(value - peak));
    peak + log1p(neumaier_sum(tail).unwrap_or(f64::NAN))
}

/// Incremental Neumaier compensated summation.
///
/// Useful when you want stable accumulation without allocating a temporary
/// `Vec<f64>` of terms (e.g., PV loops over cashflows). Handles both same-sign
/// and mixed-sign values correctly.
///
/// Updates via [`Self::add`] are atomic: if an input is non-finite or causes
/// intermediate overflow, the accumulator state is left unchanged.
///
/// # Example
///
/// ```rust
/// use finstack_quant_core::math::summation::NeumaierAccumulator;
///
/// let mut acc = NeumaierAccumulator::new();
/// for x in [1e16, 1.0, -1e16] {
///     acc.add(x)?;
/// }
/// // Result is more accurate than naive summation
/// assert!((acc.get_total()? - 1.0).abs() < 1e-10);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct NeumaierAccumulator {
    sum: f64,
    c: f64,
}

impl NeumaierAccumulator {
    /// Create a new accumulator with zero state.
    #[inline]
    pub const fn new() -> Self {
        Self { sum: 0.0, c: 0.0 }
    }

    /// Add a finite value to the running total atomically.
    ///
    /// On error, the running state (`sum` and compensation) is unchanged.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite value to add in the accumulator's units.
    ///
    /// # Errors
    ///
    /// - Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `x` is `NaN` or infinite.
    /// - Returns [`crate::Error::Internal`] when the updated running sum or
    ///   compensation term overflows to a non-finite value.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_core::math::summation::NeumaierAccumulator;
    ///
    /// let mut acc = NeumaierAccumulator::new();
    /// acc.add(1e16)?;
    /// acc.add(1.0)?;
    /// acc.add(-1e16)?;
    /// assert_eq!(acc.get_total()?, 1.0);
    /// assert!(acc.add(f64::MAX).and_then(|()| acc.add(f64::MAX)).is_err());
    /// assert_eq!(acc.get_total()?, f64::MAX);
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    #[inline]
    pub fn add(&mut self, x: f64) -> crate::Result<()> {
        let t = self.sum + x;
        let delta_c = if self.sum.abs() >= x.abs() {
            (self.sum - t) + x
        } else {
            (x - t) + self.sum
        };
        let next_c = self.c + delta_c;
        if !(t.is_finite() && next_c.is_finite()) {
            return Err(neumaier_add_error(x));
        }
        self.sum = t;
        self.c = next_c;
        Ok(())
    }

    #[inline]
    pub(crate) const fn from_parts(sum: f64, c: f64) -> Self {
        Self { sum, c }
    }

    #[inline]
    pub(crate) fn sum_and_compensation(&self) -> (f64, f64) {
        (self.sum, self.c)
    }

    /// Return the finite compensated total without consuming the accumulator.
    ///
    /// Returns `+0.0` for an empty or zero-sum accumulator.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Internal`] if `sum + c` overflows to a
    /// non-finite value.
    #[inline]
    pub fn get_total(&self) -> crate::Result<f64> {
        let total = self.sum + self.c;
        if !total.is_finite() {
            return Err(crate::Error::Internal(
                "compensated sum total is not finite".to_string(),
            ));
        }
        Ok(if total == 0.0 { 0.0 } else { total })
    }
}

#[cold]
#[inline(never)]
fn neumaier_add_error(x: f64) -> crate::Error {
    if !x.is_finite() {
        return crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(x),
        }
        .into();
    }
    crate::Error::Internal("compensated sum overflowed".to_string())
}

/// Exponent-retaining scaled compensated sum with exact rational fallback on
/// cancellation or scaling underflow.
///
/// Preserves finite results across extreme magnitudes (such as
/// `[f64::MAX, f64::MAX, -f64::MAX]`) and heavy cancellation under any element
/// permutation (such as `[1e16, 1.0, -1e16]`). Returns `+0.0` for empty or
/// all-zero slices.
///
/// # Arguments
///
/// * `values` - Finite binary64 observations in a common unit to sum.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `values` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `values.len()` exceeds `2^53`.
/// * Returns [`crate::Error::Internal`] if the true sum overflows the finite
///   binary64 range.
pub fn scaled_sum(values: &[f64]) -> crate::Result<f64> {
    scaled_sum_parts(values)?.checked_value().map_err(|_| {
        crate::Error::Internal("scaled_sum overflowed finite binary64 range".to_string())
    })
}

/// Sum a column using the compensation and exact cancellation checks of
/// [`scaled_sum`], retaining the exponent for subsequent products.
///
/// # Arguments
///
/// * `values` - Finite binary64 observations in a single common unit.
///   Empty columns and exact offsets give zero.
///
/// # Errors
///
/// Rejects nonfinite terms or an unsupported observation count.
pub fn scaled_sum_parts(values: &[f64]) -> crate::Result<super::scaled::ScaledFloat> {
    use super::interp::exact_f64_eq;
    use super::scaled::ScaledFloat;
    use super::stats::{exact, frexp_exp, ldexp, pow2_normal, validate_finite_slice};

    validate_finite_slice(values)?;
    let max_abs = values.iter().map(|x| x.abs()).fold(0.0_f64, f64::max);
    if max_abs == 0.0 {
        return Ok(ScaledFloat::new(0.0));
    }
    let exp = frexp_exp(max_abs);
    let inv_scale = pow2_normal(-exp);
    let mut acc = NeumaierAccumulator::new();
    let mut abs_sum = 0.0_f64;
    let mut exact_fallback = false;
    for &x in values {
        let scaled = if let Some(inv) = inv_scale {
            let y = x * inv;
            if y == 0.0 && x != 0.0 { 0.0 } else { y }
        } else {
            ldexp(x, -exp)
        };
        if scaled.abs() <= f64::MIN_POSITIVE && x != 0.0 && !exact_f64_eq(ldexp(scaled, exp), x) {
            exact_fallback = true;
            break;
        }
        abs_sum += scaled.abs();
        acc.add(scaled)?;
    }
    if !exact_fallback {
        let (sum, c) = acc.sum_and_compensation();
        let hi = sum + c;
        if hi.is_finite() && hi.abs() > f64::EPSILON.sqrt() * abs_sum {
            let lo = if sum.abs() >= c.abs() {
                (sum - hi) + c
            } else {
                (c - hi) + sum
            };
            let total = ldexp(hi + lo, exp);
            // The low part can place a sum on the opposite side of
            // the overflow midpoint even when the high part rounds to 1.
            if total.abs() < f64::MAX / 2.0 {
                return Ok(ScaledFloat::normalize(hi + lo, exp));
            }
        }
    }
    exact::rational_to_scaled_float(&exact::dyadic_sum(values))
}

/// Exponent-retaining scaled dot product `Σ lhs[i] * rhs[i]` with error-free
/// split multiplication and exact rational fallback on cancellation.
///
/// Retains product exponents so mixed-scale pairs (such as `1e250 * 1e-250`)
/// and cancelling large products do not spuriously overflow or lose surviving
/// terms. Returns `+0.0` for empty slices.
///
/// # Arguments
///
/// * `lhs` - First finite observation slice, paired element-by-element with `rhs`.
/// * `rhs` - Second finite observation slice; must match `lhs.len()`.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::DimensionMismatch`]
///   if `lhs.len() != rhs.len()`.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `lhs` or `rhs` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `lhs.len()` exceeds `2^53`.
/// * Returns [`crate::Error::Internal`] if the true dot product overflows or
///   nonzero cancellation underflows outside finite binary64 range.
pub fn scaled_dot(lhs: &[f64], rhs: &[f64]) -> crate::Result<f64> {
    if lhs.len() != rhs.len() {
        return Err(crate::InputError::DimensionMismatch.into());
    }
    scaled_dot_pairs(lhs.iter().copied().zip(rhs.iter().copied()))
}

/// Sum products over an ordered sequence of factor pairs using the same
/// scaled arithmetic and exact cancellation recovery as [`scaled_dot`].
///
/// Use this form for noncontiguous factors or an affine sum. Include a
/// constant as `(constant, 1.0)` so it participates in cancellation before
/// rounding the result. Empty input gives positive zero.
///
/// # Arguments
///
/// * `pairs` - Finite factors in matching pairs. Cloning must replay the
///   same values in order for exponent selection, summation and any exact
///   reduction. Use [`scaled_dot`] to check two slice lengths before pairing.
///
/// # Errors
///
/// Rejects nonfinite factors, counts above 2^53, and nonzero results
/// outside the representable binary64 range.
pub fn scaled_dot_pairs(pairs: impl Iterator<Item = (f64, f64)> + Clone) -> crate::Result<f64> {
    use super::stats::{MAX_EXACT_COUNT, exact, frexp, ldexp, normalize_zero};
    use num_traits::Zero;

    let mut max_exp: Option<i32> = None;
    for (i, (a, b)) in pairs.clone().enumerate() {
        if i == MAX_EXACT_COUNT {
            return Err(crate::Error::Validation(format!(
                "Product count exceeds maximum exact count {MAX_EXACT_COUNT}"
            )));
        }
        if !a.is_finite() || !b.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(if a.is_finite() { b } else { a }),
            }
            .into());
        }
        if a == 0.0 || b == 0.0 {
            continue;
        }
        let (_, ea) = frexp(a);
        let (_, eb) = frexp(b);
        let pe = ea + eb;
        max_exp = Some(max_exp.map_or(pe, |m| m.max(pe)));
    }
    let Some(max_exp) = max_exp else {
        return Ok(0.0);
    };

    let mut acc = NeumaierAccumulator::new();
    let mut abs_sum = 0.0_f64;
    for (a, b) in pairs.clone() {
        if a == 0.0 || b == 0.0 {
            continue;
        }
        let (ma, ea) = frexp(a);
        let (mb, eb) = frexp(b);
        let (hi, lo) = two_prod(ma, mb);
        let shift = (ea + eb) - max_exp;
        let s_hi = ldexp(hi, shift);
        let s_lo = ldexp(lo, shift);
        abs_sum += s_hi.abs();
        acc.add(s_hi)?;
        if s_lo != 0.0 {
            acc.add(s_lo)?;
        }
    }

    let (sum, c) = acc.sum_and_compensation();
    let hi = sum + c;
    if hi.is_finite() && hi.abs() > f64::EPSILON.sqrt() * abs_sum {
        let lo = if sum.abs() >= c.abs() {
            (sum - hi) + c
        } else {
            (c - hi) + sum
        };
        let total = ldexp(hi + lo, max_exp);
        if !total.is_finite() || (total == 0.0 && hi + lo != 0.0) {
            return Err(crate::Error::Internal(
                "scaled_dot result is outside finite binary64 range".to_string(),
            ));
        }
        return Ok(normalize_zero(total));
    }

    let exact_total = exact::dyadic_dot(pairs.map(|(a, b)| (a, b, 0)));
    if exact_total.is_zero() {
        return Ok(0.0);
    }
    exact::rational_to_f64(&exact_total).map(normalize_zero)
}

/// Streaming, exponent-retaining sum-of-squares accumulator with separate
/// `norm`, `rms`, `mean_square`, and `sum_of_squares` finalizers.
///
/// Tracks the largest binary exponent seen so far and rescales the running sum
/// dynamically, ensuring intermediate squares never overflow or underflow a
/// representable requested `norm` or `rms`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScaledSumOfSquares {
    exp: i32,
    acc: NeumaierAccumulator,
    count: usize,
    has_nonzero: bool,
}

impl ScaledSumOfSquares {
    /// Create an empty sum-of-squares accumulator.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            exp: 0,
            acc: NeumaierAccumulator::new(),
            count: 0,
            has_nonzero: false,
        }
    }

    /// Return the number of observations accumulated so far.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    /// Add one finite observation to the sum of squares.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite binary64 observation in caller units.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `x` is `NaN` or infinite.
    /// * Returns [`crate::Error::Validation`] if adding `x` would exceed the
    ///   exact count bound `2^53`.
    pub fn add(&mut self, x: f64) -> crate::Result<()> {
        self.add_repeated(x, 1)
    }

    /// Add `repeats` identical copies of a finite observation to the sum of squares.
    ///
    /// # Arguments
    ///
    /// * `x` - Finite binary64 observation in caller units.
    /// * `repeats` - Number of identical observations to accumulate (`0` is a no-op).
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when `x` is `NaN` or infinite.
    /// * Returns [`crate::Error::Validation`] if the total count would exceed
    ///   the exact count bound `2^53`.
    pub fn add_repeated(&mut self, x: f64, repeats: usize) -> crate::Result<()> {
        use super::stats::{MAX_EXACT_COUNT, frexp_exp, ldexp};

        if !x.is_finite() {
            return Err(crate::InputError::NonFiniteValue {
                kind: crate::NonFiniteKind::classify(x),
            }
            .into());
        }
        let Some(next_count) = self.count.checked_add(repeats) else {
            return Err(crate::Error::Validation(format!(
                "Sample count exceeds maximum exact count {MAX_EXACT_COUNT}"
            )));
        };
        if next_count > MAX_EXACT_COUNT {
            return Err(crate::Error::Validation(format!(
                "Sample count {next_count} exceeds maximum exact count {MAX_EXACT_COUNT}"
            )));
        }
        if repeats == 0 {
            return Ok(());
        }
        if x == 0.0 {
            self.count = next_count;
            return Ok(());
        }
        let r = repeats as f64;
        let ex = frexp_exp(x);
        if !self.has_nonzero {
            let u = ldexp(x, -ex);
            self.acc.add((u * u) * r)?;
            self.exp = ex;
            self.has_nonzero = true;
            self.count = next_count;
            return Ok(());
        }
        if ex > self.exp {
            let shift = 2_i64 * (i64::from(self.exp) - i64::from(ex));
            let (s, c) = self.acc.sum_and_compensation();
            let (ns, nc) = if shift < -1020 {
                (0.0, 0.0)
            } else {
                (ldexp(s, shift as i32), ldexp(c, shift as i32))
            };
            let mut next = NeumaierAccumulator::from_parts(ns, nc);
            let u = ldexp(x, -ex);
            next.add((u * u) * r)?;
            self.acc = next;
            self.exp = ex;
        } else {
            let shift = i64::from(ex) - i64::from(self.exp);
            if shift >= -537 {
                let u = ldexp(x, -self.exp);
                self.acc.add((u * u) * r)?;
            }
        }
        self.count = next_count;
        Ok(())
    }

    /// Accumulate all finite observations yielded by `iter`.
    ///
    /// # Arguments
    ///
    /// * `iter` - Iterator of finite binary64 observations.
    ///
    /// # Errors
    ///
    /// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
    ///   when any observation is `NaN` or infinite.
    /// * Returns [`crate::Error::Validation`] if the count exceeds `2^53`.
    pub fn try_from_iter<I>(iter: I) -> crate::Result<Self>
    where
        I: IntoIterator<Item = f64>,
    {
        let mut ssq = Self::new();
        for x in iter {
            ssq.add(x)?;
        }
        Ok(ssq)
    }

    /// Keep the norm's binary exponent separate for ratios whose numerator
    /// or denominator may exceed the range of an individual observation.
    pub(crate) fn scaled_norm(&self) -> crate::Result<super::scaled::ScaledFloat> {
        use super::scaled::ScaledFloat;

        if !self.has_nonzero {
            return Ok(ScaledFloat::new(0.0));
        }
        Ok(ScaledFloat::normalize(
            self.acc.get_total()?.sqrt(),
            self.exp,
        ))
    }

    /// Finalize the Euclidean 2-norm `sqrt(Σ x_i^2)` without materializing the
    /// unscaled squared norm first. Returns `+0.0` for empty or all-zero input.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Internal`] if the norm overflows or underflows out
    /// of the positive finite binary64 range.
    pub fn norm(&self) -> crate::Result<f64> {
        let res = self.scaled_norm()?.at_exponent(0);
        if !res.is_finite() || (self.has_nonzero && res == 0.0) {
            return Err(crate::Error::Internal(
                "scaled norm is outside the positive finite binary64 range".to_string(),
            ));
        }
        Ok(res)
    }

    /// Finalize the root mean square `sqrt(Σ x_i^2 / n)` without materializing
    /// the unscaled mean square first. Returns `+0.0` for empty or all-zero input.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Internal`] if the RMS overflows or underflows out
    /// of the positive finite binary64 range.
    pub fn rms(&self) -> crate::Result<f64> {
        use super::stats::ldexp;

        if self.count == 0 || !self.has_nonzero {
            return Ok(0.0);
        }
        let total = self.acc.get_total()?;
        let res = ldexp((total / self.count as f64).sqrt(), self.exp);
        if !res.is_finite() || res == 0.0 {
            return Err(crate::Error::Internal(
                "scaled RMS is outside the positive finite binary64 range".to_string(),
            ));
        }
        Ok(res)
    }

    /// Finalize the mean square `Σ x_i^2 / n`. Returns `+0.0` for empty or
    /// all-zero input.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Internal`] if the mean square of nonzero inputs
    /// overflows or underflows out of the positive finite binary64 range.
    pub fn mean_square(&self) -> crate::Result<f64> {
        use super::stats::ldexp;

        if self.count == 0 || !self.has_nonzero {
            return Ok(0.0);
        }
        let total = self.acc.get_total()?;
        let exp2 = self
            .exp
            .checked_mul(2)
            .ok_or_else(|| crate::Error::Internal("mean_square exponent overflowed".to_string()))?;
        let res = ldexp(total / self.count as f64, exp2);
        if !res.is_finite() || res == 0.0 {
            return Err(crate::Error::Internal(
                "scaled mean square is outside the positive finite binary64 range".to_string(),
            ));
        }
        Ok(res)
    }

    /// Finalize the unnormalized sum of squares `Σ x_i^2`. Returns `+0.0` for
    /// empty or all-zero input.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Internal`] if the sum of squares of nonzero inputs
    /// overflows or underflows out of the positive finite binary64 range.
    pub fn sum_of_squares(&self) -> crate::Result<f64> {
        use super::stats::ldexp;

        if !self.has_nonzero {
            return Ok(0.0);
        }
        let total = self.acc.get_total()?;
        let exp2 = self.exp.checked_mul(2).ok_or_else(|| {
            crate::Error::Internal("sum_of_squares exponent overflowed".to_string())
        })?;
        let res = ldexp(total, exp2);
        if !res.is_finite() || res == 0.0 {
            return Err(crate::Error::Internal(
                "scaled sum of squares is outside the positive finite binary64 range".to_string(),
            ));
        }
        Ok(res)
    }
}

/// Overflow- and underflow-safe Euclidean 2-norm `sqrt(Σ x_i^2)` over a finite slice.
///
/// # Arguments
///
/// * `values` - Finite binary64 vector whose 2-norm is requested.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any element is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `values.len()` exceeds `2^53`.
/// * Returns [`crate::Error::Internal`] if the norm overflows or underflows out
///   of the positive finite binary64 range.
pub fn scaled_norm(values: &[f64]) -> crate::Result<f64> {
    ScaledSumOfSquares::try_from_iter(values.iter().copied())?.norm()
}

/// Overflow- and underflow-safe root mean square `sqrt(Σ x_i^2 / n)` over a finite slice.
///
/// # Arguments
///
/// * `values` - Finite binary64 observations whose RMS is requested.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any element is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `values.len()` exceeds `2^53`.
/// * Returns [`crate::Error::Internal`] if the RMS of nonzero inputs overflows
///   or underflows out of the positive finite binary64 range.
pub fn scaled_rms(values: &[f64]) -> crate::Result<f64> {
    ScaledSumOfSquares::try_from_iter(values.iter().copied())?.rms()
}

/// Overflow- and underflow-safe mean square `Σ x_i^2 / n` over a finite slice.
///
/// # Arguments
///
/// * `values` - Finite binary64 observations whose mean square is requested.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any element is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `values.len()` exceeds `2^53`.
/// * Returns [`crate::Error::Internal`] if the mean square of nonzero inputs
///   overflows or underflows out of the positive finite binary64 range.
pub fn scaled_mean_square(values: &[f64]) -> crate::Result<f64> {
    ScaledSumOfSquares::try_from_iter(values.iter().copied())?.mean_square()
}
