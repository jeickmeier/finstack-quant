//! Positive state-price reductions shared by one-factor rate lattices.

use finstack_quant_core::Result;
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::summation::{NeumaierAccumulator, log_sum_exp, neumaier_sum};

/// Add contributions in binary units to avoid losing a thin tail before it
/// traverses intervals with negative short rates.
pub(super) fn add(slot: &mut ScaledFloat, discounted: ScaledFloat, weight: f64) {
    *slot = slot.add_scaled(discounted.mul_scaled(ScaledFloat::new(weight)));
}

pub(super) fn mass(prices: &[ScaledFloat]) -> Result<f64> {
    let exponent = prices.iter().map(|q| q.exponent()).max().unwrap_or(0);
    let total = neumaier_sum(prices.iter().map(|q| q.at_exponent(exponent)))?;
    ScaledFloat::normalize(total, exponent).checked_value()
}

pub(super) fn log_price(price: ScaledFloat) -> f64 {
    price.significand().ln() + f64::from(price.exponent()) * std::f64::consts::LN_2
}

/// Log of the discounted mass divided by the target. Near par, retain
/// tiny discounts and each contribution to the residual before taking
/// log1p. Otherwise the logarithmic reduction also admits very wide
/// trial brackets where detached discount factors are not representable.
pub(super) fn log_ratio(
    prices: &[ScaledFloat],
    discounts: impl Iterator<Item = f64> + Clone,
    target: f64,
) -> Result<f64> {
    let scale = ScaledFloat::new(target);
    let mut residual = NeumaierAccumulator::new();
    residual.add(-scale.significand())?;
    let mut local = true;
    for (price, log_df) in prices.iter().zip(discounts.clone()) {
        let q = price.at_exponent(scale.exponent());
        if log_df.abs() > std::f64::consts::LN_2 || q > 2.0 {
            local = false;
            break;
        }
        residual.add(q)?;
        residual.add(q * log_df.exp_m1())?;
    }
    if local {
        let difference = residual.get_total()? / scale.significand();
        if difference.abs() < 0.5 {
            return Ok(difference.ln_1p());
        }
    }
    let total = log_sum_exp(prices.iter().zip(discounts).map(|(&q, d)| log_price(q) + d));
    Ok(total - target.ln())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_ulp_log_discounts_survive_a_unit_target() -> Result<()> {
        // A half unit at each node with identical continuously compounded
        // discounts has the same log price as either individual discount.
        let prices = [ScaledFloat::new(0.5); 2];
        let actual = log_ratio(&prices, [-1e-20, -1e-20].into_iter(), 1.)?;
        assert!((actual + 1e-20).abs() < 1e-35);
        Ok(())
    }
}
