//! Exact binary-rational reconstruction for cancellation-sensitive statistics.
//!
//! Ordinary kernels use shifted, power-of-two scaled floating-point arithmetic.
//! These helpers retain binary64 observations as exact `BigRational` values
//! when reconstructing near-cancelled means, covariances, quantiles, or quotients
//! before a single final rounding back to `f64`.

use super::normalize_zero;
use crate::math::scaled::ScaledFloat;
use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// Sum finite binary64 amounts exactly, retaining cancellation and subnormal
/// residuals until the caller has applied any further weights or divisors.
///
/// # Arguments
///
/// * `values` - Observations in a common unit, each with weight one. An empty
///   slice has sum zero. No rounding or range restriction applies to the total.
///
/// # Errors
///
/// Rejects non-finite observations or counts above the statistics limit of 2^53.
pub fn sum(values: &[f64]) -> crate::Result<BigRational> {
    super::validate_finite_slice(values)?;
    Ok(dyadic_sum(values))
}

/// A lossless integer sum in units of `2^exp`.
#[derive(Debug)]
struct GridSum {
    total: Units,
    exp: i32,
}

#[derive(Debug)]
enum Units {
    Compact(i128),
    Wide(BigInt),
}

/// Decompose a finite value exactly as `significand * 2^exponent`.
/// The signed significand has at most 53 magnitude bits. Both zeros map to
/// `(0, 0)`. Callers preserving signed zero must handle it before decomposition.
///
/// # Arguments
///
/// * `value` - Validated finite binary64 observation, including subnormals.
pub(crate) fn signed_dyadic(value: f64) -> (i64, i32) {
    debug_assert!(value.is_finite());
    if value == 0.0 {
        return (0, 0);
    }
    let (mant, exp, sign) = num_traits::Float::integer_decode(value);
    ((mant as i64) * i64::from(sign), i32::from(exp))
}

fn term(value: f64, base: i32) -> (i64, i32) {
    let (mant, exp) = signed_dyadic(value);
    (mant, if mant == 0 { 0 } else { exp - base })
}

fn compact_term((mant, shift): (i64, i32)) -> Option<i128> {
    // 53 magnitude bits plus at most 74 shifted bits leave the sign bit free.
    (0..=74).contains(&shift).then(|| i128::from(mant) << shift)
}

fn scaled_fraction(num: BigInt, den: BigInt, exp: i32) -> BigRational {
    if exp >= 0 {
        let scaled = num << (exp as usize);
        if den.is_one() {
            return BigRational::from_integer(scaled);
        }
        BigRational::new(scaled, den)
    } else {
        // Cancel the powers of two by shifting. The search for a common divisor is slow.
        let shared = num
            .trailing_zeros()
            .unwrap_or(u64::MAX)
            .min(u64::from(exp.unsigned_abs()));
        let (num, two) = (
            num >> shared,
            BigInt::from(1) << (u64::from(exp.unsigned_abs()) - shared),
        );
        if den.is_one() {
            return BigRational::new_raw(num, two);
        }
        BigRational::new(num, den * two)
    }
}

impl GridSum {
    /// Include the optional fractional observation when choosing the grid only.
    fn accumulate(values: impl Iterator<Item = f64> + Clone, extra: f64) -> Self {
        let exp = values
            .clone()
            .chain([extra])
            .filter(|&x| x != 0.0)
            .map(|x| signed_dyadic(x).1)
            .min()
            .unwrap_or(0);
        let terms = values.map(|x| term(x, exp));
        let small = terms
            .clone()
            .try_fold(0_i128, |sum, t| sum.checked_add(compact_term(t)?));
        let total = match small {
            Some(value) => Units::Compact(value),
            None => Units::Wide(
                terms
                    .map(|(m, shift)| BigInt::from(m) << (shift as usize))
                    .sum(),
            ),
        };
        Self { total, exp }
    }

    fn units(&self) -> BigInt {
        match &self.total {
            Units::Compact(sum) => BigInt::from(*sum),
            Units::Wide(sum) => sum.clone(),
        }
    }

    fn excluding(&self, value: f64, copies: usize) -> Self {
        let (mant, shift) = term(value, self.exp);
        if let Units::Compact(sum) = self.total
            && let Some(x) = compact_term((mant, shift))
            && let Some(total) = x
                .checked_mul(copies as i128)
                .and_then(|v| sum.checked_sub(v))
        {
            return Self {
                total: Units::Compact(total),
                exp: self.exp,
            };
        }
        // External values can use a finer grid than the original sample.
        let x = BigInt::from(mant) << (shift.max(0) as usize);
        let sum = self.units() << ((-shift).max(0) as usize);
        Self {
            total: Units::Wide(sum - x * BigInt::from(copies)),
            exp: self.exp + shift.min(0),
        }
    }

    // Both integer operands of the division must be representable exactly.
    // The odd significand is at most 2^53 and all counts are validated.
    fn compact_ratio(&self, denominator: usize) -> Option<(f64, i32)> {
        let Units::Compact(numerator) = self.total else {
            return None;
        };
        if numerator == 0 {
            return Some((0.0, 0));
        }
        let shift = numerator.trailing_zeros();
        let odd = numerator >> shift;
        if odd.unsigned_abs() > 1 << 53 {
            return None;
        }
        Some(((odd as f64) / (denominator as f64), self.exp + shift as i32))
    }

    fn ratio(&self, denominator: usize) -> BigRational {
        scaled_fraction(self.units(), BigInt::from(denominator), self.exp)
    }

    fn rounded_ratio(&self, denominator: usize) -> crate::Result<f64> {
        if let Some((q, exp)) = self.compact_ratio(denominator) {
            // At MIN_POSITIVE, a rounded quotient just below the boundary
            // could have rounded again on scaling. Resolve that tie exactly.
            let result = super::ldexp(q, exp);
            if q == 0.0 || (result.is_finite() && result.abs() > f64::MIN_POSITIVE) {
                return Ok(result);
            }
        }
        rational_to_f64(&self.ratio(denominator))
    }
}

/// Exact excess mean of validated, nonempty observations. Retain the exponent
/// through the ratio calculation even when the mean itself is unrepresentable.
#[cold]
pub(super) fn exact_excess_mean(xs: &[f64], reference: f64) -> crate::Result<ScaledFloat> {
    let grid = GridSum::accumulate(xs.iter().copied(), reference).excluding(reference, xs.len());
    if let Some((q, exp)) = grid.compact_ratio(xs.len()) {
        return Ok(ScaledFloat::normalize(q, exp));
    }
    rational_to_scaled_float(&grid.ratio(xs.len()))
}

/// Exact sum with one integer accumulation and no per-observation GCDs.
#[cold]
pub(crate) fn dyadic_sum(values: &[f64]) -> BigRational {
    let grid = GridSum::accumulate(values.iter().copied(), 0.0);
    scaled_fraction(grid.units(), BigInt::one(), grid.exp)
}

/// Exact arithmetic center for refining ambiguous observations on a fitted
/// [`super::CenterScale`] coordinate system.
#[derive(Debug)]
pub struct DyadicCenter {
    grid: GridSum,
    n: usize,
    exp: i32,
}

impl DyadicCenter {
    /// Fit the exact center of a nonempty finite sample.
    ///
    /// # Arguments
    ///
    /// * `values` - Observations in original units, including repeated values.
    /// * `exp` - Binary scale exponent of the fitted center, from −1073 to 1024.
    ///
    /// # Errors
    ///
    /// Rejects invalid exponents, nonfinite data or invalid sample lengths.
    pub fn fit(values: &[f64], exp: i32) -> crate::Result<Self> {
        super::validate_finite_slice(values)?;
        if values.is_empty() || !(-1073..=1024).contains(&exp) {
            return Err(crate::Error::Validation(
                "invalid exact centering sample or exponent".into(),
            ));
        }
        Ok(Self {
            grid: GridSum::accumulate(values.iter().copied(), 0.0),
            n: values.len(),
            exp,
        })
    }

