//! Validated total-investment returns, annual-effective cash and log wealth.

use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::validation::validate_f64_positive;
use finstack_quant_core::{Error, Result};

/// Check chronological nonnegative-wealth investment returns, including a final wipeout.
pub(crate) fn validate_history(returns: &[f64]) -> Result<()> {
    for (i, &r) in returns.iter().enumerate() {
        if !r.is_finite() || r < -1.0 || (r <= -1.0 && i + 1 != returns.len()) {
            return Err(Error::Validation(format!(
                "return {i} must be finite and greater than -1, except a final terminal -1"
            )));
        }
    }
    Ok(())
}

/// Check an explicitly supplied annual-effective decimal cash rate.
pub(crate) fn validate_cash(cash: f64) -> Result<()> {
    if !cash.is_finite() || cash <= -1.0 {
        return Err(Error::Validation(
            "annual-effective cash must be finite and greater than -1".into(),
        ));
    }
    Ok(())
}

/// Reject an unrepresentable required statistic rather than manufacture a sentinel.
pub(crate) fn finite_result(value: f64, metric: &str) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Internal(format!(
            "{metric} calculation is not representable"
        )))
    }
}

/// Derive one return per adjacent price interval, preserving a final zero price.
pub(crate) fn pairwise_returns(prices: &[f64]) -> Result<Vec<f64>> {
    let Some(&p0_first) = prices.first() else {
        return Ok(Vec::new());
    };
    if prices.len() == 1 {
        if !p0_first.is_finite() || p0_first < 0.0 {
            return Err(Error::Validation(
                "prices must be positive and finite, with only a final zero allowed".into(),
            ));
        }
        return Ok(Vec::new());
    }
    if !p0_first.is_finite() || p0_first <= 0.0 {
        return Err(Error::Validation(
            "prices must be positive and finite, with only a final zero allowed".into(),
        ));
    }
    let last_idx = prices.len() - 1;
    let mut out = Vec::with_capacity(last_idx);
    let mut prev = p0_first;
    for (idx, &curr) in prices.iter().enumerate().skip(1) {
        if !curr.is_finite() || curr < 0.0 || (curr == 0.0 && idx != last_idx) {
            return Err(Error::Validation(
                "prices must be positive and finite, with only a final zero allowed".into(),
            ));
        }
        if curr == 0.0 {
            out.push(-1.0);
        } else {
            let r = finite_result((curr - prev) / prev, "price return")?;
            if r <= -1.0 {
                return Err(Error::Internal(
                    "positive price ratio collapsed to a terminal return".into(),
                ));
            }
            out.push(r);
        }
        prev = curr;
    }
    Ok(out)
}

/// Convert annual-effective decimal cash to one declared observation period.
pub(crate) fn periodic_risk_free_rate(risk_free_rate: f64, ann_factor: f64) -> Result<f64> {
    validate_cash(risk_free_rate)?;
    validate_f64_positive(ann_factor, "observation frequency")?;
    if ann_factor.total_cmp(&1.0).is_eq() {
        return Ok(risk_free_rate);
    }
    let value = finite_result(
        (risk_free_rate.ln_1p() / ann_factor).exp_m1(),
        "period cash",
    )?;
    if value <= -1.0 || (value == 0.0 && risk_free_rate != 0.0) {
        return Err(Error::Internal(
            "period cash lost its positive-growth or nonzero identity".into(),
        ));
    }
    Ok(value)
}

/// Arithmetic investment-minus-cash observations on an exactly aligned grid.
pub(crate) fn excess_returns(returns: &[f64], rf: &[f64], nperiods: f64) -> Result<Vec<f64>> {
    validate_history(returns)?;
    validate_f64_positive(nperiods, "observation frequency")?;
    if returns.len() != rf.len() {
        return Err(Error::Validation(
            "cash and investment histories must have identical lengths".into(),
        ));
    }
    rf.iter().try_for_each(|&cash| validate_cash(cash))?;
    returns
        .iter()
        .zip(rf)
        .map(|(&r, &cash)| {
            finite_result(
                r - periodic_risk_free_rate(cash, nperiods)?,
                "arithmetic excess return",
            )
        })
        .collect()
}

/// Compensated positive log wealth with a separate, exact terminal-zero state.
pub(crate) struct WealthEngine {
    acc: NeumaierAccumulator,
    invalid: bool,
    terminal: bool,
}

impl WealthEngine {
    pub(crate) fn new() -> Self {
        Self {
            acc: NeumaierAccumulator::new(),
            invalid: false,
            terminal: false,
        }
    }

    /// Apply a simple return; continuation after a terminal event is invalid.
    pub(crate) fn step(&mut self, r: f64) {
        if self.invalid || self.terminal || !r.is_finite() || r < -1.0 {
            self.invalid = true;
        } else if r <= -1.0 {
            self.terminal = true;
        } else if self.acc.add(r.ln_1p()).is_err() {
            self.invalid = true;
        }
    }

