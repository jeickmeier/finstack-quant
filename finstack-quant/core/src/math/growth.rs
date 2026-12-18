//! Compensated compounded growth, explicit terminal state, and range-safe annualization.

use super::stats::normalize_zero;
use super::summation::NeumaierAccumulator;
use crate::{Error, Result};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{Float, One, ToPrimitive};

const EXACT_COMPOUND_MAX_LEN: usize = 2048;
const EXACT_COMPOUND_MAX_BITS: u64 = 65_536;

/// Compounded total return together with its log growth and exact wipeout state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompoundedReturn {
    /// Compounded simple decimal return (`prod(1 + r_i) - 1`), `-1.0` when `terminal` is `true`.
    pub total_return: f64,
    /// Compensated log growth `sum(ln(1 + r_i))`, or `-inf` when `terminal` is `true`.
    pub log_growth: f64,
    /// Whether an exact final `-1.0` terminal wipeout occurred.
    pub terminal: bool,
}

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

#[inline]
fn dd_mul_dd(a_hi: f64, a_lo: f64, b_hi: f64, b_lo: f64) -> (f64, f64) {
    let (p_hi, p_lo) = two_prod(a_hi, b_hi);
    let (s1, e1) = two_sum(a_hi, b_hi);
    let (s2, e2) = two_sum(s1, p_hi);
    let lo = e1 + e2 + p_lo + a_lo * (1.0 + b_hi) + b_lo * (1.0 + a_hi);
    two_sum(s2, lo)
}

#[inline]
fn dd_safe(hi: f64, lo: f64, scale: f64) -> bool {
    if !hi.is_finite() || !lo.is_finite() || hi <= -0.999 || hi.abs() > 1e100 {
        return false;
    }
    if hi == 0.0 && lo == 0.0 {
        return true;
    }
    !(scale > 0.0 && (hi.abs() <= 1e-24 * scale || !hi.is_normal()))
}

#[inline]
fn dd_compound_step(d_hi: f64, d_lo: f64, r: f64) -> Option<(f64, f64)> {
    if r.abs() > 0.5 || d_hi.abs() > 1e100 || d_hi <= -0.999 {
        return None;
    }
    let (new_hi, new_lo) = dd_mul_dd(d_hi, d_lo, r, 0.0);
    let scale = d_hi.abs() + r.abs();
    if !dd_safe(new_hi, new_lo, scale) {
        return None;
    }
    Some((new_hi, new_lo))
}

#[cold]
fn exact_compound_total(returns: &[f64]) -> Option<f64> {
    if returns.len() > EXACT_COMPOUND_MAX_LEN {
        return None;
    }
    let mut num = BigInt::one();
    let mut den_shift: i64 = 0;
    for &r in returns {
        if r == 0.0 {
            continue;
        }
        let (m, e, s) = Float::integer_decode(r);
        let exp = i64::from(e);
        if exp >= 0 {
            let term = BigInt::one()
                + (BigInt::from(m) * i64::from(s)) * (BigInt::one() << (exp as usize));
            num *= term;
        } else {
            let shift = (-exp) as usize;
            let term = (BigInt::one() << shift) + BigInt::from(m) * i64::from(s);
            num *= term;
            den_shift += -exp;
        }
        if num.bits() > EXACT_COMPOUND_MAX_BITS {
            return None;
        }
    }
    let unit = if den_shift >= 0 {
        BigInt::one() << (den_shift as usize)
    } else {
        BigInt::one()
    };
    let diff = if den_shift >= 0 {
        num - unit
    } else {
        (num << ((-den_shift) as usize)) - BigInt::one()
    };
    let ratio = if den_shift > 0 {
        BigRational::new(diff, BigInt::one() << (den_shift as usize))
    } else {
        BigRational::from_integer(diff)
    };
    let out = ratio.to_f64()?;
    out.is_finite().then_some(normalize_zero(out))
}

/// Compensated positive log-growth state with an exact terminal-wipeout flag
/// and a normal-range double-double fast path.
#[derive(Debug, Clone)]
pub struct CompoundedGrowth {
    acc: NeumaierAccumulator,
    abs_log_sum: f64,
    dd_hi: f64,
    dd_lo: f64,
    dd_valid: bool,
    terminal: bool,
    invalid: bool,
    count: usize,
}

impl Default for CompoundedGrowth {
    fn default() -> Self {
        Self::new()
    }
}

