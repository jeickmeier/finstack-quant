//! Day count convention tests
//!
//! Tests for all ISDA-standard day count conventions:
//!
//! ## 30/360 Family
//! - 30/360 US (Bond Basis) with end-of-month rules
//! - 30E/360 (Eurobond Basis)
//!
//! ## Actual-Based Conventions
//! - Act/Act (ISDA)
//! - Act/Act (ISMA) - frequency-dependent
//! - Act/365L (ISDA A009 coupon-end-year rule)
//! - Act/360
//! - Act/365
//!
//! ## Business Day Count
//! - Bus/252 - calendar-dependent
//!
//! Fractions use independent calendar-day counts and 60-digit Decimal
//! evaluation of the stated convention. BUS/252 controls use QuantLib TARGET.
//! Tolerances cover binary64 rounding of the returned year fractions.

use super::common::{DAYCOUNT_TOLERANCE, by_id, make_date};
use finstack_quant_core::dates::{Date, DayCount, DayCountContext, Tenor, TenorUnit};
use proptest::prelude::*;
use time::Duration;

const TOL: f64 = DAYCOUNT_TOLERANCE;

/// ACT/ACT ICMA year fraction measured against an explicit nominal coupon
/// period and coupon frequency.
fn icma_with_period(
    start: Date,
    end: Date,
    frequency: Tenor,
    reference_start: Date,
    reference_end: Date,
) -> finstack_quant_core::Result<f64> {
    DayCount::ActActIsma.year_fraction(
        start,
        end,
        DayCountContext {
            frequency: Some(frequency),
            coupon_period: Some((reference_start, reference_end)),
            ..Default::default()
        },
    )
}

fn annual_coupon(start: Date, end: Date) -> DayCountContext<'static> {
    DayCountContext {
        frequency: Some(Tenor::annual()),
        coupon_period: Some((start, end)),
        ..Default::default()
    }
}

#[test]
fn year_fraction_rejects_inverted_dates_but_signed_accepts_them() {
    let start = make_date(2025, 7, 1);
    let end = make_date(2025, 1, 1);
    let ctx = DayCountContext::default();

    assert!(DayCount::Act365F.year_fraction(start, end, ctx).is_err());
    let signed = DayCount::Act365F
        .signed_year_fraction(start, end, ctx)
        .expect("signed year fraction should allow inverted dates");

    assert!((signed + 0.495_890_410_958_904_1).abs() < TOL);
    assert_eq!(
        DayCount::Act365F
            .signed_year_fraction(start, start, ctx)
            .expect("same date"),
        0.0
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn actual_daycounts_are_non_negative_and_monotone(
        start_offset in 0_i64..10_000,
        first_span in 0_i64..2_000,
        second_span in 0_i64..2_000,
    ) {
        let start = make_date(1990, 1, 1) + Duration::days(start_offset);
        let middle = start + Duration::days(first_span);
        let end = middle + Duration::days(second_span);
        let ctx = DayCountContext::default();

        for day_count in [DayCount::Act360, DayCount::Act365F] {
            let first = day_count.year_fraction(start, middle, ctx).unwrap();
            let second = day_count.year_fraction(middle, end, ctx).unwrap();
            let total = day_count.year_fraction(start, end, ctx).unwrap();

            prop_assert!(first >= 0.0);
            prop_assert!(second >= 0.0);
            prop_assert!(first <= total);
            prop_assert!(second <= total);
            // Actual-day conventions divide a day count by a constant, so
            // adjoining intervals add up to the whole span.
            prop_assert!((first + second - total).abs() < TOL);
        }
    }
}

#[test]
fn actual_daycounts_match_both_slices_and_the_full_span() {
    // End of 2023 through leap day to 31 March 2024, split after 60 days.
    let start = make_date(2023, 12, 31);
    let mid = make_date(2024, 2, 29);
    let end = make_date(2024, 3, 31);
    let ctx = DayCountContext::default();
    for (dc, first, second, full) in [
        (
            DayCount::Act360,
            0.166_666_666_666_666_66,
            0.086_111_111_111_111_11,
            0.252_777_777_777_777_77,
        ),
        (
            DayCount::Act365F,
            0.164_383_561_643_835_6,
            0.084_931_506_849_315_07,
            0.249_315_068_493_150_7,
        ),
    ] {
        assert!((dc.year_fraction(start, mid, ctx).unwrap() - first).abs() < TOL);
        assert!((dc.year_fraction(mid, end, ctx).unwrap() - second).abs() < TOL);
        assert!((dc.year_fraction(start, end, ctx).unwrap() - full).abs() < TOL);
    }
}

// 30/360 US (Bond Basis) - ISDA 2006 Section 4.16(f)

#[test]
fn thirty360_us_feb28_to_mar31_non_leap() {
    // ISDA: Feb 28 (last day of Feb in non-leap year) -> treat as day 30
    // Mar 31 -> treat as day 30 (since D1 was adjusted to 30)
    // Result: (30 - 30) + 30 = 30 days
    let yf = DayCount::Thirty360
        .year_fraction(
            make_date(2025, 2, 28),
            make_date(2025, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.083_333_333_333_333_33).abs() < TOL,
        "Expected 30/360, got {}",
        yf
    );
}

#[test]
fn thirty360_us_feb29_to_mar31_leap() {
    // Leap year: Feb 29 is last day of Feb -> treat as day 30
    // Mar 31 -> treat as day 30 (since D1 was adjusted to 30)
    // Result: (30 - 30) + 30 = 30 days
    let yf = DayCount::Thirty360
        .year_fraction(
            make_date(2024, 2, 29),
            make_date(2024, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.083_333_333_333_333_33).abs() < TOL,
        "Expected 30/360, got {}",
        yf
    );
}

#[test]
fn thirty360_us_feb27_to_mar31() {
    // Feb 27 is NOT last day of Feb -> D1 stays 27
    // Mar 31 -> stays 31 (D1 was not 30)
    // Result: (31 - 27) + 30 = 34 days
    let yf = DayCount::Thirty360
        .year_fraction(
            make_date(2025, 2, 27),
            make_date(2025, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.094_444_444_444_444_44).abs() < TOL,
        "Expected 34/360, got {}",
        yf
    );
}

#[test]
fn thirty360_us_feb28_to_feb28_next_year() {
    // Both are last day of Feb (non-leap 2024 to non-leap 2025)
    // D1 = 30, D2 = 30 (both adjusted)
    // Result: 360 days = 1.0
    let yf = DayCount::Thirty360
        .year_fraction(
            make_date(2024, 2, 28),
            make_date(2025, 2, 28),
            DayCountContext::default(),
        )
        .unwrap();
    assert!((yf - 1.0).abs() < TOL, "Expected 1.0, got {}", yf);
}

#[test]
fn thirty360_us_feb29_to_feb28_next_year() {
    // Feb 29 (leap) to Feb 28 (non-leap next year)
    // Both are last day of Feb -> both adjusted to 30
    // Result: 360 days = 1.0
    let yf = DayCount::Thirty360
        .year_fraction(
            make_date(2024, 2, 29),
            make_date(2025, 2, 28),
            DayCountContext::default(),
        )
        .unwrap();
    assert!((yf - 1.0).abs() < TOL, "Expected 1.0, got {}", yf);
}

#[test]
fn thirty360_us_jan31_to_feb28() {
    // Jan 31 -> D1 = 30 (31 rule)
    // Feb 28 (last day) -> but D1 was not Feb EOM, so we check D2 EOM rule
    // Result depends on whether D1 was Feb EOM (it wasn't)
    // So D2 stays 28
    // Days: (28 - 30) + 30 = 28 days
    let yf = DayCount::Thirty360
        .year_fraction(
            make_date(2025, 1, 31),
            make_date(2025, 2, 28),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.077_777_777_777_777_78).abs() < TOL,
        "Expected 28/360, got {}",
        yf
    );
}

