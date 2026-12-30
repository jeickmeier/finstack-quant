//! Internal Rate of Return (IRR) and Extended IRR (XIRR), record
//! CORE-CONVENTIONS-017.
//!
//! - [`irr`] for regularly spaced periodic cashflows (`[f64]`), returning a
//!   per-period effective rate.
//! - [`xirr`] for dated cashflows (`[(Date, f64)]`), returning an effective
//!   annual rate on a fixed ACT/365F clock.
//!
//! # Mathematical Foundation
//!
//! The returned rate `r > -1` solves:
//! ```text
//! Σ C_i / (1 + r)^t_i = 0
//! ```
//! with `t_i` the integer period index ([`irr`]) or actual calendar days from
//! the first surviving nonzero net date divided by exactly 365 ([`xirr`]).
//! The rate is a decimal effective growth rate, not percent, basis points or a
//! continuously compounded rate.
//!
//! # Root Contract
//!
//! After removing zero amounts and, for XIRR, netting each date once, the
//! stream must have at least two nonzero amounts at distinct times and both
//! signs. The rate domain is `r` in `(-1, f64::MAX]`: every finite rate above
//! -1, with no arbitrary loss floor or return cap.
//!
//! - **One sign change** (investment or borrowing direction): the root on the
//!   domain is unique and is returned.
//! - **Several sign changes** (common in private securities, e.g. `-, +, +,
//!   -, +` on different days): every root is located by a scan, the unique
//!   root is returned when there is one, and when there are several the root
//!   closest to a zero rate (smallest `|r|`; the negative one on an exact tie)
//!   is returned. This is the owner's convention of 2026-12-20, superseding the
//!   one-sign-change rule of record CORE-CONVENTIONS-017.
//! - **No root**: one-sign streams and streams whose net present value never
//!   changes sign on the domain are errors, never a zero or NaN result.
//!
//! The scan works on the grid `y = T·log1p(r)`, `T` the last time, starting
//! at `y = 0` with steps `1e-3·max(1, |y|)` (fine near zero, geometric in the
//! tails) and refines each sign-changing cell with Brent. Two roots closer
//! than one grid step, and a root where the net present value touches zero
//! without changing sign (an even-multiplicity root such as periodic
//! `[-1, 2.2, -1.21]`), are not seen; a stream whose only roots are of that
//! kind is reported as having no root.
//!
//! # Numerical Contract
//!
//! The solver works in `x = log1p(r)` over the full finite rate domain
//! `next_up(-1) ..= f64::MAX`, evaluating the scaled residual
//! `rho(x) = Σ sign_i·exp(a_i - m) / Σ exp(a_i - m)` with
//! `a_i = ln|C_i| - t_i·x` and `m = max a_i`. The shared Brent solver runs at
//! most 100 iterations with log tolerance `1e-12`. Every success path returns
//! through one gate: a finite candidate inside the bracket, a finite rate
//! greater than -1 and a separately recomputed finite residual with
//! `|rho| <= 1e-8`. These are operational tolerances, not a guaranteed error
//! bound on `r`.
//!
//! # References
//!
//! - Brent, R. P. (1973), *Algorithms for Minimization Without Derivatives*. `docs/REFERENCES.md#brent-1973`
//! - Hull, J. C., *Options, Futures, and Other Derivatives*. `docs/REFERENCES.md#hull-options-futures`

use crate::InputError;
use crate::dates::Date;
use crate::math::elementary::{exp, expm1, log1p};
use crate::math::solver::BrentSolver;
use crate::math::stable_positive_log_ratio;
use crate::math::summation::{NeumaierAccumulator, log_sum_exp};

use smallvec::SmallVec;

/// Absolute root tolerance in log-growth coordinates, `log1p(r)`.
const LOG_RATE_TOLERANCE: f64 = 1e-12;

/// Largest accepted scaled residual `|rho|` at the returned rate.
const RESIDUAL_TOLERANCE: f64 = 1e-8;

/// Maximum Brent iterations.
const MAX_ITERATIONS: usize = 100;

/// Relative grid step of the several-sign-change root scan, in units of
/// `max(1, |T·log1p(r)|)` with `T` the stream's last time.
const SCAN_STEP: f64 = 1e-3;

