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
    let params = LifeParams {
        as_of,
        currency,
        include_as_of,
    };
    let mut acc = ScaledU128::default();
    let mut iter = principal.into_iter();
    while let Some((date, amount)) = iter.next() {
        let Some(row) = validate_and_extract_row(date, amount, params)? else {
            continue;
        };
        let Some(next) = acc.try_add(row) else {
            return finish_in_bigint(acc, row, iter, params);
        };
        acc = next;
    }
    if acc.total == 0 {
        return Ok(None);
    }
    if acc.weighted_days == 0 {
        return Ok(Some(0.0));
    }
    if let Some(den) = acc.total.checked_mul(365) {
        if acc.weighted_days <= MAX_EXACT_F64_INT && den <= MAX_EXACT_F64_INT {
            return Ok(Some((acc.weighted_days as f64) / (den as f64)));
        }
        return rational_to_f64(&BigRational::new_raw(acc.weighted_days.into(), den.into()))
            .map(Some);
    }
    let weighted_days = BigRational::from_integer(acc.weighted_days.into())
        .into_raw()
        .0;
    let mut total = BigRational::from_integer(acc.total.into()).into_raw().0;
    total *= 365_u32;
    rational_to_f64(&BigRational::new_raw(weighted_days, total)).map(Some)
}

/// Exact integer powers `10^0 ..= 10^28` (`Decimal::MAX_SCALE == 28`; `10^28 < 2^94 < u128::MAX`).
const POW10_U128: [u128; 29] = {
    let mut table = [1_u128; 29];
    let mut i = 1;
    while i < 29 {
        table[i] = table[i - 1] * 10;
        i += 1;
    }
    table
};

/// Exact integer ceiling for lossless `u128 -> f64` cast (`2^53`).
const MAX_EXACT_F64_INT: u128 = 1_u128 << 53;

#[derive(Clone, Copy)]
struct LifeParams {
    as_of: Date,
    currency: Currency,
    include_as_of: bool,
}

#[derive(Clone, Copy)]
struct EligibleRow {
    mantissa: u128,
    scale: u32,
    days: u128,
}

#[derive(Clone, Copy, Default)]
struct ScaledU128 {
    total: u128,
    weighted_days: u128,
    scale: u32,
}

#[inline]
fn pow10_u128(exp: u32) -> Option<u128> {
    POW10_U128.get(exp as usize).copied()
}

#[inline]
fn validate_and_extract_row(
    date: Date,
    amount: Money,
    params: LifeParams,
) -> Result<Option<EligibleRow>> {
    if amount.currency() != params.currency {
        return Err(Error::CurrencyMismatch {
            expected: params.currency,
            actual: amount.currency(),
        });
    }
    let dec = amount.amount_decimal();
    if dec.is_sign_negative() && !dec.is_zero() {
        return Err(Error::Validation(
            "repayment life weights must be nonnegative".into(),
        ));
    }
    if date < params.as_of || (!params.include_as_of && date == params.as_of) || dec.is_zero() {
        return Ok(None);
    }
    let days = u128::from((date - params.as_of).whole_days().unsigned_abs());
    Ok(Some(EligibleRow {
        mantissa: dec.mantissa().unsigned_abs(),
        scale: dec.scale(),
        days,
    }))
}

impl ScaledU128 {
    #[inline]
    fn try_add(self, row: EligibleRow) -> Option<Self> {
        if self.total == 0 {
            let wd = row.mantissa.checked_mul(row.days)?;
            return Some(Self {
                total: row.mantissa,
                weighted_days: wd,
                scale: row.scale,
            });
        }
        let (next_scale, base_total, base_wd, row_weight) = if row.scale == self.scale {
            (self.scale, self.total, self.weighted_days, row.mantissa)
        } else if row.scale < self.scale {
            let factor = pow10_u128(self.scale - row.scale)?;
            (
                self.scale,
                self.total,
                self.weighted_days,
                row.mantissa.checked_mul(factor)?,
            )
        } else {
            let factor = pow10_u128(row.scale - self.scale)?;
            (
                row.scale,
                self.total.checked_mul(factor)?,
                self.weighted_days.checked_mul(factor)?,
                row.mantissa,
            )
        };
        let row_wd = row_weight.checked_mul(row.days)?;
        let next_total = base_total.checked_add(row_weight)?;
        let next_wd = base_wd.checked_add(row_wd)?;
        Some(Self {
            total: next_total,
            weighted_days: next_wd,
            scale: next_scale,
        })
    }
}

#[cold]
#[inline(never)]
fn finish_in_bigint(
    acc: ScaledU128,
    pending: EligibleRow,
    rest: impl Iterator<Item = (Date, Money)>,
    params: LifeParams,
) -> Result<Option<f64>> {
    let mut weighted_days = BigRational::from_integer(acc.weighted_days.into())
        .into_raw()
        .0;
    let mut total = BigRational::from_integer(acc.total.into()).into_raw().0;
    let mut scale = acc.scale;
    let mut has_positive_days = acc.weighted_days > 0;

    let mut push_row = |row: EligibleRow| -> Result<()> {
        has_positive_days |= row.days > 0;
        if row.scale > scale {
            let factor = pow10_u128(row.scale - scale)
                .ok_or_else(|| Error::Internal("decimal scale exceeds 28".into()))?;
            total *= factor;
            weighted_days *= factor;
            scale = row.scale;
        }
        if row.scale == scale {
            total += row.mantissa;
            if let Some(row_wd) = row.mantissa.checked_mul(row.days) {
                weighted_days += row_wd;
            } else {
                let mut row_wd = BigRational::from_integer(row.mantissa.into()).into_raw().0;
                row_wd *= row.days;
                weighted_days += row_wd;
            }
        } else {
            let factor = pow10_u128(scale - row.scale)
                .ok_or_else(|| Error::Internal("decimal scale exceeds 28".into()))?;
            if let Some(scaled_w) = row.mantissa.checked_mul(factor)
                && let Some(scaled_wd) = scaled_w.checked_mul(row.days)
            {
                total += scaled_w;
                weighted_days += scaled_wd;
            } else {
                let mut weight = BigRational::from_integer(row.mantissa.into()).into_raw().0;
                weight *= factor;
                weighted_days += &weight * row.days;
                total += weight;
            }
        }
        Ok(())
    };

    push_row(pending)?;
    for (date, amount) in rest {
        if let Some(row) = validate_and_extract_row(date, amount, params)? {
            push_row(row)?;
        }
    }
    if !has_positive_days {
        return Ok(Some(0.0));
    }
    total *= 365_u32;
    rational_to_f64(&BigRational::new_raw(weighted_days, total)).map(Some)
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
