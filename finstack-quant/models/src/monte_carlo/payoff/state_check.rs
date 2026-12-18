//! Finite state-variable validation and scalar money-amount helpers for Monte Carlo payoffs.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

/// Lower magnitude bound of the exact `f64 -> Decimal -> f64` round-trip band.
///
/// Any finite `f64` has at most 17 significant decimal digits in its shortest
/// round-trip text, so for `|x| >= 1e-12` the decimal scale is at most 28
/// (`Decimal::MAX_SCALE`) and zero scale-28 rounding or underflow occurs.
const SAFE_DECIMAL_ROUNDTRIP_MIN: f64 = 1.0e-12;

/// Upper magnitude bound of the exact `f64 -> Decimal -> f64` round-trip band
/// (strictly below `Decimal::MAX = 2^96 - 1 ≈ 7.9228e28`).
const SAFE_DECIMAL_ROUNDTRIP_MAX: f64 = 1.0e28;

#[cold]
#[inline(never)]
fn missing_state_err(key: &str, step: usize) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!(
        "payoff input '{key}' missing at step {step}: process/payoff wiring mismatch"
    ))
}

#[cold]
#[inline(never)]
fn non_finite_state_err(key: &str, step: usize) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!(
        "payoff input '{key}' non-finite at step {step}: diverged process state"
    ))
}

#[cold]
#[inline(never)]
fn model_value_amount_fallback(
    amount: f64,
    currency: Currency,
) -> finstack_quant_core::Result<f64> {
    Ok(Money::from_model_value(amount, currency)?.amount())
}

#[cold]
#[inline(never)]
fn strict_money_amount_fallback(
    amount: f64,
    currency: Currency,
) -> finstack_quant_core::Result<f64> {
    Ok(Money::new(amount, currency)?.amount())
}

/// Read a named payoff input, returning an error when it is missing or non-finite.
///
/// A missing state key is a process/payoff wiring bug (wrong state key, wrong
/// `num_assets`, a process that does not populate `SPOT`, or a payoff grid
/// that does not match the engine grid). Silently defaulting to `0.0` turns
/// that bug into a systematically wrong price, so the simulation fails at the
/// first affected event.
#[inline]
pub(crate) fn require_finite_state(
    value: Option<f64>,
    key: &str,
    step: usize,
) -> finstack_quant_core::Result<f64> {
    let Some(value) = value else {
        return Err(missing_state_err(key, step));
    };
    if !value.is_finite() {
        return Err(non_finite_state_err(key, step));
    }
    Ok(value)
}

/// Scalar `f64` amount bit-identical to `Money::from_model_value(amount, currency)?.amount()`.
///
/// For exact zero (normalizing `-0.0` to `+0.0`) and values inside
/// `[1e-12, 1e28]`, avoids formatting and re-parsing decimal text; boundary,
/// tiny, extreme, and non-finite inputs delegate directly to `Money::from_model_value`.
#[inline]
pub(crate) fn model_value_amount(
    amount: f64,
    currency: Currency,
) -> finstack_quant_core::Result<f64> {
    if amount == 0.0 {
        return Ok(0.0);
    }
    let abs = amount.abs();
    if (SAFE_DECIMAL_ROUNDTRIP_MIN..=SAFE_DECIMAL_ROUNDTRIP_MAX).contains(&abs) {
        return Ok(amount);
    }
    model_value_amount_fallback(amount, currency)
}

/// Scalar `f64` amount bit-identical to `Money::new(amount, currency)?.amount()`.
///
/// Preserves strict `Money::new` rejection of sub-`1e-28` nonzeros and overflows
/// by delegating everything outside `{0.0} ∪ [1e-12, 1e28]` directly to `Money::new`.
#[inline]
pub(crate) fn strict_money_amount(
    amount: f64,
    currency: Currency,
) -> finstack_quant_core::Result<f64> {
    if amount == 0.0 {
        return Ok(0.0);
    }
    let abs = amount.abs();
    if (SAFE_DECIMAL_ROUNDTRIP_MIN..=SAFE_DECIMAL_ROUNDTRIP_MAX).contains(&abs) {
        return Ok(amount);
    }
    strict_money_amount_fallback(amount, currency)
}

