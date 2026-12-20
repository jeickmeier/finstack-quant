//! Exact binary64 rational R-7 quantiles, quantile ratios and tail means.

use super::exact::{dyadic_mean, rational as binary_rational, rational_to_f64, signed_dyadic};
use super::numerics::pow2_normal;
use super::{MAX_EXACT_COUNT, normalize_zero, validate_finite_slice};
use crate::math::interp::exact_f64_eq;
use crate::math::scaled::ScaledFloat;
use crate::math::summation::{two_prod, two_sum};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

/// Exact dyadic split `count * p = whole + frac_num / 2^frac_shift`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DyadicSplit {
    /// Integer part `floor(count * p)`.
    pub whole: usize,
    /// Odd numerator of the fractional remainder (`0` when `count * p` is an integer).
    pub frac_num: u128,
    /// Binary exponent of the fractional denominator (`0` when `frac_num == 0`).
    pub frac_shift: u32,
}

impl DyadicSplit {
    /// Exact fractional remainder `frac_num / 2^frac_shift` as a [`BigRational`].
    #[must_use]
    pub fn fraction_rational(&self) -> BigRational {
        dyadic_fraction_rational(self.frac_num, self.frac_shift)
    }

    /// Exact total `whole + frac_num / 2^frac_shift` as a [`BigRational`].
    #[must_use]
    pub fn mass_rational(&self) -> BigRational {
        BigRational::from_integer(BigInt::from(self.whole)) + self.fraction_rational()
    }
}