impl CompoundedGrowth {
    /// Create a fresh growth state starting at zero log growth (unit wealth).
    #[must_use]
    pub fn new() -> Self {
        Self {
            acc: NeumaierAccumulator::new(),
            abs_log_sum: 0.0,
            dd_hi: 0.0,
            dd_lo: 0.0,
            dd_valid: true,
            terminal: false,
            invalid: false,
            count: 0,
        }
    }

    /// Apply one simple decimal period return `r >= -1.0`.
    ///
    /// Returns in excess of `-1.0` or continuation after an earlier terminal
    /// `-1.0` marks the state invalid.
    ///
    /// # Arguments
    ///
    /// * `r` - Chronological simple decimal period return (`0.01` for `+1%`).
    pub fn step(&mut self, r: f64) {
        if self.invalid || self.terminal || !r.is_finite() || r < -1.0 {
            self.invalid = true;
            return;
        }
        self.count += 1;
        if r <= -1.0 {
            self.terminal = true;
            return;
        }
        let log_r = r.ln_1p();
        self.abs_log_sum += log_r.abs();
        if self.acc.add(log_r).is_err() || !self.abs_log_sum.is_finite() {
            self.invalid = true;
            return;
        }
        if self.dd_valid {
            if let Some((hi, lo)) = dd_compound_step(self.dd_hi, self.dd_lo, r) {
                self.dd_hi = hi;
                self.dd_lo = lo;
            } else {
                self.dd_valid = false;
            }
        }
    }

    /// True if an invalid return or post-wipeout continuation was observed.
    #[must_use]
    pub const fn is_invalid(&self) -> bool {
        self.invalid
    }

    /// True if a valid final terminal wipeout (`-1.0`) was observed.
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        self.terminal
    }

    /// Number of returns applied so far.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    /// Compensated log growth, `-inf` on terminal wipeout, or `NaN` when invalid.
    #[must_use]
    pub fn log_growth(&self) -> f64 {
        if self.invalid {
            f64::NAN
        } else if self.terminal {
            f64::NEG_INFINITY
        } else {
            self.acc.get_total().unwrap_or(f64::NAN)
        }
    }

    /// Complete scalar compounded return without replaying slices; returns `Ok(None)` when empty.
    ///
    /// # Arguments
    ///
    /// * `metric` - Label used in overflow/underflow error messages.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if an invalid return sequence was observed
    /// or [`Error::Internal`] if the final compounded return cannot be represented.
    pub fn finish(&self, metric: &str) -> Result<Option<CompoundedReturn>> {
        if self.invalid {
            return Err(Error::Validation(
                "returns must be finite and greater than -1, except a final terminal -1".into(),
            ));
        }
        if self.count == 0 {
            return Ok(None);
        }
        if self.terminal {
            return Ok(Some(CompoundedReturn {
                total_return: -1.0,
                log_growth: f64::NEG_INFINITY,
                terminal: true,
            }));
        }
        let log_growth = self.acc.get_total()?;
        let total = if self.dd_valid {
            self.dd_hi
        } else {
            log_growth.exp_m1()
        };
        if !total.is_finite() {
            return Err(Error::Internal(format!(
                "{metric} calculation is not representable"
            )));
        }
        Ok(Some(CompoundedReturn {
            total_return: normalize_zero(total),
            log_growth,
            terminal: false,
        }))
    }
}

/// Validate chronological simple return history (`r > -1`, with `-1` allowed only at the end).
///
/// # Arguments
///
/// * `returns` - Chronological simple decimal returns.
///
/// # Errors
///
/// Returns [`Error::Validation`] if any return is non-finite, below `-1.0`,
/// or `-1.0` before the final position.
pub fn validate_return_history(returns: &[f64]) -> Result<()> {
    for (i, &r) in returns.iter().enumerate() {
        if !r.is_finite() || r < -1.0 || (r <= -1.0 && i + 1 != returns.len()) {
            return Err(Error::Validation(format!(
                "return {i} must be finite and greater than -1, except a final terminal -1"
            )));
        }
    }
    Ok(())
}

