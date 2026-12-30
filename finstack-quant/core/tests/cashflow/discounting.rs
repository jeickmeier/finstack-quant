//! Tests for NPV and discount factor calculations.
//!
//! These tests verify numerical stability and correctness of:
//! - NPV calculations with varying cashflow counts
//! - Extreme durations (50+ years)
//! - Large and small amounts
//! - Negative and zero rates
//! - Discount factor properties
//! - Currency safety
//!
//! # Test Curve Convention
//!
//! References use 60-digit Decimal continuous discounting on ACT/365F.
//! USD comparisons allow binary64 curve interpolation and decimal conversion
//! error, with tighter bounds for single factors and small payments.

use finstack_quant_core::cashflow::npv;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use time::Month;

#[test]
fn scalar_npv_rejects_nonfinite_amounts_and_overflow() {
    use finstack_quant_core::cashflow::npv_amounts;
    let base = d(2025, 1, 1);
    let future = d(2026, 1, 1);
    let flat = DiscountCurve::flat("FLAT", base, 0.0, DayCount::Act365F).unwrap();
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(npv_amounts(&flat, base, &[(future, invalid)], false).is_err());
    }
    assert!(
        npv_amounts(
            &flat,
            base,
            &[(future, f64::MAX), (future, f64::MAX)],
            false
        )
        .is_err()
    );
    let negative_rate = DiscountCurve::flat("NEG", base, -1.0, DayCount::Act365F).unwrap();
    assert!(npv_amounts(&negative_rate, base, &[(future, f64::MAX)], false).is_err());
    assert_eq!(
        npv_amounts(&flat, base, &[(future, -10.0), (future, 15.0)], false).unwrap(),
        5.0
    );
}

// Test Helpers

/// Helper to create dates
fn d(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

// Large Cashflow Count Tests

#[test]
fn npv_100_cashflows_maintains_precision() {
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    // 100 monthly cashflows of $1000 each, all strictly after the valuation
    // date (npv excludes flows on/before base by convention).
    let flows: Vec<(Date, Money)> = (1..=100)
        .map(|i| {
            let date = base.add_months(i).expect("monthly payment date");
            (
                date,
                Money::new(1000.0, Currency::USD).expect("valid money fixture"),
            )
        })
        .collect();

    let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");

    assert!(
        (pv.amount() - 81_613.077_977_857_97).abs() < 1e-8,
        "USD PV {pv:?}"
    );
}

#[test]
fn npv_500_cashflows_maintains_precision() {
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    // 500 weekly cashflows of $100 each (~10 years), all strictly after the
    // valuation date (npv excludes flows on/before base by convention).
    let flows: Vec<(Date, Money)> = (1..=500)
        .map(|i| {
            let date = base + time::Duration::weeks(i);
            (
                date,
                Money::new(100.0, Currency::USD).expect("valid money fixture"),
            )
        })
        .collect();

    let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");

    assert!(
        (pv.amount() - 39_701.036_713_679_39).abs() < 1e-8,
        "USD PV {pv:?}"
    );
}

// Extreme Duration Tests

#[test]
fn npv_50_year_cashflow_is_positive_and_small() {
    let base = d(2025, 1, 1);
    let maturity = d(2075, 1, 1); // 50 years
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    let flows = vec![(
        maturity,
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
    )];
    let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");

    assert!(
        (pv.amount() - 81_950.175_223_699_06).abs() < 1e-8,
        "USD PV {pv:?}"
    );
}

#[test]
fn npv_100_year_cashflow_is_tiny_but_positive() {
    let base = d(2025, 1, 1);
    let maturity = d(2125, 1, 1); // 100 years
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    let flows = vec![(
        maturity,
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
    )];
    let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");

    assert!(
        (pv.amount() - 6_715.831_219_194_979).abs() < 1e-8,
        "USD PV {pv:?}"
    );
}

#[test]
fn npv_cashflow_at_base_date_is_excluded_by_default() {
    // npv follows market-standard pricing semantics — flows on or before the
    // valuation date are excluded, so a flow on the base date prices to zero.
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    let flows = vec![(
        base,
        Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
    )];
    let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");
    assert_eq!(
        pv.amount(),
        0.0,
        "flow on the valuation date must be excluded by default"
    );

    let included = npv(&curve, base, &flows, true).unwrap();
    assert_eq!(included.amount(), 100_000.0);
    // The flat curve extends back one day under its standard tail policy.
    let pv_future = npv(&curve, d(2024, 12, 31), &flows, false).unwrap();
    assert!((pv_future.amount() - 99_986.302_308_082_51).abs() < 1e-9);
}

// Rate Sensitivity Tests

#[test]
fn npv_negative_rate_inflates_value() {
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, -0.02, DayCount::Act365F).unwrap(); // Negative rate

    let flows = vec![(
        d(2026, 1, 1),
        Money::new(100.0, Currency::USD).expect("valid money fixture"),
    )];
    let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");

    assert!((pv.amount() - 102.020_134_002_675_58).abs() < 1e-12);
}

