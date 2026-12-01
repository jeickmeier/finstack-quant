//! Bond pricing helper function tests
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
use finstack_quant_core::math::Compounding;

use finstack_quant_core::dates::{Date, DayCount, Tenor, TenorUnit};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_valuations_fixed_income::bond::pricing::quote_conversions::{
    YieldCompounding, df_from_yield, fixed_leg_annuity, par_rate_and_annuity_from_discount,
};

#[test]
fn test_periods_per_year_monthly() {
    let ratio = |tenor: Tenor| tenor.payments_per_year().expect("month tenor ratio");
    // 1 month = 12 periods per year
    assert_eq!(ratio(Tenor::monthly()), 12.0);

    // 3 months = 4 periods per year (quarterly)
    assert_eq!(ratio(Tenor::quarterly()), 4.0);

    // 6 months = 2 periods per year (semi-annual)
    assert_eq!(ratio(Tenor::semi_annual()), 2.0);

    // 12 months = 1 period per year (annual)
    assert_eq!(ratio(Tenor::annual()), 1.0);

    // A fractional nominal ratio is kept: 5M gives 2.4.
    assert_eq!(
        ratio(Tenor::new(5, TenorUnit::Months).expect("valid tenor fixture")),
        2.4
    );
}

#[test]
fn test_periods_per_year_rejects_days_and_weeks() {
    // No 365, 252 or 52 observation convention is inferred for D/W tenors
    // (CORE-CONVENTIONS-007 #8).
    for (count, unit) in [
        (30, TenorUnit::Days),
        (365, TenorUnit::Days),
        (1, TenorUnit::Weeks),
        (2, TenorUnit::Weeks),
    ] {
        assert!(
            Tenor::new(count, unit)
                .expect("valid tenor fixture")
                .payments_per_year()
                .is_err()
        );
    }
}

#[test]
fn test_periods_per_year_years() {
    assert_eq!(
        Tenor::new(2, TenorUnit::Years)
            .expect("valid tenor fixture")
            .payments_per_year()
            .expect("year tenor ratio"),
        0.5
    );
}

#[test]
fn test_df_from_yield_simple() {
    // Simple compounding: DF = 1 / (1 + y*t)
    let ytm = 0.05; // 5%
    let t = 1.0; // 1 year
    let df = df_from_yield(
        ytm,
        t,
        YieldCompounding::Rate(Compounding::Simple),
        Tenor::semi_annual(),
    )
    .unwrap();

    let expected = 1.0 / (1.0 + 0.05 * 1.0); // 1 / 1.05 = 0.9524
    assert!((df - expected).abs() < 0.0001);
}

#[test]
fn test_df_from_yield_annual() {
    // Annual compounding: DF = (1 + y)^(-t)
    let ytm = 0.05;
    let t = 2.0;
    let df = df_from_yield(
        ytm,
        t,
        YieldCompounding::Rate(Compounding::Periodic(std::num::NonZeroU32::MIN)),
        Tenor::annual(),
    )
    .unwrap();

    let expected = (1.05_f64).powf(-2.0); // 0.9070
    assert!((df - expected).abs() < 0.0001);
}

#[test]
fn test_df_from_yield_periodic_semi_annual() {
    // Semi-annual compounding: DF = (1 + y/2)^(-2*t)
    let ytm = 0.06;
    let t = 1.0;
    let df = df_from_yield(
        ytm,
        t,
        YieldCompounding::Rate(Compounding::SEMI_ANNUAL),
        Tenor::semi_annual(),
    )
    .unwrap();

    let expected = (1.0_f64 + 0.06 / 2.0).powf(-2.0 * 1.0); // (1.03)^(-2) = 0.9426
    assert!((df - expected).abs() < 0.0001);
}

#[test]
fn test_df_from_yield_periodic_quarterly() {
    // Quarterly compounding: DF = (1 + y/4)^(-4*t)
    let ytm = 0.08;
    let t = 1.0;
    let df = df_from_yield(
        ytm,
        t,
        YieldCompounding::Rate(Compounding::QUARTERLY),
        Tenor::quarterly(),
    )
    .unwrap();

    let expected = (1.0_f64 + 0.08 / 4.0).powf(-4.0 * 1.0); // (1.02)^(-4) = 0.9238
    assert!((df - expected).abs() < 0.0001);
}

#[test]
fn test_df_from_yield_continuous() {
    // Continuous compounding: DF = exp(-y*t)
    let ytm = 0.05;
    let t = 1.0;
    let df = df_from_yield(
        ytm,
        t,
        YieldCompounding::Rate(Compounding::Continuous),
        Tenor::annual(),
    )
    .unwrap();

    let expected = (-0.05_f64 * 1.0).exp(); // exp(-0.05) = 0.9512
    assert!((df - expected).abs() < 0.0001);
}

#[test]
fn test_df_from_yield_street() {
    // Street convention uses bond's frequency
    let ytm = 0.06;
    let t = 1.0;
    let frequency = Tenor::semi_annual(); // 2 periods per year
    let df = df_from_yield(ytm, t, YieldCompounding::Street, frequency).unwrap();

    // Should be same as Periodic(2)
    let expected = (1.0_f64 + 0.06 / 2.0).powf(-2.0 * 1.0);
    assert!((df - expected).abs() < 0.0001);
}

