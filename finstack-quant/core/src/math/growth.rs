//! Compensated compounded growth, explicit terminal state, and range-safe annualization.

// The checked effective-rate API belongs to growth.
pub use super::effective::{compound_rate, periodic_rate, validate_cash};

use super::elementary::{expm1, log1p};
use super::stats::exact::signed_dyadic;
use super::stats::normalize_zero;
use super::summation::{NeumaierAccumulator, two_prod, two_sum};
use crate::{Error, Result};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, ToPrimitive, Zero};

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
fn exact_compound_total(returns: &[f64]) -> Result<Option<f64>> {
    if returns.len() > EXACT_COMPOUND_MAX_LEN {
        return Ok(None);
    }
    let mut num = BigInt::one();
    let mut den_shift = 0_usize;
    for &r in returns {
        if r == 0.0 {
            continue;
        }
        let (m, exp) = signed_dyadic(r);
        if exp >= 0 {
            num *= BigInt::one() + (BigInt::from(m) << (exp as usize));
        } else {
            let shift = (-exp) as usize;
            num *= (BigInt::one() << shift) + BigInt::from(m);
            den_shift += shift;
        }
        if num.bits().max(den_shift as u64) > EXACT_COMPOUND_MAX_BITS {
            return Ok(None);
        }
    }
    let denominator = BigInt::one() << den_shift;
    let ratio = BigRational::new(num - &denominator, denominator);
    // Log-only projections remain meaningful when the total would overflow.
    let out = ratio.to_f64().filter(|value| value.is_finite());
    if out == Some(0.0) && !ratio.is_zero() {
        return Err(Error::Internal(
            "nonzero compounded return underflowed after cancellation".into(),
        ));
    }
    Ok(out.map(normalize_zero))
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

    fn from_history(returns: &[f64]) -> Result<Self> {
        validate_return_history(returns)?;
        let mut state = Self::new();
        for &r in returns {
            state.step(r);
        }
        Ok(state)
    }

    // Resolve cancellations from the original binary64 factors. An invalid
    // double-double accumulator may still carry an old, small partial sum.
    fn refine(&self, returns: &[f64], log_growth: f64) -> Result<Option<CompoundedReturn>> {
        let threshold = 1e-4 * self.abs_log_sum;
        if self.abs_log_sum > 0.0
            && (log_growth.abs() <= threshold || (self.dd_valid && self.dd_hi.abs() <= threshold))
            && let Some(total_return) = exact_compound_total(returns)?
        {
            return Ok(Some(CompoundedReturn {
                total_return,
                log_growth: if total_return > -1.0 {
                    log1p(total_return)
                } else {
                    log_growth
                },
                terminal: false,
            }));
        }
        Ok(None)
    }

    /// Apply one simple decimal period return `r >= -1.0`.
    ///
    /// Returns below `-1.0`, non-finite inputs, or continuation after an earlier terminal
    /// `-1.0` mark the state invalid.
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
        let log_r = log1p(r);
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

    /// Refine an ambiguous log-growth sign after opposing increments.
    ///
    /// # Arguments
    ///
    /// * `returns` - The same chronological decimal returns supplied to this
    ///   state since the last reset, including the current observation.
    ///
    /// # Errors
    ///
    /// Rejects a length mismatch, an invalid history, or a residual outside
    /// the range of the bounded exact product when refinement is required.
    pub fn checked_log_growth(&self, returns: &[f64]) -> Result<f64> {
        if self.invalid || returns.len() != self.count {
            return Err(Error::Validation("invalid growth history or length".into()));
        }
        let log = self.log_growth();
        // Compensating the sum cannot restore rounding in individual log1p
        // calls. The guard selects a more precise calculation, never a tie.
        if self.terminal
            || self.abs_log_sum == 0.0
            || log.abs() > 8.0 * f64::EPSILON * self.abs_log_sum
        {
            return Ok(log);
        }
        if self.dd_valid && self.dd_hi != 0.0 {
            return Ok(log1p(self.dd_hi));
        }
        // Below half a subnormal unit all higher order terms together
        // round away. Keep the compensated linear term in that case.
        if self.abs_log_sum * self.abs_log_sum == 0.0 {
            return Ok(log);
        }
        if returns.len() > EXACT_COMPOUND_MAX_LEN {
            return Err(Error::Internal(
                "growth sign exceeds exact compounding budget".into(),
            ));
        }
        validate_return_history(returns)?;
        let total = exact_compound_total(returns)?.ok_or_else(|| {
            Error::Internal("growth sign exceeds exact compounding budget".into())
        })?;
        Ok(log1p(total))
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
            expm1(log_growth)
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
/// [`Error::Internal`] if log-growth accumulation overflows or cancellation underflows.
pub fn compound_log_growth_with_status(returns: &[f64]) -> Result<Option<(f64, bool)>> {
    let state = CompoundedGrowth::from_history(returns)?;
    if returns.is_empty() {
        return Ok(None);
    }
    if state.terminal {
        return Ok(Some((f64::NEG_INFINITY, true)));
    }
    let log_growth = state.acc.get_total()?;
    if let Some(refined) = state.refine(returns, log_growth)? {
        return Ok(Some((refined.log_growth, false)));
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
/// [`Error::Internal`] if the final return overflows or cancellation underflows.
pub fn compound_total_with_status(returns: &[f64]) -> Result<Option<CompoundedReturn>> {
    let state = CompoundedGrowth::from_history(returns)?;
    if !state.terminal
        && let Some(refined) = state.refine(returns, state.acc.get_total()?)?
    {
        return Ok(Some(refined));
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
    let mut state = CompoundedGrowth::new();
    for (i, &r) in returns.iter().enumerate() {
        state.step(r);
        if state.terminal {
            out.push(-1.0);
            continue;
        }
        let total = if state.dd_valid && state.dd_hi.abs() > 1e-12 * state.abs_log_sum {
            state.dd_hi
        } else {
            let lg = state.acc.get_total()?;
            if lg.abs() <= 1e-4 * state.abs_log_sum
                && let Some(exact) = exact_compound_total(&returns[..=i])?
            {
                exact
            } else {
                expm1(lg)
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
    let out = annualized_display(log_growth, terminal, years, metric)?;
    if !terminal && out <= -1.0 {
        return Err(Error::Internal(format!(
            "{metric} collapsed positive growth to a terminal loss"
        )));
    }
    Ok(out)
}

impl CompoundedReturn {
    /// Annualize the retained log growth for a report carrying [Self::terminal].
    ///
    /// Positive remaining wealth can round to a displayed return of `-1.0`.
    /// Keep the terminal flag alongside this value. For standalone scalar
    /// results use [annualize_log_growth] to reject that ambiguity.
    ///
    /// # Arguments
    ///
    /// * `years` - Positive finite elapsed year fraction on the report's clock.
    ///
    /// # Errors
    ///
    /// Rejects an invalid horizon, nonfinite nonterminal log growth, overflow
    /// or loss of a nonzero return to zero.
    pub fn annualized_display(&self, years: f64) -> Result<f64> {
        annualized_display(self.log_growth, self.terminal, years, "annualized return")
    }
}

fn annualized_display(log_growth: f64, terminal: bool, years: f64, metric: &str) -> Result<f64> {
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
    let out = expm1(log_growth / years);
    if !out.is_finite() {
        return Err(Error::Internal(format!(
            "{metric} calculation is not representable"
        )));
    }
    if out == 0.0 && log_growth != 0.0 {
        return Err(Error::Internal(format!("nonzero {metric} underflowed")));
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
