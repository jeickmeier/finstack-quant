//! Exact binary64 rational R-7 quantiles, quantile ratios and tail means.

use super::exact::{rational as binary_rational, rational_to_f64};
use super::numerics::pow2_normal;
use super::{MAX_EXACT_COUNT, normalize_zero, validate_finite_slice};
use crate::math::interp::exact_f64_eq;
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{Float, One, Signed, Zero};

#[inline]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    let err = (a - (s - bb)) + (b - bb);
    (s, err)
}

#[inline]
fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    let err = a.mul_add(b, -p);
    (p, err)
}

/// Exact dyadic decomposition of `count * p = whole + frac_num / 2^frac_shift`
/// for `0 <= p <= 1` and `count <= 2^53`, computed without heap allocation.
#[inline]
fn split_mass_dyadic(count: usize, p: f64) -> (usize, u128, u32) {
    if count == 0 || p == 0.0 {
        return (0, 0, 0);
    }
    let (sig, exp, _) = Float::integer_decode(p);
    let prod = (count as u128) * u128::from(sig);
    let shift = u32::from(exp.unsigned_abs());
    if shift >= 128 {
        let tz = prod.trailing_zeros();
        return (0, prod >> tz, shift - tz);
    }
    let whole = (prod >> shift) as usize;
    let rem = prod & ((1_u128 << shift) - 1);
    if rem == 0 {
        (whole, 0, 0)
    } else {
        let tz = rem.trailing_zeros();
        (whole, rem >> tz, shift - tz)
    }
}

fn dyadic_fraction_rational(frac_num: u128, frac_shift: u32) -> BigRational {
    if frac_num == 0 {
        BigRational::zero()
    } else {
        BigRational::new(
            BigInt::from(frac_num),
            BigInt::one() << (frac_shift as usize),
        )
    }
}

/// Certified double-double R-7 interpolation bit-identical to exact rational evaluation.
#[inline]
fn try_certified_interpolate_r7(
    v_lo: f64,
    v_hi: f64,
    frac_num: u128,
    frac_shift: u32,
) -> Option<f64> {
    if frac_num == 0 {
        return Some(v_lo);
    }
    if frac_num >= (1_u128 << 53) || frac_shift > 1022 {
        return None;
    }
    let scale = pow2_normal(-(frac_shift as i32))?;
    let f = (frac_num as f64) * scale;
    let (omf_hi, omf_lo) = two_sum(1.0, -f);
    let (p1_hi, p1_lo) = two_prod(v_lo, omf_hi);
    let (p2_hi, p2_lo) = two_prod(v_hi, f);
    let (s_hi, s_e) = two_sum(p1_hi, p2_hi);
    let s_lo = s_e + p1_lo + p2_lo + v_lo * omf_lo;
    let (s_hi, s_lo) = two_sum(s_hi, s_lo);
    if !s_hi.is_normal() || !s_lo.is_finite() || s_hi.abs() < 1e-290 || s_hi.abs() > 1e290 {
        return None;
    }
    let err = 64.0 * (f64::EPSILON * f64::EPSILON) * (p1_hi.abs() + p2_hi.abs())
        + 4.0 * f64::EPSILON * s_lo.abs();
    if !err.is_finite() {
        return None;
    }
    let lo_cand = s_hi + (s_lo - err);
    let hi_cand = s_hi + (s_lo + err);
    if lo_cand.is_normal() && lo_cand.to_bits() == hi_cand.to_bits() {
        Some(lo_cand)
    } else {
        None
    }
}

#[cold]
fn exact_interpolate_r7_f64(
    v_lo: f64,
    v_hi: f64,
    frac_num: u128,
    frac_shift: u32,
) -> crate::Result<f64> {
    let frac = dyadic_fraction_rational(frac_num, frac_shift);
    rational_to_f64(&interpolate_r7(v_lo, v_hi, &frac)?)
}

