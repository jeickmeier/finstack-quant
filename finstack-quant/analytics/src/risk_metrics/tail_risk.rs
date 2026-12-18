//! Signed empirical and additive model tail estimates on investment returns.
//!
//! Historical estimates use R-7 VaR and exact fractional empirical ES. Gaussian
//! and classical plug-in Cornish–Fisher quantiles approximate additive sums;
//! their finite outputs may lie below the investment-return lower bound -1.

use crate::returns::validate_history;
use finstack_quant_core::math::stats::exact::{rational, rational_to_f64 as rational_output};
use finstack_quant_core::math::stats::{
    empirical_tail_mean, expected_shortfall as core_expected_shortfall, quantile_ratio,
    quantile_sorted,
};
use finstack_quant_core::validation::validate_tail_confidence;
use finstack_quant_core::{Error, Result};
use num_rational::BigRational;
use num_traits::{Float, Signed, Zero};

const MAX_HORIZON: u64 = (1_u64 << 53) - 1;

fn calculation(message: &str) -> Error {
    Error::Internal(format!("Tail calculation failed: {message}"))
}

fn validate_horizon(horizon_periods: Option<u64>) -> Result<f64> {
    let count = horizon_periods.unwrap_or(1);
    if count == 0 || count > MAX_HORIZON {
        return Err(Error::Validation(
            "horizon_periods must be an integer in 1..=2^53-1".into(),
        ));
    }
    Ok(count as f64)
}

fn historical_sample(returns: &[f64], confidence: f64) -> Result<Vec<f64>> {
    validate_tail_confidence(confidence, "confidence")?;
    validate_history(returns)?;
    let mut data = returns.to_vec();
    data.sort_unstable_by(f64::total_cmp);
    Ok(data)
}

#[inline(always)]
fn cmp_finite_f64(a: &f64, b: &f64) -> core::cmp::Ordering {
    if a < b {
        core::cmp::Ordering::Less
    } else if a > b {
        core::cmp::Ordering::Greater
    } else {
        core::cmp::Ordering::Equal
    }
}

#[inline(always)]
fn normalize_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

#[inline(always)]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    let err = (a - (s - bb)) + (b - bb);
    (s, err)
}

#[inline(always)]
fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    let err = a.mul_add(b, -p);
    (p, err)
}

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