    /// Return `value − mean` in the original units with a separate exponent.
    ///
    /// This retains the sign and significand for subsequent normalization even
    /// when the deviation would overflow or round to zero in binary64. The
    /// coordinate exponent supplied to [`Self::fit`] does not affect the result.
    ///
    /// # Arguments
    ///
    /// * `value` - Finite observation in the same units as the fitted sample.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite input or failure to reconstruct the finite significand.
    pub fn centered_unscaled(&self, value: f64) -> crate::Result<ScaledFloat> {
        super::validate_finite_slice(&[value])?;
        let delta = self.grid.excluding(value, self.n);
        if let Some((q, exp)) = delta.compact_ratio(self.n) {
            return Ok(ScaledFloat::normalize(normalize_zero(-q), exp));
        }
        rational_to_scaled_float(&(-delta.ratio(self.n)))
    }

    /// Round the scaled deviation `(value − mean) × 2^(-exp)` once.
    ///
    /// # Arguments
    ///
    /// * `value` - Finite observation in the sample's original units.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite input, overflow and loss of a nonzero result to zero.
    pub fn centered(&self, value: f64) -> crate::Result<f64> {
        super::validate_finite_slice(&[value])?;
        // Negation is exact, including at the minimum subnormal. Normalize
        // the resulting zero when the observation equals the exact mean.
        let mut delta = self.grid.excluding(value, self.n);
        delta.exp -= self.exp;
        Ok(normalize_zero(-delta.rounded_ratio(self.n)?))
    }
}

/// Exact dot product `Σ lhs[i] * rhs[i]` with one integer accumulation.
#[cold]
pub(crate) fn exact_dot(lhs: &[f64], rhs: &[f64]) -> crate::Result<BigRational> {
    if lhs.len() != rhs.len() {
        return Err(crate::InputError::DimensionMismatch.into());
    }
    super::validate_finite_slice(lhs)?;
    super::validate_finite_slice(rhs)?;
    Ok(dyadic_dot(lhs.iter().zip(rhs).map(|(&a, &b)| (a, b, 0))))
}

/// Exact row reduction for a validated matrix and exponent-separated scores.
/// Both slices must have the same length and finite entries. The caller checks
/// the exponent budget before this reduction allocates any shifted integers.
#[cold]
pub(crate) fn exact_scaled_dot(row: &[f64], scores: &[ScaledFloat]) -> BigRational {
    dyadic_dot(
        row.iter()
            .zip(scores)
            .map(|(&a, &b)| (a, b.significand(), b.exponent())),
    )
}

/// Sum validated products `a * b * 2^shift` on one common integer grid.
pub(in crate::math) fn dyadic_dot(
    terms: impl Iterator<Item = (f64, f64, i32)> + Clone,
) -> BigRational {
    let (sum, exp) = product_units(terms);
    scaled_fraction(sum, BigInt::one(), exp)
}

fn product_units(terms: impl Iterator<Item = (f64, f64, i32)> + Clone) -> (BigInt, i32) {
    let terms = terms.filter(|&(a, b, _)| a != 0.0 && b != 0.0);
    let base_exp = terms
        .clone()
        .map(|(a, b, shift)| signed_dyadic(a).1 + signed_dyadic(b).1 + shift)
        .min();
    let Some(base_exp) = base_exp else {
        return (BigInt::zero(), 0);
    };
    let mut sum = BigInt::zero();
    for (a, b, shift) in terms {
        let (ma, ea) = signed_dyadic(a);
        let (mb, eb) = signed_dyadic(b);
        // A product of two binary64 significands uses at most 106 bits.
        let prod = i128::from(ma) * i128::from(mb);
        let scale = (ea + eb + shift - base_exp) as usize;
        sum += BigInt::from(prod) << scale;
    }
    (sum, base_exp)
}

/// Exact mean with one integer accumulation and no per-observation GCDs.
///
/// # Arguments
///
/// * `whole` - Nonempty, validated finite observations of equal unit weight.
/// * `boundary` - Optional additional observation and the numerator and binary
///   shift of its fractional weight, `(value, numerator, shift)` for a weight
///   of `numerator / 2^shift`.
#[cold]
pub(super) fn dyadic_mean(whole: &[f64], boundary: Option<(f64, u128, u32)>) -> BigRational {
    let (extra, frac_num, frac_shift) = boundary.unwrap_or_default();
    let grid = GridSum::accumulate(whole.iter().copied(), extra);
    let (mant, shift) = term(extra, grid.exp);
    let fraction = BigInt::from(frac_num);
    let numerator =
        (grid.units() << frac_shift) + (BigInt::from(mant) << (shift as usize)) * &fraction;
    let denominator = (BigInt::from(whole.len()) << frac_shift) + fraction;
    scaled_fraction(numerator, denominator, grid.exp)
}

/// Validated observations with lazy exact totals for inclusive and leave-one-out means.
/// The first exact mean request reduces the original observations once.
#[derive(Debug)]
pub struct WeightedTotals {
    pairs: Vec<(f64, f64)>,
    totals: std::sync::OnceLock<WeightSums>,
}

#[derive(Debug)]
enum WeightSums {
    Equal(GridSum),
    Varying { sum: BigRational, mass: BigRational },
}

impl WeightedTotals {
    /// Validate and take ownership of a fixed sample without copying it.
    ///
    /// # Arguments
    ///
    /// * `pairs` - Nonempty (observation, weight) sample with common observation units.
    ///   Weights must be positive and need no normalization.
    ///
    /// # Errors
    ///
    /// Rejects invalid sample sizes, nonfinite terms or nonpositive weights.
    pub fn new(pairs: Vec<(f64, f64)>) -> crate::Result<Self> {
        if pairs.is_empty()
            || pairs.len() > super::MAX_EXACT_COUNT
            || pairs
                .iter()
                .any(|&(v, w)| !v.is_finite() || !w.is_finite() || w <= 0.0)
        {
            return Err(crate::Error::Validation(
                "expected finite observations with positive finite weights".into(),
            ));
        }
        Ok(Self {
            pairs,
            totals: std::sync::OnceLock::new(),
        })
    }

    /// Borrow the validated observations and weights in their original order.
    pub fn pairs(&self) -> &[(f64, f64)] {
        &self.pairs
    }

    /// Return the input storage for reuse and discard any computed totals.
    pub fn into_pairs(self) -> Vec<(f64, f64)> {
        self.pairs
    }

    fn fit(&self) -> WeightSums {
        let pairs = &self.pairs;
        let weight = pairs[0].1;
        if pairs.iter().all(|&(_, w)| w.to_bits() == weight.to_bits()) {
            WeightSums::Equal(GridSum::accumulate(pairs.iter().map(|pair| pair.0), 0.0))
        } else {
            let weights = GridSum::accumulate(pairs.iter().map(|pair| pair.1), 0.0);
            WeightSums::Varying {
                sum: dyadic_dot(pairs.iter().map(|&(v, w)| (v, w, 0))),
                mass: scaled_fraction(weights.units(), BigInt::one(), weights.exp),
            }
        }
    }