/// Certified double-double empirical tail mean bit-identical to exact rational evaluation.
fn try_certified_tail_mean(
    whole_vals: &[f64],
    extra: Option<f64>,
    whole: usize,
    frac_num: u128,
    frac_shift: u32,
) -> Option<f64> {
    let f = if frac_num == 0 {
        0.0
    } else {
        if frac_num >= (1_u128 << 53) || frac_shift > 1022 {
            return None;
        }
        (frac_num as f64) * pow2_normal(-(frac_shift as i32))?
    };
    let (mass_hi, mass_lo) = two_sum(whole as f64, f);
    let mut sum_hi = 0.0_f64;
    let mut sum_lo = 0.0_f64;
    let mut abs_sum = 0.0_f64;
    for &v in whole_vals {
        abs_sum += v.abs();
        let (s, e) = two_sum(sum_hi, v);
        sum_hi = s;
        sum_lo += e;
    }
    if let Some(ex) = extra
        && f != 0.0
    {
        let (p_hi, p_lo) = two_prod(ex, f);
        abs_sum += p_hi.abs();
        let (s, e) = two_sum(sum_hi, p_hi);
        sum_hi = s;
        sum_lo += e + p_lo;
    }
    let (sum_hi, sum_lo) = two_sum(sum_hi, sum_lo);
    if !sum_hi.is_finite() || !sum_lo.is_finite() || !abs_sum.is_finite() || sum_hi == 0.0 {
        return None;
    }
    let q_hi = sum_hi / mass_hi;
    if !q_hi.is_normal() || q_hi.abs() < 1e-290 || q_hi.abs() > 1e290 {
        return None;
    }
    let (p_hi, p_lo) = two_prod(q_hi, mass_hi);
    let rem = ((sum_hi - p_hi) - p_lo) + sum_lo - q_hi * mass_lo;
    let q_lo = rem / mass_hi;
    if !q_lo.is_finite() {
        return None;
    }
    let n_f = (whole_vals.len() as f64) + 16.0;
    let err = n_f * (f64::EPSILON * f64::EPSILON) * (abs_sum / mass_hi + q_hi.abs()) * 8.0
        + 4.0 * f64::EPSILON * q_lo.abs();
    if !err.is_finite() {
        return None;
    }
    let lo_cand = q_hi + (q_lo - err);
    let hi_cand = q_hi + (q_lo + err);
    if lo_cand.is_normal() && lo_cand.to_bits() == hi_cand.to_bits() {
        Some(lo_cand)
    } else {
        None
    }
}

/// Exact dyadic `BigInt` tail mean with zero per-element GCDs.
#[cold]
fn exact_dyadic_tail_mean(
    whole_vals: &[f64],
    extra: Option<f64>,
    whole: usize,
    frac_num: u128,
    frac_shift: u32,
) -> crate::Result<f64> {
    let mut min_exp: Option<i32> = None;
    for &v in whole_vals {
        if v != 0.0 {
            let (_, exp, _) = Float::integer_decode(v);
            let e = i32::from(exp);
            min_exp = Some(min_exp.map_or(e, |cur| cur.min(e)));
        }
    }
    if let Some(ex) = extra
        && frac_num != 0
        && ex != 0.0
    {
        let (_, exp, _) = Float::integer_decode(ex);
        let e = i32::from(exp) - (frac_shift as i32);
        min_exp = Some(min_exp.map_or(e, |cur| cur.min(e)));
    }
    let Some(base_exp) = min_exp else {
        return Ok(0.0);
    };

    let mut total_num = BigInt::zero();
    for &v in whole_vals {
        if v != 0.0 {
            let (mant, exp, sign) = Float::integer_decode(v);
            let shift = (i32::from(exp) - base_exp) as usize;
            let mut term = BigInt::from(mant) << shift;
            if sign < 0 {
                term = -term;
            }
            total_num += term;
        }
    }
    if let Some(ex) = extra
        && frac_num != 0
        && ex != 0.0
    {
        let (mant, exp, sign) = Float::integer_decode(ex);
        let e = i32::from(exp) - (frac_shift as i32);
        let shift = (e - base_exp) as usize;
        let prod = u128::from(mant) * frac_num;
        let mut term = BigInt::from(prod) << shift;
        if sign < 0 {
            term = -term;
        }
        total_num += term;
    }

    if total_num.is_zero() {
        return Ok(0.0);
    }

    // total = total_num * 2^base_exp; mass = (whole * 2^frac_shift + frac_num) / 2^frac_shift.
    // total / mass = (total_num * 2^(base_exp + frac_shift)) / (whole * 2^frac_shift + frac_num).
    let mass_num = (BigInt::from(whole) << (frac_shift as usize)) + BigInt::from(frac_num);
    let net_exp = base_exp + (frac_shift as i32);
    let ratio = if net_exp >= 0 {
        BigRational::new(total_num << (net_exp as usize), mass_num)
    } else {
        BigRational::new(total_num, mass_num << ((-net_exp) as usize))
    };
    rational_to_f64(&ratio)
}