#[test]
fn npv_zero_rate_preserves_value() {
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, 0.0, DayCount::Act365F).unwrap();

    let flows = vec![
        (
            d(2026, 1, 1),
            Money::new(1000.0, Currency::USD).expect("valid money fixture"),
        ),
        (
            d(2027, 1, 1),
            Money::new(1000.0, Currency::USD).expect("valid money fixture"),
        ),
        (
            d(2028, 1, 1),
            Money::new(1000.0, Currency::USD).expect("valid money fixture"),
        ),
    ];
    let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");

    // Zero rate: DF = 1.0, so PV = sum of cashflows
    assert_eq!(
        pv.amount(),
        3000.0,
        "Zero rate PV should equal sum of cashflows: got {}",
        pv.amount()
    );
}

// Extreme Amount Tests

#[test]
fn npv_very_large_amounts() {
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    // $1 trillion cashflow
    let flows = vec![(
        d(2026, 1, 1),
        Money::new(1e12, Currency::USD).expect("valid money fixture"),
    )];
    let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");

    assert!((pv.amount() - 951229424500.714).abs() < 0.001);
}

#[test]
fn npv_very_small_amounts() {
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    // $0.01 cashflow (1 cent, minimum for USD)
    let flows = vec![(
        d(2026, 1, 1),
        Money::new(0.01, Currency::USD).expect("valid money fixture"),
    )];
    let pv = npv(&curve, base, &flows, false).expect("NPV should succeed");

    assert!((pv.amount() - 0.009_512_294_245_007_14).abs() < 1e-16);
}

// Discount Factor Property Tests

#[test]
fn discount_factor_monotonically_decreases() {
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    let mut prev_df = f64::MAX;
    for (t, expected) in [
        (0.0, 1.0),
        (0.25, 0.987_577_800_493_881_4),
        (0.5, 0.975_309_912_028_332_6),
        (1.0, 0.951_229_424_500_714),
        (2.0, 0.904_837_418_035_959_6),
        (5.0, 0.778_800_783_071_404_9),
        (10.0, 0.606_530_659_712_633_4),
        (30.0, 0.223_130_160_148_429_82),
        (50.0, 0.082_084_998_623_898_8),
    ] {
        let df = curve.df(t).unwrap();
        assert!((df - expected).abs() < 1e-12, "t={t}, factor={df}");
        assert!(
            df <= prev_df,
            "DF must be monotonically decreasing: DF({}) = {} > DF(prev)",
            t,
            df
        );
        assert!(df > 0.0, "DF must be positive: DF({}) = {}", t, df);
        assert!(
            df <= 1.0,
            "DF must be <= 1.0 for positive rates: DF({}) = {}",
            t,
            df
        );
        prev_df = df;
    }
}

#[test]
fn discount_factor_at_zero_is_one() {
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    let df_at_zero = curve.df(0.0).unwrap();
    assert!(
        (df_at_zero - 1.0).abs() < 1e-12,
        "DF(0) must equal 1.0, got {}",
        df_at_zero
    );
}

#[test]
fn discount_factor_handles_negative_time() {
    // Cashflows before base date - verify graceful handling
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    let df_negative = curve.df(-1.0).unwrap();
    // Extend extrapolates the flat log-linear curve to the left.
    assert!((df_negative - 1.051_271_096_376_024_1).abs() < 1e-12);
}

// Currency Safety Tests

#[test]
fn npv_rejects_mixed_currencies() {
    let base = d(2025, 1, 1);
    let curve = DiscountCurve::flat("TEST", base, 0.05, DayCount::Act365F).unwrap();

    let flows = vec![
        (
            d(2026, 1, 1),
            Money::new(1000.0, Currency::USD).expect("valid money fixture"),
        ),
        (
            d(2027, 1, 1),
            Money::new(1000.0, Currency::EUR).expect("valid money fixture"),
        ), // Different currency!
    ];

    let result = npv(&curve, base, &flows, false);

    // Should error due to currency mismatch
    assert!(result.is_err(), "NPV should reject mixed currencies");
}

// Record CORE-CONVENTIONS-016 boundary rows (independent qualification).