/// Exact dyadic decomposition of `count * p = whole + frac_num / 2^frac_shift`
/// for `0 <= p <= 1` and `count <= 2^53`, computed without heap allocation.
#[inline]
fn split_mass_dyadic(count: usize, p: f64) -> (usize, u128, u32) {
    if count == 0 || p == 0.0 {
        return (0, 0, 0);
    }
    let (sig, exp) = signed_dyadic(p);
    let prod = (count as u128) * u128::from(sig.unsigned_abs());
    let shift = exp.unsigned_abs();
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

/// Exact dyadic split of `count * p` using the supplied binary64 probability.
///
/// Preserves consequential near-integer boundary differences (for example,
/// `10 * 0.9_f64 > 9`) without snapping to decimals or heap-allocating.
///
/// # Arguments
///
/// * `count` - Non-negative item or sample count at most `2^53`.
/// * `p` - Finite probability in `[0.0, 1.0]` evaluated at its exact binary64 value.
///
/// # Errors
///
/// Returns [`crate::Error::Validation`] if `count` exceeds `2^53` or if `p` is
/// non-finite or outside `[0.0, 1.0]`.
pub fn split_dyadic_product(count: usize, p: f64) -> crate::Result<DyadicSplit> {
    if count > MAX_EXACT_COUNT {
        return Err(crate::Error::Validation(format!(
            "Exact dyadic split count {count} exceeds limit {MAX_EXACT_COUNT}"
        )));
    }
    if !p.is_finite() || !(0.0..=1.0).contains(&p) {
        return Err(crate::Error::Validation(format!(
            "Probability must be finite and in [0, 1], got {p}"
        )));
    }
    let (whole, frac_num, frac_shift) = split_mass_dyadic(count, p);
    Ok(DyadicSplit {
        whole,
        frac_num,
        frac_shift,
    })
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
    let (mass_hi, mass_lo) = two_sum(whole_vals.len() as f64, f);
    let mut s0 = 0.0_f64;
    let mut e0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut e1 = 0.0_f64;
    let mut abs_sum = 0.0_f64;
    let (chunks, chunks_rem) = whole_vals.as_chunks::<2>();
    for pair in chunks {
        let a = pair[0];
        let b = pair[1];
        abs_sum += a.abs() + b.abs();
        let (ns0, ne0) = two_sum(s0, a);
        s0 = ns0;
        e0 += ne0;
        let (ns1, ne1) = two_sum(s1, b);
        s1 = ns1;
        e1 += ne1;
    }
    for &v in chunks_rem {
        abs_sum += v.abs();
        let (ns0, ne0) = two_sum(s0, v);
        s0 = ns0;
        e0 += ne0;
    }
    let (sum_hi, sum_e) = two_sum(s0, s1);
    let sum_lo = e0 + e1 + sum_e;
    let (sum_hi, sum_lo) = if let Some(ex) = extra
        && f != 0.0
    {
        let (p_hi, p_lo) = two_prod(ex, f);
        abs_sum += p_hi.abs();
        let (s, e) = two_sum(sum_hi, p_hi);
        two_sum(s, sum_lo + e + p_lo)
    } else {
        two_sum(sum_hi, sum_lo)
    };
    finish_certified_tail_mean(sum_hi, sum_lo, abs_sum, mass_hi, mass_lo, whole_vals.len())
}

#[inline]
fn finish_certified_tail_mean(
    sum_hi: f64,
    sum_lo: f64,
    abs_sum: f64,
    mass_hi: f64,
    mass_lo: f64,
    len: usize,
) -> Option<f64> {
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
    let n_f = (len as f64) + 16.0;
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

fn sample_tail_pivot(values: &[f64], target_k: usize) -> f64 {
    const SAMPLE_LEN: usize = 256;
    let n = values.len();
    let step = n / SAMPLE_LEN;
    let mut sample = [0.0_f64; SAMPLE_LEN];
    let mut idx = 0usize;
    for slot in &mut sample {
        *slot = values[idx];
        idx += step;
    }
    let rank = ((target_k * SAMPLE_LEN) / n + 8).min(SAMPLE_LEN - 1);
    sample.select_nth_unstable_by(rank, f64::total_cmp);
    sample[rank]
}

fn collect_tail_prefix(values: &[f64], need_index: usize) -> Vec<f64> {
    let n = values.len();
    if n >= 512 && need_index.saturating_mul(5) <= n {
        let pivot = sample_tail_pivot(values, need_index);
        let cap = (need_index + (n >> 5) + 32).min(n);
        let mut buf = Vec::with_capacity(cap);
        for &v in values {
            if v <= pivot {
                buf.push(v);
            }
        }
        if buf.len() > need_index {
            return buf;
        }
    }
    values.to_vec()
}

fn tail_mean_from_parts(
    whole_vals: &[f64],
    extra: Option<f64>,
    frac_num: u128,
    frac_shift: u32,
) -> crate::Result<f64> {
    if let Some(val) = try_certified_tail_mean(whole_vals, extra, frac_num, frac_shift) {
        return Ok(normalize_zero(val));
    }
    let boundary = extra.map(|x| (x, frac_num, frac_shift));
    Ok(normalize_zero(rational_to_f64(&dyadic_mean(
        whole_vals, boundary,
    ))?))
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

/// Empirical R-7 quantile of non-empty or empty unsorted observations without mutating `data`.
///
/// Uses tail-prefix selection on large lower-tail queries to avoid copying
/// irrelevant upper observations, matching [`quantile`] bit-for-bit while
/// preserving the caller's slice.
///
/// # Arguments
///
/// * `data` - Finite observations in any order; the slice is not mutated.
/// * `p` - Quantile probability in `[0.0, 1.0]` (R-7 / NumPy linear convention).
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if `p` is non-finite or outside
///   `[0.0, 1.0]`, or if `data.len()` exceeds `2^53`.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `data` is `NaN` or infinite.
/// * Returns [`crate::Error::Internal`] when a nonzero interpolated quantile
///   underflows or overflows binary64 range.
pub fn quantile_copy(data: &[f64], p: f64) -> crate::Result<Option<f64>> {
    if !p.is_finite() || !(0.0..=1.0).contains(&p) {
        return Err(crate::Error::Validation(format!(
            "Quantile probability must be finite and in [0, 1], got {p}"
        )));
    }
    validate_finite_slice(data)?;
    if data.is_empty() {
        return Ok(None);
    }
    if data.len() == 1 {
        return Ok(Some(normalize_zero(data[0])));
    }
    let (lo, frac_num, frac_shift) = split_mass_dyadic(data.len() - 1, p);
    let hi = if frac_num == 0 { lo } else { lo + 1 };
    let mut scratch = collect_tail_prefix(data, hi);
    scratch.select_nth_unstable_by(lo, f64::total_cmp);
    let v_lo = scratch[lo];
    if frac_num == 0 {
        return Ok(Some(normalize_zero(v_lo)));
    }
    let v_hi = scratch[lo + 1..]
        .iter()
        .copied()
        .min_by(f64::total_cmp)
        .ok_or_else(|| crate::Error::Internal("missing upper bracket in quantile_copy".into()))?;
    if exact_f64_eq(v_lo, v_hi) {
        return Ok(Some(normalize_zero(v_lo)));
    }
    let val = match try_certified_interpolate_r7(v_lo, v_hi, frac_num, frac_shift) {
        Some(v) => v,
        None => exact_interpolate_r7_f64(v_lo, v_hi, frac_num, frac_shift)?,
    };
    Ok(Some(normalize_zero(val)))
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
    Ok(Some(quantile_sorted_unchecked(sorted, p)?))
}

fn quantile_sorted_unchecked(sorted: &[f64], p: f64) -> crate::Result<f64> {
    let (lo, frac_num, frac_shift) = split_mass_dyadic(sorted.len() - 1, p);
    let v_lo = sorted[lo];
    if frac_num == 0 {
        return Ok(normalize_zero(v_lo));
    }
    let v_hi = sorted[lo + 1];
    if exact_f64_eq(v_lo, v_hi) {
        return Ok(normalize_zero(v_lo));
    }
    let val = match try_certified_interpolate_r7(v_lo, v_hi, frac_num, frac_shift) {
        Some(v) => v,
        None => exact_interpolate_r7_f64(v_lo, v_hi, frac_num, frac_shift)?,
    };
    Ok(normalize_zero(val))
}

/// Multiple R-7 quantiles on an already-sorted sample, validated once.
///
/// Validates all probabilities in `probabilities` and the finite ascending
/// ordering of `sorted` once, returning `Ok(None)` when `sorted` is empty.
///
/// # Arguments
///
/// * `sorted` - Finite observations sorted in non-decreasing order.
/// * `probabilities` - Quantile probabilities in `[0.0, 1.0]`.
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if any probability is non-finite or
///   outside `[0.0, 1.0]`, if `sorted` is not non-decreasing, or if
///   `sorted.len()` exceeds `2^53`.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `sorted` is `NaN` or infinite.
/// * Returns [`crate::Error::Internal`] when any nonzero requested quantile
///   overflows or underflows binary64 range.
pub fn quantiles_sorted(sorted: &[f64], probabilities: &[f64]) -> crate::Result<Option<Vec<f64>>> {
    for &p in probabilities {
        if !p.is_finite() || !(0.0..=1.0).contains(&p) {
            return Err(crate::Error::Validation(format!(
                "Quantile probability must be finite and in [0, 1], got {p}"
            )));
        }
    }
    validate_finite_slice(sorted)?;
    if sorted.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err(crate::Error::Validation(
            "quantiles_sorted requires observations in non-decreasing order".into(),
        ));
    }
    if sorted.is_empty() {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(probabilities.len());
    for &p in probabilities {
        out.push(quantile_sorted_unchecked(sorted, p)?);
    }
    Ok(Some(out))
}

/// Lower and upper R-7 quantiles for an already sorted sample, validated once.
///
/// Returns `Ok(None)` when `sorted` is empty.
///
/// # Arguments
///
/// * `sorted` - Finite observations sorted in non-decreasing order.
/// * `lower` - Lower quantile probability in `[0.0, 1.0]`.
/// * `upper` - Upper quantile probability in `[lower, 1.0]`.
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if probabilities are invalid or out of
///   order, if `sorted` is not non-decreasing, or if `sorted.len()` exceeds
///   `2^53`.
/// * Returns [`crate::Error::Input`] with [`crate::InputError::NonFiniteValue`]
///   when any observation in `sorted` is `NaN` or infinite.
/// * Returns [`crate::Error::Internal`] when an interpolated endpoint overflows
///   or underflows binary64 range.
pub fn quantile_bounds_sorted(
    sorted: &[f64],
    lower: f64,
    upper: f64,
) -> crate::Result<Option<(f64, f64)>> {
    if !lower.is_finite()
        || !upper.is_finite()
        || !(0.0..=1.0).contains(&lower)
        || !(0.0..=1.0).contains(&upper)
        || lower > upper
    {
        return Err(crate::Error::Validation(format!(
            "Quantile bounds require finite 0 <= lower <= upper <= 1, got [{lower}, {upper}]"
        )));
    }
    validate_finite_slice(sorted)?;
    if sorted.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err(crate::Error::Validation(
            "quantile_bounds_sorted requires observations in non-decreasing order".into(),
        ));
    }
    if sorted.is_empty() {
        return Ok(None);
    }
    Ok(Some((
        quantile_sorted_unchecked(sorted, lower)?,
        quantile_sorted_unchecked(sorted, upper)?,
    )))
}

/// Median and median absolute deviation (MAD) retaining both central observations.
///
/// The displayed midpoint can round to an endpoint. Scoring and filtering
/// therefore use the original endpoints, even for a half-subnormal midpoint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaledMedianMad {
    middle: [f64; 2],
    mad_points: [f64; 2],
    spread: ScaledFloat,
    is_constant: bool,
}

// For a sample point both differences have the same sign. Averaging
// distances avoids ever subtracting a rounded midpoint. Keep a separate
// exponent if the differences overflow or the average is subnormal.
fn midpoint_distance(x: f64, [lo, hi]: [f64; 2]) -> ScaledFloat {
    let a = x - lo;
    let b = x - hi;
    if a.is_finite() && b.is_finite() {
        let d = a.midpoint(b);
        if d.is_normal() || (a == 0.0 && b == 0.0) {
            return ScaledFloat::new(d);
        }
        return ScaledFloat::normalize(a + b, -1);
    }
    let half = x * 0.5;
    ScaledFloat::normalize((half - lo * 0.5).midpoint(half - hi * 0.5), 1)
}

// Merge the two monotone sequences of distances only up to the central
// pair. When two distances tie after subtraction, compare their exact sum.
fn middle_deviations(sorted: &[f64], [lo, hi]: [f64; 2]) -> [f64; 2] {
    let k = sorted.len() / 2;
    let mut left = sorted[..k].iter().rev().copied().peekable();
    let mut right = sorted[k..].iter().copied().peekable();
    let mut points = [lo; 2];
    for _ in 0..=k {
        let take_left = match (left.peek(), right.peek()) {
            (Some(&x), Some(&y)) => {
                let a = lo - x;
                let b = y - hi;
                if a < b {
                    true
                } else if a > b {
                    false
                } else if a == 0.0 {
                    true
                } else {
                    !super::exact::dyadic_sum(&[lo, hi, -x, -y]).is_positive()
                }
            }
            (Some(_), None) => true,
            _ => false,
        };
        if let Some(next) = if take_left { left.next() } else { right.next() } {
            points = [points[1], next];
        }
    }
    if sorted.len() % 2 == 1 {
        [points[1]; 2]
    } else {
        points
    }
}

impl ScaledMedianMad {
    /// Type-7 median rounded to the original binary64 units.
    #[must_use]
    pub fn median(&self) -> f64 {
        normalize_zero(self.middle[0].midpoint(self.middle[1]))
    }

    /// Whether every observation in the fitted sample was identical.
    #[must_use]
    pub const fn is_constant(&self) -> bool {
        self.is_constant
    }

    /// Median absolute deviation in input units.
    ///
    /// # Errors
    ///
    /// Returns a range error if a positive MAD cannot be represented.
    pub fn mad(&self) -> crate::Result<f64> {
        self.spread.checked_value()
    }

    // In doubled units both the center and the individual differences
    // are dyadic, even for the midpoint of adjacent binary64 values.
    fn exact_deviations(&self, value: f64) -> (BigRational, BigRational) {
        let [a, b] = self.middle;
        let dev = |x| super::exact::dyadic_sum(&[x, x, -a, -b]);
        let [x, y] = self.mad_points;
        (dev(value), (dev(x).abs() + dev(y).abs()) / BigInt::from(2))
    }

    /// Compute the signed deviation divided by MAD with a final scale factor.
    ///
    /// Constant samples produce zero. A varying sample with zero MAD
    /// makes the score unavailable. Range checks apply to the final score.
    ///
    /// # Arguments
    ///
    /// * `value` - Finite observation in the fitted sample's units.
    /// * `multiplier` - Finite nonnegative score multiplier, such as the
    ///   normal consistency factor for a robust z-score.
    pub fn standardized_deviation(
        &self,
        value: f64,
        multiplier: f64,
    ) -> crate::Result<Option<f64>> {
        // Preserve the scalar API's first-invalid-input precedence.
        if !value.is_finite() {
            validate_finite_slice(&[value])?;
        }
        self.scorer(multiplier)?(value)
    }

    /// Prepare a reusable score function for a fixed MAD multiplier.
    ///
    /// The returned function accepts a finite observation and uses the same
    /// range and missing-result rules as [Self::standardized_deviation].
    ///
    /// # Arguments
    ///
    /// * `multiplier` - Finite nonnegative factor applied after dividing the
    ///   centered observation by the median absolute deviation.
    pub fn scorer(
        &self,
        multiplier: f64,
    ) -> crate::Result<impl Fn(f64) -> crate::Result<Option<f64>> + '_> {
        validate_finite_slice(&[multiplier])?;
        if multiplier < 0.0 {
            return Err(crate::Error::Validation(
                "negative MAD score multiplier".into(),
            ));
        }
        let factor = ScaledFloat::new(multiplier);
        let spread = self.spread.at_exponent(0);
        Ok(move |value| {
            validate_finite_slice(&[value])?;
            if self.is_constant {
                return Ok(Some(0.0));
            }
            if self.spread.is_zero() {
                return Ok(None);
            }
            let [lo, hi] = self.middle;
            if value > lo && value < hi {
                let (d, mad) = self.exact_deviations(value);
                return rational_to_f64(&(d * binary_rational(multiplier)? / mad)).map(Some);
            }
            // With normal intermediates the separated powers of two are exact
            // and commute with rounding. Keep division before multiplication.
            if spread.is_normal() && self.spread.exponent() >= -1021 {
                let delta = (value - lo).midpoint(value - hi);
                let ratio = delta / spread;
                let result = ratio * multiplier;
                if delta.is_normal()
                    && ratio.abs() > f64::MIN_POSITIVE
                    && result.abs() > f64::MIN_POSITIVE
                    && result.is_finite()
                {
                    return Ok(Some(result));
                }
            }
            let score = midpoint_distance(value, self.middle)
                .div_scaled(self.spread)
                .mul_scaled(factor);
            Ok(Some(normalize_zero(score.checked_value()?)))
        })
    }

    /// Test a strict absolute-deviation band without rounding its width first.
    ///
    /// # Arguments
    ///
    /// * `value` - Finite observation in the fitted sample's units.
    /// * `threshold` - Finite nonnegative width in robust scale units.
    /// * `consistency` - Finite positive factor converting MAD to the chosen scale.
    pub fn exceeds_scaled_threshold(
        &self,
        value: f64,
        threshold: f64,
        consistency: f64,
    ) -> crate::Result<bool> {
        validate_finite_slice(&[value, threshold, consistency])?;
        if threshold < 0.0 || consistency <= 0.0 {
            return Err(crate::Error::Validation(
                "invalid MAD band parameters".into(),
            ));
        }
        if self.is_constant {
            return Ok(false);
        }
        let dev = midpoint_distance(value, self.middle).abs();
        let width = self
            .spread
            .mul_scaled(ScaledFloat::new(threshold))
            .mul_scaled(ScaledFloat::new(consistency));
        if width.is_zero() && (value <= self.middle[0] || value >= self.middle[1]) {
            return Ok(!dev.is_zero());
        }
        let d = dev.at_exponent(width.exponent());
        let w = width.significand();
        if (value <= self.middle[0] || value >= self.middle[1])
            && (d - w).abs() > 8.0 * f64::EPSILON
        {
            return Ok(d > w);
        }
        let (dev, mad) = self.exact_deviations(value);
        Ok(dev.abs() > mad * binary_rational(threshold)? * binary_rational(consistency)?)
    }
}

