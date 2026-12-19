//! Validated total-investment returns, annual-effective cash and log wealth.

use finstack_quant_core::math::growth;
use finstack_quant_core::validation::validate_f64_positive;
use finstack_quant_core::{Error, Result};

/// Check chronological nonnegative-wealth investment returns, including a final wipeout.
pub(crate) fn validate_history(returns: &[f64]) -> Result<()> {
    growth::validate_return_history(returns)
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
            let r = finstack_quant_core::math::proportional_change(prev, curr).map_err(|_| {
                Error::Internal("price return calculation is not representable".into())
            })?;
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

/// One cumulative return per selected return endpoint, without a baseline row.
pub(crate) fn comp_sum(returns: &[f64]) -> Result<Vec<f64>> {
    growth::compound_cumulative(returns)
}

/// Compound a slice that is already guaranteed valid (returns finite and > -1,
/// with -1 allowed only at the end).
#[inline]
pub(crate) fn comp_total_prevalidated(returns: &[f64]) -> Result<f64> {
    comp_total(returns)
}

/// Final compound return; empty observed histories are undefined.
pub(crate) fn comp_total(returns: &[f64]) -> Result<f64> {
    Ok(growth::compound_total(returns)?.unwrap_or(f64::NAN))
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