/// Days in the fixed XIRR year (ACT/365F).
const XIRR_DAYS_PER_YEAR: f64 = 365.0;

/// Calculate the internal rate of return for periodic cashflows.
///
/// `cashflows[i]` occurs at integer period `i`. Zero amounts preserve elapsed
/// periods; the time origin is the first nonzero amount. The returned rate is
/// per input period and is annual only when the periods are annual.
///
/// # Arguments
///
/// * `cashflows` - Finite signed cash amounts on a regularly spaced period
///   grid owned by the caller; positive receipts, negative payments. After
///   dropping zeros there must be at least two amounts of both signs; any
///   number of sign changes is accepted.
///
/// # Returns
///
/// The per-period effective rate `r > -1` with `Σ cashflows[i]/(1+r)^i = 0`:
/// the unique root, or the root closest to zero when there are several (see
/// the module's root contract).
///
/// # Errors
///
/// Returns an error if an amount is non-finite, fewer than two nonzero amounts
/// remain, all amounts have one sign, the net present value has no sign
/// change on the rate domain, a period offset is not exactly representable as
/// `f64`, or the solver cannot produce a finite rate above -1 that passes the
/// residual gate.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::cashflow::irr;
///
/// let rate = irr(&[-100.0, 60.0, 60.0])?;
/// assert!((rate - 0.1306623863).abs() < 1e-8);
/// // A zero amount keeps its period: [-100, 0, 121] is 10% per period.
/// assert!((irr(&[-100.0, 0.0, 121.0])? - 0.1).abs() < 1e-8);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn irr(cashflows: &[f64]) -> crate::Result<f64> {
    validate_amounts(cashflows.iter().copied())?;
    let mut terms: SmallVec<[(f64, f64, f64); 32]> = SmallVec::new();
    let mut first: Option<usize> = None;
    for (index, &amount) in cashflows.iter().enumerate() {
        if amount == 0.0 {
            continue;
        }
        let origin = *first.get_or_insert(index);
        // Shift in integer space, then require an exact f64 offset.
        let offset = u64::try_from(index - origin).map_err(|_| period_offset_error())?;
        terms.push((exact_time(offset)?, amount.abs(), amount.signum()));
    }
    solve_terms(&mut terms)
}