/// Fit a Type-7 median and MAD for a finite sample, returning None for no rows.
///
/// # Arguments
///
/// * `values` - Unordered observations in a common unit. The input is not mutated.
///
/// # Errors
///
/// Returns an input error for nonfinite observations or an invalid sample size.
pub fn scaled_median_mad(values: &[f64]) -> crate::Result<Option<ScaledMedianMad>> {
    validate_finite_slice(values)?;
    Ok(fit_median_mad(&mut values.to_vec()))
}

/// Fit a Type-7 median and MAD using the caller's sortable workspace.
///
/// # Arguments
///
/// * `values` - Finite observations in one unit. Sorted in ascending total
///   order after validation. An empty slice returns `None`.
pub fn scaled_median_mad_in_place(values: &mut [f64]) -> crate::Result<Option<ScaledMedianMad>> {
    validate_finite_slice(values)?;
    Ok(fit_median_mad(values))
}

fn fit_median_mad(sorted: &mut [f64]) -> Option<ScaledMedianMad> {
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_unstable_by(f64::total_cmp);
    let n = sorted.len();
    let middle = [sorted[(n - 1) / 2], sorted[n / 2]];
    let mad_points = middle_deviations(sorted, middle);
    let [x, y] = mad_points.map(|v| midpoint_distance(v, middle).abs());
    let spread = x.add_scaled(y).mul_scaled(ScaledFloat::new(0.5));
    Some(ScaledMedianMad {
        middle,
        mad_points,
        spread,
        is_constant: exact_f64_eq(sorted[0], sorted[n - 1]),
    })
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
        return Ok(normalize_zero(min_val));
    }
    let need_index = if frac_num != 0 { whole } else { whole - 1 };
    let mut scratch = collect_tail_prefix(data, need_index);
    let extra = if frac_num != 0 {
        scratch.select_nth_unstable_by(whole, f64::total_cmp);
        Some(scratch[whole])
    } else if whole < scratch.len() {
        scratch.select_nth_unstable_by(whole - 1, f64::total_cmp);
        None
    } else {
        None
    };
    tail_mean_from_parts(&scratch[..whole], extra, frac_num, frac_shift)
}