#[test]
fn test_df_from_yield_validation_errors_cover_multiple_compounding_modes() {
    assert!(
        df_from_yield(
            -2.0,
            1.0,
            YieldCompounding::Rate(Compounding::Simple),
            Tenor::annual()
        )
        .is_err()
    );
    assert!(
        df_from_yield(
            -1.5,
            1.0,
            YieldCompounding::Rate(Compounding::Periodic(std::num::NonZeroU32::MIN)),
            Tenor::annual()
        )
        .is_err()
    );
    assert!(df_from_yield(-5.0, 1.0, YieldCompounding::Street, Tenor::semi_annual()).is_err());
}

#[test]
fn test_df_from_yield_zero_time() {
    // t = 0 should return DF = 1.0
    let ytm = 0.05;
    let df = df_from_yield(
        ytm,
        0.0,
        YieldCompounding::Rate(Compounding::Simple),
        Tenor::annual(),
    )
    .unwrap();
    assert_eq!(df, 1.0);
}

#[test]
fn test_df_from_yield_negative_time() {
    // Negative time should return DF = 1.0
    let ytm = 0.05;
    let df = df_from_yield(
        ytm,
        -1.0,
        YieldCompounding::Rate(Compounding::Simple),
        Tenor::annual(),
    )
    .unwrap();
    assert_eq!(df, 1.0);
}

#[test]
fn test_df_from_yield_zero_ytm() {
    // Zero yield should give DF = 1.0 for all compounding
    let t = 1.0;

    let df_simple = df_from_yield(
        0.0,
        t,
        YieldCompounding::Rate(Compounding::Simple),
        Tenor::annual(),
    )
    .unwrap();
    assert_eq!(df_simple, 1.0);

    let df_annual = df_from_yield(
        0.0,
        t,
        YieldCompounding::Rate(Compounding::Periodic(std::num::NonZeroU32::MIN)),
        Tenor::annual(),
    )
    .unwrap();
    assert_eq!(df_annual, 1.0);

    let df_continuous = df_from_yield(
        0.0,
        t,
        YieldCompounding::Rate(Compounding::Continuous),
        Tenor::annual(),
    )
    .unwrap();
    assert_eq!(df_continuous, 1.0);
}

#[test]
fn test_df_from_yield_high_ytm() {
    // High yield should give small DF
    let ytm = 0.20; // 20%
    let t = 5.0;
    let df = df_from_yield(
        ytm,
        t,
        YieldCompounding::Rate(Compounding::Periodic(std::num::NonZeroU32::MIN)),
        Tenor::annual(),
    )
    .unwrap();

    let expected = (1.20_f64).powf(-5.0); // 0.4019
    assert!((df - expected).abs() < 0.0001);
    assert!(df < 0.5); // Should be significantly discounted
}

#[test]
fn test_df_from_yield_street_with_monthly() {
    // Street convention with monthly frequency
    let ytm = 0.12; // 12% annual
    let t = 0.5; // 6 months
    let frequency = Tenor::monthly(); // 12 periods per year
    let df = df_from_yield(ytm, t, YieldCompounding::Street, frequency).unwrap();

    // Should use monthly compounding
    let expected = (1.0_f64 + 0.12 / 12.0).powf(-12.0 * 0.5);
    assert!((df - expected).abs() < 0.0001);
}

#[test]
fn test_df_from_yield_street_with_quarterly() {
    let ytm = 0.08;
    let t = 1.0;
    let frequency = Tenor::quarterly();
    let df = df_from_yield(ytm, t, YieldCompounding::Street, frequency).unwrap();

    // Should use quarterly compounding (4 periods per year)
    let expected = (1.0_f64 + 0.08 / 4.0).powf(-4.0 * 1.0);
    assert!((df - expected).abs() < 0.0001);
}

#[test]
fn test_fixed_leg_annuity_and_par_rate_discount_helpers_cover_edge_cases() {
    let as_of = Date::from_calendar_date(2024, time::Month::January, 1).unwrap();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let short_schedule = vec![as_of];
    assert_eq!(
        fixed_leg_annuity(&curve, DayCount::Act365F, None, &short_schedule).unwrap(),
        0.0
    );
    assert_eq!(
        par_rate_and_annuity_from_discount(&curve, DayCount::Act365F, None, &short_schedule)
            .unwrap(),
        (0.0, 0.0)
    );

    let end = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let schedule = vec![as_of, end];
    let annuity = fixed_leg_annuity(&curve, DayCount::Act365F, None, &schedule).unwrap();
    assert!((annuity - 1.002739726).abs() < 1e-9);

    let (par_rate, par_annuity) =
        par_rate_and_annuity_from_discount(&curve, DayCount::Act365F, None, &schedule).unwrap();
    assert_eq!(par_rate, 0.0);
    assert!((par_annuity - annuity).abs() < 1e-12);
}