#[inline]
fn pow2_neg(shift: u32) -> Option<f64> {
    if shift > 1022 {
        None
    } else {
        Some(f64::from_bits(((1023 - shift as i32) as u64) << 52))
    }
}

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
    if frac_num >= (1_u128 << 53) {
        return None;
    }
    let scale = pow2_neg(frac_shift)?;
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
fn exact_interpolate_r7(v_lo: f64, v_hi: f64, frac_num: u128, frac_shift: u32) -> Result<f64> {
    let mut denom = BigRational::from_integer(2.into()).pow(frac_shift as i32);
    if frac_num == 0 {
        return Ok(v_lo);
    }
    let num_hi = (frac_num >> 64) as u64;
    let num_lo = frac_num as u64;
    let frac_int = if num_hi == 0 {
        BigRational::from_integer(num_lo.into())
    } else {
        let hi_val =
            BigRational::from_integer(num_hi.into()) * BigRational::from_integer(2.into()).pow(64);
        hi_val + BigRational::from_integer(num_lo.into())
    };
    let frac = frac_int / core::mem::replace(&mut denom, BigRational::zero());
    let one = BigRational::from_integer(1.into());
    let r_lo = rational(v_lo)?;
    let r_hi = rational(v_hi)?;
    let interp = (&one - &frac) * r_lo + frac * r_hi;
    rational_output(&interp)
}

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
        if frac_num >= (1_u128 << 53) {
            return None;
        }
        (frac_num as f64) * pow2_neg(frac_shift)?
    };
    let (mass_hi, mass_lo) = two_sum(whole as f64, f);
    let mut s0 = 0.0_f64;
    let mut e0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut e1 = 0.0_f64;
    let mut abs_sum = 0.0_f64;
    let mut chunks = whole_vals.chunks_exact(2);
    for pair in &mut chunks {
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
    for &v in chunks.remainder() {
        abs_sum += v.abs();
        let (ns0, ne0) = two_sum(s0, v);
        s0 = ns0;
        e0 += ne0;
    }
    let (sum_hi, sum_e) = two_sum(s0, s1);
    let sum_lo = e0 + e1 + sum_e;
    if let Some(ex) = extra
        && f != 0.0
    {
        let (p_hi, p_lo) = two_prod(ex, f);
        abs_sum += p_hi.abs();
        let (s, e) = two_sum(sum_hi, p_hi);
        let (sh, sl) = two_sum(s, sum_lo + e + p_lo);
        return finish_certified_tail_mean(sh, sl, abs_sum, mass_hi, mass_lo, whole_vals.len());
    }
    let (sum_hi, sum_lo) = two_sum(sum_hi, sum_lo);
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

fn sample_tail_pivot(returns: &[f64], target_k: usize) -> f64 {
    const SAMPLE_LEN: usize = 256;
    let n = returns.len();
    let step = n / SAMPLE_LEN;
    let mut sample = [0.0_f64; SAMPLE_LEN];
    let mut idx = 0usize;
    for slot in &mut sample {
        *slot = returns[idx];
        idx += step;
    }
    let rank = ((target_k * SAMPLE_LEN) / n + 8).min(SAMPLE_LEN - 1);
    sample.select_nth_unstable_by(rank, cmp_finite_f64);
    sample[rank]
}

fn collect_tail_prefix(returns: &[f64], need_index: usize) -> Vec<f64> {
    let n = returns.len();
    if n >= 512 && need_index.saturating_mul(5) <= n {
        let pivot = sample_tail_pivot(returns, need_index);
        let cap = (need_index + (n >> 5) + 32).min(n);
        let mut buf = Vec::with_capacity(cap);
        for &v in returns {
            if v <= pivot {
                buf.push(v);
            }
        }
        if buf.len() > need_index {
            return buf;
        }
    }
    returns.to_vec()
}

/// Signed native-period R-7 historical lower quantile on a validated history.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal,
///   already checked by `validate_history`.
/// * `confidence` - Finite tail confidence strictly between 0.5 and 1, already validated.
///
/// # Returns
/// Undefined for empty history; otherwise the signed interpolated observation.
/// Unrepresentable requested estimates return an error.
pub(crate) fn value_at_risk_validated(returns: &[f64], confidence: f64) -> Result<f64> {
    if returns.is_empty() {
        return Ok(f64::NAN);
    }
    if returns.len() == 1 {
        return Ok(normalize_zero(returns[0]));
    }
    let (lo, frac_num, frac_shift) = split_mass_dyadic(returns.len() - 1, 1.0 - confidence);
    let hi = if frac_num == 0 { lo } else { lo + 1 };
    let mut data = collect_tail_prefix(returns, hi);
    data.select_nth_unstable_by(lo, cmp_finite_f64);
    let v_lo = data[lo];
    if frac_num == 0 {
        return Ok(normalize_zero(v_lo));
    }
    let v_hi = data[lo + 1..].iter().copied().fold(f64::INFINITY, f64::min);
    if (v_lo == 0.0 && v_hi == 0.0) || v_lo.to_bits() == v_hi.to_bits() {
        return Ok(normalize_zero(v_lo));
    }
    let val = match try_certified_interpolate_r7(v_lo, v_hi, frac_num, frac_shift) {
        Some(v) => v,
        None => exact_interpolate_r7(v_lo, v_hi, frac_num, frac_shift)?,
    };
    Ok(normalize_zero(val))
}

/// Signed mean of exactly the worst empirical tail mass on a validated history.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal,
///   already checked by `validate_history`.
/// * `confidence` - Finite tail confidence strictly between 0.5 and 1, already validated.
///
/// # Returns
/// Undefined for empty history; numerical failures return an error.
pub(crate) fn expected_shortfall_validated(returns: &[f64], confidence: f64) -> Result<f64> {
    if returns.is_empty() {
        return Ok(f64::NAN);
    }
    let p = 1.0 - confidence;
    let (whole, frac_num, frac_shift) = split_mass_dyadic(returns.len(), p);
    if whole == 0 {
        let min_val = returns.iter().copied().fold(f64::INFINITY, f64::min);
        return Ok(min_val);
    }
    let need_index = if frac_num != 0 { whole } else { whole - 1 };
    let mut data = collect_tail_prefix(returns, need_index);
    let extra = if frac_num != 0 {
        data.select_nth_unstable_by(whole, cmp_finite_f64);
        Some(data[whole])
    } else if whole < data.len() {
        data.select_nth_unstable_by(whole - 1, cmp_finite_f64);
        None
    } else {
        None
    };
    if let Some(val) = try_certified_tail_mean(&data[..whole], extra, whole, frac_num, frac_shift) {
        return Ok(val);
    }
    core_expected_shortfall(returns, confidence)
}

/// Evaluate both selected historical estimators on one sorted active sample.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
/// * `confidence` - Explicit finite tail confidence strictly between 0.5 and 1.
///
/// # Returns
/// Signed R-7 VaR and fractional empirical ES; empty histories yield two NaNs.
pub(crate) fn value_at_risk_and_es(returns: &[f64], confidence: f64) -> Result<(f64, f64)> {
    let data = historical_sample(returns, confidence)?;
    if data.is_empty() {
        return Ok((f64::NAN, f64::NAN));
    }
    let var = quantile_sorted(&data, 1.0 - confidence)?
        .ok_or_else(|| calculation("empty sample after emptiness check"))?;
    let es = empirical_tail_mean(&data, 1.0 - confidence)?;
    if es > var {
        return Err(calculation("empirical ES exceeds the paired R-7 quantile"));
    }
    Ok((var, es))
}

/// Unannualized magnitude ratio of upper and lower R-7 quantiles.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
/// * `confidence` - Explicit finite tail confidence strictly between 0.5 and 1.
///
/// # Returns
/// Undefined for empty history or two zero quantiles; positive infinity for a
/// genuinely zero lower quantile and nonzero upper quantile. Numerical failures error.
pub(crate) fn tail_ratio(returns: &[f64], confidence: f64) -> Result<f64> {
    let data = historical_sample(returns, confidence)?;
    if data.is_empty() {
        return Ok(f64::NAN);
    }
    quantile_ratio(&data, confidence, 1.0 - confidence)
}

struct Moments {
    exponent: i32,
    mean: BigRational,
    sd: f64,
    skew: Option<BigRational>,
    kurt: Option<BigRational>,
}

/// Dimensional quantities remain normalized until a requested final estimate is formed.
fn moments(returns: &[f64], shape_order: u8) -> Result<Moments> {
    let magnitude = returns.iter().map(|x| x.abs()).fold(0.0, f64::max);
    let exponent = if magnitude == 0.0 {
        0
    } else {
        (((magnitude.to_bits() >> 52) & 0x7ff) as i32 - 1023).max(-1022)
    };
    let scale = BigRational::from_integer(2.into()).pow(exponent);
    let data: Vec<BigRational> = returns
        .iter()
        .map(|&x| rational(x).map(|x| x / &scale))
        .collect::<Result<_>>()?;
    let count = BigRational::from_integer(returns.len().into());
    let one = BigRational::from_integer(1.into());
    let two = BigRational::from_integer(2.into());
    let three = BigRational::from_integer(3.into());
    let sum: BigRational = data.iter().cloned().sum();
    let mean = sum / &count;
    let deviations: Vec<BigRational> = data.iter().map(|x| x - &mean).collect();
    let max_deviation = deviations
        .iter()
        .map(Signed::abs)
        .max()
        .unwrap_or_else(BigRational::zero);
    if max_deviation.is_zero() {
        return Ok(Moments {
            exponent,
            mean,
            sd: 0.0,
            skew: None,
            kurt: None,
        });
    }
    // Normalize before reconstructing the bounded dimensional moment. Exact
    // source differences and centered powers avoid both false point masses at
    // high offsets and lost cancellation signs in requested shape estimates.
    let mut second = BigRational::zero();
    let mut third = BigRational::zero();
    let mut fourth = BigRational::zero();
    for deviation in deviations {
        let delta = deviation / &max_deviation;
        let square = &delta * &delta;
        second += &square;
        if shape_order >= 3 {
            third += &square * &delta;
        }
        if shape_order >= 4 {
            fourth += &square * &square;
        }
    }
    let max_deviation = rational_output(&max_deviation)?;
    let variance = rational_output(&(&second / (&count - &one)))?;
    let sd = max_deviation * variance.sqrt();
    if !sd.is_finite() || sd <= 0.0 {
        return Err(calculation("sample dispersion could not be resolved"));
    }
    let skew = if shape_order >= 3 {
        let second_sqrt = rational_output(&second)?.sqrt();
        let n = returns.len() as f64;
        let adjustment = n * (n - 1.0).sqrt() / (n - 2.0);
        Some(third * rational(adjustment)? / (&second * rational(second_sqrt)?))
    } else {
        None
    };
    let kurt = if shape_order >= 4 {
        let ratio = &count * fourth / (&second * &second);
        Some(
            (&count - &one)
                * ((&count + &one) * (ratio - &three) + BigRational::from_integer(6.into()))
                / ((&count - &two) * (&count - &three)),
        )
    } else {
        None
    };
    Ok(Moments {
        exponent,
        mean,
        sd,
        skew,
        kurt,
    })
}

/// Fisher-adjusted Type 2 sample skewness.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
///
/// # Returns
/// Dimensionless shape, undefined below three observations or for constant history.
/// Invalid inputs and numerical failures return an error.
pub(crate) fn skewness(returns: &[f64]) -> Result<f64> {
    validate_history(returns)?;
    Ok(finstack_quant_core::math::stats::exact::skewness(returns)?.unwrap_or(f64::NAN))
}

/// Fisher-adjusted Type 2 excess kurtosis, with zero as the normal reference.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
///
/// # Returns
/// Dimensionless excess shape, undefined below four observations or for constant history.
/// Invalid inputs and numerical failures return an error.
pub(crate) fn kurtosis(returns: &[f64]) -> Result<f64> {
    validate_history(returns)?;
    Ok(finstack_quant_core::math::stats::exact::excess_kurtosis(returns)?.unwrap_or(f64::NAN))
}

fn horizon_quantile(moment: &Moments, z: &BigRational, horizon: f64) -> Result<f64> {
    let mean = &moment.mean * rational(horizon)?;
    let volatility = rational(moment.sd)? * rational(horizon.sqrt())? * z;
    let scale = BigRational::from_integer(2.into()).pow(moment.exponent);
    rational_output(&((mean + volatility) * scale))
}

/// Gaussian signed quantile for an additive whole-observation-period horizon.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
/// * `confidence` - Explicit finite tail confidence strictly between 0.5 and 1.
/// * `horizon_periods` - Whole periods in 1..=2^53-1; omitted means one, independent of dates/frequency.
///
/// # Returns
/// Undefined below two observations; constant history produces its additive point mass.
/// Finite estimates may be below -1. Invalid requests and unrepresentable outputs error.
pub(crate) fn parametric_var(
    returns: &[f64],
    confidence: f64,
    horizon_periods: Option<u64>,
) -> Result<f64> {
    validate_tail_confidence(confidence, "confidence")?;
    let horizon = validate_horizon(horizon_periods)?;
    validate_history(returns)?;
    if returns.len() < 2 {
        return Ok(f64::NAN);
    }
    let moment = moments(returns, 2)?;
    let z =
        finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1.0 - confidence)?;
    horizon_quantile(&moment, &rational(z)?, horizon)
}