/// An event may use only the state at its own stored knot. Earlier knots
/// do nothing, later knots cannot replace a missed observation.
pub(super) fn event_due(
    times: &[f64],
    index: usize,
    time: f64,
) -> finstack_quant_core::Result<bool> {
    if index > 0 && time <= times[index - 1] {
        return Err(finstack_quant_core::Error::Validation(format!(
            "repeated or out-of-order observation at {time}"
        )));
    }
    let Some(&expected) = times.get(index) else {
        return Ok(false);
    };
    if !time.is_finite() || time > expected {
        return Err(finstack_quant_core::Error::Validation(format!(
            "missing required observation at {expected}, received {time}"
        )));
    }
    Ok(time.to_bits() == expected.to_bits())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::rng::philox::PhiloxRng;
    use crate::monte_carlo::traits::RandomStream;

    fn assert_same_result(
        actual: finstack_quant_core::Result<f64>,
        expected: finstack_quant_core::Result<f64>,
        label: &str,
    ) {
        match (actual, expected) {
            (Ok(a), Ok(e)) => assert_eq!(
                a.to_bits(),
                e.to_bits(),
                "{label}: actual={a:e} ({:#018x}) != expected={e:e} ({:#018x})",
                a.to_bits(),
                e.to_bits()
            ),
            (Err(a), Err(e)) => assert_eq!(
                std::mem::discriminant(&a),
                std::mem::discriminant(&e),
                "{label}: err mismatch {a:?} vs {e:?}"
            ),
            (a, e) => panic!("{label}: outcome mismatch actual={a:?}, expected={e:?}"),
        }
    }

    #[test]
    fn value_amount_helpers_match_money_bit_for_bit_across_domain_and_boundaries() {
        let ccy = Currency::USD;
        let special = [
            0.0_f64,
            -0.0,
            1e-30,
            -1e-30,
            5e-29,
            6e-29,
            1e-28,
            1e-13,
            1e-12_f64.next_down(),
            1e-12,
            1e-12_f64.next_up(),
            -1e-12,
            0.1,
            0.1 + 0.2,
            -12345.678901234567,
            1e28_f64.next_down(),
            1e28,
            1e28_f64.next_up(),
            7.9228e28,
            8e28,
            -8e28,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for &x in &special {
            assert_same_result(
                model_value_amount(x, ccy),
                Money::from_model_value(x, ccy).map(|m| m.amount()),
                &format!("model_value_amount({x:e})"),
            );
            assert_same_result(
                strict_money_amount(x, ccy),
                Money::new(x, ccy).map(|m| m.amount()),
                &format!("strict_money_amount({x:e})"),
            );
        }

        // Sweep 10,000 PRNG-generated finite f64 values spanning 10^-29 .. 10^29.
        let mut rng = PhiloxRng::new(0xDEC1_0001);
        let mut us = vec![0.0; 20_000];
        rng.fill_u01(&mut us);
        for pair in us.as_chunks::<2>().0 {
            let exp10 = -29.0 + pair[0] * 58.0;
            let sign = if pair[1] < 0.5 { -1.0 } else { 1.0 };
            let x = sign * (1.0 + pair[1]) * 10.0_f64.powf(exp10);
            assert_same_result(
                model_value_amount(x, ccy),
                Money::from_model_value(x, ccy).map(|m| m.amount()),
                &format!("prng model_value_amount({x:e})"),
            );
            assert_same_result(
                strict_money_amount(x, ccy),
                Money::new(x, ccy).map(|m| m.amount()),
                &format!("prng strict_money_amount({x:e})"),
            );
        }
    }
}