/// Calculate XIRR for dated cashflows on the fixed ACT/365F clock.
///
/// Each date's amounts are netted once (ascending absolute value, then signed
/// value, with compensated summation); dates whose net is exactly zero are
/// removed before the first surviving date becomes the time origin. Time is
/// actual calendar days from that origin divided by exactly 365, with no
/// holiday, coupon or fiscal adjustment.
///
/// # Arguments
///
/// * `flows` - `(date, amount)` pairs of finite signed cash amounts in one
///   owner-selected currency; positive receipts, negative payments. The input
///   may be unsorted and repeat dates. After netting there must be at least
///   two nonzero dates of both signs; any number of sign changes is accepted.
///
/// # Returns
///
/// The effective annual rate on a 365-day basis, `r > -1`: the unique root,
/// or the root closest to zero when there are several (see the module's root
/// contract).
///
/// # Errors
///
/// Returns an error if an amount or a date's net is non-finite, fewer than two
/// nonzero net dates remain, all net amounts have one sign, the net present
/// value has no sign change on the rate domain, or the solver cannot produce
/// a finite rate above -1 that passes the residual gate.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::cashflow::xirr;
/// use finstack_quant_core::dates::create_date;
/// use time::Month;
///
/// let flows = [
///     (create_date(2025, Month::January, 1)?, -100.0),
///     (create_date(2026, Month::January, 1)?, 110.0),
/// ];
/// assert!((xirr(&flows)? - 0.10).abs() < 1e-8);
///
/// // 2024 has a leap day: the return is (1.1)^(365/366) - 1, not 10%.
/// let leap = [
///     (create_date(2024, Month::January, 1)?, -100.0),
///     (create_date(2025, Month::January, 1)?, 110.0),
/// ];
/// assert!((xirr(&leap)? - 0.099_713_585_934_141_24).abs() < 1e-10);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn xirr(flows: &[(Date, f64)]) -> crate::Result<f64> {
    // Single validation + strictly-increasing-nonzero check.
    let mut strictly_sorted_nonzero = true;
    let mut prev_date: Option<Date> = None;
    for &(date, amount) in flows {
        if !amount.is_finite() {
            return Err(crate::Error::Validation(
                "IRR cashflow amounts must be finite".into(),
            ));
        }
        if amount == 0.0 || prev_date.is_some_and(|prev| date <= prev) {
            strictly_sorted_nonzero = false;
        }
        prev_date = Some(date);
    }

    let mut terms: SmallVec<[(f64, f64, f64); 32]> = SmallVec::with_capacity(flows.len().min(64));
    if strictly_sorted_nonzero {
        let Some(&(origin, _)) = flows.first() else {
            return Err(InputError::TooFewPoints.into());
        };
        let origin_jdn = origin.to_julian_day();
        for &(date, amount) in flows {
            let days = u64::try_from(date.to_julian_day() - origin_jdn)
                .map_err(|_| period_offset_error())?;
            terms.push((
                exact_time(days)? / XIRR_DAYS_PER_YEAR,
                amount.abs(),
                amount.signum(),
            ));
        }
        return solve_terms(&mut terms);
    }

    let mut dated: SmallVec<[(Date, f64); 32]> = SmallVec::from_slice(flows);
    dated.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.abs().total_cmp(&b.1.abs()))
            .then_with(|| a.1.total_cmp(&b.1))
    });

    let mut origin_jdn: Option<i32> = None;
    let mut start = 0;
    while start < dated.len() {
        let date = dated[start].0;
        let mut end = start + 1;
        let net = if end < dated.len() && dated[end].0 == date {
            let mut sum = NeumaierAccumulator::new();
            sum.add(dated[start].1)?;
            while end < dated.len() && dated[end].0 == date {
                sum.add(dated[end].1)?;
                end += 1;
            }
            sum.get_total()?
        } else {
            dated[start].1
        };
        if net != 0.0 {
            let orig = *origin_jdn.get_or_insert_with(|| date.to_julian_day());
            let days =
                u64::try_from(date.to_julian_day() - orig).map_err(|_| period_offset_error())?;
            terms.push((
                exact_time(days)? / XIRR_DAYS_PER_YEAR,
                net.abs(),
                net.signum(),
            ));
        }
        start = end;
    }
    solve_terms(&mut terms)
}

/// Reject non-finite amounts before any shortcut.
fn validate_amounts(amounts: impl IntoIterator<Item = f64>) -> crate::Result<()> {
    if amounts.into_iter().any(|amount| !amount.is_finite()) {
        return Err(crate::Error::Validation(
            "IRR cashflow amounts must be finite".into(),
        ));
    }
    Ok(())
}

/// An integer time offset as an exactly representable `f64`.
fn exact_time(offset: u64) -> crate::Result<f64> {
    let time = offset as f64;
    // Use a wider integer so a rounded 2^64 cannot saturate to u64::MAX.
    if time as u128 != u128::from(offset) {
        return Err(period_offset_error());
    }
    Ok(time)
}

fn period_offset_error() -> crate::Error {
    crate::Error::Validation("IRR time offset is not exactly representable as f64".into())
}

