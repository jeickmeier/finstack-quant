//! Audit tests for accrued interest calculations.
//!
//! These tests validate that accrued interest is correctly calculated and
//! attributed to the appropriate periods for fixed-income instruments.
//! The tests verify:
//!
//! - **Accrual accumulation**: Interest accrues linearly between coupon dates
//! - **Cash payment timing**: Coupon payments occur on the correct dates
//! - **Accrual reset**: Accrued interest resets to zero after payment
//! - **Period attribution**: Cashflows are assigned to correct reporting periods
//!
//! # Conventions
//!
//! - **Periods**: Half-open intervals `[start, end)` - a cashflow on `end` falls
//!   into the next period
//! - **Day count**: Tests use the bond's default day count (typically 30/360 for
//!   corporate bonds or ACT/ACT for government bonds)
//! - **Accrual direction**: Positive accrued = interest earned but not yet paid
//!
//! # References
//!
//! - ISDA 2006 Definitions for day count conventions
//! - Bond market conventions per SIFMA guidelines

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use time::Month;

use crate::support;

/// A USD 1m bond paying 5% semiannually accrues on US 30/360. The
/// June 30 close is one 30/360 day short of the full USD 25,000 coupon.
/// The July 1 payment belongs to July under the half-open reporting grid.
#[test]
fn test_accrued_interest_semi_annual_bond() -> Result<(), Box<dyn std::error::Error>> {
    // Semi-annual bond: 5% coupon, $1M face value
    // First coupon: July 1, 2025 (6 months after issue)
    // Semi-annual coupon = 1,000,000 × 5% ÷ 2 = $25,000
    let issue_date = Date::from_calendar_date(2025, Month::January, 1)?;
    let maturity_date = Date::from_calendar_date(2030, Month::January, 1)?;

    let bond = Bond::fixed(
        InstrumentId::new("BOND-AUDIT"),
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        issue_date,
        maturity_date,
        finstack_quant_core::dates::StubKind::ShortFront,
        CurveId::new("USD-OIS"),
    )?;

    let cashflows = support::bond_flows([("BOND-AUDIT", bond)], "2025M1..M12", issue_date);
    assert_eq!(cashflows.totals.len(), 12);
    let get_metrics = |month: u8, scope: &str| {
        let period_id =
            finstack_quant_core::dates::PeriodId::month(2025, month).expect("valid period fixture");
        let accrued = cashflows
            .get_component("accrued_interest", scope, &period_id)
            .expect("accrued");
        let cash = cashflows
            .get_component("interest_expense_cash", scope, &period_id)
            .expect("cash");
        (accrued, cash)
    };
    // US corporate 30/360, USD 25,000 semiannual coupon. Each close earns
    // through its last day, so the first numerators are 30, 60, 90, 120 and
    // 150 days. The coupon paid on July 1 is unpaid at the June close, which
    // carries all 180 days; July pays it and starts the next accrual.
    for (month, accrued, paid) in [
        (1, 4166.666666666667, 0.),
        (2, 8333.333333333334, 0.),
        (3, 12500., 0.),
        (4, 16666.666666666668, 0.),
        (5, 20833.333333333332, 0.),
        (6, 25000., 0.),
        (7, 4166.666666666667, 25000.),
        (8, 8333.333333333334, 0.),
        (9, 12500., 0.),
        (10, 16666.666666666668, 0.),
        (11, 20833.333333333332, 0.),
        (12, 25000., 0.),
    ] {
        for scope in ["BOND-AUDIT", "total"] {
            let (actual_accrued, actual_cash) = get_metrics(month, scope);
            assert_eq!(actual_cash, paid, "cash M{month}");
            assert!(
                (actual_accrued - accrued).abs() < 1e-8,
                "accrual M{month}: {actual_accrued}"
            );
        }
    }
    Ok(())
}