fn knot_curve(base: Date, knots: &[(f64, f64)]) -> DiscountCurve {
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    DiscountCurve::builder("KNOTS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .knots(knots.iter().copied())
        .build()
        .unwrap()
}

fn usd_str(amount: &str) -> Money {
    Money::from_decimal_str(amount, Currency::USD).unwrap()
}

#[test]
fn record_016_discounts_relative_to_the_valuation_date_factor() {
    // DF 0.75 at valuation and 0.375 at payment: relative factor 0.5, PV 50.
    let base = d(2025, 1, 1);
    let curve = knot_curve(base, &[(0.0, 1.0), (1.0, 0.75), (2.0, 0.375)]);
    let as_of = base + time::Duration::days(365);
    let pay = base + time::Duration::days(730);
    assert_eq!(
        npv(&curve, as_of, &[(pay, usd_str("100"))], false).unwrap(),
        usd_str("50")
    );
    assert_eq!(
        finstack_quant_core::cashflow::npv_amounts(&curve, as_of, &[(pay, 100.0)], false).unwrap(),
        50.0
    );
}

#[test]
fn record_016_relative_npv_respects_curve_holidays_and_coverage() {
    use finstack_quant_core::cashflow::npv_amounts;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    // TARGET2 excludes Good Friday and Easter Monday. Starting on Wednesday
    // 16 April, Thursday and Tuesday are at 1/252 and 2/252. The same dates
    // on a weekdays-only curve are at 1/252 and 4/252, beyond the last knot.
    let as_of = d(2025, 4, 17);
    let pay = d(2025, 4, 22);
    let curve = |calendar: &str| {
        DiscountCurve::builder("BUS252")
            .base_date(d(2025, 4, 16))
            .day_count(DayCount::Bus252)
            .calendar_id(calendar)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Error)
            .knots([
                (0.0, 1.0),
                (0.003968253968253968, 0.75),
                (0.007936507936507936, 0.375),
            ])
            .build()
            .unwrap()
    };
    let target = curve("target2");
    let weekdays = curve("weekends_only");
    let amounts = [(as_of, -2.0), (pay, 100.0)];
    let cash = [(as_of, usd_str("-2")), (pay, usd_str("100"))];
    // Half the future amount plus today's settlement when selected.
    assert_eq!(npv(&target, as_of, &cash, true).unwrap(), usd_str("48"));
    assert_eq!(npv_amounts(&target, as_of, &amounts, false).unwrap(), 50.0);
    assert!(npv(&weekdays, as_of, &cash, true).is_err());
    assert!(npv_amounts(&weekdays, as_of, &amounts, false).is_err());
}

#[test]
fn record_016_same_date_rows_accumulate_without_netting() {
    let base = d(2025, 1, 1);
    let curve = knot_curve(base, &[(0.0, 1.0), (1.0, 0.75), (2.0, 0.375)]);
    let pay = base + time::Duration::days(365);
    let flows = [
        (pay, usd_str("-100")),
        (pay, usd_str("102")),
        (pay, usd_str("100")),
    ];
    // 102 * 0.75 = 76.5; the three rows sum to 102 before the exact factor.
    assert_eq!(npv(&curve, base, &flows, false).unwrap(), usd_str("76.5"));
}

#[test]
fn record_016_money_factor_products_and_exact_addition() {
    let base = d(2025, 1, 1);
    let big = usd_str("10000000000000000000000000000");

    // Same-day factor 1: 1e28 + 0.01 needs 31 digits, so exact addition fails.
    let unusable = knot_curve(base, &[(0.0, 1.0), (1.0, 0.75)]);
    assert!(
        npv(
            &unusable,
            base,
            &[(base, big), (base, usd_str("0.01"))],
            true
        )
        .is_err()
    );

    // 2026-12-09 amendment to 012/016: the factor's shortest decimal text is
    // multiplied directly, so 1e28 * 1e-29 is 0.1 rather than an admission error.
    // The knot factor is 1e-29 to within a few ulps after log-linear lookup.
    let deep = knot_curve(base, &[(0.0, 1.0), (1.0, 1e-29)]);
    let pay = base + time::Duration::days(365);
    let pv = npv(&deep, base, &[(pay, big)], false).unwrap();
    assert!((pv.amount() - 0.1).abs() <= 1e-16, "{pv}");
    // A product below 0.5e-28 remains an underflow error.
    assert!(npv(&deep, base, &[(pay, usd_str("1"))], false).is_err());
}

#[test]
fn record_016_scalar_sum_keeps_small_term_between_cancelling_products() {
    let base = d(2025, 1, 1);
    let curve = knot_curve(base, &[(0.0, 1.0), (1.0, 0.75)]);
    let flows = [(base, 1e16), (base, 1.0), (base, -1e16)];
    assert_eq!(
        finstack_quant_core::cashflow::npv_amounts(&curve, base, &flows, true).unwrap(),
        1.0
    );
}