/// Solve the prepared stream: strictly increasing times from zero, nonzero
/// finite amounts encoded as `(time, |amount|, sign)`.
fn solve_terms(terms: &mut [(f64, f64, f64)]) -> crate::Result<f64> {
    if terms.len() < 2 {
        return Err(InputError::TooFewPoints.into());
    }
    let mut sign_changes = 0usize;
    let mut split_idx = 0usize;
    let mut prev_sign = terms[0].2;
    for (idx, &(_, _, sign)) in terms.iter().enumerate().skip(1) {
        if sign.to_bits() != prev_sign.to_bits() {
            sign_changes += 1;
            split_idx = idx;
            prev_sign = sign;
        }
    }
    if sign_changes == 0 {
        return Err(crate::Error::Validation(
            "IRR requires both positive and negative net cashflows; all have one sign".into(),
        ));
    }
    // Common scaling cancels in the residual. Take log ratios directly so
    // neighboring large cash amounts cannot become identical rounded logs.
    let scale = terms[0].1;
    for (_, magnitude, _) in terms.iter_mut() {
        *magnitude = stable_positive_log_ratio(*magnitude, scale)?;
    }
    let rho = |log_growth: f64| scaled_residual(terms, log_growth);

    let min_rate = (-1.0_f64).next_up();
    let max_rate = f64::MAX;
    let lower = log1p(min_rate);
    let upper = log1p(max_rate);

    if sign_changes > 1 {
        let candidate = closest_scanned_root(terms, lower, upper)?;
        return accept(terms, candidate, (lower, min_rate), (upper, max_rate));
    }

    // Closed-form exact candidate for 2-flow streams (still gated by `accept`).
    if terms.len() == 2 {
        let x_exact = (terms[1].1 - terms[0].1) / (terms[1].0 - terms[0].0);
        if x_exact.is_finite()
            && (lower..=upper).contains(&x_exact)
            && let Ok(rate) = accept(terms, x_exact, (lower, min_rate), (upper, max_rate))
        {
            return Ok(rate);
        }
    }

    // Tight analytical monotone bracket for single-sign-change streams:
    // Group A (0..split_idx) has times in [t_a_min, t_a_max], Group B
    // (split_idx..) has times in [t_b_min, t_b_max] with t_a_max < t_b_min.
    // The unique root always lies in [min(d/dt_max, d/dt_min), max(d/dt_max, d/dt_min)].
    let group_a = &terms[..split_idx];
    let group_b = &terms[split_idx..];
    let diff_log = log_sum_exp(group_b.iter().map(|term| term.1))
        - log_sum_exp(group_a.iter().map(|term| term.1));
    let dt_min = group_b[0].0 - group_a[group_a.len() - 1].0;
    let dt_max = group_b[group_b.len() - 1].0 - group_a[0].0;

    if diff_log.is_finite() && dt_min > 0.0 && dt_max > 0.0 {
        let x1 = diff_log / dt_max;
        let x2 = diff_log / dt_min;
        if x1.is_finite() && x2.is_finite() {
            let raw_lo = x1.min(x2);
            let raw_hi = x1.max(x2);
            let pad = 1e-9 * (raw_hi - raw_lo).max(1.0);
            let lo = (raw_lo - pad).clamp(lower, upper);
            let hi = (raw_hi + pad).clamp(lower, upper);
            if lo < hi
                && let (Ok(flo), Ok(fhi)) = (rho(lo), rho(hi))
                && (flo == 0.0 || fhi == 0.0 || flo.signum() != fhi.signum())
            {
                let candidate = BrentSolver::new(LOG_RATE_TOLERANCE, MAX_ITERATIONS)?
                    .solve_with_evaluated_bracket(rho, lo, flo, hi, fhi)?;
                return accept(terms, candidate, (lower, min_rate), (upper, max_rate));
            }
        }
    }

    let at_lower = rho(lower)?;
    let at_upper = rho(upper)?;
    if at_lower != 0.0 && at_upper != 0.0 && at_lower.signum() == at_upper.signum() {
        return Err(crate::Error::Validation(
            "IRR root is not bracketed in the finite rate domain greater than -1".into(),
        ));
    }

    let candidate = BrentSolver::new(LOG_RATE_TOLERANCE, MAX_ITERATIONS)?
        .solve_with_evaluated_bracket(rho, lower, at_lower, upper, at_upper)?;
    accept(terms, candidate, (lower, min_rate), (upper, max_rate))
}