#[test]
fn thirty360_us_feb28_to_mar30() {
    // Feb 28 (EOM) -> D1 = 30
    // Mar 30 -> D2 stays 30 (not 31)
    // Days: (30 - 30) + 30 = 30 days
    let yf = DayCount::Thirty360
        .year_fraction(
            make_date(2025, 2, 28),
            make_date(2025, 3, 30),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.083_333_333_333_333_33).abs() < TOL,
        "Expected 30/360, got {}",
        yf
    );
}

#[test]
fn thirty360_us_feb28_to_apr30() {
    // Feb 28 (EOM) -> D1 = 30
    // Apr 30 -> D2 stays 30
    // Days: (30 - 30) + 60 = 60 days
    let yf = DayCount::Thirty360
        .year_fraction(
            make_date(2025, 2, 28),
            make_date(2025, 4, 30),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.166_666_666_666_666_66).abs() < TOL,
        "Expected 60/360, got {}",
        yf
    );
}

// 30E/360 (Eurobond Basis) - ISDA 2006 Section 4.16(g)

#[test]
fn thirty_e360_d2_always_30_when_31() {
    // 30E/360: D2=31 -> 30 unconditionally (unlike US)
    // Jan 30 to Mar 31: D1=30, D2=30 (adjusted from 31)
    // Days: (30-30) + 60 = 60 days
    let yf = DayCount::ThirtyE360
        .year_fraction(
            make_date(2025, 1, 30),
            make_date(2025, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.166_666_666_666_666_66).abs() < TOL,
        "Expected 60/360, got {}",
        yf
    );
}