fn tail_mean_from_parts(
    whole_vals: &[f64],
    extra: Option<f64>,
    whole: usize,
    frac_num: u128,
    frac_shift: u32,
) -> crate::Result<f64> {
    if let Some(val) = try_certified_tail_mean(whole_vals, extra, whole, frac_num, frac_shift) {
        return Ok(val);
    }
    exact_dyadic_tail_mean(whole_vals, extra, whole, frac_num, frac_shift)
}

fn quantile_validated(data: &mut [f64], p: f64) -> crate::Result<Option<f64>> {
    if data.is_empty() {
        return Ok(None);
    }
    let (lo, frac_num, frac_shift) = split_mass_dyadic(data.len() - 1, p);
    data.select_nth_unstable_by(lo, f64::total_cmp);
    let v_lo = data[lo];
    if frac_num == 0 {
        return Ok(Some(normalize_zero(v_lo)));
    }
    data[lo + 1..].select_nth_unstable_by(0, f64::total_cmp);
    let v_hi = data[lo + 1];
    if exact_f64_eq(v_lo, v_hi) {
        return Ok(Some(normalize_zero(v_lo)));
    }
    let val = match try_certified_interpolate_r7(v_lo, v_hi, frac_num, frac_shift) {
        Some(v) => v,
        None => exact_interpolate_r7_f64(v_lo, v_hi, frac_num, frac_shift)?,
    };
    Ok(Some(normalize_zero(val)))
}