/// Log-growth coordinate of the root closest to a zero rate, for a stream
/// with several sign changes.
///
/// Scans outward from `x = 0` in both directions on the grid
/// `y = T·x`, `T` the last time, with steps `SCAN_STEP·max(1, |y|)`: fine
/// near zero and geometric in the tails. Each cell whose end residuals
/// change sign (or whose far end is an exact zero) is refined with Brent.
/// The first root on each side is the nearest on that side; the result is
/// the one with the smaller `|r|`, the negative one on an exact tie.
fn closest_scanned_root(terms: &[(f64, f64, f64)], lower: f64, upper: f64) -> crate::Result<f64> {
    let rho = |log_growth: f64| scaled_residual(terms, log_growth);
    let at_zero = rho(0.0)?;
    if at_zero == 0.0 {
        return Ok(0.0);
    }
    let span = terms[terms.len() - 1].0;
    let first_root = |bound: f64, cutoff: f64| -> crate::Result<Option<f64>> {
        let direction = bound.signum();
        let (mut x, mut fx) = (0.0_f64, at_zero);
        while (x * direction) < (bound * direction) && (x * direction) < cutoff {
            let step = SCAN_STEP * (1.0 / span).max(x.abs());
            let next = if direction > 0.0 {
                (x + step).min(bound)
            } else {
                (x - step).max(bound)
            };
            let f_next = rho(next)?;
            if f_next == 0.0 || f_next.signum() != fx.signum() {
                let root = BrentSolver::new(LOG_RATE_TOLERANCE, MAX_ITERATIONS)?
                    .solve_with_evaluated_bracket(rho, x, fx, next, f_next)?;
                return Ok(Some(root));
            }
            (x, fx) = (next, f_next);
        }
        Ok(None)
    };
    let below = first_root(lower, f64::INFINITY)?;
    // A positive root beyond `log1p(|r_below|)` is farther from zero.
    let cutoff = below.map_or(f64::INFINITY, |x| log1p(-expm1(x)));
    let above = first_root(upper, cutoff)?;
    match (below, above) {
        (Some(neg), Some(pos)) => Ok(if -expm1(neg) <= expm1(pos) { neg } else { pos }),
        (Some(root), None) | (None, Some(root)) => Ok(root),
        (None, None) => Err(crate::Error::Validation(
            "IRR has no root: the net present value does not change sign for any rate \
             in (-1, f64::MAX]"
                .into(),
        )),
    }
}

/// The single acceptance gate for every success path (record 017 #9/#10).
fn accept(
    terms: &[(f64, f64, f64)],
    candidate: f64,
    (lower, min_rate): (f64, f64),
    (upper, max_rate): (f64, f64),
) -> crate::Result<f64> {
    let unrepresentable = || {
        crate::Error::Validation(
            "IRR root is not representable as a sufficiently accurate finite rate greater than -1"
                .into(),
        )
    };
    if !candidate.is_finite() || candidate < lower || candidate > upper {
        return Err(unrepresentable());
    }
    // Endpoints use their finite rates directly; `expm1(log1p(MAX))` can
    // overflow without proving MAX unrepresentable.
    let rate = if candidate.to_bits() == lower.to_bits() {
        min_rate
    } else if candidate.to_bits() == upper.to_bits() {
        max_rate
    } else {
        expm1(candidate)
    };
    if !rate.is_finite() || rate <= -1.0 {
        return Err(unrepresentable());
    }
    let residual = scaled_residual(terms, log1p(rate))?;
    if !(residual.is_finite() && residual.abs() <= RESIDUAL_TOLERANCE) {
        return Err(unrepresentable());
    }
    // Normalize a signed zero.
    Ok(if rate == 0.0 { 0.0 } else { rate })
}

