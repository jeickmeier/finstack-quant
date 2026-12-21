//! Tests for IRR (Internal Rate of Return) and XIRR calculations.
//!
//! Dated roots were computed independently with 60-digit Decimal bisection
//! on the ACT/365F equation, using the calendar dates in each example.
//! Periodic examples use equally spaced cashflows. Comparisons allow
//! binary64 log/exponential conversion and solver error in decimal rates.

use finstack_quant_core::cashflow::{irr, xirr};
use finstack_quant_core::dates::Date;
use finstack_quant_core::{Error, InputError};
use time::Month;

const XIRR_TOLERANCE: f64 = 1e-10;

/// Helper to create dates
fn d(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

/// Reference: Brealey, Myers, Allen - Principles of Corporate Finance (13th ed)
/// Chapter 5, Example 5.3 (simplified for annual IRR)
///
/// Investment pattern: -$1000 upfront, receive $400 annually for 3 years
/// IRR solves: -1000 + 400/(1+r) + 400/(1+r)^2 + 400/(1+r)^3 = 0
#[test]
fn xirr_brealey_myers_three_year_annuity() {
    let flows = vec![
        (d(2024, 1, 1), -1000.0),
        (d(2025, 1, 1), 400.0),
        (d(2026, 1, 1), 400.0),
        (d(2027, 1, 1), 400.0),
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!(
        (rate - 0.096_866_910_416_509_6).abs() < XIRR_TOLERANCE,
        "rate={rate}"
    );
}

/// Reference: Hull - Options, Futures, and Other Derivatives (10th ed)
/// Chapter 4, Example 4.4 (bond yield calculation pattern)
///
/// Simple 2-period return: invest $1000, receive $1100 after 1 year
/// Expected: 10% annual return adjusted for day count
#[test]
fn xirr_hull_simple_annual_return() {
    let flows = vec![(d(2025, 1, 1), -1000.0), (d(2026, 1, 1), 1100.0)];
    let rate = xirr(&flows).expect("unique annual return");
    assert!((rate - 0.1).abs() < XIRR_TOLERANCE, "rate={rate}");
}

// Private Equity / GIPS Style

/// Reference: CFA Institute GIPS Standards - PE/VC performance measurement
///
/// J-curve pattern typical in PE: early drawdowns, later distributions
/// Capital calls: -400K, -300K, -300K over first 18 months
/// Distributions: 200K, 400K, 800K over years 2-4
#[test]
fn xirr_gips_pe_j_curve() {
    let flows = vec![
        (d(2020, 1, 1), -400_000.0), // Initial commitment
        (d(2020, 7, 1), -300_000.0), // Second drawdown
        (d(2021, 1, 1), -300_000.0), // Third drawdown
        (d(2022, 1, 1), 200_000.0),  // First distribution
        (d(2023, 1, 1), 400_000.0),  // Second distribution
        (d(2024, 1, 1), 800_000.0),  // Exit distribution
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!(
        (rate - 0.120_391_867_470_424_37).abs() < XIRR_TOLERANCE,
        "rate={rate}"
    );
}

/// Reference: GIPS methodology for VC fund performance
///
/// High-return VC scenario: 5x MOIC over 1.5 years
/// Investment: $100K at t=0, exit: $500K at t=1.5 years
#[test]
fn xirr_gips_vc_high_return() {
    let flows = vec![
        (d(2022, 1, 1), -100_000.0),
        (d(2023, 7, 1), 500_000.0), // 1.5 years later
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!(
        (rate - 1.932_649_547_319_817_8).abs() < XIRR_TOLERANCE,
        "rate={rate}"
    );
}

// Irregular ACT/365F scenarios

/// Reference: Microsoft Excel XIRR function
///
/// Test case matching Excel XIRR calculation:
/// Total invested: $10,000, total received: $11,000 over 1 year
#[test]
fn xirr_excel_quarterly_returns() {
    let flows = vec![
        (d(2024, 1, 15), -10_000.0),
        (d(2024, 4, 15), 2_750.0),
        (d(2024, 7, 15), 2_750.0),
        (d(2024, 10, 15), 2_750.0),
        (d(2025, 1, 15), 2_750.0),
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!(
        (rate - 0.166_381_957_619_854_64).abs() < XIRR_TOLERANCE,
        "rate={rate}"
    );
}

/// Reference: Microsoft Excel XIRR with irregular dates
///
/// Random irregular payment schedule
#[test]
fn xirr_excel_irregular_dates() {
    let flows = vec![
        (d(2024, 3, 7), -50_000.0),
        (d(2024, 5, 23), -25_000.0),
        (d(2024, 8, 14), 10_000.0),
        (d(2024, 11, 30), 20_000.0),
        (d(2025, 2, 28), 30_000.0),
        (d(2025, 6, 15), 25_000.0),
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!(
        (rate - 0.154_666_683_203_476_6).abs() < XIRR_TOLERANCE,
        "rate={rate}"
    );
}

// Day Count Convention Tests

/// XIRR uses the fixed ACT/365F clock (record 017 #3): there is no day-count
/// argument, and a 182-day holding period annualizes over 365 days.
#[test]
fn xirr_uses_the_fixed_act365f_clock() {
    let flows = [
        (d(2024, 1, 1), -100_000.0),
        (d(2024, 7, 1), 102_500.0), // 182 days
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!(
        (rate - 0.050_767_551_846_438_025).abs() < XIRR_TOLERANCE,
        "rate={rate}"
    );
}

// Edge Cases - Break-Even and Boundaries

/// Test XIRR with exactly break-even return (IRR = 0)
#[test]
fn xirr_breakeven_zero_return() {
    let flows = [(d(2024, 1, 1), -100_000.0), (d(2025, 1, 1), 100_000.0)];
    let rate = xirr(&flows).expect("unique annual return");
    assert!(rate.abs() < XIRR_TOLERANCE, "rate={rate}");
}

/// Test XIRR with same-day cashflows (instant return)
#[test]
fn xirr_same_day_instant_return() {
    // Investment and return on same day - mathematically undefined IRR
    // This should return a typed error (no panic).
    let flows = [(d(2024, 6, 15), -100_000.0), (d(2024, 6, 15), 110_000.0)];

    assert!(matches!(
        xirr(&flows),
        Err(Error::Input(InputError::TooFewPoints))
    ));
}

/// Test XIRR with very long duration (30 years)
#[test]
fn xirr_long_duration_30_years() {
    let flows = vec![
        (d(2024, 1, 1), -100_000.0),
        (d(2054, 1, 1), 500_000.0), // 30 years later
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!(
        (rate - 0.055_071_739_554_674_94).abs() < XIRR_TOLERANCE,
        "rate={rate}"
    );
}

// Edge Cases - Near Singularity (r approaching -1)

#[test]
fn irr_handles_near_minus_one_singularity() {
    for (payoff, expected) in [(0.5, -0.995), (0.2, -0.998), (0.01, -0.9999)] {
        let rate = irr(&[-100.0, payoff]).expect("distressed unique return must converge");
        assert!((rate - expected).abs() < 1e-12);
    }
}

#[test]
fn irr_handles_total_loss() {
    // Total loss scenario: invest 100, get 0 back
    // This has no finite solution above -1: the zero payoff cannot offset the investment.
    let amounts = [-100.0, 0.0];
    let result = irr(&amounts);

    // Should error (no sign change) or handle gracefully
    // Zero return means no sign change since -100 and 0 don't have opposite signs
    assert!(
        result.is_err(),
        "Total loss (no positive cashflow) should error"
    );
}

#[test]
fn irr_handles_99_percent_loss() {
    let rate = irr(&[-100.0, 1.0]).expect("unique periodic return");
    assert!((rate - (-0.99)).abs() < 1e-12, "rate={rate}");
}

// Edge Cases - Multiple Roots (Non-Conventional Cashflows)

#[test]
fn irr_multiple_sign_changes_return_the_root_closest_to_zero() {
    // Mining-project pattern -100, +320, -320, +100. In g = 1 + r the NPV
    // times g^3 is -(g - 1)(g^2 - 2.2g + 1): roots g = 1 and
    // 1.1 -/+ sqrt(0.21), i.e. r = 0 and about -35.8% and +55.8%. Zero is
    // the closest to zero.
    let rate = irr(&[-100.0, 320.0, -320.0, 100.0]).expect("closest root");
    assert!(rate.abs() < 1e-12, "rate={rate}");
}

#[test]
fn irr_two_sign_changes_pattern_returns_the_root_closest_to_zero() {
    // Invest, profit, reinvest: -100, +210, -100. -g^2 + 2.1g - 1 = 0 gives
    // g = 1.05 -/+ sqrt(0.1025): r = 0.05 - sqrt(0.1025) (about -27.0%) and
    // r = 0.05 + sqrt(0.1025) (about +37.0%); the negative root is closer.
    // 0.05 - sqrt(0.1025) = -0.270156211871642... (Python Decimal, 60 digits).
    let rate = irr(&[-100.0, 210.0, -100.0]).expect("closest root");
    assert!((rate + 0.270_156_211_871_642).abs() < 1e-10, "rate={rate}");
}

// Edge Cases - Extreme Returns

#[test]
fn irr_handles_very_high_return() {
    let rate = irr(&[-100.0, 1000.0]).expect("unique periodic return");
    assert!((rate - (9.0)).abs() < 1e-12, "rate={rate}");
}

#[test]
fn irr_handles_100x_return() {
    let rate = irr(&[-100.0, 10000.0]).expect("unique periodic return");
    assert!((rate - (99.0)).abs() < 1e-12, "rate={rate}");
}

#[test]
fn irr_handles_small_positive_return() {
    let rate = irr(&[-100.0, 100.1]).expect("unique periodic return");
    assert!((rate - (0.001)).abs() < 1e-12, "rate={rate}");
}

#[test]
fn irr_handles_small_negative_return() {
    let rate = irr(&[-100.0, 99.9]).expect("unique periodic return");
    assert!((rate - (-0.001)).abs() < 1e-12, "rate={rate}");
}

// XIRR Duration and Pattern Edge Cases

#[test]
fn xirr_handles_very_short_duration() {
    // Very short investment: 1 week
    let flows = vec![
        (d(2025, 1, 1), -100_000.0),
        (d(2025, 1, 8), 101_000.0), // 1% return in 1 week
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!(
        (rate - 0.680_075_411_492_519_6).abs() < XIRR_TOLERANCE,
        "rate={rate}"
    );
}

#[test]
fn xirr_handles_same_day_multiple_flows() {
    // Multiple flows on same day - should aggregate correctly
    let flows = vec![
        (d(2025, 1, 1), -50_000.0),
        (d(2025, 1, 1), -50_000.0), // Second investment same day
        (d(2026, 1, 1), 110_000.0),
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!((rate - 0.1).abs() < XIRR_TOLERANCE, "rate={rate}");
}

#[test]
fn xirr_handles_distant_horizon() {
    // Very long horizon: 50 years
    let flows = vec![
        (d(2025, 1, 1), -100_000.0),
        (d(2075, 1, 1), 1_000_000.0), // 10x over 50 years
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!(
        (rate - 0.047_096_861_715_057_71).abs() < XIRR_TOLERANCE,
        "rate={rate}"
    );
}

// Input Validation Tests

#[test]
fn irr_rejects_single_cashflow() {
    let amounts = [-100.0];
    let result = irr(&amounts);
    assert!(result.is_err(), "Single cashflow should error");
}

#[test]
fn irr_rejects_empty_cashflows() {
    let amounts: Vec<f64> = vec![];
    let result = irr(&amounts);
    assert!(result.is_err(), "Empty cashflows should error");
}

#[test]
fn irr_rejects_all_positive_cashflows() {
    // All positive = no investment pattern
    let amounts = [100.0, 200.0, 300.0];
    let result = irr(&amounts);
    assert!(result.is_err(), "All positive cashflows should error");
}

#[test]
fn irr_rejects_all_negative_cashflows() {
    // All negative = no return pattern
    let amounts = [-100.0, -200.0, -300.0];
    let result = irr(&amounts);
    assert!(result.is_err(), "All negative cashflows should error");
}

#[test]
fn xirr_rejects_single_flow() {
    let flows = [(d(2025, 1, 1), -100_000.0)];
    let result = xirr(&flows);
    assert!(result.is_err(), "Single dated flow should error");
}

#[test]
fn xirr_rejects_all_same_sign() {
    let flows = [(d(2025, 1, 1), 100_000.0), (d(2026, 1, 1), 200_000.0)];
    let result = xirr(&flows);
    assert!(result.is_err(), "All same sign flows should error");
}

#[test]
fn xirr_rejects_unsorted_multi_sign_change_flows_without_a_root() {
    let flows = [
        (d(2026, 1, 1), 250.0),
        (d(2025, 1, 1), -100.0),
        (d(2027, 1, 1), -175.0),
    ];

    // Sorted, on whole 365-day years: -100 + 250/g - 175/g^2 with
    // g = 1 + r. -g^2 + 2.5g - 1.75 has discriminant 6.25 - 7 < 0, so no
    // rate solves.
    let error = xirr(&flows).expect_err("time-ordered net flows have no root");
    assert!(error.to_string().contains("no root"), "{error}");
}

#[test]
fn xirr_ignores_zero_flows_when_detecting_sign_changes() {
    let flows = [
        (d(2025, 1, 1), -100.0),
        (d(2025, 6, 1), 0.0),
        (d(2026, 1, 1), 120.0),
    ];
    let rate = xirr(&flows).expect("unique annual return");
    assert!((rate - 0.2).abs() < XIRR_TOLERANCE, "rate={rate}");
}