    /// Compute the weighted mean, optionally subtracting one exact contribution.
    ///
    /// # Arguments
    ///
    /// * `exclude` - Zero-based index of the original pair to omit from this
    ///   calculation alone. Use `None` to include every observation.
    ///
    /// # Errors
    ///
    /// Rejects an invalid index, an empty remaining sample or an unrepresentable mean.
    pub fn mean(&self, exclude: Option<usize>) -> crate::Result<f64> {
        if exclude.is_some_and(|i| i >= self.pairs.len() || self.pairs.len() == 1) {
            return Err(crate::Error::Validation(
                "invalid weighted mean exclusion".into(),
            ));
        }
        let n = self.pairs.len();
        match self.totals.get_or_init(|| self.fit()) {
            WeightSums::Equal(sum) => match exclude {
                None => sum.rounded_ratio(n),
                Some(i) => sum.excluding(self.pairs[i].0, 1).rounded_ratio(n - 1),
            },
            WeightSums::Varying { sum, mass } => {
                let Some(i) = exclude else {
                    return rational_to_f64(&(sum / mass));
                };
                let (v, w) = self.pairs[i];
                let weight = rational(w)?;
                // The validated sample contains at least one other positive
                // weight, so the exact remaining mass is strictly positive.
                rational_to_f64(&((sum - rational(v)? * &weight) / (mass - weight)))
            }
        }
    }
}

/// Exact centered first and second moments of two equal-length series `(x, y)`.
#[derive(Debug, Clone)]
pub struct ExactPair {
    /// Exact arithmetic mean of the `x` series.
    pub mean_x: BigRational,
    /// Exact arithmetic mean of the `y` series.
    pub mean_y: BigRational,
    /// Exact centered sum of squares `Σ (x_i - mean_x)^2`.
    pub sxx: BigRational,
    /// Exact centered cross-product `Σ (x_i - mean_x)(y_i - mean_y)`.
    pub sxy: BigRational,
    /// Exact centered sum of squares `Σ (y_i - mean_y)^2`.
    pub syy: BigRational,
}

/// Convert a finite `f64` into its exact `BigRational` representation.
///
/// # Arguments
///
/// * `value` - Finite IEEE-754 binary64 observation to lift into exact rational arithmetic.
///
/// # Errors
///
/// Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
/// when `value` is `NaN` or infinite.
pub fn rational(value: f64) -> crate::Result<BigRational> {
    if !value.is_finite() {
        return Err(crate::InputError::NonFiniteValue {
            kind: crate::NonFiniteKind::classify(value),
        }
        .into());
    }
    Ok(dyadic_sum(&[value]))
}

// Magnitudes of finite binary64 products need at most 106 significant
// bits. Normalize to a common top bit so tuple order compares products
// exactly, even when their binary64 representations overflow or underflow.
pub(crate) fn product_magnitude(a: f64, b: f64) -> (i32, u128) {
    let (x, e) = signed_dyadic(a);
    let (y, f) = signed_dyadic(b);
    let product = u128::from(x.unsigned_abs()) * u128::from(y.unsigned_abs());
    if product == 0 {
        return (i32::MIN, 0);
    }
    let shift = product.leading_zeros();
    (e + f - shift as i32, product << shift)
}

/// Enforce the same precision ceiling during accumulation and reconstruction.
fn check_ratio_budget(width: u64, work: u64) -> crate::Result<()> {
    const MAX_LIMB_BITS: u64 = 65_536;
    const MAX_BIT_WORK: u64 = 512_000_000;
    if width > MAX_LIMB_BITS || work > MAX_BIT_WORK {
        return Err(crate::Error::Validation(
            "exact centering exceeds precision budget".into(),
        ));
    }
    Ok(())
}

// Add one reduced quotient to a potentially much wider reduced total.
// For a/b + c/d, let g = gcd(b,d). The numerator a(d/g) + c(b/g)
// is coprime to both b/g and d/g, so only factors of g can cancel.
// Take remainders first to keep both GCDs within the input's bit width.
fn add_quotient(total: BigRational, term: BigRational) -> BigRational {
    let (a, b) = total.into_raw();
    let (c, d) = term.into_raw();
    let common = (&b % &d).gcd(&d);
    let left = b / &common;
    let numerator = a * (&d / &common) + c * &left;
    let cancel = (&numerator % &common).gcd(&common);
    BigRational::new_raw(numerator / &cancel, left * (d / cancel))
}

/// Center finite quotients exactly and scale by their range before rounding.
///
/// This is the cold path for a partition whose ratios cannot be distinguished
/// reliably after binary64 division. A constant partition returns zeros.
///
/// # Arguments
///
/// * `pairs` - Ordered (numerator, positive denominator) pairs in common units.
///
/// # Errors
///
/// Returns an error for invalid pairs, excessive rational work or a nonzero
/// centered coordinate that cannot be represented after scaling.
#[cold]
pub fn centered_ratios(pairs: &[(f64, f64)]) -> crate::Result<Vec<f64>> {
    normalized_ratios(pairs, false)
}

/// Center finite quotients and divide by the sum of absolute deviations.
///
/// The mean and normalization stay rational until the final rounding of
/// each coordinate. Constant quotients produce all zeros.
///
/// # Arguments
///
/// * `pairs` - Ordered numerators and strictly positive denominators in common units.
///
/// # Errors
///
/// Rejects invalid pairs, excessive exact arithmetic work and a nonzero
/// normalized coordinate that rounds to zero.
#[cold]
pub fn unit_gross_ratios(pairs: &[(f64, f64)]) -> crate::Result<Vec<f64>> {
    normalized_ratios(pairs, true)
}

fn normalized_ratios(pairs: &[(f64, f64)], unit_gross: bool) -> crate::Result<Vec<f64>> {
    let Some(&(num, den)) = pairs.first() else {
        return Ok(Vec::new());
    };
    if pairs
        .iter()
        .any(|&(n, d)| !n.is_finite() || !d.is_finite() || d <= 0.0)
    {
        return Err(crate::Error::Validation(
            "expected finite ratios with positive denominators".into(),
        ));
    }
    // Positive denominators preserve the sign of each nonzero numerator.
    // Both signed zeros describe the same zero ratio.
    if pairs.iter().all(|&(n, d)| {
        if num == 0.0 {
            n == 0.0
        } else {
            num.is_sign_negative() == n.is_sign_negative()
                && product_magnitude(num, d) == product_magnitude(n, den)
        }
    }) {
        return Ok(vec![0.0; pairs.len()]);
    }
    // A common divisor cancels under either normalization. In particular,
    // rank and raw-signal portfolios use 1.
    if pairs.iter().all(|&(_, d)| d.to_bits() == den.to_bits()) {
        let values: Vec<_> = pairs.iter().map(|&(x, _)| x).collect();
        let mean = dyadic_mean(&values, None);
        let scale = if unit_gross {
            let mut gross = BigRational::zero();
            for &x in &values {
                gross += (rational(x)? - &mean).abs();
            }
            gross
        } else {
            let min = values.iter().copied().fold(f64::INFINITY, f64::min);
            let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            rational(max)? - rational(min)?
        };
        return values
            .into_iter()
            .map(|x| rational_to_f64(&((rational(x)? - &mean) / &scale)))
            .collect();
    }
    let ratio = |&(n, d): &(f64, f64)| -> crate::Result<_> { Ok(rational(n)? / rational(d)?) };
    // Summing arbitrary quotients can multiply unrelated odd denominators.
    // Stream the operands, bounding both peak precision and cumulative work.
    let mut total = BigRational::zero();
    let mut min = ratio(&pairs[0])?;
    let mut max = min.clone();
    // The second pass also operates on the final denominator for every
    // coordinate. Budget its full width even if the sum only grew at the end.
    let mut work = 0_u64;
    for pair in pairs {
        let x = ratio(pair)?;
        let bits = total.numer().bits().max(total.denom().bits());
        work = work.saturating_add(bits.max(64));
        check_ratio_budget(bits, work)?;
        if x < min {
            min = x.clone();
        }
        if x > max {
            max = x.clone();
        }
        total = add_quotient(total, x);
    }
    let mean = total / BigInt::from(pairs.len());
    let width = mean.numer().bits().max(mean.denom().bits());
    work = work.saturating_add(width.saturating_mul(pairs.len() as u64));
    check_ratio_budget(width, work)?;
    let scale = if unit_gross {
        // The deviations sum to zero. Twice the positive mass therefore
        // gives the gross without summing fractions with wide denominators.
        let mut positive = BigRational::zero();
        let mut count = 0_usize;
        for pair in pairs {
            let x = ratio(pair)?;
            if x > mean {
                positive = add_quotient(positive, x);
                count += 1;
            }
            let bits = positive.numer().bits().max(positive.denom().bits());
            work = work.saturating_add(bits.max(width).max(64));
            check_ratio_budget(bits, work)?;
        }
        let gross = (positive - &mean * BigInt::from(count)) * BigInt::from(2);
        let bits = gross.numer().bits().max(gross.denom().bits());
        work = work.saturating_add(bits.saturating_mul(pairs.len() as u64));
        check_ratio_budget(bits, work)?;
        gross
    } else {
        max - min
    };
    pairs
        .iter()
        .map(|pair| {
            // Only conversion follows. The scale is strictly positive and
            // reducing this potentially wide fraction cannot change rounding.
            let (n, d) = ratio(pair)?.into_raw();
            let delta = n * mean.denom() - mean.numer() * &d;
            rational_to_f64(&BigRational::new_raw(
                delta * scale.denom(),
                d * mean.denom() * scale.numer(),
            ))
        })
        .collect()
}

