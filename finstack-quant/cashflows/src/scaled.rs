//! Exact intermediate sums shared by period aggregation and principal replay.
//! Callers use Money::checked_sum_exact when the widened coefficient overflows.

use finstack_quant_core::{currency::Currency, money::Money};
use rust_decimal::Decimal;

/// Exact signed powers `10^0 ..= 10^28` (`10^28 < 2^94 < i128::MAX`).
const POW10_I128: [i128; 29] = {
    let mut table = [1_i128; 29];
    let mut i = 1;
    while i < 29 {
        table[i] = table[i - 1] * 10;
        i += 1;
    }
    table
};

/// Exact lossless scaled `i128` addition; returns `None` only on `i128` overflow.
#[inline]
pub(crate) fn add_scaled_i128(
    acc_m: i128,
    acc_s: u32,
    rhs_m: i128,
    rhs_s: u32,
) -> Option<(i128, u32)> {
    if acc_s == rhs_s {
        return acc_m.checked_add(rhs_m).map(|m| (m, acc_s));
    }
    if rhs_s < acc_s {
        let factor = *POW10_I128.get((acc_s - rhs_s) as usize)?;
        let scaled = rhs_m.checked_mul(factor)?;
        acc_m.checked_add(scaled).map(|m| (m, acc_s))
    } else {
        let factor = *POW10_I128.get((rhs_s - acc_s) as usize)?;
        let scaled = acc_m.checked_mul(factor)?;
        scaled.checked_add(rhs_m).map(|m| (m, rhs_s))
    }
}

#[inline]
pub(crate) fn scaled_money(mantissa: i128, scale: u32, currency: Currency) -> Option<Money> {
    Decimal::try_from_i128_with_scale(mantissa, scale)
        .ok()
        .map(|amount| Money::from_decimal(amount, currency))
}