/// Empirical quantile via partial sort.
///
/// # Interpolation method
///
/// Returns the `p`-th quantile (`0 <= p <= 1`) using **linear interpolation
/// between adjacent order statistics** — specifically R's `type = 7` /
/// NumPy's default `linear` mode, which computes
///
/// ```text
/// h = (n - 1) · p
/// lo = floor(h), hi = lo + 1
/// result = (1 - (h - lo)) · data[lo] + (h - lo) · data[hi]
/// ```
///
/// Ranks and binary64 weights are evaluated in exact rational arithmetic before
/// the single final conversion back to `f64`, preventing near-integer residual
/// loss and endpoint subtraction overflow on large opposite-signed values.
///
/// # Mutation and cost
///
/// The input slice is **mutated** (partially sorted via
/// [`slice::select_nth_unstable_by`]) to avoid allocation. Cost is
/// expected O(n). Returns `Ok(None)` when `data` is empty after validating `p`.
///
/// # Arguments
///
/// * `data` - Finite observations to partially sort in place. The function
///   mutates their order to avoid allocating a sorted copy.
/// * `p` - Quantile probability in the inclusive `0.0..=1.0` range, using the
///   R-7/NumPy linear interpolation convention.
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if `p` is non-finite or outside
///   `[0.0, 1.0]`, or if `data.len()` exceeds the exact count limit (`2^53`).
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `data` is `NaN` or infinite (checked before
///   partially sorting `data`).
/// * Returns [`crate::Error::Internal`] when a mathematically nonzero
///   interpolated quantile underflows or overflows binary64 range.
pub fn quantile(data: &mut [f64], p: f64) -> crate::Result<Option<f64>> {
    if !p.is_finite() || !(0.0..=1.0).contains(&p) {
        return Err(crate::Error::Validation(format!(
            "Quantile probability must be finite and in [0, 1], got {p}"
        )));
    }
    validate_finite_slice(data)?;
    quantile_validated(data, p)
}

/// Empirical R-7 quantile of data that is already sorted ascending.
///
/// Same estimator as [`quantile`] (`h = (n - 1) · p`, linear interpolation
/// between the bracketing order statistics) for callers that sort once and
/// read several quantiles. Validates finiteness and non-decreasing ordering
/// across the entire slice on every call without mutating `sorted`.
///
/// # Arguments
///
/// * `sorted` - Finite observations sorted in non-decreasing order.
/// * `p` - Quantile probability in the inclusive `0.0..=1.0` range.
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if `p` is non-finite or outside
///   `[0.0, 1.0]`, if `sorted` is not non-decreasing, or if `sorted.len()`
///   exceeds `2^53`.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `sorted` is `NaN` or infinite.
/// * Returns [`crate::Error::Internal`] when a mathematically nonzero
///   interpolated quantile underflows or overflows binary64 range.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::stats::quantile_sorted;
/// # fn main() -> finstack_quant_core::Result<()> {
///
/// let sorted = [1.0, 2.0, 3.0, 4.0];
/// assert_eq!(quantile_sorted(&sorted, 0.5)?, Some(2.5));
/// assert_eq!(quantile_sorted(&sorted, 1.0)?, Some(4.0));
/// assert_eq!(quantile_sorted(&[], 0.5)?, None);
/// # Ok(())
/// # }
/// ```
pub fn quantile_sorted(sorted: &[f64], p: f64) -> crate::Result<Option<f64>> {
    if !p.is_finite() || !(0.0..=1.0).contains(&p) {
        return Err(crate::Error::Validation(format!(
            "Quantile probability must be finite and in [0, 1], got {p}"
        )));
    }
    validate_finite_slice(sorted)?;
    if sorted.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err(crate::Error::Validation(
            "quantile_sorted requires observations in non-decreasing order".into(),
        ));
    }
    if sorted.is_empty() {
        return Ok(None);
    }
    let (lo, frac_num, frac_shift) = split_mass_dyadic(sorted.len() - 1, p);
    let v_lo = sorted[lo];
    if frac_num == 0 {
        return Ok(Some(normalize_zero(v_lo)));
    }
    let v_hi = sorted[lo + 1];
    if exact_f64_eq(v_lo, v_hi) {
        return Ok(Some(normalize_zero(v_lo)));
    }
    let val = match try_certified_interpolate_r7(v_lo, v_hi, frac_num, frac_shift) {
        Some(v) => v,
        None => exact_interpolate_r7_f64(v_lo, v_hi, frac_num, frac_shift)?,
    };
    Ok(Some(normalize_zero(val)))
}

/// Sample median (R-7 0.5-quantile) over finite observations.
///
/// Copies finite observations into a scratch buffer and delegates to
/// [`quantile`] with `p = 0.5`. Returns `Ok(None)` when `xs` is empty.
///
/// # Arguments
///
/// * `xs` - Finite observations whose sample median is required.
///
/// # Errors
///
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `xs` is `NaN` or infinite.
/// * Returns [`crate::Error::Validation`] if `xs.len()` exceeds `2^53`.
/// * Returns [`crate::Error::Internal`] when a nonzero median underflows
///   binary64 range.
pub fn median(xs: &[f64]) -> crate::Result<Option<f64>> {
    validate_finite_slice(xs)?;
    if xs.is_empty() {
        return Ok(None);
    }
    let mut buf = xs.to_vec();
    quantile_validated(&mut buf, 0.5)
}

/// Magnitude ratio of two R-7 quantiles, rounded only after division.
///
/// Both quantiles retain their exact binary-rational rank weights and
/// interpolation values until their magnitude ratio is formed. Individually
/// unrepresentable component quantiles therefore do not prevent a
/// representable requested ratio. This also preserves consequential residuals
/// at the final ratio's rounding boundary. A genuinely zero denominator gives
/// positive infinity for a nonzero numerator, or NaN for two zero quantiles.
///
/// # Arguments
///
/// * `sorted` - Nonempty finite observations in ascending order. Their
///   order is validated, and the slice is not modified.
/// * `numerator_p` - Numerator quantile probability in the inclusive
///   `0.0..=1.0` range, interpreted as its supplied binary64 value.
/// * `denominator_p` - Denominator quantile probability in the inclusive
///   `0.0..=1.0` range, interpreted as its supplied binary64 value.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] for empty, nonfinite or unordered
/// observations, or an invalid probability. Returns
/// [`crate::Error::Internal`] for an unrepresentable requested nonzero finite
/// ratio; arithmetic underflow never creates an observed zero ratio.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::stats::quantile_ratio;
/// let tiny = f64::from_bits(1);
/// assert_eq!(quantile_ratio(&[0.0, tiny], 0.75, 0.25)?, 3.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn quantile_ratio(sorted: &[f64], numerator_p: f64, denominator_p: f64) -> crate::Result<f64> {
    validate_sorted_sample(sorted)?;
    let numerator = quantile_rational(sorted, numerator_p)?.abs();
    let denominator = quantile_rational(sorted, denominator_p)?.abs();
    if denominator.is_zero() {
        return Ok(if numerator.is_zero() {
            f64::NAN
        } else {
            f64::INFINITY
        });
    }
    rational_to_f64(&(numerator / denominator))
}

