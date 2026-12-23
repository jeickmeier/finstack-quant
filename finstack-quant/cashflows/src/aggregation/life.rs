//! Product-independent ACT/365F reporting on qualified principal repayments.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::stats::exact::rational_to_f64;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use num_rational::BigRational;

/// ACT/365F mean time to the supplied principal repayments, in years.
/// Returns `None` when no eligible positive weight remains.
///
/// # Arguments
///
/// * `principal` - Product-selected dated principal weights, all nonnegative Money.
///   The caller chooses the economic or cash-receipt date required by its convention.
/// * `as_of` - Origin for exact actual-day differences.
/// * `currency` - Required native currency of every supplied weight.
/// * `include_as_of` - Whether same-day repayments contribute to the denominator.
///
/// # Errors
///
/// Returns an error on any currency mismatch, negative weight or unrepresentable result.
pub fn repayment_life(
    principal: impl IntoIterator<Item = (Date, Money)>,
    as_of: Date,
    currency: Currency,
    include_as_of: bool,
) -> Result<Option<f64>> {
    let mut total = BigRational::default();
    let mut weighted_days = BigRational::default();
    for (date, amount) in principal {
        if amount.currency() != currency {
            return Err(Error::CurrencyMismatch {
                expected: currency,
                actual: amount.currency(),
            });
        }
        let amount = amount.amount_decimal();
        if amount.is_sign_negative() && !amount.is_zero() {
            return Err(Error::Validation(
                "repayment life weights must be nonnegative".into(),
            ));
        }
        if date < as_of || (!include_as_of && date == as_of) || amount.is_zero() {
            continue;
        }
        let weight = BigRational::new(amount.mantissa().into(), 10_i128.pow(amount.scale()).into());
        weighted_days += &weight * BigRational::from_integer((date - as_of).whole_days().into());
        total += weight;
    }
    if total == BigRational::default() {
        return Ok(None);
    }
    rational_to_f64(&(weighted_days / (total * BigRational::from_integer(365.into())))).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn same_day_life_is_distinct_from_no_repayments() {
        let today = date!(2025 - 01 - 01);
        let usd = Money::from((100_i64, Currency::USD));
        assert_eq!(
            repayment_life([(today, usd)], today, Currency::USD, false).unwrap(),
            None
        );
        assert_eq!(
            repayment_life([(today, usd)], today, Currency::USD, true).unwrap(),
            Some(0.0)
        );
        assert_eq!(
            repayment_life(
                [(today, usd), (date!(2026 - 01 - 01), usd)],
                today,
                Currency::USD,
                true
            )
            .unwrap(),
            Some(0.5)
        );
        assert!(
            repayment_life(
                [(today, Money::from((-100_i64, Currency::USD)))],
                today,
                Currency::USD,
                false
            )
            .is_err()
        );
        assert!(repayment_life([(today, usd)], today, Currency::EUR, false).is_err());
    }
}
