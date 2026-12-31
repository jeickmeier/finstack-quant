//! Canonical market tenor conversion for swaption underlying swaps.

use finstack_quant_core::dates::{Date, DateExt};

/// Maximum calendar-day deviation allowed between `end` and `start + months`
/// to accommodate business-day roll adjustments without accepting bespoke or
/// sub-month spans (for example, a 1-day January-to-February interval).
const MAX_ROLL_ADJUSTMENT_DAYS: i64 = 5;

/// Convert effective swap dates to the canonical market tenor coordinate.
///
/// Swaption cubes are rectangular grids labeled by contractual month/year
/// tenors (for example, 2Y, 5Y, 10Y), not by day-count year fractions. Business
/// day adjustment and settlement lag can shorten or lengthen the actual accrual
/// interval by a few days without changing that market tenor label.
///
/// Day-of-month is checked against `start.add_months(months)` so that short or
/// non-whole-month spans (such as a 1-day Jan 31 to Feb 1 range) are rejected
/// instead of returning a spurious monthly tenor.
///
/// # Arguments
///
/// * `start` - Contractual effective date of the underlying swap.
/// * `end` - Contractual maturity date of the underlying swap.
///
/// # Errors
///
/// Returns a validation error when `end` is not after `start` or the dates do
/// not match a positive whole-month tenor (within business-day roll bounds).
pub fn contractual_swap_tenor_years(start: Date, end: Date) -> finstack_quant_core::Result<f64> {
    if end <= start {
        return Err(finstack_quant_core::Error::Validation(format!(
            "swaption underlying maturity {end} must be after effective start {start}"
        )));
    }
    let raw_months = (end.year() - start.year()) * 12 + i32::from(end.month() as u8)
        - i32::from(start.month() as u8);
    let mut best: Option<(i32, i64)> = None;
    for candidate in [raw_months - 1, raw_months, raw_months + 1] {
        if candidate < 0 {
            continue;
        }
        let shifted = start.add_months(candidate)?;
        let diff = (end - shifted).whole_days().abs();
        if best.is_none_or(|(_, best_diff)| diff < best_diff) {
            best = Some((candidate, diff));
        }
    }
    let Some((months, diff)) = best else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "swaption underlying dates {start} to {end} do not define a positive monthly tenor"
        )));
    };
    if months <= 0 || diff > MAX_ROLL_ADJUSTMENT_DAYS {
        return Err(finstack_quant_core::Error::Validation(format!(
            "swaption underlying dates {start} to {end} do not match a positive whole-month tenor"
        )));
    }
    Ok(f64::from(months) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn rejects_one_day_month_boundary_and_mid_month_spans() {
        assert!(
            contractual_swap_tenor_years(date!(2025 - 01 - 31), date!(2025 - 02 - 01)).is_err()
        );
        assert!(
            contractual_swap_tenor_years(date!(2025 - 01 - 01), date!(2025 - 02 - 15)).is_err()
        );
        assert!(
            contractual_swap_tenor_years(date!(2025 - 03 - 10), date!(2025 - 03 - 20)).is_err()
        );
    }

    #[test]
    fn accepts_exact_eom_and_bdc_rolled_whole_month_tenors() {
        assert_eq!(
            contractual_swap_tenor_years(date!(2025 - 01 - 15), date!(2025 - 02 - 15)).unwrap(),
            1.0 / 12.0
        );
        assert_eq!(
            contractual_swap_tenor_years(date!(2025 - 01 - 31), date!(2025 - 02 - 28)).unwrap(),
            1.0 / 12.0
        );
        // 5Y swap with a -2 day business-day roll at maturity.
        assert_eq!(
            contractual_swap_tenor_years(date!(2027 - 01 - 18), date!(2032 - 01 - 16)).unwrap(),
            5.0
        );
    }
}