/// Compute exact binary64-rational means and centered sums of squares/products
/// for two nonempty equal-length finite series `(x, y)`.
///
/// # Arguments
///
/// * `x` - Predictor / first observation series; all entries must be finite.
/// * `y` - Response / second observation series; must match `x.len()` and be finite.
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if `x` and `y` differ in length or are empty.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   if any observation in `x` or `y` is non-finite.
pub fn exact_pair(x: &[f64], y: &[f64]) -> crate::Result<ExactPair> {
    if x.len() != y.len() || x.is_empty() {
        return Err(crate::Error::Validation(
            "exact paired statistics require nonempty equal-length arrays".into(),
        ));
    }
    super::validate_finite_slice(x)?;
    super::validate_finite_slice(y)?;
    // Accumulate integers on one binary grid per series and reduce each
    // fraction once. `n * Σab - Σa * Σb` is the centered sum times `n`, so no
    // observation needs its own rational subtraction and GCD.
    let n = BigInt::from(x.len());
    let sum_x = GridSum::accumulate(x.iter().copied(), 0.0);
    let sum_y = GridSum::accumulate(y.iter().copied(), 0.0);
    let (total_x, total_y) = (sum_x.units(), sum_y.units());
    let centered = |a: &[f64], b: &[f64], totals: BigInt, exp: i32| {
        let (products, base) = product_units(a.iter().zip(b).map(|(&a, &b)| (a, b, 0)));
        // Every product lies on the product grid of the two series. An empty
        // product sum is zero, for which the shift is irrelevant.
        let products = products << ((base - exp).max(0) as usize);
        scaled_fraction(products * &n - totals, n.clone(), exp)
    };
    let (ex, ey) = (sum_x.exp, sum_y.exp);
    Ok(ExactPair {
        mean_x: sum_x.ratio(x.len()),
        mean_y: sum_y.ratio(y.len()),
        sxx: centered(x, x, &total_x * &total_x, 2 * ex),
        sxy: centered(x, y, &total_x * &total_y, ex + ey),
        syy: centered(y, y, &total_y * &total_y, 2 * ey),
    })
}

/// Round an exact `BigRational` to `f64`, rejecting overflow and nonzero underflow.
///
/// # Arguments
///
/// * `value` - Exact rational value to convert to a finite IEEE-754 binary64 number.
///
/// # Errors
///
/// Returns [`crate::Error::Internal`] if `value` cannot be converted to a finite
/// `f64` or if a mathematically nonzero `value` underflows to zero.
pub fn rational_to_f64(value: &BigRational) -> crate::Result<f64> {
    let rounded = value.to_f64().ok_or_else(|| {
        crate::Error::Internal("exact statistical result could not be reconstructed".into())
    })?;
    if !rounded.is_finite()
        || (rounded.classify() == std::num::FpCategory::Zero && !value.is_zero())
    {
        return Err(crate::Error::Internal(
            "requested statistical result is outside the nonzero finite binary64 range".into(),
        ));
    }
    Ok(rounded)
}

/// Round the significand of an exact fraction without materializing its scale.
///
/// # Arguments
///
/// * `value` - Exact signed fraction in the caller's units. Its binary exponent
///   must fit in an `i32`. Zero is preserved, including for exact cancellation.
pub fn rational_to_scaled_float(value: &BigRational) -> crate::Result<ScaledFloat> {
    if value.is_zero() {
        return Ok(ScaledFloat::new(0.0));
    }
    let exponent =
        i32::try_from(i128::from(value.numer().bits()) - i128::from(value.denom().bits()))
            .map_err(|_| {
                crate::Error::Internal("exact value exceeds the scaled exponent range".into())
            })?;
    let scale = BigInt::one() << exponent.unsigned_abs() as usize;
    let shifted = if exponent < 0 {
        value * scale
    } else {
        value / scale
    };
    Ok(ScaledFloat::normalize(rational_to_f64(&shifted)?, exponent))
}

/// Compute the binary64 square root of a non-negative `BigRational` with exact
/// power-of-two exponent normalization to avoid intermediate overflow/underflow.
///
/// # Arguments
///
/// * `value` - Non-negative exact rational square whose binary64 square root is required.
///
/// # Errors
///
/// Returns [`crate::Error::Internal`] if `value` is negative or if its square
/// root overflows or underflows outside the positive finite binary64 range.
pub fn rational_sqrt(value: &BigRational) -> crate::Result<f64> {
    if value.is_negative() {
        return Err(crate::Error::Internal(
            "negative reconstructed statistical square".into(),
        ));
    }
    sample_root(value.numer().clone(), value.denom().clone(), 0)
}

// For a nonnegative exact sample projection, round the root directly on
// the binary64 lattice. Rounding the square first can change the last bit.
// The square is num / den * 2^scale. Keeping the shared binary
// exponent separate avoids normalization and repeated large GCDs.
fn sample_root(mut num: BigInt, mut den: BigInt, scale: i32) -> crate::Result<f64> {
    if num.is_zero() {
        return Ok(0.0);
    }
    // Original inputs are binary64 with at most 2^53 observations. Even
    // the squared ratio of opposite extremes needs fewer than 10,000 bits.
    let mut log = num.bits() as i32 - den.bits() as i32;
    if (&num << ((-log).max(0) as usize)) < (&den << (log.max(0) as usize)) {
        log -= 1;
    }
    let unbiased_exp = (log + scale).div_euclid(2);
    if !(-1075..=1023).contains(&unbiased_exp) {
        return Err(crate::Error::Internal(
            "sample projection outside the finite nonzero binary64 range".into(),
        ));
    }
    let exp = (unbiased_exp - 52).max(-1074);
    let shift = scale - 2 * exp;
    if shift >= 0 {
        num <<= shift as usize;
    } else {
        den <<= (-shift) as usize;
    }
    let mut units = (&num / &den).sqrt();
    // Compare the exact square with (units + 1/2)^2, including ties at
    // binade boundaries, subnormals and the carry into overflow.
    let twice_mid = (&units << 1_usize) + BigInt::one();
    let gap = (num << 2_usize) - &twice_mid * &twice_mid * den;
    if gap.is_positive() || (gap.is_zero() && units.bit(0)) {
        units += 1;
    }
    // The integer significand has at most 53 bits, or is exactly 2^53.
    let rounded = units.to_f64().map(|u| super::ldexp(u, exp));
    rounded
        .filter(|v| v.is_finite() && *v != 0.0)
        .ok_or_else(|| {
            crate::Error::Internal(
                "sample projection outside the finite nonzero binary64 range".into(),
            )
        })
}