/// Return the signed mean of the worst fractional tail of an empirical sample.
///
/// # Arguments
/// * `data` - Nonempty finite observations in any order, such as signed
///   simple returns. The result has the observations' units.
/// * `confidence` - Probability strictly between zero and one. The lower
///   tail contains exactly `1 - confidence` of the empirical mass.
///
/// # Errors
/// Returns a validation error for invalid confidence, empty data or nonfinite
/// observations, or a computation error for an unrepresentable result.
pub fn expected_shortfall(data: &[f64], confidence: f64) -> crate::Result<f64> {
    if !(confidence > 0.0 && confidence < 1.0) {
        return Err(crate::Error::Validation(
            "Expected shortfall confidence must be in (0, 1)".into(),
        ));
    }
    if data.is_empty()
        || data.len() > MAX_EXACT_COUNT
        || data.iter().any(|value| !value.is_finite())
    {
        return Err(crate::Error::Validation(
            "A nonempty finite ascending sample is required".into(),
        ));
    }
    let p = 1.0 - confidence;
    if !(p > 0.0 && p <= 1.0) {
        return Err(crate::Error::Validation(
            "Empirical tail probability must be in (0, 1]".into(),
        ));
    }
    let (whole, frac_num, frac_shift) = split_mass_dyadic(data.len(), p);
    if whole == 0 {
        let mut min_val = data[0];
        for &v in &data[1..] {
            if v.total_cmp(&min_val).is_lt() {
                min_val = v;
            }
        }
        return Ok(min_val);
    }
    let mut scratch = data.to_vec();
    let extra = if frac_num != 0 {
        scratch.select_nth_unstable_by(whole, f64::total_cmp);
        Some(scratch[whole])
    } else if whole < scratch.len() {
        scratch.select_nth_unstable_by(whole - 1, f64::total_cmp);
        None
    } else {
        None
    };
    tail_mean_from_parts(&scratch[..whole], extra, whole, frac_num, frac_shift)
}

/// Mean of exactly the lowest `p` mass of an equal-weight empirical sample.
///
/// With `mass = p * sorted.len()`, the calculation includes every observation
/// below `floor(mass)` and exactly the required fraction of the next one.
/// Ties do not expand the tail. Integer counts and supplied binary64 values
/// are evaluated exactly before the final rounding, preserving consequential
/// near-integer mass residuals, cancellation and subnormal observations.
/// This is an empirical tail mean, not an integral of the R-7 quantile curve.
///
/// # Arguments
///
/// * `sorted` - Nonempty finite observations in ascending order. The slice
///   is validated and is not modified; values can be positive or negative.
/// * `p` - Strictly positive selected probability mass, at most `1.0`.
///   A mass smaller than one observation returns the smallest observation.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] for an empty, nonfinite or unordered
/// sample or a probability outside `(0, 1]`. Returns
/// [`crate::Error::Internal`] for an unrepresentable nonzero requested mean.
/// Genuine zero means remain valid; no floor or clipping is applied.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::stats::empirical_tail_mean;
/// assert!((empirical_tail_mean(&[-0.2, -0.1, 0.0], 0.5)? + 1.0 / 6.0).abs() < 1e-15);
/// let tiny = f64::from_bits(1);
/// assert_eq!(empirical_tail_mean(&[tiny; 5], 0.4)?, tiny);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn empirical_tail_mean(sorted: &[f64], p: f64) -> crate::Result<f64> {
    validate_sorted_sample(sorted)?;
    if !(p > 0.0 && p <= 1.0) {
        return Err(crate::Error::Validation(
            "Empirical tail probability must be in (0, 1]".into(),
        ));
    }
    let (whole, frac_num, frac_shift) = split_mass_dyadic(sorted.len(), p);
    if whole == 0 {
        return Ok(sorted[0]);
    }
    let extra = (frac_num != 0).then(|| sorted[whole]);
    tail_mean_from_parts(&sorted[..whole], extra, whole, frac_num, frac_shift)
}