/// Accumulate log growth and explicit wipeout state without converting total wealth to binary64.
///
/// Use this when annualizing or comparing long horizons whose final `exp_m1(log_growth)`
/// would overflow or round to `-1.0` even though `annualize_log_growth` stays finite.
///
/// # Arguments
///
/// * `returns` - Chronological finite simple decimal returns (`r > -1`, final `-1` allowed).
///
/// # Errors
///
/// Returns [`Error::Validation`] if `returns` violates return domain rules, or
/// [`Error::Internal`] if log-growth accumulation overflows.
pub fn compound_log_growth_with_status(returns: &[f64]) -> Result<Option<(f64, bool)>> {
    validate_return_history(returns)?;
    if returns.is_empty() {
        return Ok(None);
    }
    let mut state = CompoundedGrowth::new();
    for &r in returns {
        state.step(r);
    }
    if state.terminal {
        return Ok(Some((f64::NEG_INFINITY, true)));
    }
    let log_growth = state.acc.get_total()?;
    let near_zero_cancel = state.abs_log_sum > 0.0
        && (log_growth.abs() <= 1e-4 * state.abs_log_sum
            || (state.dd_valid && state.dd_hi.abs() <= 1e-4 * state.abs_log_sum));
    if near_zero_cancel && let Some(exact_total) = exact_compound_total(returns) {
        let exact_log = if exact_total.abs() < 0.5 {
            exact_total.ln_1p()
        } else {
            log_growth
        };
        return Ok(Some((exact_log, false)));
    }
    Ok(Some((log_growth, false)))
}

/// Compound simple returns into a final total return, log growth, and terminal flag.
///
/// Does not materialize intermediate cumulative wealth, so paths whose intermediate
/// wealth would overflow or underflow remain valid when the final return is
/// representable. Resolves opposing-sign cancellation near zero via exact dyadic
/// arithmetic before rounding once to binary64. Returns `Ok(None)` when `returns` is empty.
///
/// # Arguments
///
/// * `returns` - Chronological finite simple decimal returns (`r > -1`, final `-1` allowed).
///
/// # Errors
///
/// Returns [`Error::Validation`] if `returns` violates return domain rules, or
/// [`Error::Internal`] if the final return overflows.
pub fn compound_total_with_status(returns: &[f64]) -> Result<Option<CompoundedReturn>> {
    validate_return_history(returns)?;
    if returns.is_empty() {
        return Ok(None);
    }
    let mut state = CompoundedGrowth::new();
    for &r in returns {
        state.step(r);
    }
    if state.terminal {
        return Ok(Some(CompoundedReturn {
            total_return: -1.0,
            log_growth: f64::NEG_INFINITY,
            terminal: true,
        }));
    }
    let log_growth = state.acc.get_total()?;
    let need_exact = !state.dd_valid
        && (log_growth.abs() <= 1e-4 * state.abs_log_sum
            || state.dd_hi.abs() <= 1e-4 * state.abs_log_sum);
    if !state.dd_valid && !need_exact {
        let total = log_growth.exp_m1();
        if !total.is_finite() {
            return Err(Error::Internal(
                "total return calculation is not representable".into(),
            ));
        }
        return Ok(Some(CompoundedReturn {
            total_return: normalize_zero(total),
            log_growth,
            terminal: false,
        }));
    }
    if state.dd_valid && (state.dd_hi.abs() > 1e-4 * state.abs_log_sum || state.abs_log_sum == 0.0)
    {
        return Ok(Some(CompoundedReturn {
            total_return: normalize_zero(state.dd_hi),
            log_growth,
            terminal: false,
        }));
    }
    if let Some(exact_total) = exact_compound_total(returns) {
        let exact_log = if exact_total.abs() < 0.5 {
            exact_total.ln_1p()
        } else {
            log_growth
        };
        return Ok(Some(CompoundedReturn {
            total_return: exact_total,
            log_growth: exact_log,
            terminal: false,
        }));
    }
    state.finish("total return")
}

/// Compound simple returns into one final decimal total return (`Ok(None)` when empty).
///
/// # Arguments
///
/// * `returns` - Chronological finite simple decimal returns (`r > -1`, final `-1` allowed).
///
/// # Errors
///
/// Propagates [`compound_total_with_status`] validation and numerical errors.
pub fn compound_total(returns: &[f64]) -> Result<Option<f64>> {
    Ok(compound_total_with_status(returns)?.map(|res| res.total_return))
}