// These are exact integer-grid reductions. No floating raw moments are
// subtracted, and neither the variance nor the mean is rounded here.
fn sample_moments(xs: &[f64], annualization: f64) -> crate::Result<(GridSum, BigInt)> {
    crate::validation::validate_f64_positive(annualization, "observation frequency")?;
    super::validate_finite_slice(xs)?;
    if xs.len() < 2 {
        return Err(crate::Error::Validation(
            "sample dispersion requires two observations".into(),
        ));
    }
    let total = GridSum::accumulate(xs.iter().copied(), 0.0);
    let (squares, exp) = product_units(xs.iter().map(|&x| (x, x, 0)));
    // Same nonzero terms in both grids, so the minimum exponent doubles.
    // S² and nQ can exceed i128 even when S is compact. Widen first.
    debug_assert_eq!(exp, 2 * total.exp);
    let sum = total.units();
    let centered = squares * xs.len() - &sum * &sum;
    Ok((total, centered))
}

// Represent the annual sample variance as numerator / denominator × 2^exp.
// Variance and volatility each round directly to their own output lattice.
fn sample_variance_parts(xs: &[f64], annualization: f64) -> crate::Result<(BigInt, BigInt, i32)> {
    let (total, centered) = sample_moments(xs, annualization)?;
    let (frequency, exp) = term(annualization, 0);
    Ok((
        centered * frequency,
        BigInt::from(xs.len()) * (xs.len() - 1),
        2 * total.exp + exp,
    ))
}

/// Demeaned sample variance with the annualization applied before rounding.
///
/// # Arguments
///
/// * `xs` - At least two equally weighted finite observations in a common unit.
/// * `annualization` - Positive finite number of observations per year. The
///   annual result uses the squared observation unit and the n − 1 divisor.
///
/// # Errors
///
/// Rejects invalid samples or frequencies, overflow and nonzero underflow.
pub fn sample_variance(xs: &[f64], annualization: f64) -> crate::Result<f64> {
    let (num, den, exp) = sample_variance_parts(xs, annualization)?;
    rational_to_f64(&scaled_fraction(num, den, exp))
}

/// Annualized sample standard deviation with a single final rounding.
///
/// # Arguments
///
/// * `xs` - At least two finite observations in a common unit, with equal weight.
/// * `annualization` - Positive finite observations per year. Applied to the
///   sample variance before taking the square root.
///
/// # Errors
///
/// Rejects invalid samples or frequencies, overflow and nonzero underflow.
#[cold]
pub fn sample_volatility(xs: &[f64], annualization: f64) -> crate::Result<f64> {
    let (num, den, exp) = sample_variance_parts(xs, annualization)?;
    sample_root(num, den, exp)
}

/// Annualized ratio of arithmetic excess to sample dispersion, rounded once.
/// Zero dispersion preserves the sign of the exact excess.
///
/// # Arguments
///
/// * `xs` - At least two finite periodic observations, equally weighted.
/// * `reference` - Finite per-observation cash return in the same units as `xs`.
/// * `annualization` - Positive finite observations per year. The ratio is
///   multiplied by the square root of this frequency.
///
/// # Errors
///
/// Rejects invalid inputs, overflow and nonzero underflow.
#[cold]
pub fn sample_excess_ratio(
    xs: &[f64],
    reference: f64,
    annualization: f64,
) -> crate::Result<super::ScaledRatioOutcome> {
    use super::ScaledRatioOutcome;
    super::validate_finite_slice(&[reference])?;
    let (total, centered) = sample_moments(xs, annualization)?;
    let reward = total.excluding(reference, xs.len());
    let excess = reward.units();
    if centered.is_zero() {
        return Ok(ScaledRatioOutcome::ZeroDispersion {
            numerator_sign: i8::from(excess.is_positive()) - i8::from(excess.is_negative()),
        });
    }
    // Q = sum(x²), S = sum(x), E = S - n * reference, in grid units.
    // The excess grid may be finer than the sample's. Keep its exponent.
    let (frequency, exp) = term(annualization, 0);
    let magnitude = sample_root(
        &excess * &excess * (xs.len() - 1) * frequency,
        centered * xs.len(),
        2 * (reward.exp - total.exp) + exp,
    )?;
    Ok(ScaledRatioOutcome::Finite(if excess.is_negative() {
        -magnitude
    } else {
        magnitude
    }))
}

/// Reconstruct exact binary64-rational Pearson correlation without endpoint clamping.
///
/// Returns `Ok(None)` when either series is constant (`sxx == 0` or `syy == 0`).
///
/// # Arguments
///
/// * `x` - First observation series; must match `y.len()`, be nonempty, and contain only finite values.
/// * `y` - Second observation series; must match `x.len()`, be nonempty, and contain only finite values.
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if `x` and `y` differ in length or are empty.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   if any observation is non-finite.
/// * Returns [`crate::Error::Internal`] if reconstruction overflows, underflows,
///   or yields a magnitude outside `(0.0, 1.0]`.
pub fn pearson(x: &[f64], y: &[f64]) -> crate::Result<Option<f64>> {
    let pair = exact_pair(x, y)?;
    if pair.sxx.is_zero() || pair.syy.is_zero() {
        return Ok(None);
    }
    if pair.sxy.is_zero() {
        return Ok(Some(0.0));
    }
    let square = (&pair.sxy * &pair.sxy) / (&pair.sxx * &pair.syy);
    let mag = rational_sqrt(&square)?;
    if !(0.0..=1.0).contains(&mag) || mag == 0.0 {
        return Err(crate::Error::Internal(format!(
            "exact Pearson reconstruction yielded invalid magnitude {mag}"
        )));
    }
    let signed = if pair.sxy.is_negative() { -mag } else { mag };
    Ok(Some(normalize_zero(signed)))
}

/// Normalized central-moment power sums computed in exact binary64 rationals.
#[derive(Clone, Debug)]
pub struct ExactCentralMoments {
    /// Power-of-two shift exponent applied to normalize magnitudes.
    pub exponent: i32,
    /// Exact observation count `N`.
    pub count: BigRational,
    /// Exact normalized sample mean in `2^-exponent` units.
    pub mean: BigRational,
    /// Exact maximum normalized absolute deviation `max |x_i/2^exp - mean|`.
    /// Zero when all observations are identical.
    pub max_deviation: BigRational,
    /// Exact sum of squared deviations normalized by `max_deviation`.
    pub second: BigRational,
    /// Exact sum of cubed deviations normalized by `max_deviation` (zero when
    /// `shape_order < 3`).
    pub third: BigRational,
    /// Exact sum of fourth-power deviations normalized by `max_deviation` (zero
    /// when `shape_order < 4`).
    pub fourth: BigRational,
}