fn empirical_tail_mean_unchecked(sorted: &[f64], p: f64) -> crate::Result<f64> {
    let (whole, frac_num, frac_shift) = split_mass_dyadic(sorted.len(), p);
    if whole == 0 {
        return Ok(normalize_zero(sorted[0]));
    }
    let extra = (frac_num != 0).then(|| sorted[whole]);
    tail_mean_from_parts(&sorted[..whole], extra, frac_num, frac_shift)
}

/// Pair of R-7 quantile and fractional empirical lower-tail mean at `p`.
///
/// Validates `sorted` and `p` once, evaluates the R-7 quantile at rank
/// `(sorted.len() - 1) * p` and the empirical mean of the lowest `p` mass,
/// and checks `tail_mean <= quantile` before returning.
///
/// # Arguments
///
/// * `sorted` - Nonempty finite observations in ascending order.
/// * `p` - Lower-tail probability strictly in `(0, 1]`.
///
/// # Errors
///
/// * Returns [`crate::Error::Validation`] if `sorted` is empty, non-finite, or
///   not sorted ascending, or if `p` is outside `(0, 1]`.
/// * Returns [`crate::Error::Internal`] if either requested estimate overflows
///   or underflows binary64 range or if `tail_mean > quantile`.
pub fn quantile_and_tail_mean_sorted(sorted: &[f64], p: f64) -> crate::Result<(f64, f64)> {
    validate_sorted_sample(sorted)?;
    if !(p > 0.0 && p <= 1.0) {
        return Err(crate::Error::Validation(
            "Empirical tail probability must be in (0, 1]".into(),
        ));
    }
    let q = quantile_sorted_unchecked(sorted, p)?;
    let tail_mean = empirical_tail_mean_unchecked(sorted, p)?;
    if tail_mean > q {
        return Err(crate::Error::Internal(
            "Empirical tail mean exceeds paired R-7 quantile".into(),
        ));
    }
    Ok((q, tail_mean))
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
    empirical_tail_mean_unchecked(sorted, p)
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
    tail_mean_from_parts(&sorted[tail_start..], extra, frac_num, frac_shift)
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