/// Mean of exactly the highest `p` mass of an equal-weight empirical sample.
///
/// Upper-tail twin of [`empirical_tail_mean`] for positive loss distributions.
/// With `mass = p * sorted.len()`, the calculation includes the largest
/// `floor(mass)` observations and exactly the required fraction of the next
/// observation below them. Ties do not expand the tail. Integer counts and
/// supplied binary64 values are evaluated exactly before the final rounding,
/// giving the coherent Acerbi-Tasche empirical Expected Shortfall.
///
/// # Arguments
///
/// * `sorted` - Nonempty finite observations in ascending order. The slice
///   is validated and is not modified.
/// * `p` - Strictly positive selected upper-tail probability mass, at most `1.0`
///   (for example `1.0 - confidence` for loss Expected Shortfall). A mass smaller
///   than one observation returns the largest observation.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] for an empty, nonfinite or unordered
/// sample or a probability outside `(0, 1]`. Returns
/// [`crate::Error::Internal`] for an unrepresentable nonzero requested mean.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::stats::empirical_upper_tail_mean;
/// assert!((empirical_upper_tail_mean(&[0.0, 0.1, 0.2], 0.5)? - 1.0 / 6.0).abs() < 1e-15);
/// assert_eq!(empirical_upper_tail_mean(&[1.0, 2.0, 10.0], 0.1)?, 10.0);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn empirical_upper_tail_mean(sorted: &[f64], p: f64) -> crate::Result<f64> {
    validate_sorted_sample(sorted)?;
    if !(p > 0.0 && p <= 1.0) {
        return Err(crate::Error::Validation(
            "Empirical tail probability must be in (0, 1]".into(),
        ));
    }
    let (whole, frac_num, frac_shift) = split_mass_dyadic(sorted.len(), p);
    if whole == 0 {
        return Ok(sorted[sorted.len() - 1]);
    }
    let tail_start = sorted.len() - whole;
    let extra = (frac_num != 0).then(|| sorted[tail_start - 1]);
    tail_mean_from_parts(&sorted[tail_start..], extra, whole, frac_num, frac_shift)
}

fn validate_sorted_sample(sorted: &[f64]) -> crate::Result<()> {
    if sorted.is_empty()
        || sorted.len() > MAX_EXACT_COUNT
        || sorted.iter().any(|value| !value.is_finite())
        || sorted.windows(2).any(|pair| pair[0] > pair[1])
    {
        return Err(crate::Error::Validation(
            "A nonempty finite ascending sample is required".into(),
        ));
    }
    Ok(())
}

fn interpolate_r7(lower: f64, upper: f64, fraction: &BigRational) -> crate::Result<BigRational> {
    if lower.to_bits() == upper.to_bits() || fraction.is_zero() {
        return binary_rational(lower);
    }
    Ok(binary_rational(lower)? * (BigRational::one() - fraction)
        + binary_rational(upper)? * fraction)
}

fn quantile_rational(sorted: &[f64], p: f64) -> crate::Result<BigRational> {
    if sorted.is_empty() || !(0.0..=1.0).contains(&p) {
        return Err(crate::Error::Validation(
            "R-7 requires observations and a probability in [0, 1]".into(),
        ));
    }
    let (lo, frac_num, frac_shift) = split_mass_dyadic(sorted.len() - 1, p);
    let lower = sorted[lo];
    if frac_num == 0 {
        return binary_rational(lower);
    }
    let fraction = dyadic_fraction_rational(frac_num, frac_shift);
    interpolate_r7(lower, sorted[lo + 1], &fraction)
}