/// Compute exact binary64-rational normalized central-moment power sums up to
/// `shape_order` (2, 3, or 4).
///
/// # Arguments
///
/// * `xs` - Nonempty finite binary64 observations.
/// * `shape_order` - Highest central moment power to accumulate (`2`, `3`, or `4`).
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   if any observation is non-finite.
/// * Returns [`crate::Error::Validation`] if `xs` is empty.
pub fn exact_central_moments(xs: &[f64], shape_order: u8) -> crate::Result<ExactCentralMoments> {
    if xs.is_empty() {
        return Err(crate::Error::Validation(
            "exact_central_moments requires at least one observation".into(),
        ));
    }
    super::validate_finite_slice(xs)?;
    let magnitude = xs.iter().map(|x| x.abs()).fold(0.0, f64::max);
    let exponent = if magnitude == 0.0 {
        0
    } else {
        (((magnitude.to_bits() >> 52) & 0x7ff) as i32 - 1023).max(-1022)
    };
    // Deviations are the integers `n * x_i - Σx` in units of `2^grid / n`.
    // The unit cancels from every normalized power sum, so each fraction is
    // reduced once instead of once per observation.
    let grid = GridSum::accumulate(xs.iter().copied(), 0.0);
    let total = grid.units();
    let n = BigInt::from(xs.len());
    let deviations: Vec<BigInt> = xs
        .iter()
        .map(|&x| {
            let (mant, shift) = term(x, grid.exp);
            (BigInt::from(mant) << (shift as usize)) * &n - &total
        })
        .collect();
    let largest = deviations
        .iter()
        .map(Signed::abs)
        .max()
        .unwrap_or_else(BigInt::zero);
    let count = BigRational::from_integer(n.clone());
    let mean = scaled_fraction(total, n.clone(), grid.exp - exponent);
    if largest.is_zero() {
        return Ok(ExactCentralMoments {
            exponent,
            count,
            mean,
            max_deviation: BigRational::zero(),
            second: BigRational::zero(),
            third: BigRational::zero(),
            fourth: BigRational::zero(),
        });
    }
    let mut second = BigInt::zero();
    let mut third = BigInt::zero();
    let mut fourth = BigInt::zero();
    for deviation in &deviations {
        let square = deviation * deviation;
        if shape_order >= 3 {
            third += &square * deviation;
        }
        if shape_order >= 4 {
            fourth += &square * &square;
        }
        second += square;
    }
    let normalized = |sum: BigInt, power: u32| BigRational::new(sum, largest.pow(power));
    Ok(ExactCentralMoments {
        exponent,
        count,
        mean,
        second: normalized(second, 2),
        third: normalized(third, 3),
        fourth: normalized(fourth, 4),
        max_deviation: scaled_fraction(largest, n, grid.exp - exponent),
    })
}

/// Reconstruct exact binary64-rational Fisher-adjusted (Type 2 / G1) sample skewness.
///
/// Returns `Ok(None)` when `xs.len() < 3` or all observations are identical.
///
/// # Arguments
///
/// * `xs` - Finite observations whose Fisher G1 skewness is required.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   if any observation is non-finite.
/// * Returns [`crate::Error::Internal`] if reconstruction overflows or underflows
///   a nonzero result outside the finite binary64 range.
pub fn skewness(xs: &[f64]) -> crate::Result<Option<f64>> {
    if xs.len() < 3 {
        for &x in xs {
            let _ = rational(x)?;
        }
        return Ok(None);
    }
    let m = exact_central_moments(xs, 3)?;
    if m.max_deviation.is_zero() {
        return Ok(None);
    }
    if m.third.is_zero() {
        return Ok(Some(0.0));
    }
    // Form G1² before taking the root. Rounding the sample correction
    // and the dispersion separately can move a true underflow above half
    // the smallest subnormal.
    let n = &m.count;
    let adjustment = n / (n - BigInt::from(2));
    let square = adjustment.pow(2) * (n - BigInt::one()) * m.third.pow(2) / m.second.pow(3);
    let magnitude = rational_sqrt(&square)?;
    Ok(Some(if m.third.is_negative() {
        -magnitude
    } else {
        magnitude
    }))
}

