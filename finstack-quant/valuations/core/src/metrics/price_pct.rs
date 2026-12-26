//! Per-100 quote views of native-currency settlement amounts.

use finstack_quant_core::math::units::DECIMAL_TO_PERCENT;
use finstack_quant_core::{Error, Result};

/// Quote a settlement amount per 100 of the matching positive face.
///
/// # Arguments
///
/// * `amount` - Signed clean or dirty cash in the settlement currency.
/// * `face` - Positive finite quote principal in the same currency.
pub fn price_per_100(amount: f64, face: f64) -> Result<f64> {
    if !face.is_finite() || face <= 0.0 {
        return Err(Error::Validation(
            "per-100 price requires finite positive quote face".into(),
        ));
    }
    let price = amount / face * DECIMAL_TO_PERCENT;
    if !price.is_finite() {
        return Err(Error::Validation("per-100 price must be finite".into()));
    }
    Ok(price)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settlement_quote_uses_the_delivered_face() {
        assert_eq!(price_per_100(78.0, 80.0).unwrap(), 97.5);
        assert_eq!(price_per_100(79.50, 80.0).unwrap(), 99.375);
        assert_eq!(price_per_100(0.0, 80.0).unwrap(), 0.0);
        assert_eq!(price_per_100(1e-12, 1e-12).unwrap(), 100.0);
        for face in [0.0, -1.0, f64::INFINITY, f64::NAN] {
            assert!(price_per_100(79.50, face).is_err());
        }
        assert!(price_per_100(f64::MAX, 1.0).is_err());
    }
}