/// Compute cumulative compounded returns at every endpoint without a baseline row.
///
/// # Arguments
///
/// * `returns` - Chronological finite simple decimal returns (`r > -1`, final `-1` allowed).
///
/// # Errors
///
/// Returns [`Error::Validation`] for invalid returns or [`Error::Internal`] if any
/// cumulative wealth step overflows or underflows non-zero cancellation.
pub fn compound_cumulative(returns: &[f64]) -> Result<Vec<f64>> {
    validate_return_history(returns)?;
    if returns.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::with_capacity(returns.len());
    let mut acc = NeumaierAccumulator::new();
    let mut abs_log_sum = 0.0_f64;
    let mut d_hi = 0.0_f64;
    let mut d_lo = 0.0_f64;
    let mut dd_valid = true;

    for (i, &r) in returns.iter().enumerate() {
        if r <= -1.0 {
            out.push(-1.0);
            continue;
        }
        let log_r = r.ln_1p();
        abs_log_sum += log_r.abs();
        acc.add(log_r)?;
        if dd_valid {
            if let Some((nh, nl)) = dd_compound_step(d_hi, d_lo, r) {
                d_hi = nh;
                d_lo = nl;
            } else {
                dd_valid = false;
            }
        }
        let total = if dd_valid && d_hi.abs() > 1e-12 * abs_log_sum {
            normalize_zero(d_hi)
        } else {
            let lg = acc.get_total()?;
            if lg.abs() <= 1e-4 * abs_log_sum {
                if let Some(exact) = exact_compound_total(&returns[..=i]) {
                    exact
                } else {
                    lg.exp_m1()
                }
            } else {
                lg.exp_m1()
            }
        };
        if !total.is_finite() {
            return Err(Error::Internal(
                "cumulative return calculation is not representable".into(),
            ));
        }
        out.push(normalize_zero(total));
    }
    Ok(out)
}

/// Annualize accumulated log growth over a positive year fraction using `expm1(log_growth / years)`.
///
/// # Arguments
///
/// * `log_growth` - Accumulated natural log growth (`-inf` when `terminal` is true).
/// * `terminal` - True only for an exact `-1.0` wipeout; yields `-1.0` directly.
/// * `years` - Strictly positive finite elapsed year fraction.
/// * `metric` - Label used in error diagnostics.
///
/// # Errors
///
/// Returns [`Error::Validation`] if `years` is non-finite or non-positive, or
/// [`Error::Internal`] if annualized growth overflows or collapses positive growth.
pub fn annualize_log_growth(
    log_growth: f64,
    terminal: bool,
    years: f64,
    metric: &str,
) -> Result<f64> {
    if !years.is_finite() || years <= 0.0 {
        return Err(Error::Validation(format!(
            "{metric} requires a strictly positive finite year fraction (got {years})"
        )));
    }
    if terminal {
        return Ok(-1.0);
    }
    if !log_growth.is_finite() {
        return Err(Error::Internal(format!(
            "{metric} log growth is not finite"
        )));
    }
    let out = (log_growth / years).exp_m1();
    if !out.is_finite() {
        return Err(Error::Internal(format!(
            "{metric} calculation is not representable"
        )));
    }
    if out == 0.0 && log_growth != 0.0 {
        return Err(Error::Internal(format!("nonzero {metric} underflowed")));
    }
    if out <= -1.0 {
        return Err(Error::Internal(format!(
            "{metric} collapsed positive growth to a terminal loss"
        )));
    }
    Ok(normalize_zero(out))
}

/// Annualize positive-baseline growth `(ending / base)^(1 / years) - 1` without
/// intermediate ratio overflow.
///
/// # Arguments
///
/// * `base` - Strictly positive finite opening level.
/// * `ending` - Non-negative finite ending level (`0.0` yields `-1.0`).
/// * `years` - Strictly positive finite elapsed year fraction.
/// * `metric` - Label used in error diagnostics.
///
/// # Errors
///
/// Returns [`Error::Validation`] for non-finite or out-of-domain inputs, or
/// [`Error::Internal`] if annualization overflows or loses precision.
pub fn annualize_positive_ratio(base: f64, ending: f64, years: f64, metric: &str) -> Result<f64> {
    if !base.is_finite() || base <= 0.0 || !ending.is_finite() || ending < 0.0 {
        return Err(Error::Validation(format!(
            "{metric} requires strictly positive finite base and non-negative finite ending level"
        )));
    }
    if ending == 0.0 {
        if !years.is_finite() || years <= 0.0 {
            return Err(Error::Validation(format!(
                "{metric} requires a strictly positive finite year fraction (got {years})"
            )));
        }
        return Ok(-1.0);
    }
    let log_growth = super::log_ratio::stable_positive_log_ratio(ending, base)?;
    annualize_log_growth(log_growth, false, years, metric)
}