/// Reconstruct exact binary64-rational Fisher-adjusted (Type 2 / G2) sample excess kurtosis.
///
/// Uses zero as the normal reference. Returns `Ok(None)` when `xs.len() < 4`
/// or all observations are identical.
///
/// # Arguments
///
/// * `xs` - Finite observations whose Fisher G2 excess kurtosis is required.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   if any observation is non-finite.
/// * Returns [`crate::Error::Internal`] if reconstruction overflows or underflows
///   a nonzero result outside the finite binary64 range.
pub fn excess_kurtosis(xs: &[f64]) -> crate::Result<Option<f64>> {
    if xs.len() < 4 {
        for &x in xs {
            let _ = rational(x)?;
        }
        return Ok(None);
    }
    let m = exact_central_moments(xs, 4)?;
    if m.max_deviation.is_zero() {
        return Ok(None);
    }
    let one = BigRational::one();
    let two = BigRational::from_integer(BigInt::from(2));
    let three = BigRational::from_integer(BigInt::from(3));
    let six = BigRational::from_integer(BigInt::from(6));
    let ratio = &m.count * m.fourth / (&m.second * &m.second);
    let kurt = (&m.count - &one) * ((&m.count + &one) * (ratio - &three) + six)
        / ((&m.count - &two) * (&m.count - &three));
    let value = rational_to_f64(&kurt)?;
    Ok(Some(normalize_zero(value)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::stats::ScaledRatioOutcome::{Finite, ZeroDispersion};

    #[test]
    fn annual_sample_projections_round_only_after_annualization() {
        // Offline Fraction pairwise squared differences and Decimal(160)
        // roots, rounded once to nearest binary64. First three rows follow
        // consecutive evictions of the large observations from W4.
        for (values, cash, frequency, vol, ratio) in [
            (
                [-0.99, 0.02, 1e10, 1.1],
                0.0,
                252.0,
                79372539331.59377,
                7.937253933331351,
            ),
            (
                [0.02, 1e10, 1.1, 0.0],
                0.0,
                252.0,
                79372539328.97447,
                7.9372539343790685,
            ),
            (
                [1e10, 1.1, 0.0, 0.0001220703125],
                0.0,
                252.0,
                79372539329.02707,
                7.937253934358032,
            ),
            (
                [0.0, 1.0, 3.0, 5.0],
                0.1,
                365.25,
                42.37702797507159,
                18.530971555200797,
            ),
        ] {
            assert_eq!(sample_volatility(&values, frequency).unwrap(), vol);
            assert_eq!(
                sample_excess_ratio(&values, cash, frequency).unwrap(),
                Finite(ratio)
            );
        }
        assert_eq!(
            sample_excess_ratio(&[0.01, -0.01, 1e-20], 0., 252.).unwrap(),
            Finite(5.291502622129181e-18)
        );
        assert_eq!(
            sample_excess_ratio(&[0., 1., 2.0000000000000004], 1., 252.).unwrap(),
            Finite(2.349899218380882e-15)
        );
        assert_eq!(
            sample_excess_ratio(&[-1., -1.0000000000000002], 0., 252.).unwrap(),
            Finite(-1.0110556087693914e17)
        );
    }

    #[test]
    fn integer_sample_grid_carries_squares_counts_and_cash_exponents() {
        // Offline Decimal pairwise squared differences, exact binary64
        // inputs. Results agreed at 95 and 1500 digits. On the 2^-52
        // grid 32768² exceeds i128. For [1024,1024,1024,1] the sum
        // of squares fits but multiplication by four exceeds i128.
        for (xs, reference, annualization, volatility, ratio) in [
            (
                &[1., 32768.][..],
                8.077935669463161e-28,
                252.,
                367808.6627772652,
                11.225657299160309,
            ),
            (&[1024., 1024., 1024., 1.][..], 1024., 1., 511.5, -0.5),
            (
                &[1., 1.0000000000000002, 1.0000000000000004][..],
                1.,
                365.25,
                4.243608765190119e-15,
                19.11151485361639,
            ),
            (&[1e100, 1e-100, 0., -1.][..], 1e-120, 1., 5e99, 0.5),
            (&[0.25, 0.75][..], 1e-6, 0.5, 0.25, 0.999998),
        ] {
            assert_eq!(sample_volatility(xs, annualization).unwrap(), volatility);
            assert_eq!(
                sample_excess_ratio(xs, reference, annualization).unwrap(),
                Finite(ratio)
            );
        }
    }

    #[test]
    fn sample_roots_handle_halfway_carries_and_range_limits() {
        // Two observations and frequency 1/2 give half the exact separation.
        // The two midpoints above 1 round in opposite directions to even.
        assert_eq!(
            sample_volatility(&[-1., 1.0000000000000002], 0.5).unwrap(),
            1.
        );
        assert_eq!(
            sample_volatility(&[-1., 1.0000000000000007], 0.5).unwrap(),
            1.0000000000000004
        );
        let u = f64::from_bits(1);
        assert!(sample_volatility(&[0., u], 0.5).is_err());
        assert_eq!(
            sample_volatility(&[0., f64::from_bits(3)], 0.5)
                .unwrap()
                .to_bits(),
            2
        );
        assert_eq!(sample_volatility(&[0., u], 252.).unwrap().to_bits(), 11);
        assert_eq!(
            sample_excess_ratio(&[0., u], 0., 252.).unwrap(),
            Finite(11.224972160321824)
        );
        assert_eq!(
            sample_volatility(&[-f64::MAX, f64::MAX], 0.5).unwrap(),
            f64::MAX
        );
        assert!(sample_volatility(&[-f64::MAX, f64::MAX], 1.).is_err());
        assert!(sample_excess_ratio(&[0., u], 1., 1.).is_err());
        assert!(sample_excess_ratio(&[-f64::MAX, f64::MAX], u, 1.).is_err());
    }

    #[test]
    fn sample_projections_distinguish_zero_dispersion_and_zero_reward() {
        assert_eq!(sample_volatility(&[-0., 0.], 252.).unwrap().to_bits(), 0);
        for (cash, numerator_sign) in [(0., 1), (1., 0), (2., -1)] {
            assert_eq!(
                sample_excess_ratio(&[1., 1.], cash, 252.).unwrap(),
                ZeroDispersion { numerator_sign }
            );
        }
        assert_eq!(
            sample_excess_ratio(&[1., 3.], 2., 252.).unwrap(),
            Finite(0.)
        );
        assert!(sample_excess_ratio(&[0., 1.], f64::NAN, 1.).is_err());
        assert!(sample_volatility(&[0., f64::INFINITY], 1.).is_err());
        assert!(sample_volatility(&[0., 1.], 0.).is_err());
        assert!(sample_volatility(&[1.], 252.).is_err());
    }

    #[test]
    fn excess_mean_keeps_original_terms_through_cancellation_and_scaling() {
        use crate::math::stats::scaled_mean_excess;

        // The first pair cancels exactly. The remaining excess is either
        // zero or one minimum subnormal before division by three.
        let u = f64::from_bits(1);
        assert_eq!(
            scaled_mean_excess(&[f64::MAX, -f64::MAX, 3.0], 1.0, 1.0).unwrap(),
            Some(0.0)
        );
        assert_eq!(
            scaled_mean_excess(&[f64::MAX, -f64::MAX, u], 0.0, 3.0).unwrap(),
            Some(u)
        );
        // A single ulp at two divided by three, rounded to nearest even.
        assert_eq!(
            scaled_mean_excess(&[0.0, 1.0, 2.0000000000000004], 1.0, 1.0).unwrap(),
            Some(1.4802973661668753e-16)
        );
        // The unscaled excess is twice the maximum finite value.
        assert_eq!(
            scaled_mean_excess(&[f64::MAX], -f64::MAX, 0.5).unwrap(),
            Some(f64::MAX)
        );
        assert_eq!(scaled_mean_excess(&[0.0, u], u, 2.0).unwrap(), Some(-u));
    }

    #[test]
    fn exact_ratio_budget_is_inclusive_on_both_axes() {
        assert!(check_ratio_budget(65_536, 512_000_000).is_ok());
        assert!(matches!(
            check_ratio_budget(65_537, 512_000_000),
            Err(crate::Error::Validation(_))
        ));
        assert!(matches!(
            check_ratio_budget(65_536, 512_000_001),
            Err(crate::Error::Validation(_))
        ));
    }

    // Expected values were rounded once from Python Fraction arithmetic on
    // the exact binary64 inputs. The fourth interval ends one ulp above four.
    #[test]
    fn exact_center_retains_scaled_small_deviations() {
        let values = [0.0, 1.0, 2.0, 3.0, 4.000000000000001];
        let large = DyadicCenter::fit(&values, 3).unwrap();
        let small = DyadicCenter::fit(&values, -3).unwrap();
        assert_eq!(large.centered(2.0).unwrap(), -2.2204460492503132e-17);
        assert_eq!(small.centered(2.0).unwrap(), -1.4210854715202005e-15);

        // The subtraction must retain a finer grid than the training data.
        let constant = DyadicCenter::fit(&[2.0, 2.0, 2.0], 1).unwrap();
        assert_eq!(
            constant.centered(2.0000000000000004).unwrap(),
            2.220446049250313e-16
        );
        assert_eq!(constant.centered(2.0).unwrap().to_bits(), 0);
        assert!(constant.centered(f64::INFINITY).is_err());
        assert!(DyadicCenter::fit(&[], 0).is_err());
        assert!(DyadicCenter::fit(&[f64::NAN], 0).is_err());
        assert!(DyadicCenter::fit(&[1.0], 1025).is_err());
        assert!(DyadicCenter::fit(&[1.0], -1074).is_err());
    }

    #[test]
    fn exact_center_handles_wide_grid_and_intermediate_overflow() {
        // Exact Fraction references for a 74-bit alignment with an overflowing
        // count product, a 75-bit alignment and an overflowing partial sum.
        let a = f64::from_bits(0x4490_0000_0000_0000);
        let b = f64::from_bits(0x44a0_0000_0000_0000);
        let at_limit = DyadicCenter::fit(&[a, 1.0, -a], 75).unwrap();
        assert_eq!(at_limit.centered(a).unwrap(), 0.5);
        assert_eq!(at_limit.centered(1.0).unwrap(), 1.764651973446459e-23);
        let wide = DyadicCenter::fit(&[-b, 1.0, b], 76).unwrap();
        assert_eq!(wide.centered(b).unwrap(), 0.5);
        assert_eq!(wide.centered(1.0).unwrap(), 8.823259867232295e-24);
        let split = DyadicCenter::fit(&[a, a, 1.0, -a, -a], 75).unwrap();
        assert_eq!(split.centered(1.0).unwrap(), 2.117582368135751e-23);
    }

    #[test]
    fn exact_center_rounds_halfway_and_rejects_nonzero_underflow() {
        // u is one minimum subnormal. -1.5u rounds to -2u, -0.5u would
        // round to zero, and -0.5u in units of 2u is exactly -0.25.
        let u = f64::from_bits(1);
        let half = DyadicCenter::fit(&[0.0, u], 0).unwrap();
        assert!(half.centered(0.0).is_err());
        let tie = DyadicCenter::fit(&[0.0, f64::from_bits(3)], 0).unwrap();
        assert_eq!(tie.centered(0.0).unwrap().to_bits(), 0x8000_0000_0000_0002);
        let tiny = DyadicCenter::fit(&[0.0, u], -1073).unwrap();
        assert_eq!(tiny.centered(0.0).unwrap(), -0.25);
        assert!(tiny.centered(f64::MAX).is_err());
        let max = DyadicCenter::fit(&[-f64::MAX, f64::MAX], 0).unwrap();
        assert_eq!(max.centered(f64::MAX).unwrap(), f64::MAX);
    }

    #[test]
    fn weighted_mean_rounds_once_at_the_minimum_normal_boundary() {
        // With low = MIN - u, the exact means MIN - u/2, MIN - 2u/3,
        // and MIN - u/3 round to MIN, low and MIN, respectively.
        let low = f64::from_bits(0x000f_ffff_ffff_ffff);
        let high = f64::MIN_POSITIVE;
        let sample =
            WeightedTotals::new(vec![(low, 1.0), (high, 1.0), (low, 1.0), (high, 1.0)]).unwrap();
        assert_eq!(sample.mean(None).unwrap(), high);
        assert_eq!(sample.mean(Some(1)).unwrap(), low);
        assert_eq!(sample.mean(Some(0)).unwrap(), high);

        let zero = DyadicCenter::fit(&[-0.0, 0.0], -1073).unwrap();
        assert_eq!(zero.centered(-0.0).unwrap().to_bits(), 0);
    }

    #[test]
    fn weighted_totals_reuse_the_original_peers_without_rounding() {
        // Removing the dominant member leaves weights 1:3 at levels 10
        // and 30, for a mean of 25. The full result rounds to MAX.
        let dominant = (f64::MAX, f64::MAX);
        let fitted = WeightedTotals::new(vec![(10.0, 1.0), dominant, (30.0, 3.0)]).unwrap();
        assert!(fitted.totals.get().is_none());
        assert!(fitted.mean(Some(3)).is_err());
        assert!(fitted.totals.get().is_none());
        assert_eq!(fitted.mean(Some(1)).unwrap(), 25.0);
        assert!(fitted.totals.get().is_some());
        assert_eq!(fitted.mean(None).unwrap(), f64::MAX);
        assert_eq!(fitted.mean(Some(1)).unwrap(), 25.0);
        let equal = WeightedTotals::new(vec![(10.0, 3.0), (20.0, 3.0), (30.0, 3.0)]).unwrap();
        assert_eq!(equal.mean(None).unwrap(), 20.0);
        assert_eq!(equal.mean(Some(0)).unwrap(), 25.0);
        let wide =
            WeightedTotals::new(vec![(f64::MAX, 1.0), (-f64::MAX, 1.0), (3.0, 1.0)]).unwrap();
        assert_eq!(wide.mean(None).unwrap(), 1.0);
        assert_eq!(wide.mean(Some(2)).unwrap(), 0.0);
    }

    #[test]
    fn weighted_totals_check_admission_mass_and_representability() {
        assert!(WeightedTotals::new(vec![]).is_err());
        assert!(WeightedTotals::new(vec![(1.0, 0.0)]).is_err());
        assert!(WeightedTotals::new(vec![(1.0, f64::INFINITY)]).is_err());
        assert!(WeightedTotals::new(vec![(f64::NAN, 1.0)]).is_err());
        let singleton = WeightedTotals::new(vec![(1.0, 2.0)]).unwrap();
        assert!(singleton.mean(Some(0)).is_err());
        let tiny = WeightedTotals::new(vec![(f64::from_bits(1), 1.0), (0.0, 1.0)]).unwrap();
        assert!(tiny.mean(None).is_err());
        assert!(tiny.mean(Some(2)).is_err());
        let mixed = WeightedTotals::new(vec![(1.0, 1.0), (2.0, 2.0)]).unwrap();
        assert!(mixed.mean(Some(2)).is_err());
    }

    /// Equal ratios have zero centered range. Opposite unit ratios have
    /// mean zero and range two even when their cross-products overflow.
    #[test]
    fn centered_ratios_preserve_sign_and_tie_both_zeros() {
        // 1/6 + 1/3 reduces to 1/2 and then cancels exactly.
        // The centered span is 5/6, so the coordinates are fifths.
        assert_eq!(
            centered_ratios(&[(1.0, 6.0), (1.0, 3.0), (-1.0, 2.0)]).unwrap(),
            [0.2, 0.4, -0.6]
        );
        let u = f64::from_bits(1);
        assert_eq!(
            centered_ratios(&[(-0.0, u), (0.0, f64::MAX)]).unwrap(),
            [0.0, 0.0]
        );
        assert_eq!(
            centered_ratios(&[(-u, u), (-f64::MAX, f64::MAX)]).unwrap(),
            [0.0, 0.0]
        );
        assert_eq!(
            centered_ratios(&[(-f64::MAX, f64::MAX), (1e308, 1e308)]).unwrap(),
            [-0.5, 0.5]
        );
    }

    #[test]
    fn exact_sum_keeps_one_across_integer_accumulator_boundaries() {
        // 2^74 and 2^75. A single aligned 2^74 term fits a signed
        // 128-bit integer, two overflow it and a 75-bit shift is too wide.
        let a = f64::from_bits(0x4490_0000_0000_0000);
        let b = f64::from_bits(0x44a0_0000_0000_0000);
        for values in [
            [a, 1.0, -a, 0.0, 0.0],
            [a, a, 1.0, -a, -a],
            [-b, 1.0, b, 0.0, 0.0],
        ] {
            assert_eq!(sum(&values).expect("finite"), BigRational::one());
        }
    }

    #[test]
    fn exact_sum_retains_tiny_residuals_and_accepts_empty_slices() {
        assert_eq!(sum(&[]).expect("empty sum"), BigRational::zero());
        let u = f64::from_bits(1);
        let xs = [f64::MAX, u, f64::MAX, -f64::MAX, -f64::MAX];
        assert_eq!(sum(&xs).expect("exact sum"), rational(u).expect("finite"));
        assert!(sum(&[1.0, f64::NAN]).is_err());
        assert!(sum(&[f64::INFINITY]).is_err());
    }

    #[test]
    fn paired_and_central_sums_match_offline_fractions() {
        // Python `fractions.Fraction`, from the definitions: subtract the
        // exact mean from every observation, then sum the products.
        let fraction = |text: &str| text.parse::<BigRational>().unwrap();
        for (x, y, expected) in [
            (
                &[0.5, -0.25, 3.0][..],
                &[0.0, 0.125, -1.5][..],
                ["13/12", "-11/24", "139/24", "-73/24", "157/96"],
            ),
            // Grids 60 and 63 binary orders wide, with zero products.
            (
                &[1_099_511_627_776.0, 0.0, -(-20_f64).exp2(), 1.0],
                &[(-30_f64).exp2(), 7.0, 0.0, 8_589_934_592.0],
                [
                    "1152921504607895551/4194304",
                    "9223372044370968577/4294967296",
                    "3987683987352329769378038230242295811/4398046511104",
                    "-10633823974915893025883112047501115391/4503599627370496",
                    "255211775052054563348601081873588813827/4611686018427387904",
                ],
            ),
        ] {
            let pair = exact_pair(x, y).unwrap();
            let actual = [pair.mean_x, pair.mean_y, pair.sxx, pair.sxy, pair.syy];
            assert_eq!(actual, expected.map(fraction));
        }
        for (xs, exponent, expected) in [
            (
                &[0.5, -0.25, 3.0, 0.0][..],
                1,
                ["13/32", "35/32", "244/175", "7128/8575", "230476/214375"],
            ),
            (
                &[1_099_511_627_776.0, 0.0, -(-20_f64).exp2()],
                40,
                [
                    "384307168202282325/1152921504606846976",
                    "768614336404564651/1152921504606846976",
                    "886151997189943916037819043258127702/590767998126629277358546028838751801",
                    "443075998594971958018909521629063850/590767998126629277358546028838751801",
                    "392632681061863185032953018327710274784858208562441099194744141269900402/349006827610545053362624905180186910526028631082194792156297439680743601",
                ],
            ),
        ] {
            let m = exact_central_moments(xs, 4).unwrap();
            assert_eq!(m.exponent, exponent);
            let actual = [m.mean, m.max_deviation, m.second, m.third, m.fourth];
            assert_eq!(actual, expected.map(fraction));
        }
        let constant = exact_central_moments(&[0.006; 6], 4).unwrap();
        assert!(constant.max_deviation.is_zero() && constant.second.is_zero());
        assert!(exact_pair(&[f64::NAN], &[0.0]).is_err());
        assert!(exact_central_moments(&[f64::INFINITY], 2).is_err());
    }

    #[test]
    fn covariance_cancellation_keeps_a_representable_subnormal_correlation() {
        let rho = pearson(&[1e308, 0.0, 1.0], &[0.0, 1.0, -1.0])
            .expect("exact pearson should succeed")
            .expect("non-constant inputs yield correlation");
        // Pearson correlation evaluated with 740-digit Decimal arithmetic
        // on the binary64 inputs, then rounded once to binary64.
        let expected = -8.660254037844386e-309;
        assert!(rho < 0.0);
        assert!((rho - expected).abs() < 1e-14 * expected.abs());
    }
}