/// Scaled residual `Σ sign·exp(a - m) / Σ exp(a - m)` at `log_growth`.
///
/// Entries are `(time, ln|amount|, sign)`. Non-finite intermediates and a
/// non-positive or non-finite gross sum are errors, never a fabricated sign.
fn scaled_residual(terms: &[(f64, f64, f64)], log_growth: f64) -> crate::Result<f64> {
    let invalid =
        || crate::Error::Validation("IRR residual evaluation is not finite at this rate".into());
    let mut max_log = f64::NEG_INFINITY;
    for &(time, log_amount, _) in terms {
        let a = log_amount - time * log_growth;
        if !a.is_finite() {
            return Err(invalid());
        }
        max_log = max_log.max(a);
    }
    let mut net = NeumaierAccumulator::new();
    let mut gross = NeumaierAccumulator::new();
    for &(time, log_amount, sign) in terms {
        let scaled = exp(log_amount - time * log_growth - max_log);
        net.add(sign * scaled)?;
        gross.add(scaled)?;
    }
    let (net, gross) = (net.get_total()?, gross.get_total()?);
    if gross <= 0.0 {
        return Err(invalid());
    }
    let residual = net / gross;
    if !residual.is_finite() {
        return Err(invalid());
    }
    Ok(residual)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::create_date;
    use time::Month;

    fn date(y: i32, m: Month, d: u8) -> Date {
        create_date(y, m, d).expect("valid date")
    }

    // Independent 60-digit Decimal bisection on equally spaced or
    // ACT/365F cashflows. Tolerances cover binary64 logs and solver error.
    // Record 017 boundary rows.

    #[test]
    fn periodic_investment_and_borrowing_directions() {
        assert!((irr(&[-100.0, 110.0]).expect("investment") - 0.1).abs() < 1e-10);
        assert!((irr(&[100.0, -110.0]).expect("borrowing") - 0.1).abs() < 1e-10);
    }

    #[test]
    fn periodic_zero_keeps_its_period_and_leading_zero_shifts_origin() {
        assert!((irr(&[-100.0, 0.0, 121.0]).expect("spaced") - 0.1).abs() < 1e-10);
        let shifted = irr(&[0.0, -100.0, 110.0]).expect("shifted");
        let plain = irr(&[-100.0, 110.0]).expect("plain");
        assert!((shifted - plain).abs() < 1e-14);
        for lag in [1, 5, 20] {
            let mut delayed = vec![0.0; lag];
            delayed.extend_from_slice(&[-100.0, -30.0, 150.0]);
            let expected = 0.083_896_267_925_306_59;
            assert!((irr(&delayed).expect("delayed") - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn periodic_rates_match_independent_roots() {
        for (amounts, expected) in [
            (
                &[-1000.0, 300.0, 300.0, 300.0, 300.0][..],
                0.077_138_472_952_083_55,
            ),
            (&[-100.0, 60.0, 60.0][..], 0.130_662_386_291_807_5),
        ] {
            let rate = irr(amounts).expect("unique return");
            assert!((rate - expected).abs() < 1e-10, "rate={rate}");
        }
    }

    #[test]
    fn xirr_annual_and_leap_year_clock() {
        let r = xirr(&[
            (date(2025, Month::January, 1), -100.0),
            (date(2026, Month::January, 1), 110.0),
        ])
        .expect("annual");
        assert!((r - 0.1).abs() < 1e-10);
        let leap = xirr(&[
            (date(2024, Month::January, 1), -100.0),
            (date(2025, Month::January, 1), 110.0),
        ])
        .expect("leap year");
        assert!((leap - 0.099_713_585_934_141_24).abs() < 1e-12);
    }

    #[test]
    fn xirr_is_order_independent_and_nets_each_date_once() {
        let d0 = date(2025, Month::January, 1);
        let d1 = date(2026, Month::January, 1);
        let amounts = [-1e16, -1.0, 1e16];
        let mut results = Vec::new();
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let mut flows: Vec<_> = order.into_iter().map(|i| (d0, amounts[i])).collect();
            flows.push((d1, 1.1));
            results.push(xirr(&flows).expect("compensated net outflow"));
        }
        assert!((results[0] - 0.1).abs() < 1e-8);
        assert!(results.iter().all(|r| r.to_bits() == results[0].to_bits()));
    }

    #[test]
    fn xirr_zero_and_cancelled_dates_do_not_set_the_origin() {
        let early = date(2025, Month::January, 1);
        let d0 = date(2030, Month::January, 1);
        let d1 = date(2031, Month::January, 1);
        let plain = xirr(&[(d0, -100.0), (d1, 110.0)]).expect("root");
        assert!((plain - 0.1).abs() < 1e-12);
        for prefix in [vec![(early, 0.0)], vec![(early, -1.0), (early, 1.0)]] {
            let mut flows = prefix;
            flows.extend([(d0, -100.0), (d1, 110.0)]);
            assert_eq!(xirr(&flows).expect("root").to_bits(), plain.to_bits());
        }
    }

    #[test]
    fn underdetermined_and_one_sign_streams_are_errors() {
        let d = date(2025, Month::January, 1);
        let later = date(2026, Month::January, 1);
        assert!(irr(&[]).is_err());
        assert!(irr(&[0.0, 0.0]).is_err());
        assert!(irr(&[-100.0]).is_err());
        assert!(irr(&[100.0, 200.0, 300.0]).is_err());
        assert!(xirr(&[]).is_err());
        assert!(
            xirr(&[(d, -100.0), (d, 110.0)]).is_err(),
            "one surviving date"
        );
        assert!(
            xirr(&[(d, -100.0), (later, 100.0), (later, -100.0)]).is_err(),
            "cancelled"
        );
        // An exact wipeout is not a finite rate above -1.
        assert!(irr(&[-100.0, 0.0]).is_err());
    }

    #[test]
    fn several_sign_changes_with_one_root_return_it() {
        // -g^3 + 1.08g^2 - g + 1.08 = -(g - 1.08)(g^2 + 1) in g = 1 + r:
        // the only real root is 8%. Likewise [-1, 1, -1, 1] has only r = 0.
        let unique = irr(&[-1.0, 1.08, -1.0, 1.08]).expect("unique root");
        assert!((unique - 0.08).abs() < 1e-10, "rate={unique}");
        let zero = irr(&[-1.0, 1.0, -1.0, 1.0]).expect("zero root");
        assert!(zero.abs() < 1e-12, "rate={zero}");
        // Whole 365-day years (2025..2028 cross no leap day): same root.
        let dated = xirr(&[
            (date(2025, Month::January, 1), -1.0),
            (date(2026, Month::January, 1), 1.08),
            (date(2027, Month::January, 1), -1.0),
            (date(2028, Month::January, 1), 1.08),
        ])
        .expect("unique dated root");
        assert!((dated - 0.08).abs() < 1e-10, "rate={dated}");
    }

    #[test]
    fn several_roots_return_the_one_closest_to_zero() {
        // -g^2 + 2.3g - 1.32 = -(g - 1.1)(g - 1.2): roots 10% and 20%, in
        // either cash direction.
        for amounts in [[-1.0, 2.3, -1.32], [1.0, -2.3, 1.32]] {
            let rate = irr(&amounts).expect("closest root");
            assert!((rate - 0.1).abs() < 1e-10, "rate={rate}");
        }
        // Roots -52%, -43%, 48%, 63% and 425% (1 + r = 0.48, 0.57, 1.48,
        // 1.63, 5.25 multiply out to these coefficients): |-43%| is the
        // smallest, although 48% is nearer in log growth.
        let amounts = [-1.0, 9.41, -27.7915, 34.629291, -18.42559164, 3.46517136];
        let rate = irr(&amounts).expect("closest of five roots");
        assert!((rate + 0.43).abs() < 1e-10, "rate={rate}");
    }

    #[test]
    fn several_sign_changes_without_a_root_are_errors() {
        // -g^2 + g - 1 < 0 for every g: no rate solves.
        let error = irr(&[-100.0, 100.0, -100.0]).expect_err("no root");
        assert!(error.to_string().contains("no root"), "{error}");
    }

    #[test]
    fn non_finite_amounts_are_rejected_before_shortcuts() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(irr(&[-100.0, bad, 110.0]).is_err());
            assert!(irr(&[0.0, bad]).is_err());
            let d = date(2025, Month::January, 1);
            assert!(xirr(&[(d, bad)]).is_err());
        }
        // A finite exact net can still overflow under summation: rejected.
        let d0 = date(2025, Month::January, 1);
        let d1 = date(2026, Month::January, 1);
        assert!(xirr(&[(d0, f64::MAX), (d0, f64::MAX), (d1, -1.0)]).is_err());
    }

    #[test]
    fn distressed_and_large_finite_returns_converge_without_a_guess() {
        let start = date(2025, Month::January, 1);
        let end = date(2026, Month::January, 1);
        // Absolute rate tolerances correspond to the 1e-8 relative
        // growth-factor budget for the respective payoff.
        for (payoff, expected, tolerance) in [
            (0.2, -0.998, 2e-11),
            (0.01, -0.9999, 1e-12),
            (0.0001, -0.999999, 1e-14),
            (1e10, 99_999_999.0, 1.0),
            (1e100, 1e98, 1e90),
        ] {
            let rate = irr(&[-100.0, payoff]).expect("unique finite return");
            let dated = xirr(&[(start, -100.0), (end, payoff)]).expect("dated return");
            assert!((rate - expected).abs() < tolerance);
            assert!((dated - expected).abs() < tolerance);
        }
        // Growth factors whose rates round to -1 or overflow f64 are errors.
        assert!(irr(&[-1.0, 1e-100]).is_err());
        assert!(irr(&[-1e-100, 1e300]).is_err());
    }

    #[test]
    fn scale_invariant_for_large_notionals() {
        let d0 = date(2024, Month::January, 1);
        let d1 = date(2024, Month::July, 1);
        let d2 = date(2025, Month::January, 1);
        let unit = xirr(&[(d0, -1.0), (d1, 0.03), (d2, 1.05)]).expect("unit");
        let large = xirr(&[(d0, -1.0e9), (d1, 0.03e9), (d2, 1.05e9)]).expect("large");
        assert!((unit - 0.080_970_288_978_145_98).abs() < 1e-10);
        assert!((unit - large).abs() < 1e-10);
        let high = xirr(&[(d0, -1.0), (d2, 12.0)]).expect("high return");
        assert!((high - 10.918_803_598_623_576).abs() < 1e-10);
    }

    #[test]
    fn residual_matches_the_one_period_closed_form_and_fails_explicitly() {
        let terms = [
            (0.0, 4.605_170_185_988_092, -1.0),
            (1.0, 4.700_480_365_792_417, 1.0),
        ];
        // Decimal log-growth and scaled residual for annual rates
        // -99%, -50%, 0%, 10%, 100% and 1000%, then the binary64 edges.
        for (log_growth, expected) in [
            (-4.605_170_185_988_092, 0.981_981_981_981_981_9),
            (-std::f64::consts::LN_2, 0.375),
            (0.0, 0.047_619_047_619_047_616),
            (0.095_310_179_804_324_87, 0.0),
            (std::f64::consts::LN_2, -0.290_322_580_645_161_3),
            (2.397_895_272_798_370_7, -0.818_181_818_181_818_2),
            (-36.736_800_569_677_1, 1.0),
            (709.782_712_893_384, -1.0),
        ] {
            let residual = scaled_residual(&terms, log_growth).expect("finite");
            assert!((residual - expected).abs() < 1e-14);
        }
        assert!(scaled_residual(&terms, f64::NAN).is_err());
        assert!(scaled_residual(&terms, f64::INFINITY).is_err());
    }

    #[test]
    fn integer_offsets_require_exact_binary64_representation() {
        // Above 2^53 the representable integers are spaced two apart.
        assert_eq!(
            super::exact_time(9_007_199_254_740_994).expect("even"),
            9_007_199_254_740_994.0
        );
        assert!(super::exact_time(9_007_199_254_740_993).is_err());
        assert!(super::exact_time(u64::MAX).is_err());
    }

    #[test]
    fn largest_finite_rate_is_an_admissible_endpoint_only_for_a_root() {
        // The exact one-period returns round to MAX and exceed MAX, respectively.
        assert_eq!(irr(&[-1.0, f64::MAX]).expect("finite endpoint"), f64::MAX);
        assert!(irr(&[-0.5, f64::MAX]).is_err());
    }

    #[test]
    fn returned_zero_rate_is_unsigned() {
        let rate = irr(&[-100.0, 100.0]).expect("zero return");
        assert!(rate.abs() < 1e-12);
        // The gate normalizes a signed-zero candidate.
        let terms = [
            (0.0, 4.605_170_185_988_092, -1.0),
            (1.0, 4.605_170_185_988_092, 1.0),
        ];
        // Binary64 domain endpoints and log-growth coordinates, independently
        // evaluated with log1p at -1's successor and the largest finite rate.
        let accepted = accept(
            &terms,
            -0.0,
            (-36.736_800_569_677_1, -0.999_999_999_999_999_9),
            (709.782_712_893_384, f64::MAX),
        )
        .expect("exact zero return");
        assert_eq!(accepted.to_bits(), 0.0_f64.to_bits());
    }
}