fn cf_polynomial(
    z: f64,
    skew: &BigRational,
    kurt: &BigRational,
    horizon: f64,
) -> Result<BigRational> {
    // Use the exact supplied binary coefficients and exact whole-period h.
    // Keeping the sqrt(h) operand rational also preserves consequential
    // scaling residues; no coefficient is rounded away before the gate.
    let skew = skew / rational(horizon.sqrt())?;
    let kurt = kurt / rational(horizon)?;
    let square = &skew * &skew;
    // Integer-scaled derivative: 72*g'(z) = A*z² + B*z + D.
    let a = &kurt * BigRational::from_integer(9.into())
        - &square * BigRational::from_integer(12.into());
    let b = &skew * BigRational::from_integer(24.into());
    let d = BigRational::from_integer(72.into()) - &kurt * BigRational::from_integer(9.into())
        + square * BigRational::from_integer(10.into());
    let discriminant = &a * &d * BigRational::from_integer(4.into()) - &b * &b;
    let zero = BigRational::zero();
    let identity = skew.is_zero() && kurt.is_zero();
    if !identity && (a <= zero || discriminant < zero) {
        return Err(Error::Validation(
            "Cornish–Fisher quantile curve is not globally nondecreasing".into(),
        ));
    }
    let z = rational(z)?;
    // Exact Horner evaluation retains isolated flat points, including z³/3
    // for S=0,K=8, and leaves final representability to the requested Q.
    let cubic = a / BigRational::from_integer(3.into());
    let quadratic = &skew * BigRational::from_integer(12.into());
    let constant = -skew * BigRational::from_integer(12.into());
    Ok((((cubic * &z + quadratic) * &z + d) * z + constant) / BigRational::from_integer(72.into()))
}