    /// Positive log wealth, negative infinity for explicit zero, or NaN for invalid history.
    pub(crate) fn log_growth(&self) -> f64 {
        if self.invalid {
            f64::NAN
        } else if self.terminal {
            f64::NEG_INFINITY
        } else {
            self.acc.get_total().unwrap_or(f64::NAN)
        }
    }

    /// Accumulate simple returns and return final [`Self::log_growth`].
    pub(crate) fn log_growth_of(returns: &[f64]) -> f64 {
        let mut engine = Self::new();
        for &r in returns {
            engine.step(r);
        }
        engine.log_growth()
    }
}

#[inline]
pub(crate) fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    let err = (a - (s - bb)) + (b - bb);
    (s, err)
}

#[inline]
pub(crate) fn two_prod(a: f64, b: f64) -> (f64, f64) {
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

/// Exact-enough double-double update for `(1 + d_hi + d_lo) * (1 + r) - 1`.
/// Returns `None` when `r` or `d_hi` leaves the safe normal double-double regime,
/// or when severe cancellation occurs so the caller can fall back to log-wealth.
#[inline]
pub(crate) fn dd_compound_step(d_hi: f64, d_lo: f64, r: f64) -> Option<(f64, f64)> {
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

fn comp_sum_log_wealth(returns: &[f64]) -> Result<Vec<f64>> {
    validate_history(returns)?;
    let mut engine = WealthEngine::new();
    returns
        .iter()
        .map(|&r| {
            engine.step(r);
            finite_result(engine.log_growth().exp_m1(), "cumulative return")
        })
        .collect()
}

/// One cumulative return per selected return endpoint, without a baseline row.
pub(crate) fn comp_sum(returns: &[f64]) -> Result<Vec<f64>> {
    if returns.is_empty() {
        return Ok(Vec::new());
    }
    let len = returns.len();
    let mut out = Vec::with_capacity(len);
    let mut d = 0.0_f64;
    let mut w = 1.0_f64;
    let mut use_w = false;
    let mut chunks = returns[..len - 1].chunks_exact(4);
    for c in &mut chunks {
        let r0 = c[0];
        let r1 = c[1];
        let r2 = c[2];
        let r3 = c[3];
        if !((-0.5..=0.5).contains(&r0)
            && (-0.5..=0.5).contains(&r1)
            && (-0.5..=0.5).contains(&r2)
            && (-0.5..=0.5).contains(&r3))
            || (r0 != 0.0 && r0.abs() < 1e-12)
            || (r1 != 0.0 && r1.abs() < 1e-12)
            || (r2 != 0.0 && r2.abs() < 1e-12)
            || (r3 != 0.0 && r3.abs() < 1e-12)
        {
            return comp_sum_log_wealth(returns);
        }
        if use_w {
            let g0 = 1.0 + r0;
            let g1 = g0 * (1.0 + r1);
            let g2 = g1 * (1.0 + r2);
            let g3 = g2 * (1.0 + r3);
            let w0 = w * g0;
            let w1 = w * g1;
            let w2 = w * g2;
            let w3 = w * g3;
            if !w3.is_normal() || !(1e-100..=1e100).contains(&w3) {
                return comp_sum_log_wealth(returns);
            }
            if (w0 - 1.0).abs() <= 1e-12
                || (w1 - 1.0).abs() <= 1e-12
                || (w2 - 1.0).abs() <= 1e-12
                || (w3 - 1.0).abs() <= 1e-12
            {
                return comp_sum_log_wealth(returns);
            }
            out.extend_from_slice(&[w0 - 1.0, w1 - 1.0, w2 - 1.0, w3 - 1.0]);
            w = w3;
            if w > 0.5 && w < 2.0 {
                use_w = false;
                d = w - 1.0;
            }
            continue;
        }
        let p1 = (r0 + r1) + r0 * r1;
        let p2 = (p1 + r2) + p1 * r2;
        let p3 = (p2 + r3) + p2 * r3;
        let y0 = (d + r0) + d * r0;
        let y1 = (d + p1) + d * p1;
        let y2 = (d + p2) + d * p2;
        let y3 = (d + p3) + d * p3;
        let scale = d.abs() + r0.abs() + r1.abs() + r2.abs() + r3.abs();
        if !y3.is_finite()
            || (scale > 0.0
                && ((y0 != 0.0 && y0.abs() <= 1e-12 * scale)
                    || (y1 != 0.0 && y1.abs() <= 1e-12 * scale)
                    || (y2 != 0.0 && y2.abs() <= 1e-12 * scale)
                    || (y3 != 0.0 && y3.abs() <= 1e-12 * scale)))
            || (y3 != 0.0 && !y3.is_normal())
        {
            return comp_sum_log_wealth(returns);
        }
        out.extend_from_slice(&[y0, y1, y2, y3]);
        d = y3;
        if !(d > -0.5 && d < 1.0) {
            use_w = true;
            w = 1.0 + d;
        }
    }
    let tail_start = len - 1 - chunks.remainder().len();
    let mut d_hi = if use_w { w - 1.0 } else { d };
    let mut d_lo = 0.0_f64;
    for (offset, &r) in returns[tail_start..].iter().enumerate() {
        let i = tail_start + offset;
        if !r.is_finite() || r < -1.0 || (r <= -1.0 && i + 1 != len) {
            return Err(Error::Validation(format!(
                "return {i} must be finite and greater than -1, except a final terminal -1"
            )));
        }
        if r <= -1.0 {
            out.push(-1.0);
            continue;
        }
        let Some((nh, nl)) = dd_compound_step(d_hi, d_lo, r) else {
            return comp_sum_log_wealth(returns);
        };
        d_hi = nh;
        d_lo = nl;
        out.push(nh);
    }
    Ok(out)
}

fn comp_total_log_wealth(returns: &[f64]) -> Result<f64> {
    validate_history(returns)?;
    if returns.is_empty() {
        return Ok(f64::NAN);
    }
    finite_result(
        WealthEngine::log_growth_of(returns).exp_m1(),
        "total return",
    )
}

/// Compound a slice that is already guaranteed valid (returns finite and > -1,
/// with -1 allowed only at the end).
#[inline]
pub(crate) fn comp_total_prevalidated(returns: &[f64]) -> Result<f64> {
    if returns.is_empty() {
        return Ok(f64::NAN);
    }
    let mut d_hi = 0.0_f64;
    let mut d_lo = 0.0_f64;
    for &r in returns {
        if r <= -1.0 {
            return Ok(-1.0);
        }
        let Some((nh, nl)) = dd_compound_step(d_hi, d_lo, r) else {
            return finite_result(
                WealthEngine::log_growth_of(returns).exp_m1(),
                "total return",
            );
        };
        d_hi = nh;
        d_lo = nl;
    }
    Ok(d_hi)
}

/// Final compound return; empty observed histories are undefined.
pub(crate) fn comp_total(returns: &[f64]) -> Result<f64> {
    if returns.is_empty() {
        return Ok(f64::NAN);
    }
    let len = returns.len();
    let mut d_hi = 0.0_f64;
    let mut d_lo = 0.0_f64;
    let mut terminal = false;
    for (i, &r) in returns.iter().enumerate() {
        if !r.is_finite() || r < -1.0 || (r <= -1.0 && i + 1 != len) {
            return Err(Error::Validation(format!(
                "return {i} must be finite and greater than -1, except a final terminal -1"
            )));
        }
        if r <= -1.0 {
            terminal = true;
            continue;
        }
        let Some((nh, nl)) = dd_compound_step(d_hi, d_lo, r) else {
            return comp_total_log_wealth(returns);
        };
        d_hi = nh;
        d_lo = nl;
    }
    Ok(if terminal { -1.0 } else { d_hi })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_loss_is_exact_and_cannot_continue() {
        assert_eq!(comp_total(&[0.05, -1.0]).unwrap(), -1.0);
        assert_eq!(comp_sum(&[0.05, -1.0]).unwrap()[1], -1.0);
        assert!(comp_total(&[-1.0, 0.0]).is_err());
        assert!(comp_total(&[-1.01]).is_err());
        assert!(comp_total(&[f64::NAN]).is_err());
    }

    #[test]
    fn cash_validation_precedes_empty_shortcuts() {
        assert!(excess_returns(&[], &[], 0.0).is_err());
        assert!(excess_returns(&[0.1], &[-1.0], 12.0).is_err());
        assert!(excess_returns(&[0.1], &[], 12.0).is_err());
        assert_eq!(periodic_risk_free_rate(0.05, 1.0).unwrap(), 0.05);
        assert!(
            (periodic_risk_free_rate(0.05, 12.0).unwrap() - 0.0040741237836483535).abs() < 1e-16
        );
    }

    #[test]
    fn final_only_growth_does_not_require_finite_prefix_wealth() {
        // Wealth reaches 1e310, then halves twice. The last three 90%
        // losses bring it back into binary64 range. Allow log-exp rounding.
        let r = [1e155, 1e155, -0.5, -0.5, -0.9, -0.9, -0.9];
        assert!(comp_sum(&r).is_err());
        assert!((comp_total(&r).unwrap() - 2.5e306).abs() < 2.5e294);
        assert!((comp_total(&[1e200, -0.5]).unwrap() - 5e199).abs() < 5e187);
        assert!(comp_total(&[]).unwrap().is_nan());
    }

    #[test]
    fn price_returns_preserve_terminal_and_small_moves() {
        assert_eq!(pairwise_returns(&[100.0, 0.0]).unwrap(), vec![-1.0]);
        assert!(pairwise_returns(&[100.0, 0.0, 1.0]).is_err());
        assert!(pairwise_returns(&[1e308, 1e-308]).is_err());
        assert!(pairwise_returns(&[0.0]).unwrap().is_empty());
    }
}
