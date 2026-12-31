//! Single monetary boundary for parent coupons and replay.

use super::CouponType;
use super::emission::{GENERATED_PRINCIPAL_SCALE, post_modelled_principal};
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use num_bigint::{BigInt, Sign};
use num_rational::BigRational;
use rust_decimal::Decimal;

pub(crate) fn exact(value: Decimal) -> BigRational {
    BigRational::new(value.mantissa().into(), 10_i128.pow(value.scale()).into())
}

/// Round from the original exact numerator at each candidate scale. Dividing a
/// previously rounded coefficient would round some close ties twice.
fn rounded(value: &BigRational, max_scale: u32) -> Result<Decimal> {
    let denominator = value.denom().magnitude();
    let mut scaled = value.numer().magnitude() * num_bigint::BigUint::from(10_u128.pow(max_scale));
    let max = num_bigint::BigUint::from(Decimal::MAX.mantissa().unsigned_abs());
    if value.numer().magnitude() > &(&max * denominator) {
        return Err(Error::Validation(
            "exact result exceeds Decimal range".into(),
        ));
    }
    for scale in (0..=max_scale).rev() {
        let mut q = &scaled / denominator;
        if q <= max {
            let twice = (&scaled % denominator) << 1_usize;
            if twice > *denominator || (twice == *denominator && q.bit(0)) {
                q += 1_u8;
            }
            if q <= max {
                let signed = BigInt::from_biguint(value.numer().sign(), q);
                return i128::try_from(signed)
                    .ok()
                    .and_then(|n| Decimal::try_from_i128_with_scale(n, scale).ok())
                    .map(|d| d.normalize())
                    .ok_or_else(|| Error::Validation("invalid Decimal coefficient".into()));
            }
        }
        scaled /= 10_u8;
    }
    Err(Error::Validation(
        "exact result exceeds Decimal range".into(),
    ))
}

pub(crate) fn restore(value: &BigRational) -> Result<Decimal> {
    let decimal = rounded(value, Decimal::MAX_SCALE)?;
    if decimal.is_zero() && value.numer().sign() != Sign::NoSign {
        return Err(Error::Validation(
            "nonzero result below Decimal precision".into(),
        ));
    }
    Ok(decimal)
}

pub(crate) fn weight(fraction: f64) -> Result<Decimal> {
    if fraction < 0.0 {
        return Err(Error::Validation("negative coupon accrual fraction".into()));
    }
    f64_to_decimal(fraction)
}

pub(crate) fn interest(balance: Decimal, rate: Decimal, fraction: f64) -> Result<Decimal> {
    if balance < Decimal::ZERO {
        return Err(Error::Validation("negative coupon principal".into()));
    }
    restore(&(exact(balance) * exact(rate) * exact(weight(fraction)?)))
}

/// Capitalize once per coupon. A cash-bearing split takes the exact residual
/// after the stock has admitted the 12-place posting.
pub(crate) fn allocate(
    total: Decimal,
    kind: CouponType,
    stock: &mut Money,
) -> Result<(Decimal, Decimal)> {
    let (cash_fraction, pik_fraction) = kind.split_parts()?;
    if pik_fraction.is_zero() {
        return Ok((total, Decimal::ZERO));
    }
    if total < Decimal::ZERO {
        return Err(Error::Validation(format!(
            "negative PIK coupon amount on a parent coupon of {total}"
        )));
    }
    let share = rounded(
        &(exact(total) * exact(pik_fraction)),
        GENERATED_PRINCIPAL_SCALE,
    )?;
    if share.is_zero() {
        return Ok((
            if cash_fraction.is_zero() {
                Decimal::ZERO
            } else {
                total
            },
            Decimal::ZERO,
        ));
    }
    let currency = stock.currency();
    let (closing, posted) = post_modelled_principal(*stock, Money::from_decimal(share, currency))?;
    let cash = if cash_fraction.is_zero() {
        Decimal::ZERO
    } else {
        let remainder = Money::from_decimal(total, currency)
            .checked_sum_exact([posted.checked_neg()])?
            .amount_decimal();
        if remainder <= Decimal::ZERO {
            return Err(Error::Validation(
                "PIK rounding would remove the coupon cash share".into(),
            ));
        }
        remainder
    };
    *stock = closing;
    Ok((cash, posted.amount_decimal()))
}

/// Calculate total, cash and noncash PIK for one constant-balance contractual period.
///
/// # Arguments
///
/// * `notional` - Exact nonnegative principal over the entire period.
/// * `rate` - Contractually admitted annual decimal rate.
/// * `period` - Guarded accrual context owned by the coupon or an authorized
///   termination provision. No payment or capitalization is posted.
/// * `kind` - Contractual cash and capitalization allocation.
pub fn coupon_amount(
    notional: Money,
    rate: Decimal,
    period: &super::SchedulePeriod,
    kind: CouponType,
) -> Result<(Money, Money, Money)> {
    if notional.amount_decimal() < Decimal::ZERO {
        return Err(Error::Validation(
            "coupon principal must be nonnegative".into(),
        ));
    }
    kind.validate()?;
    let total = interest(
        notional.amount_decimal(),
        rate,
        period.get_accrual_year_fraction(),
    )?;
    let mut stock = notional;
    let (cash, pik) = allocate(total, kind, &mut stock)?;
    let money = |value| Money::from_decimal(value, notional.currency());
    Ok((money(total), money(cash), money(pik)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use rust_decimal_macros::dec;

    #[test]
    fn restore_only_after_fusing_the_complete_product() {
        // MAX times two exceeds the monetary range, but a half-year cancels it.
        assert_eq!(
            interest(Decimal::MAX, dec!(2), 0.5).expect("exact cancellation"),
            Decimal::MAX
        );
        assert!(interest(Decimal::MAX, dec!(2), 1.0).is_err());
        // Half of one final Decimal unit would disappear. Half of three
        // units is the tie between one and two, with the even choice two.
        assert!(interest(dec!(0.0000000000000000000000000001), dec!(0.5), 1.0).is_err());
        assert_eq!(
            interest(dec!(0.0000000000000000000000000003), dec!(0.5), 1.0).expect("even tie"),
            dec!(0.0000000000000000000000000002)
        );
    }

    #[test]
    fn post_one_even_pik_share_and_retain_exact_cash() {
        let mut stock = Money::from_decimal(dec!(100), Currency::USD);
        let half = CouponType::split(dec!(0.5)).expect("half cash");
        // At 12 places the nearest even share of five picodollars is two.
        assert_eq!(
            allocate(dec!(0.000000000005), half, &mut stock).expect("split"),
            (dec!(0.000000000003), dec!(0.000000000002))
        );
        assert_eq!(stock.amount_decimal(), dec!(100.000000000002));
        assert_eq!(
            allocate(dec!(0.000000000001), half, &mut stock).expect("suppressed PIK"),
            (dec!(0.000000000001), Decimal::ZERO)
        );
        let small_cash = CouponType::split(dec!(0.01)).expect("one percent cash");
        assert!(allocate(dec!(0.000000000001), small_cash, &mut stock).is_err());
        assert!(allocate(dec!(-1), half, &mut stock).is_err());
        assert_eq!(
            allocate(dec!(-1), CouponType::Cash, &mut stock).expect("signed cash"),
            (dec!(-1), Decimal::ZERO)
        );
        assert_eq!(stock.amount_decimal(), dec!(100.000000000002));
    }
}