#[test]
fn thirty_e360_vs_us_difference() {
    // Key test showing the difference between US and European conventions
    // Jan 15 to Mar 31: D1=15, D2=31
    // US: D1_adj = 15 (not 31), D2=31 stays (D1_adj != 30) -> Days = (31-15) + 60 = 76
    // Euro: D1_adj = 15, D2=30 (always adjust 31) -> Days = (30-15) + 60 = 75
    let us = DayCount::Thirty360
        .year_fraction(
            make_date(2025, 1, 15),
            make_date(2025, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();
    let euro = DayCount::ThirtyE360
        .year_fraction(
            make_date(2025, 1, 15),
            make_date(2025, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();

    assert!(
        (us - 0.211_111_111_111_111_1).abs() < TOL,
        "US expected 76/360, got {}",
        us
    );
    assert!(
        (euro - 0.208_333_333_333_333_34).abs() < TOL,
        "Euro expected 75/360, got {}",
        euro
    );
    assert!(us > euro);
}

#[test]
fn thirty_e360_full_year() {
    // Full year should be 360/360 = 1.0
    let yf = DayCount::ThirtyE360
        .year_fraction(
            make_date(2025, 1, 1),
            make_date(2026, 1, 1),
            DayCountContext::default(),
        )
        .unwrap();
    assert!((yf - 1.0).abs() < TOL, "Expected 1.0, got {}", yf);
}

#[test]
fn thirty_e360_jan31_to_mar31() {
    // D1=31 -> 30, D2=31 -> 30 (Euro always adjusts)
    // Days: (30-30) + 60 = 60 days
    let yf = DayCount::ThirtyE360
        .year_fraction(
            make_date(2025, 1, 31),
            make_date(2025, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.166_666_666_666_666_66).abs() < TOL,
        "Expected 60/360, got {}",
        yf
    );
}

#[test]
fn thirty_e360_jan31_to_mar31_same_as_us() {
    // When D1=31 (adjusted to 30), both conventions give same result for D2=31
    // US: D1_adj=30, D2=31 -> D2=30 (because D1_adj==30)
    // Euro: D1_adj=30, D2=31 -> D2=30 (always)
    let us = DayCount::Thirty360
        .year_fraction(
            make_date(2025, 1, 31),
            make_date(2025, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();
    let euro = DayCount::ThirtyE360
        .year_fraction(
            make_date(2025, 1, 31),
            make_date(2025, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();

    assert!(
        (us - euro).abs() < TOL,
        "US and Euro should be equal when D1=31: US={}, Euro={}",
        us,
        euro
    );
}

#[test]
fn thirty_e360_feb28_not_adjusted() {
    // 30E/360 does NOT have Feb EOM rule like US does
    // Feb 28 stays as day 28
    // Feb 28 to Mar 31: D1=28, D2=30 (31 adjusted)
    // Days: (30-28) + 30 = 32 days
    let yf = DayCount::ThirtyE360
        .year_fraction(
            make_date(2025, 2, 28),
            make_date(2025, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.088_888_888_888_888_89).abs() < TOL,
        "Expected 32/360, got {}",
        yf
    );
}

#[test]
fn thirty_e360_short_period() {
    // Jan 15 to Jan 25 = 10 days
    let yf = DayCount::ThirtyE360
        .year_fraction(
            make_date(2025, 1, 15),
            make_date(2025, 1, 25),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.027_777_777_777_777_776).abs() < TOL,
        "Expected 10/360, got {}",
        yf
    );
}

#[test]
fn thirty_e360_dec31_to_jan31() {
    // Dec 31 to Jan 31 (next year)
    // D1=31 -> 30, D2=31 -> 30
    // Days: (30-30) + 30 = 30 days
    let yf = DayCount::ThirtyE360
        .year_fraction(
            make_date(2024, 12, 31),
            make_date(2025, 1, 31),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.083_333_333_333_333_33).abs() < TOL,
        "Expected 30/360, got {}",
        yf
    );
}

// 30/360 Italian (QuantLib Thirty360::Italian)

const ITALIAN_TOL: f64 = 1e-14;

#[test]
fn thirty360_italian_jan31_to_feb28_vs_european_and_us_sia() {
    // Italian: D1=31→30, Feb 28 > 27 → D2=30 → 30 days.
    // European: D2 stays 28 (no Feb>27 rule) → 28 days.
    // US SIA: D1=31→30, Feb EOM only when both ends are Feb EOM → D2 stays 28.
    let start = make_date(2025, 1, 31);
    let end = make_date(2025, 2, 28);
    let ctx = DayCountContext::default();

    let italian = DayCount::Thirty360It
        .year_fraction(start, end, ctx)
        .unwrap();
    let european = DayCount::ThirtyE360.year_fraction(start, end, ctx).unwrap();
    let us_sia = DayCount::Thirty360.year_fraction(start, end, ctx).unwrap();

    assert!(
        (italian - 0.083_333_333_333_333_33).abs() < ITALIAN_TOL,
        "Italian expected 30/360, got {italian}"
    );
    assert!(
        (european - 0.077_777_777_777_777_78).abs() < ITALIAN_TOL,
        "European expected 28/360, got {european}"
    );
    assert!(
        (us_sia - 0.077_777_777_777_777_78).abs() < ITALIAN_TOL,
        "US SIA expected 28/360, got {us_sia}"
    );
}

#[test]
fn thirty360_italian_leap_feb29_to_mar31() {
    // Italian: Feb 29 > 27 → D1=30, D2=31→30 → 30 days.
    let yf = DayCount::Thirty360It
        .year_fraction(
            make_date(2024, 2, 29),
            make_date(2024, 3, 31),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.083_333_333_333_333_33).abs() < ITALIAN_TOL,
        "Italian leap expected 30/360, got {yf}"
    );
}

// Act/365L (ICMA Rule 251)

#[test]
fn act365l_period_contains_feb29_uses_366() {
    // Jan 1 to Mar 1 in 2024 (leap year) = 60 actual days, contains Feb 29
    let yf = DayCount::Act365L
        .year_fraction(
            make_date(2024, 1, 1),
            make_date(2024, 3, 1),
            annual_coupon(make_date(2024, 1, 1), make_date(2024, 3, 1)),
        )
        .unwrap();
    assert!(
        (yf - 0.163_934_426_229_508_18).abs() < TOL,
        "Expected 60/366, got {}",
        yf
    );
}

#[test]
fn act365l_period_no_feb29_uses_365() {
    // Jan 1 to Mar 1 in 2025 (non-leap) = 59 actual days, no Feb 29
    let yf = DayCount::Act365L
        .year_fraction(
            make_date(2025, 1, 1),
            make_date(2025, 3, 1),
            annual_coupon(make_date(2025, 1, 1), make_date(2025, 3, 1)),
        )
        .unwrap();
    assert!(
        (yf - 0.161_643_835_616_438_36).abs() < TOL,
        "Expected 59/365, got {}",
        yf
    );
}

#[test]
fn act365l_period_ending_on_feb29() {
    // ICMA Rule 251 window is (start, end]: a period ENDING on Feb 29
    // includes it -> 366 denom. (Updated from the incorrect [start, end)
    // window per the )
    // 59 actual days, Feb 29 in (start, end] -> 366 denom
    let yf = DayCount::Act365L
        .year_fraction(
            make_date(2024, 1, 1),
            make_date(2024, 2, 29),
            annual_coupon(make_date(2024, 1, 1), make_date(2024, 2, 29)),
        )
        .unwrap();
    assert!(
        (yf - 0.161_202_185_792_349_74).abs() < TOL,
        "Expected 59/366, got {}",
        yf
    );
}

#[test]
fn act365l_period_before_feb29_uses_the_leap_end_year() {
    // Jan 1 to Feb 28 in 2024: no Feb 29 in the period, but it ends in leap
    // year 2024 -> 366 denom (ISDA coupon-end-year rule).
    let yf = DayCount::Act365L
        .year_fraction(
            make_date(2024, 1, 1),
            make_date(2024, 2, 28),
            annual_coupon(make_date(2024, 1, 1), make_date(2024, 2, 28)),
        )
        .unwrap();
    assert!(
        (yf - 0.158_469_945_355_191_27).abs() < TOL,
        "Expected 58/366, got {}",
        yf
    );
}

#[test]
fn act365l_full_leap_year_ending_in_a_common_year() {
    // 366 days of 2024 in a period ending in common year 2025 -> 366/365.
    let yf = DayCount::Act365L
        .year_fraction(
            make_date(2024, 1, 1),
            make_date(2025, 1, 1),
            annual_coupon(make_date(2024, 1, 1), make_date(2025, 1, 1)),
        )
        .unwrap();
    assert!(
        (yf - 1.002_739_726_027_397_4).abs() < TOL,
        "Expected 366/365, got {}",
        yf
    );
}

#[test]
fn act365l_full_year_non_leap() {
    // Full non-leap year: 365 days / 365 = 1.0
    let yf = DayCount::Act365L
        .year_fraction(
            make_date(2025, 1, 1),
            make_date(2026, 1, 1),
            annual_coupon(make_date(2025, 1, 1), make_date(2026, 1, 1)),
        )
        .unwrap();
    assert!((yf - 1.0).abs() < TOL, "Expected 1.0, got {}", yf);
}

#[test]
fn act365l_spanning_leap_year_boundary() {
    // Dec 1, 2023 to Mar 1, 2024 - spans into leap year, contains Feb 29
    // 91 actual days, contains Feb 29 -> 366 denom
    let yf = DayCount::Act365L
        .year_fraction(
            make_date(2023, 12, 1),
            make_date(2024, 3, 1),
            annual_coupon(make_date(2023, 12, 1), make_date(2024, 3, 1)),
        )
        .unwrap();
    assert!(
        (yf - 0.248_633_879_781_420_76).abs() < TOL,
        "Expected 91/366, got {}",
        yf
    );
}

#[test]
fn act365l_spanning_non_leap_year_boundary() {
    // Dec 1, 2024 to Mar 1, 2025 - spans year boundary, 2025 not leap
    // 90 actual days, no Feb 29 in range -> 365 denom
    let yf = DayCount::Act365L
        .year_fraction(
            make_date(2024, 12, 1),
            make_date(2025, 3, 1),
            annual_coupon(make_date(2024, 12, 1), make_date(2025, 3, 1)),
        )
        .unwrap();
    assert!(
        (yf - 0.246_575_342_465_753_4).abs() < TOL,
        "Expected 90/365, got {}",
        yf
    );
}

#[test]
fn act365l_single_day_feb29() {
    // (Feb 28, Feb 29] = 1 day; Feb 29 is the period END and so is included
    // by the ICMA Rule 251 window -> 366 denom.
    let yf = DayCount::Act365L
        .year_fraction(
            make_date(2024, 2, 28),
            make_date(2024, 2, 29),
            annual_coupon(make_date(2024, 2, 28), make_date(2024, 2, 29)),
        )
        .unwrap();
    assert!(
        (yf - 0.002_732_240_437_158_47).abs() < TOL,
        "Expected 1/366, got {}",
        yf
    );
}

#[test]
fn act365l_single_day_not_feb29_in_a_leap_end_year() {
    // Mar 1 to Mar 2 2024 = 1 day; the period ends in leap year 2024 -> 366.
    let yf = DayCount::Act365L
        .year_fraction(
            make_date(2024, 3, 1),
            make_date(2024, 3, 2),
            annual_coupon(make_date(2024, 3, 1), make_date(2024, 3, 2)),
        )
        .unwrap();
    assert!(
        (yf - 0.002_732_240_437_158_47).abs() < TOL,
        "Expected 1/366, got {}",
        yf
    );
}

// Act/Act ISDA - Gregorian Leap-Year Boundaries

#[test]
fn act365l_partial_accrual_retains_annual_and_non_annual_coupon_denominators() {
    for (start, end, query, frequency, earned, left, whole) in [
        (
            make_date(2023, 7, 1),
            make_date(2024, 7, 1),
            make_date(2023, 12, 1),
            Tenor::annual(),
            // 153, 213, 366 days on a 366-day basis.
            0.418_032_786_885_245_9,
            0.581_967_213_114_754_1,
            1.0,
        ),
        (
            make_date(2023, 10, 15),
            make_date(2024, 4, 15),
            make_date(2023, 12, 15),
            Tenor::semi_annual(),
            // 61, 122, 183 days on a 366-day basis.
            0.166_666_666_666_666_66,
            0.333_333_333_333_333_3,
            0.5,
        ),
        (
            make_date(2024, 10, 15),
            make_date(2025, 4, 15),
            make_date(2024, 12, 15),
            Tenor::semi_annual(),
            // 61, 121, 182 days on a 365-day basis.
            0.167_123_287_671_232_88,
            0.331_506_849_315_068_5,
            0.498_630_136_986_301_4,
        ),
        (
            make_date(2024, 1, 1),
            make_date(2024, 4, 1),
            make_date(2024, 2, 1),
            Tenor::quarterly(),
            // 31, 60, 91 days on a 366-day basis.
            0.084_699_453_551_912_57,
            0.163_934_426_229_508_18,
            0.248_633_879_781_420_76,
        ),
        (
            make_date(2024, 3, 1),
            make_date(2025, 3, 1),
            make_date(2024, 5, 1),
            Tenor::annual(),
            // 61, 304, 365 days on a 365-day basis.
            0.167_123_287_671_232_88,
            0.832_876_712_328_767_1,
            1.0,
        ),
    ] {
        let ctx = DayCountContext {
            frequency: Some(frequency),
            coupon_period: Some((start, end)),
            ..Default::default()
        };
        let accrued = DayCount::Act365L.year_fraction(start, query, ctx).unwrap();
        let remaining = DayCount::Act365L.year_fraction(query, end, ctx).unwrap();
        let full = DayCount::Act365L.year_fraction(start, end, ctx).unwrap();
        assert!((accrued - earned).abs() < 1e-14);
        assert!((remaining - left).abs() < 1e-14);
        assert!((full - whole).abs() < 1e-14);
        let reverse = DayCount::Act365L
            .signed_year_fraction(query, start, ctx)
            .unwrap();
        assert!((reverse + earned).abs() < 1e-14);
    }
}

#[test]
fn act365l_requires_enclosing_coupon_context() {
    let start = make_date(2023, 10, 15);
    let end = make_date(2024, 4, 15);
    // The 183-day coupon ends in 2024. No frequency is required.
    let fraction = DayCount::Act365L
        .year_fraction(
            start,
            end,
            DayCountContext {
                coupon_period: Some((start, end)),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(fraction, 0.5);
    for ctx in [
        DayCountContext::default(),
        DayCountContext {
            frequency: Some(Tenor::semi_annual()),
            ..Default::default()
        },
        DayCountContext {
            frequency: Some(Tenor::semi_annual()),
            coupon_period: Some((end, start)),
            ..Default::default()
        },
    ] {
        assert!(DayCount::Act365L.year_fraction(start, end, ctx).is_err());
    }
    let ctx = DayCountContext {
        frequency: Some(Tenor::semi_annual()),
        coupon_period: Some((start, end)),
        ..Default::default()
    };
    assert!(
        DayCount::Act365L
            .year_fraction(make_date(2023, 10, 14), end, ctx)
            .is_err()
    );
    assert!(
        DayCount::Act365L
            .year_fraction(start, make_date(2024, 4, 16), ctx)
            .is_err()
    );
}

#[test]
fn actact_isda_applies_gregorian_century_leap_rule() {
    let leap_century = DayCount::ActAct
        .year_fraction(
            make_date(2000, 2, 1),
            make_date(2000, 3, 1),
            DayCountContext::default(),
        )
        .unwrap();
    let non_leap_century = DayCount::ActAct
        .year_fraction(
            make_date(2100, 2, 1),
            make_date(2100, 3, 1),
            DayCountContext::default(),
        )
        .unwrap();

    assert!((leap_century - 0.079_234_972_677_595_63).abs() < TOL);
    assert!((non_leap_century - 0.076_712_328_767_123_29).abs() < TOL);
}

#[test]
fn one_one_equal_dates_are_zero_across_the_supported_range() {
    // CORE-CONVENTIONS-001 grants one unit only for a nonempty interval.
    // QuantLib grants one unit even on an empty interval.
    for day in [
        make_date(-9999, 1, 1),
        make_date(0, 2, 29),
        make_date(9999, 12, 31),
    ] {
        let ctx = DayCountContext::default();
        assert_eq!(DayCount::OneOne.year_fraction(day, day, ctx).unwrap(), 0.0);
        assert_eq!(
            DayCount::OneOne
                .signed_year_fraction(day, day, ctx)
                .unwrap(),
            0.0
        );
    }
}

// ACT/ACT AFB (QuantLib ActualActual::AFB / Actual/Actual Euro)

const AFB_TOL: f64 = 1e-14;

#[test]
fn act_act_afb_outside_quantlib_date_limits() {
    // Hand-counted proleptic Gregorian examples under CORE-CONVENTIONS-001 §3.
    // The first interval has 19,998 anniversaries and 364/365 of a common year.
    let cases = [
        (
            make_date(-9999, 1, 1),
            make_date(9999, 12, 31),
            19_998.997_260_273_973,
        ),
        // One day at either limit is 1/365.
        (
            make_date(-9999, 1, 1),
            make_date(-9999, 1, 2),
            0.002_739_726_027_397_260_3,
        ),
        (
            make_date(9999, 12, 30),
            make_date(9999, 12, 31),
            0.002_739_726_027_397_260_3,
        ),
        // Year zero is divisible by 400 (2/366), whereas 1900 is common (1/365).
        (
            make_date(0, 2, 28),
            make_date(0, 3, 1),
            0.005_464_480_874_316_94,
        ),
        (
            make_date(1900, 2, 28),
            make_date(1900, 3, 1),
            0.002_739_726_027_397_260_3,
        ),
        // The backward anchor lands on leap day, excluded from the one-day
        // residual. The two fractions are therefore 4 + 1/365 and 1 + 1/365.
        (
            make_date(-400, 2, 28),
            make_date(-396, 2, 28),
            4.002_739_726_027_397,
        ),
        (
            make_date(2400, 2, 28),
            make_date(2401, 2, 28),
            1.002_739_726_027_397_4,
        ),
    ];
    for (start, end, expected) in cases {
        let actual = DayCount::ActActAfb
            .year_fraction(start, end, DayCountContext::default())
            .unwrap();
        assert!(
            (actual - expected).abs() <= AFB_TOL,
            "AFB {start}..{end}: expected {expected}, got {actual}"
        );
    }
}

#[test]
fn act_act_afb_short_leap_february() {
    let yf = DayCount::ActActAfb
        .year_fraction(
            make_date(2024, 2, 1),
            make_date(2024, 3, 1),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.079_234_972_677_595_63).abs() < AFB_TOL,
        "AFB leap short period expected 29/366, got {yf}"
    );
}

#[test]
fn act_act_afb_short_non_leap_february() {
    let yf = DayCount::ActActAfb
        .year_fraction(
            make_date(2025, 2, 1),
            make_date(2025, 3, 1),
            DayCountContext::default(),
        )
        .unwrap();
    assert!(
        (yf - 0.076_712_328_767_123_29).abs() < AFB_TOL,
        "AFB non-leap short period expected 28/365, got {yf}"
    );
}

#[test]
fn act_act_afb_multi_year_whole_year_walk() {
    // Backwards from 2025-09-15: two accepted year steps to 2023-09-15,
    // remainder [2023-03-15, 2023-09-15) = 184 days / 365.
    let yf = DayCount::ActActAfb
        .year_fraction(
            make_date(2023, 3, 15),
            make_date(2025, 9, 15),
            DayCountContext::default(),
        )
        .unwrap();
    let expected = 2.504_109_589_041_096;
    assert!(
        (yf - expected).abs() < AFB_TOL,
        "AFB multi-year expected {expected}, got {yf}"
    );
}

// Act/Act ISMA - Contained Nominal Period + Frequency

#[test]
fn actact_isma_requires_frequency_and_coupon_period() {
    let start = make_date(2025, 1, 1);
    let end = make_date(2025, 7, 1);
    let semi = Tenor::new(6, TenorUnit::Months).expect("valid tenor fixture");

    // Empty context -> error
    assert!(
        DayCount::ActActIsma
            .year_fraction(start, end, DayCountContext::default())
            .is_err()
    );

    // Frequency without coupon_period -> error even for a regular coupon
    let freq_only = DayCountContext {
        frequency: Some(semi),
        ..DayCountContext::default()
    };
    let err = DayCount::ActActIsma
        .year_fraction(start, end, freq_only)
        .expect_err("missing coupon_period must fail");
    assert!(err.to_string().contains("coupon_period"), "{err}");

    // coupon_period without frequency -> error
    let period_only = DayCountContext {
        coupon_period: Some((start, end)),
        ..DayCountContext::default()
    };
    assert!(
        DayCount::ActActIsma
            .year_fraction(start, end, period_only)
            .is_err()
    );

    // Both frequency and enclosing nominal coupon_period -> succeeds
    let ctx = DayCountContext {
        frequency: Some(semi),
        coupon_period: Some((start, end)),
        ..DayCountContext::default()
    };
    let yf = DayCount::ActActIsma.year_fraction(start, end, ctx).unwrap();
    assert!((yf - 0.5).abs() < TOL);
}

#[test]
fn actact_isma_full_coupon_period() {
    let start = make_date(2025, 1, 1);
    let end = make_date(2025, 7, 1);

    let yf = icma_with_period(start, end, Tenor::semi_annual(), start, end).unwrap();

    // Full semi-annual period = 0.5 year fraction (6 months / 12 months)
    assert!((yf - 0.5).abs() < TOL, "Expected 0.5, got {}", yf);
}

#[test]
fn actact_isma_short_coupon_uses_the_nominal_period() {
    // CORE-CONVENTIONS-002 short coupon. March 15 to July 15 spans 122
    // of the 181 nominal days. Two coupons per year give 122/362.
    let end = make_date(2025, 7, 15);
    let actual = icma_with_period(
        make_date(2025, 3, 15),
        end,
        Tenor::semi_annual(),
        make_date(2025, 1, 15),
        end,
    )
    .unwrap();
    assert!((actual - 0.337_016_574_585_635_4).abs() < TOL);
}

#[test]
fn actact_isma_supported_frequencies() {
    let cases = [
        (
            make_date(2025, 1, 1),
            make_date(2025, 2, 1),
            Tenor::monthly(),
            0.083_333_333_333_333_33,
        ),
        (
            make_date(2025, 1, 1),
            make_date(2025, 3, 1),
            Tenor::new(2, TenorUnit::Months).expect("2M"),
            0.166_666_666_666_666_66,
        ),
        (
            make_date(2025, 1, 1),
            make_date(2025, 4, 1),
            Tenor::quarterly(),
            0.25,
        ),
        (
            make_date(2025, 1, 1),
            make_date(2025, 5, 1),
            Tenor::new(4, TenorUnit::Months).expect("4M"),
            0.333_333_333_333_333_3,
        ),
        (
            make_date(2025, 1, 1),
            make_date(2025, 7, 1),
            Tenor::semi_annual(),
            0.5,
        ),
        (
            make_date(2025, 1, 1),
            make_date(2026, 1, 1),
            Tenor::new(12, TenorUnit::Months).expect("12M"),
            1.0,
        ),
        (
            make_date(2025, 1, 1),
            make_date(2026, 1, 1),
            Tenor::annual(),
            1.0,
        ),
    ];

    for (start, end, freq, expected) in cases {
        let yf = icma_with_period(start, end, freq, start, end).unwrap();
        assert!(
            (yf - expected).abs() < TOL,
            "{freq}: expected {expected}, got {yf}"
        );
    }
}

#[test]
fn actact_isma_eom_regular_period_is_exactly_half() {
    for (start, end) in [
        (make_date(2025, 8, 31), make_date(2026, 2, 28)),
        (make_date(2025, 3, 31), make_date(2025, 9, 30)),
    ] {
        let yf = icma_with_period(start, end, Tenor::semi_annual(), start, end).unwrap();
        assert!((yf - 0.5).abs() < TOL, "Expected exactly 0.5, got {}", yf);
    }
}

#[test]
fn actact_isma_rejects_multi_period_span_without_schedule_slicing() {
    let start = make_date(2025, 8, 31);
    let mid = make_date(2026, 2, 28);
    let end = make_date(2026, 8, 31);
    assert!(icma_with_period(start, end, Tenor::semi_annual(), start, mid).is_err());
    assert!(icma_with_period(start, end, Tenor::semi_annual(), start, end).is_err());

    let first = icma_with_period(start, mid, Tenor::semi_annual(), start, mid).unwrap();
    let second = icma_with_period(mid, end, Tenor::semi_annual(), mid, end).unwrap();
    assert!((first - 0.5).abs() < TOL);
    assert!((second - 0.5).abs() < TOL);
}

#[test]
fn actact_isma_backward_only_month_roll_requires_reference_period() {
    for (start, end, frequency, expected) in [
        (
            make_date(2025, 2, 28),
            make_date(2025, 3, 31),
            Tenor::monthly(),
            0.083_333_333_333_333_33,
        ),
        (
            make_date(2024, 2, 29),
            make_date(2024, 3, 31),
            Tenor::monthly(),
            0.083_333_333_333_333_33,
        ),
        (
            make_date(2025, 4, 30),
            make_date(2025, 5, 31),
            Tenor::monthly(),
            0.083_333_333_333_333_33,
        ),
        (
            make_date(2025, 2, 28),
            make_date(2025, 8, 31),
            Tenor::semi_annual(),
            0.5,
        ),
    ] {
        let ctx = DayCountContext {
            frequency: Some(frequency),
            ..Default::default()
        };
        let error = DayCount::ActActIsma
            .year_fraction(start, end, ctx)
            .expect_err("reference period required");
        assert!(error.to_string().contains("coupon_period"), "{error}");
        let with_reference = DayCountContext {
            coupon_period: Some((start, end)),
            ..ctx
        };
        let fraction = DayCount::ActActIsma
            .year_fraction(start, end, with_reference)
            .unwrap();
        assert!(
            (fraction - expected).abs() < TOL,
            "{start} to {end}: {fraction}"
        );
    }
}

#[test]
fn actact_isma_partial_period() {
    let start = make_date(2025, 1, 15);
    let end = make_date(2025, 4, 15);

    let ctx = DayCountContext {
        calendar: None,
        frequency: Some(Tenor::new(6, TenorUnit::Months).expect("valid tenor fixture")),
        bus_basis: None,
        coupon_period: None,
        end_is_termination_date: None,
    };

    let yf = DayCount::ActActIsma
        .year_fraction(start, end, ctx)
        .expect_err("partial Act/Act ICMA without coupon_period must fail");
    assert!(
        yf.to_string().contains("coupon_period"),
        "unexpected error: {yf}"
    );
}

#[test]
fn actact_vs_actact_isma_comparison() {
    let start = make_date(2025, 1, 1);
    let end = make_date(2026, 1, 1);

    let yf_isda = DayCount::ActAct
        .year_fraction(start, end, DayCountContext::default())
        .unwrap();

    let ctx_isma = DayCountContext {
        calendar: None,
        frequency: Some(Tenor::new(12, TenorUnit::Months).expect("valid tenor fixture")),
        bus_basis: None,
        coupon_period: Some((start, end)),
        end_is_termination_date: None,
    };
    let yf_isma = DayCount::ActActIsma
        .year_fraction(start, end, ctx_isma)
        .unwrap();

    // For a full year period with annual frequency, both should give 1.0
    assert!(
        (yf_isda - 1.0).abs() < TOL,
        "ISDA expected 1.0, got {}",
        yf_isda
    );
    assert!(
        (yf_isma - 1.0).abs() < TOL,
        "ISMA expected 1.0, got {}",
        yf_isma
    );
}

#[test]
fn actact_isma_reference_period_preserves_short_month_coupon_tenor() {
    for (start, end, frequency, expected, earned, left) in [
        (
            make_date(2024, 8, 30),
            make_date(2025, 2, 28),
            Tenor::semi_annual(),
            0.5,
            0.027_472_527_472_527_472,
            0.472_527_472_527_472_5, // 182-day reference period
        ),
        (
            make_date(2023, 8, 30),
            make_date(2024, 2, 29),
            Tenor::semi_annual(),
            0.5,
            0.027_322_404_371_584_7,
            0.472_677_595_628_415_3, // 183-day reference period
        ),
        (
            make_date(2025, 1, 30),
            make_date(2025, 2, 28),
            Tenor::monthly(),
            0.083_333_333_333_333_33,
            0.028_735_632_183_908_046,
            0.054_597_701_149_425_29, // 29-day reference period
        ),
    ] {
        let context = DayCountContext {
            frequency: Some(frequency),
            coupon_period: Some((start, end)),
            ..Default::default()
        };
        let full = DayCount::ActActIsma
            .year_fraction(start, end, context)
            .unwrap();
        assert!((full - expected).abs() < TOL, "{start} -> {end}: {full}");
        let mid = start + Duration::days(10);
        let accrued = DayCount::ActActIsma
            .year_fraction(start, mid, context)
            .unwrap();
        let remaining = DayCount::ActActIsma
            .year_fraction(mid, end, context)
            .unwrap();
        assert!((accrued - earned).abs() < TOL);
        assert!((remaining - left).abs() < TOL);
    }
}

#[test]
fn actact_isma_reference_period_handles_short_front_stub_with_month_end_anchor() {
    let start = make_date(2025, 3, 15);
    let end = make_date(2025, 7, 31);
    let reference_start = make_date(2025, 1, 31);
    let reference_end = make_date(2025, 7, 31);

    let yf = icma_with_period(
        start,
        end,
        Tenor::semi_annual(),
        reference_start,
        reference_end,
    )
    .unwrap();

    // 138 days of a 181-day semiannual coupon.
    let expected = 0.381_215_469_613_259_7;
    assert!(
        (yf - expected).abs() < TOL,
        "Expected {:.12}, got {:.12}",
        expected,
        yf
    );
}

#[test]
fn actact_isma_rejects_uncontained_long_stub_without_slicing() {
    let start = make_date(2025, 1, 31);
    let end = make_date(2025, 10, 15);
    let reference_start = make_date(2025, 7, 31);
    let reference_end = make_date(2026, 1, 31);

    assert!(
        icma_with_period(
            start,
            end,
            Tenor::semi_annual(),
            reference_start,
            reference_end,
        )
        .is_err()
    );

    // Each nominal period is valued directly.
    let first = icma_with_period(
        start,
        reference_start,
        Tenor::semi_annual(),
        start,
        reference_start,
    )
    .unwrap();
    let second = icma_with_period(
        reference_start,
        end,
        Tenor::semi_annual(),
        reference_start,
        reference_end,
    )
    .unwrap();
    // One full coupon and 76 of the following 184 days.
    assert!((first - 0.5).abs() < TOL);
    assert!((second - 0.206_521_739_130_434_78).abs() < TOL);
}

#[test]
fn actact_isma_accepts_reference_periods_from_a_quarterly_imm_schedule() {
    use finstack_quant_core::dates::{BusinessDayConvention, GridMode, ScheduleSpec, StubKind};

    let spec = ScheduleSpec {
        start: make_date(2025, 3, 19),
        end: make_date(2025, 6, 18),
        frequency: Tenor::quarterly(),
        stub: StubKind::None,
        grid: GridMode::QuarterlyImm,
        business_day_convention: BusinessDayConvention::Unadjusted,
        calendar_id: None,
        payment_lag_days: 0,
        fixing_lag_business_days: None,
    };
    spec.validate().unwrap();
    let (start, end) = (spec.start, spec.end);
    let full = icma_with_period(start, end, spec.frequency, start, end).unwrap();
    assert!((full - 0.25).abs() < TOL);
    let settlement = make_date(2025, 5, 19);
    let partial = icma_with_period(settlement, end, spec.frequency, start, end).unwrap();
    assert!((partial - 0.082_417_582_417_582_42).abs() < TOL);
    let off_grid = make_date(2025, 6, 17);
    assert!(icma_with_period(start, off_grid, spec.frequency, start, off_grid).is_err());
}

#[test]
fn actact_isma_rejects_frequency_period_mismatch_and_non_nominal_endpoints() {
    let start = make_date(2025, 1, 15);
    let end = make_date(2025, 7, 15);

    // 6-month coupon_period supplied with a 3M frequency must fail.
    assert!(icma_with_period(start, end, Tenor::quarterly(), start, end).is_err());

    // An adjusted payment date (16th instead of 15th) does not share the nominal month grid.
    let adjusted_end = make_date(2025, 7, 16);
    assert!(icma_with_period(start, end, Tenor::semi_annual(), start, adjusted_end).is_err());

    // Non-EOM mismatch (Apr 29 -> May 31) is rejected, whereas EOM (Apr 30 -> May 31) succeeds.
    assert!(
        icma_with_period(
            make_date(2025, 4, 29),
            make_date(2025, 5, 31),
            Tenor::monthly(),
            make_date(2025, 4, 29),
            make_date(2025, 5, 31),
        )
        .is_err()
    );
    let regular = icma_with_period(
        make_date(2025, 4, 30),
        make_date(2025, 5, 31),
        Tenor::monthly(),
        make_date(2025, 4, 30),
        make_date(2025, 5, 31),
    )
    .unwrap();
    assert!((regular - 0.083_333_333_333_333_33).abs() < TOL);
}

#[test]
fn actact_isma_reference_period_rejects_invalid_ranges() {
    assert!(
        icma_with_period(
            make_date(2025, 3, 31),
            make_date(2025, 1, 15),
            Tenor::semi_annual(),
            make_date(2024, 9, 30),
            make_date(2025, 3, 31),
        )
        .is_err()
    );
    assert!(
        icma_with_period(
            make_date(2025, 1, 15),
            make_date(2025, 3, 31),
            Tenor::semi_annual(),
            make_date(2025, 3, 31),
            make_date(2025, 3, 31),
        )
        .is_err()
    );
}

// Bus/252 - Calendar-Dependent

#[test]
fn bus252_equal_dates_require_calendar_coverage() {
    let context = DayCountContext {
        calendar: Some(by_id("sgsi")),
        ..Default::default()
    };
    let supported = make_date(2026, 1, 1);
    assert_eq!(
        DayCount::Bus252
            .year_fraction(supported, supported, context)
            .unwrap(),
        0.0
    );
    let unsupported = make_date(2028, 1, 3);
    assert!(
        DayCount::Bus252
            .year_fraction(unsupported, unsupported, context)
            .is_err()
    );
    assert!(
        DayCount::Bus252
            .signed_year_fraction(unsupported, unsupported, context)
            .is_err()
    );
}

#[test]
fn bus252_requires_calendar() {
    let start = make_date(2025, 1, 1);
    let end = make_date(2025, 1, 10);

    // Without calendar, should error
    let result = DayCount::Bus252.year_fraction(start, end, DayCountContext::default());
    assert!(result.is_err());

    // With calendar, should work
    let calendar = by_id("target2");
    let ctx = DayCountContext {
        calendar: Some(&calendar),
        frequency: None,
        bus_basis: None,
        coupon_period: None,
        end_is_termination_date: None,
    };
    let yf = DayCount::Bus252.year_fraction(start, end, ctx).unwrap();
    // QuantLib TARGET, six business days.
    assert!((yf - 0.023_809_523_809_523_808).abs() < 1e-15);
}

#[test]
fn bus252_rejects_zero_basis() {
    let calendar = by_id("target2");
    let ctx = DayCountContext {
        calendar: Some(&calendar),
        frequency: None,
        bus_basis: Some(0),
        coupon_period: None,
        end_is_termination_date: None,
    };

    assert!(
        DayCount::Bus252
            .year_fraction(make_date(2025, 1, 1), make_date(2025, 1, 10), ctx)
            .is_err()
    );
}

#[test]
fn bus252_counts_only_business_days() {
    let calendar = by_id("target2");
    let start = make_date(2025, 1, 2); // Thursday
    let end = make_date(2025, 1, 6); // Monday (includes weekend)

    let ctx = DayCountContext {
        calendar: Some(&calendar),
        frequency: None,
        bus_basis: None,
        coupon_period: None,
        end_is_termination_date: None,
    };

    let yf = DayCount::Bus252.year_fraction(start, end, ctx).unwrap();

    // QuantLib TARGET reports 2 business days, start included, end excluded.
    assert!((yf - 0.007_936_507_936_507_936).abs() < 1e-15);
}

#[test]
fn bus252_full_year_is_deterministic() {
    let calendar = by_id("target2");
    let start = make_date(2025, 1, 2);
    let end = make_date(2026, 1, 2);

    let ctx = DayCountContext {
        calendar: Some(&calendar),
        frequency: None,
        bus_basis: None,
        coupon_period: None,
        end_is_termination_date: None,
    };

    let yf = DayCount::Bus252.year_fraction(start, end, ctx).unwrap();

    // QuantLib TARGET reports 255 business days, start included, end excluded.
    assert!((yf - 1.011_904_761_904_761_9).abs() < 1e-15);
}

#[test]
fn bus252_excludes_holidays() {
    let calendar = by_id("target2");

    // Period including Christmas
    let start = make_date(2024, 12, 23); // Monday
    let end = make_date(2024, 12, 30); // Monday next week

    let ctx = DayCountContext {
        calendar: Some(&calendar),
        frequency: None,
        bus_basis: None,
        coupon_period: None,
        end_is_termination_date: None,
    };

    let yf = DayCount::Bus252.year_fraction(start, end, ctx).unwrap();
    // QuantLib TARGET reports 3 business days, start included, end excluded.
    assert!((yf - 0.011_904_761_904_761_904).abs() < 1e-15);
}

#[test]
fn tenor_year_fraction_rejects_end_adjusted_before_origin() {
    // Saturday 2024-03-02 + 1D is Sunday 2024-03-03; Preceding on TARGET2
    // moves it to Friday 2024-03-01, before the origin.
    let calendar = by_id("target2");
    let error = Tenor::parse("1D")
        .expect("tenor")
        .to_years_with_context(
            make_date(2024, 3, 2),
            Some(&calendar),
            finstack_quant_core::dates::BusinessDayConvention::Preceding,
            DayCount::Act365F,
            DayCountContext::default(),
        )
        .expect_err("an end adjusted before its origin is an input error");
    assert!(matches!(error, finstack_quant_core::Error::Validation(_)));
}