/// Classical plug-in CF quantile with an analytic global ordering gate.
///
/// # Arguments
/// * `returns` - Chronological investment simple decimal returns, with -1 only terminal.
/// * `confidence` - Explicit finite tail confidence strictly between 0.5 and 1.
/// * `horizon_periods` - Whole periods in 1..=2^53-1; omitted means one.
///
/// # Returns
/// Undefined below four observations or for constant history. Invalid CF curves
/// and numerical failures error explicitly without estimator substitution. Valid
/// finite outputs use additive return units and may be below -1.
pub(crate) fn cornish_fisher_var(
    returns: &[f64],
    confidence: f64,
    horizon_periods: Option<u64>,
) -> Result<f64> {
    validate_tail_confidence(confidence, "confidence")?;
    let horizon = validate_horizon(horizon_periods)?;
    validate_history(returns)?;
    if returns.len() < 4 {
        return Ok(f64::NAN);
    }
    let moment = moments(returns, 4)?;
    if moment.sd == 0.0 {
        return Ok(f64::NAN);
    }
    let (Some(skew), Some(kurt)) = (&moment.skew, &moment.kurt) else {
        return Err(calculation(
            "required CF moments are unavailable after admission",
        ));
    };
    let z =
        finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1.0 - confidence)?;
    horizon_quantile(&moment, &cf_polynomial(z, skew, kurt, horizon)?, horizon)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cf_value(z: f64, skew: f64, kurt: f64) -> Result<f64> {
        rational_output(&cf_polynomial(z, &rational(skew)?, &rational(kurt)?, 1.0)?)
    }

    #[test]
    fn historical_pair_uses_distinct_accepted_estimators() {
        let mut sample = vec![0.0; 30];
        sample[0] = -0.2;
        sample[1] = -0.1;
        let (var, es) = value_at_risk_and_es(&sample, 0.95).expect("valid sample");
        assert!((var + 0.055).abs() < 1e-14);
        assert!((es + 0.16666666666666666).abs() < 1e-14);
        assert!(es <= var);
        assert_eq!(
            value_at_risk_validated(&[0.01], 0.95).expect("singleton"),
            0.01
        );
    }

    #[test]
    fn requests_are_validated_before_availability() {
        for confidence in [f64::NAN, 0.5, 0.1, 1.0] {
            assert!(parametric_var(&[], confidence, None).is_err());
            assert!(cornish_fisher_var(&[], confidence, None).is_err());
        }
        for horizon in [0, 1_u64 << 53, u64::MAX] {
            assert!(parametric_var(&[], 0.95, Some(horizon)).is_err());
            assert!(cornish_fisher_var(&[], 0.95, Some(horizon)).is_err());
        }
    }

    #[test]
    fn unavailable_shape_is_distinct_from_genuine_zero_shape() {
        assert!(skewness(&[1.0, 2.0]).expect("short").is_nan());
        assert!(kurtosis(&[1.0; 4]).expect("constant").is_nan());
        assert!(
            cornish_fisher_var(&[1.0; 4], 0.95, None)
                .expect("constant")
                .is_nan()
        );
        for exponent in [-600, 0, 600] {
            let scale = 2_f64.powi(exponent);
            let sample = [0.0, scale, 2.0 * scale, 3.0 * scale];
            assert_eq!(skewness(&sample).expect("symmetric"), 0.0);
            assert!((kurtosis(&sample).expect("scaled") + 1.2).abs() < 1e-13);
        }
    }

    #[test]
    fn gaussian_constant_and_model_support_are_preserved() {
        assert_eq!(
            parametric_var(&[-0.75, -0.75], 0.95, Some(2)).expect("point mass"),
            -1.5
        );
        assert!(parametric_var(&[0.01], 0.95, None).expect("short").is_nan());
    }

    #[test]
    fn cf_gate_is_global_and_allows_isolated_flat_points() {
        assert!(cf_value(-1.644853626951, 0.0, 10.0).is_err());
        let z = -1e-10;
        let expected = -3.3333333333333338e-31;
        let actual = cf_value(z, 0.0, 8.0).expect("valid flat point");
        assert!((actual / expected - 1.0).abs() < 1e-15);
        assert_eq!(cf_value(-2.0, 0.0, 0.0).expect("Gaussian identity"), -2.0);
        let mut sample = vec![-0.01; 80];
        sample.extend(vec![0.05; 20]);
        assert!(cornish_fisher_var(&sample, 0.95, None).is_err());
    }

    #[test]
    fn subnormal_joint_ratio_avoids_component_rounding() {
        let u = f64::from_bits(1);
        assert!(value_at_risk_validated(&[0.0, u], 0.75).is_err());
        assert_eq!(
            expected_shortfall_validated(&[0.0, u], 0.75).expect("zero ES"),
            0.0
        );
        assert_eq!(tail_ratio(&[0.0, u], 0.75).expect("joint ratio"), 3.0);
        assert_eq!(
            expected_shortfall_validated(&[u; 5], 0.6).expect("constant subnormal"),
            u
        );
    }

    #[test]
    fn joint_ratio_preserves_a_consequential_subnormal_midpoint_residual() {
        let tiny = f64::from_bits(1);
        let sample = [-0.3333333333333333, -tiny, 0.0, -1.0];
        assert_eq!(tail_ratio(&sample, 0.875).expect("exact joint ratio"), tiny);
    }

    #[test]
    fn skewness_preserves_small_centering_residuals() {
        let tiny = 1e-20;
        let actual = skewness(&[1.0, tiny, -1.0]).expect("terminal valid sample");
        assert!((actual + 3e-20).abs() < 3e-34);
    }

    #[test]
    fn moments_resolve_half_ulp_centers_at_a_large_offset() {
        let epsilon = f64::EPSILON;
        let sample = [1.0, 1.0 + epsilon, 1.0 + 2.0 * epsilon, 1.0 + 3.0 * epsilon];
        assert_eq!(skewness(&sample).expect("symmetric adjacent values"), 0.0);
        assert!((kurtosis(&sample).expect("adjacent values") + 1.2).abs() < 1e-13);
    }

    #[test]
    fn valid_cf_matches_the_selected_polynomial() {
        let sample = [-0.2, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        // R qnorm(.05), sample SD 0.09428090415820634, zero skew
        // and 4.5 unbiased excess kurtosis in the CF expansion.
        let expected = -0.14651632151044916;
        let actual = cornish_fisher_var(&sample, 0.95, None).expect("valid global CF curve");
        assert!((actual - expected).abs() < 1e-14);
    }

    #[test]
    fn terminal_history_is_checked_before_tail_sorting() {
        assert!(validate_history(&[-1.0, 0.01]).is_err());
        assert!(validate_history(&[0.01, -1.0]).is_ok());
        assert!(value_at_risk_validated(&[0.01, -1.0], 0.95).is_ok());
        assert!(skewness(&[f64::INFINITY; 4]).is_err());
    }

    #[test]
    fn validated_tail_risk_matches_joint_estimator_across_lengths() {
        // NumPy linear loss quantiles and decimal fractional lower-tail means.
        // 1e-14 permits binary64 tail-probability rounding.
        for (len, confidence, expected_var, expected_es) in [
            (30, 0.9, -0.1182, -0.1395),
            (30, 0.95, -0.134775, -0.1465),
            (30, 0.99, -0.146955, -0.15),
            (600, 0.9, -0.12014999999999999, -0.13575),
            (600, 0.95, -0.135075, -0.14325),
            (600, 0.99, -0.14701499999999998, -0.14925),
            (1000, 0.9, -0.12014999999999999, -0.13575),
            (1000, 0.95, -0.135075, -0.14325),
            (1000, 0.99, -0.14701499999999998, -0.14925),
        ] {
            let sample: Vec<f64> = (0..len)
                .map(|i| ((i * 37 % 200) as f64 - 100.0) * 0.0015)
                .collect();
            let (joint_var, joint_es) = value_at_risk_and_es(&sample, confidence).unwrap();
            assert!((joint_var - expected_var).abs() < 1e-14);
            assert!((joint_es - expected_es).abs() < 1e-14);
            let actual_var = value_at_risk_validated(&sample, confidence).expect("validated VaR");
            let actual_es =
                expected_shortfall_validated(&sample, confidence).expect("validated ES");
            assert!(
                (actual_var - expected_var).abs() < 1e-14,
                "VaR mismatch at len={len}, conf={confidence}: {actual_var} vs {expected_var}"
            );
            assert!(
                (actual_es - expected_es).abs() < 1e-14,
                "ES mismatch at len={len}, conf={confidence}: {actual_es} vs {expected_es}"
            );
        }
    }
}
