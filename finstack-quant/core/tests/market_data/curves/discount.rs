//! Tests for DiscountCurve functionality.
//!
//! This module consolidates all discount curve tests including:
//! - Builder validation and construction
//! - Interpolation styles (Linear, LogLinear, MonotoneConvex, CubicHermite, PiecewiseQuadraticForward)
//! - Extrapolation policies (FlatZero, FlatForward)
//! - Monotonicity validation and no-arbitrage checks
//! - Parallel and key-rate bumps
//! - Serialization roundtrips
//! - Analytical verification
//!
//! Reference factors and rates are offline decimal worksheets (70 digits)
//! rounded to binary64. Interpolated controls use the Hagan–West integral,
//! Fritsch–Butland Hermite slopes and a dense natural spline on log discount
//! factors. The usual 1e-12 factor tolerance covers interpolation and compounded
//! shocks. Short-tenor controls account separately for binary input rounding.

use super::super::test_helpers::{sample_base_date, sample_discount_curve};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::{BumpSpec, Bumpable};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use proptest::prelude::*;
use time::Month;

// Annual factors for flat continuous yields from zero through 24.999%.
const FLAT_FACTORS: [(f64, f64, f64); 9] = [
    (1.0, 1.0, 1.0),
    (0.9999000049998333, 0.9998000199986667, 0.9997000449955004),
    (0.9950124791926823, 0.9900498337491681, 0.9851119396030626),
    (0.9801986733067553, 0.9607894391523232, 0.9417645335842487),
    (0.951229424500714, 0.9048374180359596, 0.8607079764250578),
    (0.9048374180359596, 0.8187307530779818, 0.7408182206817179),
    (0.8607079764250578, 0.7408182206817179, 0.6376281516217733),
    (0.8187307530779818, 0.6703200460356393, 0.5488116360940264),
    (0.7788085711181757, 0.6065427904471347, 0.472380723950164),
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn positive_flat_rate_discount_curve_interpolates_inside_no_arbitrage_bounds(
        (df1, df2, df3) in prop::sample::select(&FLAT_FACTORS[..]),
        t in 0.0_f64..3.0,
    ) {
        let curve = DiscountCurve::builder("PROP-FLAT")
            .base_date(sample_base_date())
            .knots([(0.0, 1.0), (1.0, df1), (2.0, df2), (3.0, df3)])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        let interpolated = curve.df(t).unwrap();
        prop_assert!(interpolated.is_finite());
        prop_assert!(interpolated > 0.0);
        prop_assert!(interpolated <= 1.000000000001);
    }

    /// The same bounds over the whole continuous range of flat yields from
    /// zero to 25%, not only the tabulated ones. Production turns each
    /// drawn continuously compounded rate into its annual knots.
    #[test]
    fn any_positive_flat_rate_discount_curve_interpolates_inside_no_arbitrage_bounds(
        annual_rate in 0.0_f64..0.25,
        t in 0.0_f64..3.0,
    ) {
        let curve = DiscountCurve::from_zero_rates(
            "PROP-FLAT",
            sample_base_date(),
            &[(1.0, annual_rate), (2.0, annual_rate), (3.0, annual_rate)],
            finstack_quant_core::math::Compounding::Continuous,
            DayCount::Act365F,
            InterpStyle::Linear,
            ExtrapolationPolicy::Extend,
        )
        .unwrap();

        let interpolated = curve.df(t).unwrap();
        prop_assert!(interpolated.is_finite());
        prop_assert!(interpolated > 0.0);
        prop_assert!(interpolated <= 1.0 + 1e-12);
    }
}

#[test]
fn date_discounting_supports_dates_before_curve_base() {
    let base = sample_base_date();
    let curve = DiscountCurve::builder("SPOT-BASED")
        .base_date(base)
        .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let before = base - time::Duration::days(30);
    let after = base + time::Duration::days(30);

    let forward = curve.df_between_dates(before, after).unwrap();
    let backward = curve.df_between_dates(after, before).unwrap();
    // ACT/365F over two 30-day intervals straddling the curve anchor.
    assert!((forward - 0.9916036732910636).abs() < 1e-12);
    assert!((backward - 1.0084674219500112).abs() < 1e-12);
    assert!((curve.df_between_dates(before, base).unwrap() - 0.9957929871670435).abs() < 1e-12);
    assert!((curve.df_between_dates(base, after).unwrap() - 0.9957929871670435).abs() < 1e-12);
}

// Builder Validation Tests

#[test]
fn builder_rejects_fewer_than_two_points() {
    let err = DiscountCurve::builder("INVALID")
        .base_date(sample_base_date())
        .knots([(0.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect_err("should fail with fewer than two points");
    assert!(matches!(err, finstack_quant_core::Error::Input(_)));
}

#[test]
fn builder_rejects_non_positive_discount_factor() {
    let err = DiscountCurve::builder("NONPOS")
        .base_date(sample_base_date())
        .knots([(0.0, 1.0), (1.0, 0.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect_err("non-positive discount factor should be rejected");
    assert!(matches!(err, finstack_quant_core::Error::Input(_)));
}

#[test]
fn builder_requires_explicit_base_date() {
    let err = DiscountCurve::builder("MISSING-BASE")
        .knots([(0.0, 1.0), (1.0, 0.98)])
        .build()
        .expect_err("discount curve should require an explicit base date");
    assert!(err.to_string().contains("requires base_date"), "{err}");
}

#[test]
fn builder_requires_explicit_clock_interp_and_extrapolation() {
    let base = sample_base_date();
    assert!(
        DiscountCurve::builder("NO-DC")
            .base_date(base)
            .knots([(0.0, 1.0), (1.0, 0.95)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .is_err()
    );
    assert!(
        DiscountCurve::builder("NO-INTERP")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.95)])
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .is_err()
    );
    assert!(
        DiscountCurve::builder("NO-EXTRAP")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.95)])
            .interp(InterpStyle::LogLinear)
            .build()
            .is_err()
    );

    let curve = DiscountCurve::builder("EXPLICIT")
        .base_date(base)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("explicit curve builds");
    assert_eq!(curve.day_count(), DayCount::Act360);
    assert!(
        curve
            .zero_rate_on_date(
                base - time::Duration::days(1),
                finstack_quant_core::math::Compounding::Continuous,
            )
            .is_err(),
        "pre-base zero_rate_on_date must error"
    );
}

#[test]
fn monotonic_df_accepted() {
    let result = DiscountCurve::builder("VALID-MONOTONIC")
        .base_date(sample_base_date())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([
            (0.0, 1.0),
            (1.0, 0.98),
            (2.0, 0.95),
            (5.0, 0.85),
            (10.0, 0.70),
        ])
        .build();

    assert!(
        result.is_ok(),
        "Monotonic discount factors should be accepted: {:?}",
        result.err()
    );

    let curve = result.unwrap();
    assert_eq!(curve.id().as_str(), "VALID-MONOTONIC");
}

#[test]
fn non_monotonic_and_negative_rate_dfs_accepted_without_flags() {
    let non_mono = DiscountCurve::builder("NON-MONOTONIC")
        .base_date(sample_base_date())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.96)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build();
    assert!(
        non_mono.is_ok(),
        "Positive non-monotonic DFs should build cleanly: {:?}",
        non_mono.err()
    );

    let neg = DiscountCurve::builder("NEG-EUR-CHF")
        .base_date(sample_base_date())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 1.005), (5.0, 1.02)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build();
    assert!(neg.is_ok(), "DF > 1 must build cleanly: {:?}", neg.err());
    assert!(
        DiscountCurve::builder("ZERO-DF")
            .base_date(sample_base_date())
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.0)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .is_err(),
        "non-positive DF must error"
    );
}

// Interpolation Tests

#[test]
fn interpolation_consistency_at_knot_points() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let knots = [(0.0, 1.0), (1.0, 0.98), (2.0, 0.95), (5.0, 0.88)];

    let curves = [
        DiscountCurve::builder("LINEAR")
            .base_date(base_date)
            .knots(knots)
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap(),
        DiscountCurve::builder("LOG")
            .base_date(base_date)
            .knots(knots)
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap(),
        DiscountCurve::builder("MC")
            .base_date(base_date)
            .knots(knots)
            .interp(InterpStyle::MonotoneConvex)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap(),
        DiscountCurve::builder("CH")
            .base_date(base_date)
            .knots(knots)
            .interp(InterpStyle::CubicHermite)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap(),
        DiscountCurve::builder("PQF")
            .base_date(base_date)
            .knots(knots)
            .interp(InterpStyle::PiecewiseQuadraticForward)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap(),
    ];

    // All methods should agree exactly at knot points
    for (t, expected_df) in knots {
        for curve in &curves {
            assert!((curve.df(t).unwrap() - expected_df).abs() < 1e-12);
        }
    }
}

#[test]
fn interpolation_styles_produce_valid_results() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let knots = [(0.0, 1.0), (1.0, 0.95), (2.0, 0.90)];

    for style in [
        InterpStyle::Linear,
        InterpStyle::LogLinear,
        InterpStyle::MonotoneConvex,
        InterpStyle::CubicHermite,
        InterpStyle::PiecewiseQuadraticForward,
    ] {
        let curve = DiscountCurve::builder("TEST")
            .base_date(base_date)
            .knots(knots)
            .interp(style)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        // Interpolation should produce positive values
        assert!(curve.df(0.5).unwrap() > 0.0, "{:?} failed at t=0.5", style);
        assert!(curve.df(1.5).unwrap() > 0.0, "{:?} failed at t=1.5", style);
    }
}

// Extrapolation Tests

fn create_test_curve(
    extrapolation: ExtrapolationPolicy,
) -> Result<DiscountCurve, Box<dyn std::error::Error>> {
    Ok(DiscountCurve::builder("TEST-CURVE")
        .base_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
        .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.90), (5.0, 0.78)])
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(extrapolation)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()?)
}

#[test]
fn flat_zero_extrapolation() {
    let curve = create_test_curve(ExtrapolationPolicy::Flat).unwrap();

    // Test left extrapolation (negative time)
    assert_eq!(curve.df(-0.5).unwrap(), 1.0);
    assert_eq!(curve.df(-1.0).unwrap(), 1.0);

    // Test right extrapolation (beyond 5 years)
    assert_eq!(curve.df(10.0).unwrap(), 0.78);
    assert_eq!(curve.df(100.0).unwrap(), 0.78);

    // Test exact knot values remain unchanged
    assert_eq!(curve.df(0.0).unwrap(), 1.0);
    assert_eq!(curve.df(5.0).unwrap(), 0.78);
}

#[test]
fn flat_forward_extrapolation() {
    let curve = create_test_curve(ExtrapolationPolicy::Extend).unwrap();

    // Test left extrapolation - should extend the forward rate
    let left_extrap = curve.df(-0.5).unwrap();
    assert!(left_extrap > 1.0); // Should be higher than 1.0 for negative time with positive rates

    // Test right extrapolation - should extend the forward rate from last segment
    let right_extrap_near = curve.df(7.0).unwrap();
    let right_extrap_far = curve.df(10.0).unwrap();
    assert!(right_extrap_near < 0.78); // Should decay further
    assert!(right_extrap_far < right_extrap_near); // Should continue decaying

    assert!(
        curve.df(-10.0).unwrap().is_finite(),
        "Expected finite -10Y extrapolation"
    );
    let df_50y = curve.df(50.0).unwrap();
    assert!(
        df_50y.is_finite() && df_50y > 0.0 && df_50y < 1.0,
        "Expected finite 50Y extrapolation in (0,1), got {df_50y}"
    );

    // Test exact knot values remain unchanged
    assert_eq!(curve.df(0.0).unwrap(), 1.0);
    assert_eq!(curve.df(5.0).unwrap(), 0.78);
}

#[test]
fn flat_forward_extrapolation_continues_slope() {
    let curve = DiscountCurve::builder("EXTRAP")
        .base_date(sample_base_date())
        .knots([(0.0, 1.0), (2.0, 0.95)])
        .extrapolation(ExtrapolationPolicy::Extend)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .build()
        .unwrap();

    let df2 = curve.df(2.0).unwrap();
    let df4 = curve.df(4.0).unwrap();
    assert_eq!(df2, 0.95);
    assert!((df4 - 0.9025).abs() < 1e-14);
    assert!((curve.instantaneous_forward(4.).unwrap() - 0.025646647193775268).abs() < 1e-14);
    assert!(
        df4 < df2,
        "flat-forward extrapolation should decay beyond last knot"
    );
}

#[test]
fn interpolation_styles_with_both_extrapolation_policies() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let knots = [(0.0, 1.0), (1.0, 0.95), (2.0, 0.90)];

    for extrapolation in [ExtrapolationPolicy::Flat, ExtrapolationPolicy::Extend] {
        for style in [
            InterpStyle::Linear,
            InterpStyle::LogLinear,
            InterpStyle::MonotoneConvex,
            InterpStyle::CubicHermite,
        ] {
            let curve = DiscountCurve::builder("TEST")
                .base_date(base_date)
                .knots(knots)
                .interp(style)
                .extrapolation(extrapolation)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .unwrap();

            let extrap_test_time = 5.0;
            match extrapolation {
                ExtrapolationPolicy::Flat => {
                    assert_eq!(curve.df(extrap_test_time).unwrap(), 0.90);
                }
                ExtrapolationPolicy::Extend => {
                    assert!(curve.df(extrap_test_time).unwrap() < 0.90);
                }
                _ => {}
            }
        }
    }
}

// MonotoneConvex Specific Tests

#[test]
fn monotone_convex_guarantees_positive_forwards() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = DiscountCurve::builder("MC-POS-FWD")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.95), (5.0, 0.78), (10.0, 0.60)])
        .interp(InterpStyle::MonotoneConvex)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Complex-step derivatives of the offline Hagan–West log discount integral.
    // Grid spacing is 0.01 year, including both endpoints. The 1e-13 bound
    // covers binary64 evaluation of the analytic derivative in each segment.
    let grid: Vec<(f64, f64)> = serde_json::from_str(include_str!("monotone_convex_forwards.json"))
        .expect("Hagan-West controls");
    assert_eq!(grid.len(), 1001);
    for (t, expected) in grid {
        let forward = curve.instantaneous_forward(t).unwrap();
        assert!(
            forward >= -1e-10,
            "Forward rate at t={t} is negative: {forward}"
        );
        assert!(
            (forward - expected).abs() < 1e-13,
            "forward at {t} was {forward}, expected {expected}"
        );
    }
}

#[test]
fn monotone_convex_forward_continuity_at_knots() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = DiscountCurve::builder("MC-CONT")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.90), (5.0, 0.78)])
        .interp(InterpStyle::MonotoneConvex)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Hagan–West forwards one microyear to either side of each knot.
    for (left, expected_left, right, expected_right) in [
        (
            0.999999,
            0.052680253668024896,
            1.000001,
            0.05268026579382959,
        ),
        (1.999999, 0.05247549627650372, 2.000001, 0.05247548148089196),
    ] {
        let fwd_left = curve.instantaneous_forward(left).unwrap();
        let fwd_right = curve.instantaneous_forward(right).unwrap();
        assert!((fwd_left - expected_left).abs() < 1e-13);
        assert!((fwd_right - expected_right).abs() < 1e-13);
        assert!((fwd_left - fwd_right).abs() < 1e-4);
    }
}

// Bump Tests

#[test]
fn parallel_bump_lowers_discount_factors() {
    let curve = sample_discount_curve("USD-OIS");
    let bumped = curve.apply_bump(BumpSpec::parallel_bp(15.0)).unwrap();
    assert_eq!(bumped.id().as_str(), "USD-OIS");

    let times = [0.5, 1.0, 2.0];
    for &t in &times {
        assert!(bumped.df(t).unwrap() < curve.df(t).unwrap());
    }
}

#[test]
fn triangular_key_rate_bump_targets_bucket() {
    let curve = DiscountCurve::builder("KR")
        .base_date(sample_base_date())
        .knots([(0.0, 1.0), (1.0, 0.98), (2.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // Triangular bump centered at 1.0, with neighbors at 0.0 and 2.0
    let bumped = curve
        .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
            Some(0.0),
            1.0,
            Some(2.0),
            25.0,
        ))
        .unwrap();

    // DF at t=0 is unchanged (weight = 0 at t=0)
    assert_eq!(bumped.df(0.0).unwrap(), curve.df(0.0).unwrap());
    // DF at t=1 has maximum bump (weight = 1.0 at target)
    assert!(bumped.df(1.0).unwrap() < curve.df(1.0).unwrap());
    // DF at t=2 is unchanged (weight = 0 at t=2)
    assert_eq!(bumped.df(2.0).unwrap(), curve.df(2.0).unwrap());
}

#[test]
fn discount_stress_supports_negative_rates_and_rejects_zero_df() {
    let curve = DiscountCurve::builder("OIS")
        .base_date(sample_base_date())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (0.5, 0.999), (1.0, 0.998)])
        .build()
        .unwrap();
    for result in [
        curve.apply_bump(BumpSpec::parallel_bp(-100.0)),
        curve.apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
            None,
            0.5,
            Some(1.0),
            100.0,
        )),
    ] {
        let bumped = result.expect("stress permits negative forwards");
        assert!(bumped.df(1.0).unwrap() > bumped.df(0.5).unwrap());
    }
    assert!(curve.apply_bump(BumpSpec::parallel_bp(1e8)).is_err());
}

#[test]
fn parallel_bump_admits_valid_shocks_and_rejects_factor_underflow() {
    let curve = DiscountCurve::builder("VALID")
        .base_date(sample_base_date())
        .knots([(0.0, 1.0), (1.0, 0.98), (5.0, 0.85)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    for (bp, one, five) in [
        (10.0, 0.9790204898367075, 0.84576060731378),
        (500.0, 0.9322048360106997, 0.6619806656106941),
    ] {
        let shocked = curve.apply_bump(BumpSpec::parallel_bp(bp)).unwrap();
        assert!((shocked.df(1.).unwrap() - one).abs() < 1e-14);
        assert!((shocked.df(5.).unwrap() - five).abs() < 1e-14);
    }
    assert!(matches!(
        curve.apply_bump(BumpSpec::parallel_bp(1e8)),
        Err(finstack_quant_core::Error::Validation(_))
    ));
}

#[test]
fn key_rate_rejects_nonpositive_extrapolated_target_or_neighbour() {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(sample_base_date())
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.78), (10.0, 0.60)])
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("valid curve at its contractual knots");
    // Extending the final slope gives 0.24 at 20Y and -0.12 at 30Y.
    assert!((curve.df(20.0).expect("valid 20Y factor") - 0.24).abs() < 1e-12);
    assert!(curve.df(30.0).is_err());
    for bp in [-1.0, 1.0] {
        let shock = |prev, target, next| {
            curve.apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                Some(prev),
                target,
                next,
                bp,
            ))
        };
        assert!(shock(10.0, 15.0, Some(20.0)).is_ok());
        assert!(shock(15.0, 20.0, Some(30.0)).is_err());
        assert!(shock(20.0, 30.0, None).is_err());
    }
}

#[test]
fn triangular_key_rate_bump_error_handling() {
    let curve = DiscountCurve::builder("VALID-KR")
        .base_date(sample_base_date())
        .knots([(0.0, 1.0), (1.0, 0.98), (2.0, 0.95), (5.0, 0.85)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let standard = curve
        .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
            Some(0.5),
            1.5,
            Some(2.5),
            15.,
        ))
        .unwrap();
    assert!((standard.df(1.5).unwrap() - 0.9627148654982586).abs() < 1e-14);
    let extreme = curve
        .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
            Some(0.),
            1.,
            Some(2.),
            1000.,
        ))
        .unwrap();
    assert!((extreme.df(1.).unwrap() - 0.8867406696752403).abs() < 1e-14);
    assert_eq!(extreme.df(2.).unwrap(), 0.95);
}

#[test]
fn parallel_bump_magnitude_verification() {
    let curve = sample_discount_curve("USD-OIS");
    let bp = 25.0;
    let bumped = curve.apply_bump(BumpSpec::parallel_bp(bp)).unwrap();

    // Linear factors including the extrapolated third year and +25 bp controls.
    for (t, base, expected) in [
        (0.0, 1.0, 1.0),
        (0.5, 0.99, 0.9887632731153351),
        (1.0, 0.98, 0.9775530599495109),
        (1.5, 0.97, 0.9663693117950959),
        (2.0, 0.96, 0.955211980024975),
        (3.0, 0.94, 0.9329763715299901),
    ] {
        assert!((curve.df(t).unwrap() - base).abs() < 1e-12);
        assert!((bumped.df(t).unwrap() - expected).abs() < 1e-12);
    }
}

#[test]
fn triangular_key_rate_bump_weight_verification() {
    let curve = DiscountCurve::builder("KR-VERIFY")
        .base_date(sample_base_date())
        .knots([
            (0.0, 1.0),
            (0.5, 0.995),
            (1.0, 0.98),
            (1.5, 0.965),
            (2.0, 0.95),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let bp = 25.0;
    let bumped = curve
        .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
            Some(0.0),
            1.0,
            Some(2.0),
            bp,
        ))
        .unwrap();

    // Both wings and the peak of the 25 bp shock.
    for (t, base, expected) in [
        (0.0, 1.0, 1.0),
        (0.5, 0.995, 0.9943783192954572),
        (1.0, 0.98, 0.9775530599495109),
        (1.5, 0.965, 0.9631923202293786),
        (2.0, 0.95, 0.95),
    ] {
        assert!((curve.df(t).unwrap() - base).abs() < 1e-12);
        assert!((bumped.df(t).unwrap() - expected).abs() < 1e-12);
    }
}

// Analytical Verification Tests

#[test]
fn forward_rate_analytical_verification() {
    let curve = DiscountCurve::builder("FWD-TEST")
        .base_date(sample_base_date())
        .knots([(0.0, 1.0), (1.0, 0.98), (2.0, 0.95)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    // f(1,2) = ln(DF(1)/DF(2)) / (t2-t1) = ln(0.98/0.95) / 1.0
    let expected = 0.031090587070031084;
    let actual = curve
        .forward(1.0, 2.0)
        .expect("forward(1,2) should succeed");
    assert!(
        (actual - expected).abs() < 1e-12,
        "forward rate: got {}, expected {}",
        actual,
        expected
    );

    // f(0,1) = ln(1.0/0.98) / 1.0
    let expected_01 = 0.02020270731751945;
    let actual_01 = curve
        .forward(0.0, 1.0)
        .expect("forward(0,1) should succeed");
    assert!(
        (actual_01 - expected_01).abs() < 1e-12,
        "forward rate 0-1: got {}, expected {}",
        actual_01,
        expected_01
    );
}

#[test]
fn forward_and_df_on_date() {
    let curve = sample_discount_curve("USD-OIS");
    let t1 = 0.5;
    let t2 = 1.0;
    let fwd = curve.forward(t1, t2).expect("forward should succeed");
    let zero_1 = curve
        .zero_rate(t1, finstack_quant_core::math::Compounding::Continuous)
        .unwrap();
    let zero_2 = curve
        .zero_rate(t2, finstack_quant_core::math::Compounding::Continuous)
        .unwrap();

    assert!((zero_1 - 0.020100671707002884).abs() < 1e-12);
    assert!((zero_2 - 0.02020270731751945).abs() < 1e-12);
    assert!((fwd - 0.020304742928036013).abs() < 1e-12);

    let base = curve.base_date();
    let date = Date::from_calendar_date(base.year(), Month::December, 31).unwrap();
    let df_curve = curve.df_on_date(date).expect("df_on_date should succeed");
    // 365 actual days from 1 January to 31 December 2024.
    assert_eq!(df_curve, 0.98);
}

#[test]
fn df_on_date_uses_stored_day_count() {
    let base = sample_base_date();
    let target = base + time::Duration::days(182); // ~6 months

    let curve_360 = DiscountCurve::builder("DC-360")
        .base_date(base)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let curve_365 = DiscountCurve::builder("DC-365")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let df_360 = curve_360
        .df_on_date(target)
        .expect("df_on_date should succeed");
    let df_365 = curve_365
        .df_on_date(target)
        .expect("df_on_date should succeed");

    // Linear factors at day 182 of the quoted 360- and 365-day years.
    assert!((df_360 - 0.9747222222222223).abs() < 1e-14);
    assert!((df_365 - 0.9750684931506849).abs() < 1e-14);
    assert!(
        (df_360 - df_365).abs() > 1e-6,
        "Day counts should produce different DFs: {} vs {}",
        df_360,
        df_365
    );
}

// Special Environment Tests

#[test]
fn negative_rate_environment() {
    // Simulate EUR/CHF negative rates: DF > 1.0 for t > 0
    let curve = DiscountCurve::builder("NEG-RATES")
        .base_date(sample_base_date())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 1.005), (2.0, 1.008)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    assert!(
        curve.df(1.0).unwrap() > 1.0,
        "DF should be > 1 for negative rates"
    );
    assert!(
        curve
            .zero_rate(1.0, finstack_quant_core::math::Compounding::Continuous)
            .unwrap()
            < 0.0,
        "Zero rate should be negative"
    );
}

/// MonotoneConvex supports negative-rate (DF > 1) curves end-to-end.
///
/// MonotoneConvex auto-detects negative discrete forwards and skips
/// the Hagan-West positivity amelioration, so a flat -1% curve (EUR/CHF/JPY
/// style) builds and interpolates faithfully.
#[test]
fn negative_rate_environment_monotone_convex() {
    let rate = -0.01_f64;
    let knots = [
        (0.0, 1.0),
        (1.0, 1.010050167084168),
        (2.0, 1.0202013400267558),
        (3.0, 1.030454533953517),
        (5.0, 1.0512710963760241),
    ];
    let curve = DiscountCurve::builder("EUR-NEG-MC")
        .base_date(sample_base_date())
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("MonotoneConvex negative-rate curve should build");

    // DF > 1 at and between knots; zero rate round-trips the flat -1%.
    for t in [0.5, 1.0, 1.7, 2.5, 3.0, 4.2, 5.0] {
        let df = curve.df(t).unwrap();
        assert!(
            df > 1.0,
            "DF({t}) = {df} should exceed 1 for negative rates"
        );
        let zero = curve
            .zero_rate(t, finstack_quant_core::math::Compounding::Continuous)
            .unwrap();
        assert!(
            (zero - rate).abs() < 1e-9,
            "zero rate at t={t} should be ~ -1%, got {zero}"
        );
    }
}

#[test]
fn monotone_convex_long_tail_discount_factors() {
    // These are direct discount inputs. CDS calibration belongs to the calibration crate.
    let curve = DiscountCurve::builder("LONG-TAIL")
        .base_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
        .knots([
            (0.0, 1.0),
            (0.5, 0.9975031223974601),
            (1.0, 0.9925280548191384),
            (3.0, 0.9646402934831231),
            (5.0, 0.9277434863285529),
            (10.0, 0.8187307530779818),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();

    for (t, expected) in [
        (1.0, 0.9925280548191384),
        (5.0, 0.9277434863285529),
        (10.0, 0.8187307530779819),
        (15.0, 0.7154658367024932),
    ] {
        assert!((curve.df(t).unwrap() - expected).abs() < 1e-13);
    }
}

#[test]
fn minimal_two_point_curve() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();

    let minimal_curve = DiscountCurve::builder("MINIMAL")
        .base_date(base_date)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();

    assert_eq!(minimal_curve.df(0.0).unwrap(), 1.0);
    assert_eq!(minimal_curve.df(1.0).unwrap(), 0.95);

    // Test extrapolation with minimal curve
    assert_eq!(minimal_curve.df(-0.5).unwrap(), 1.0); // Flat-zero left
    assert_eq!(minimal_curve.df(2.0).unwrap(), 0.95); // Flat-zero right
}

// Forward-rate numerical precision against independently calculated log slopes
// across pillars, interpolation intervals and short tenors.

#[test]
fn forward_matches_canonical_formula_across_tenor_grid() {
    // Build a non-trivial curve so that zeros are not constant.
    let curve = DiscountCurve::builder("USD")
        .base_date(sample_base_date())
        .knots([
            (0.0, 1.0),
            (0.25, 0.99),
            (0.5, 0.98),
            (1.0, 0.96),
            (2.0, 0.92),
            (5.0, 0.80),
            (10.0, 0.62),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve builds");

    // Constant log slopes for the two off-pillar pairs.
    for (t1, t2, expected) in [
        (0.0, 0.25, 0.04020134341400577),
        (0.0, 1.0, 0.04082199452025513),
        (0.25, 0.5, 0.040609485856072026),
        (0.5, 1.0, 0.041238574405471365),
        (1.0, 2.0, 0.04255961441879593),
        (2.0, 5.0, 0.046587314125052896),
        (5.0, 10.0, 0.050978449925758014),
        (0.1, 0.2, 0.04020134341400577),
        (1.5, 1.75, 0.04255961441879593),
    ] {
        let actual = curve.forward(t1, t2).expect("finite forward");
        assert!(
            (actual - expected).abs() < 1e-13,
            "forward({t1}, {t2}) = {actual}, expected {expected}"
        );
    }
}

#[test]
fn forward_on_flat_continuously_compounded_curve_equals_rate() {
    // On an exactly flat curve DF(t) = exp(-r * t), the forward f(t1, t2)
    // must equal r to machine precision.
    let r = 0.037_f64;
    let knots = [
        (0.0, 1.0),
        (1.0, 0.9636761353490535),
        (5.0, 0.8311042838521256),
    ];
    let curve = DiscountCurve::builder("FLAT")
        .base_date(sample_base_date())
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve builds");

    for &(t1, t2) in &[(0.0, 1.0), (1.0, 5.0), (0.25, 4.75)] {
        let fwd = curve.forward(t1, t2).expect("finite forward");
        // Absolute error budget for rounded factors and the log ratio.
        let tol = 1e-15;
        assert!(
            (fwd - r).abs() < tol,
            "forward({t1}, {t2}) on flat curve = {fwd}, want {r}, tol = {tol}"
        );
    }
}

#[test]
fn forward_short_tenor_retains_precision() {
    // At very short Δt the z·t round-trip of the pre-fix form is the
    // dominant error source. The post-fix form computes a single log-ratio
    // and divides by Δt, which is the numerically optimal evaluation order
    // for this identity.
    let curve = DiscountCurve::builder("USD")
        .base_date(sample_base_date())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (2.0, 0.92), (5.0, 0.80)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve builds");

    // Decimal log ratios over exact binary64 times. Round the relative factor
    // and the absolute endpoint to binary64 before computing each reference
    // rate, since even one endpoint ulp is material at these intervals.
    for (t2, endpoint, expected) in [
        (1.00001, 0.9599995914277885, 0.042559614421708816),
        (1.000001, 0.959999959142771, 0.04255961438148768),
        (1.0000001, 0.959999995914277, 0.0425596144632288),
        (1.00000001, 0.9599999995914277, 0.04255961350874102),
    ] {
        assert_eq!(curve.df(t2).unwrap(), endpoint);
        let fwd = curve.forward(1.0, t2).expect("finite forward");
        assert!(
            (fwd - expected).abs() < 1e-15,
            "forward(1.0,{t2}) got {fwd}, expected {expected}"
        );
    }
}

// Serialization Tests

mod serde_tests {
    use super::*;

    #[test]
    fn roundtrip_linear() {
        let original = DiscountCurve::builder("USD-OIS")
            .base_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            .knots([(0.0, 1.0), (1.0, 0.98), (2.0, 0.95), (5.0, 0.88)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .unwrap();

        let json = serde_json::to_string(&original).unwrap();
        let deserialized: DiscountCurve = serde_json::from_str(&json).unwrap();

        assert_eq!(original.id(), deserialized.id());
        assert_eq!(original.base_date(), deserialized.base_date());
        assert_eq!(original.knots(), deserialized.knots());
        assert_eq!(original.dfs(), deserialized.dfs());

        for t in [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 5.0, 7.0] {
            assert!(
                (original.df(t).unwrap() - deserialized.df(t).unwrap()).abs() < 1e-12,
                "DF mismatch at t={}: {} vs {}",
                t,
                original.df(t).unwrap(),
                deserialized.df(t).unwrap()
            );
        }
    }

    #[test]
    fn roundtrip_log_linear() {
        let original = DiscountCurve::builder("EUR-ESTR")
            .base_date(Date::from_calendar_date(2025, Month::June, 30).unwrap())
            .knots([(0.0, 1.0), (0.25, 0.995), (0.5, 0.99), (1.0, 0.98)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        let json = serde_json::to_string(&original).unwrap();
        let deserialized: DiscountCurve = serde_json::from_str(&json).unwrap();

        for t in [0.0, 0.1, 0.25, 0.4, 0.5, 0.75, 1.0, 1.5] {
            assert!(
                (original.df(t).unwrap() - deserialized.df(t).unwrap()).abs() < 1e-12,
                "LogLinear DF mismatch at t={}: {} vs {}",
                t,
                original.df(t).unwrap(),
                deserialized.df(t).unwrap()
            );
        }
    }

    #[test]
    fn roundtrip_monotone_convex() {
        let original = DiscountCurve::builder("GBP-SONIA")
            .base_date(Date::from_calendar_date(2025, Month::March, 15).unwrap())
            .knots([
                (0.0, 1.0),
                (0.5, 0.99),
                (1.0, 0.975),
                (2.0, 0.95),
                (5.0, 0.88),
                (10.0, 0.75),
            ])
            .interp(InterpStyle::MonotoneConvex)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        let json = serde_json::to_string(&original).unwrap();
        let deserialized: DiscountCurve = serde_json::from_str(&json).unwrap();

        for t in [0.0, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 5.0, 7.5, 10.0] {
            assert!(
                (original.df(t).unwrap() - deserialized.df(t).unwrap()).abs() < 1e-12,
                "MonotoneConvex DF mismatch at t={}: {} vs {}",
                t,
                original.df(t).unwrap(),
                deserialized.df(t).unwrap()
            );
        }
    }

    #[test]
    fn roundtrip_cubic_hermite() {
        let original = DiscountCurve::builder("JPY-TONAR")
            .base_date(Date::from_calendar_date(2025, Month::September, 1).unwrap())
            .knots([(0.0, 1.0), (1.0, 0.99), (3.0, 0.96), (5.0, 0.92)])
            .interp(InterpStyle::CubicHermite)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        let json = serde_json::to_string(&original).unwrap();
        let deserialized: DiscountCurve = serde_json::from_str(&json).unwrap();

        for t in [0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0] {
            assert!(
                (original.df(t).unwrap() - deserialized.df(t).unwrap()).abs() < 1e-12,
                "CubicHermite DF mismatch at t={}: {} vs {}",
                t,
                original.df(t).unwrap(),
                deserialized.df(t).unwrap()
            );
        }
    }

    #[test]
    fn roundtrip_flat_fwd() {
        let original = DiscountCurve::builder("CHF-SARON")
            .base_date(Date::from_calendar_date(2025, Month::December, 31).unwrap())
            .knots([(0.0, 1.0), (0.5, 0.995), (1.0, 0.988), (2.0, 0.975)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        let json = serde_json::to_string(&original).unwrap();
        let deserialized: DiscountCurve = serde_json::from_str(&json).unwrap();

        for t in [0.0, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 2.5] {
            assert!(
                (original.df(t).unwrap() - deserialized.df(t).unwrap()).abs() < 1e-12,
                "LogLinear DF mismatch at t={}: {} vs {}",
                t,
                original.df(t).unwrap(),
                deserialized.df(t).unwrap()
            );
        }
    }

    #[test]
    fn extrapolation_policy_preserved() {
        // Test FlatZero extrapolation
        let curve_flat_zero = DiscountCurve::builder("TEST-FLAT-ZERO")
            .base_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            .knots([(0.0, 1.0), (1.0, 0.98), (2.0, 0.95)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .unwrap();

        let json = serde_json::to_string(&curve_flat_zero).unwrap();
        let deserialized_flat_zero: DiscountCurve = serde_json::from_str(&json).unwrap();

        let t_beyond = 10.0;
        assert!(
            (curve_flat_zero.df(t_beyond).unwrap() - deserialized_flat_zero.df(t_beyond).unwrap())
                .abs()
                < 1e-12,
            "FlatZero extrapolation mismatch"
        );

        // Test FlatForward extrapolation
        let curve_flat_forward = DiscountCurve::builder("TEST-FLAT-FWD")
            .base_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            .knots([(0.0, 1.0), (1.0, 0.98), (2.0, 0.95)])
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .unwrap();

        let json = serde_json::to_string(&curve_flat_forward).unwrap();
        let deserialized_flat_forward: DiscountCurve = serde_json::from_str(&json).unwrap();

        assert!(
            (curve_flat_forward.df(t_beyond).unwrap()
                - deserialized_flat_forward.df(t_beyond).unwrap())
            .abs()
                < 1e-12,
            "FlatForward extrapolation mismatch"
        );

        // Verify the two policies give different results
        assert!(
            (curve_flat_zero.df(t_beyond).unwrap() - curve_flat_forward.df(t_beyond).unwrap())
                .abs()
                > 0.01,
            "Different extrapolation policies should produce different results"
        );
    }

    #[test]
    fn pretty_json_roundtrip() {
        let original = DiscountCurve::builder("TEST-PRETTY")
            .base_date(Date::from_calendar_date(2025, Month::January, 1).unwrap())
            .knots([(0.0, 1.0), (1.0, 0.98), (2.0, 0.95)])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        let json = serde_json::to_string_pretty(&original).unwrap();
        let deserialized: DiscountCurve = serde_json::from_str(&json).unwrap();

        for t in [0.0, 0.5, 1.0, 1.5, 2.0] {
            assert!(
                (original.df(t).unwrap() - deserialized.df(t).unwrap()).abs() < 1e-12,
                "Pretty JSON DF mismatch at t={}: {} vs {}",
                t,
                original.df(t).unwrap(),
                deserialized.df(t).unwrap()
            );
        }
    }

    #[test]
    fn validates_on_deserialization() {
        let bad_json = r#"{
            "id": "BAD",
            "base": "2025-01-15",
            "day_count": "act_365f",
            "knot_points": [[0.0, 1.0], [1.0, 0.0]],
            "interp_style": "linear",
            "extrapolation": "extend"
        }"#;

        let result: Result<DiscountCurve, _> = serde_json::from_str(bad_json);
        assert!(
            result.is_err(),
            "Should reject non-positive discount factors"
        );
    }
}

mod roll_forward_realized_forward {
    //! Realized-forward roll semantics :
    //! `DF_new(T - dt) = DF_old(T) / DF_old(dt)`, so forwards realize and a
    //! flat curve stays flat under roll.

    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;

    /// Synthetic IDs require explicit day count, interpolation, and extrapolation.
    fn flat_curve(points: &[(f64, f64)]) -> DiscountCurve {
        DiscountCurve::builder("TEST-FLAT")
            .base_date(date!(2025 - 01 - 01))
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots(points.iter().copied())
            .build()
            .unwrap()
    }

    #[test]
    fn flat_curve_stays_flat_under_roll_forward() {
        // Decimal flat 5% discount factors on the original and rolled grids.
        let curve = flat_curve(&[
            (0.5, 0.9753099120283326),
            (1.0, 0.951229424500714),
            (2.0, 0.9048374180359596),
            (3.0, 0.8607079764250578),
            (5.0, 0.7788007830714049),
            (7.0, 0.7046880897187134),
            (10.0, 0.6065306597126334),
        ]);
        let rolled = curve.condition(date!(2026 - 01 - 01)).unwrap();
        let references = [
            (1.0, 0.951229424500714),
            (2.0, 0.9048374180359596),
            (4.0, 0.8187307530779818),
            (6.0, 0.7408182206817179),
            (9.0, 0.6376281516217733),
        ];
        let fresh = flat_curve(&references);
        for (t, expected) in references {
            assert!((rolled.df(t).unwrap() - expected).abs() < 1e-12);
            assert!((fresh.df(t).unwrap() - expected).abs() < 1e-12);
        }
        // DF(0) = 1 exactly (prepended knot is correct after renormalization).
        assert!((rolled.df(0.0).unwrap() - 1.0).abs() < 1e-14);
    }

    #[test]
    fn roll_forward_realizes_forwards() {
        // Non-flat curve.
        let curve = DiscountCurve::builder("TEST-ROLL")
            .base_date(date!(2025 - 01 - 01))
            .knots([
                (0.5, 0.995),
                (1.0, 0.985),
                (2.0, 0.955),
                (5.0, 0.86),
                (10.0, 0.70),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        // Condition 365 days = dt = 1.0y under Act365F.
        let rolled = curve.condition(date!(2026 - 01 - 01)).unwrap();
        for (t, expected) in [
            (1.0, 0.9695431472081218),
            (4.0, 0.8730964467005076),
            (9.0, 0.7106598984771574),
        ] {
            assert!((rolled.df(t).unwrap() - expected).abs() < 1e-12);
        }
    }

    /// A single-pillar curve (`(0, 1)` plus one knot) has one live knot after
    /// the roll; `build()` re-anchors `(0, 1)`, so the roll must succeed.
    #[test]
    fn two_pillar_curve_rolls_forward() {
        let curve = DiscountCurve::builder("TEST-TWO-PILLAR")
            .base_date(date!(2025 - 01 - 01))
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        // Condition 365 days = dt = 1.0y under Act365F.
        let rolled = curve.condition(date!(2026 - 01 - 01)).unwrap();
        let expected = 0.8365116420730185;
        assert!((rolled.df(4.0).unwrap() - expected).abs() < 1e-12);
        assert!((rolled.df(0.0).unwrap() - 1.0).abs() < 1e-14);
    }

    /// Conditioning past every pillar under ExtrapolationPolicy::None must fail.
    #[test]
    fn roll_past_last_pillar_fails() {
        let curve = DiscountCurve::builder("TEST-TWO-PILLAR")
            .base_date(date!(2025 - 01 - 01))
            .knots([(0.0, 1.0), (1.0, 0.95)])
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .build()
            .unwrap();
        assert!(curve.condition(date!(2027 - 01 - 01)).is_err());
    }
}

mod continuous_transform_regressions {
    use super::*;

    fn shaped(style: InterpStyle) -> DiscountCurve {
        DiscountCurve::builder("CONTINUOUS")
            .base_date(sample_base_date())
            .interp(style)
            .knots([
                (0.5, 0.995),
                (1.0, 0.985),
                (2.0, 0.955),
                (5.0, 0.86),
                (10.0, 0.70),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid shaped curve")
    }

    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 2e-12,
            "actual {actual}, expected {expected}"
        );
    }

    #[test]
    fn every_interpolation_preserves_off_pillar_realized_forwards() {
        // Each row is an ACT/365F roll in days and independent relative factors,
        // ordered by the seven constant tenors. The source includes the unit origin.
        let tenors = [0.0, 0.02, 0.1, 0.5, 1.5, 3.0, 7.0];
        for (style, rows) in [
            (
                InterpStyle::Linear,
                [
                    (
                        0,
                        [
                            1.0,
                            0.9998,
                            0.999,
                            0.995,
                            0.97,
                            0.9233333333333333,
                            0.7959999999999999,
                        ],
                    ),
                    (
                        1,
                        [
                            1.0,
                            0.9997999945203978,
                            0.9989999726019891,
                            0.9949724649990411,
                            0.969944382037864,
                            0.9232718704622044,
                            0.7959341351817858,
                        ],
                    ),
                    (
                        73,
                        [
                            1.0,
                            0.9997995991983968,
                            0.998997995991984,
                            0.9929859719438878,
                            0.9659318637274549,
                            0.9188376753507014,
                            0.7911823647294589,
                        ],
                    ),
                    (
                        365,
                        [
                            1.0,
                            0.9993908629441624,
                            0.9969543147208122,
                            0.9847715736040609,
                            0.9534686971235194,
                            0.9052453468697123,
                            0.7756345177664975,
                        ],
                    ),
                ],
            ),
            (
                InterpStyle::LogLinear,
                [
                    (
                        0,
                        [
                            1.0,
                            0.9997995184261753,
                            0.9989979939789199,
                            0.995,
                            0.9698840136841106,
                            0.9222211219698383,
                            0.7920238995557544,
                        ],
                    ),
                    (
                        1,
                        [
                            1.0,
                            0.9997995184261753,
                            0.99899799397892,
                            0.9949722573106481,
                            0.9698284655877112,
                            0.9221582078325667,
                            0.7919563193062271,
                        ],
                    ),
                    (
                        73,
                        [
                            1.0,
                            0.9997995184261754,
                            0.9989979939789199,
                            0.992976815158766,
                            0.9658373520503342,
                            0.9176396511800904,
                            0.7871056647623518,
                        ],
                    ),
                    (
                        365,
                        [
                            1.0,
                            0.999381585283425,
                            0.9969117484204282,
                            0.984653820999097,
                            0.9527588415590678,
                            0.9041292665450953,
                            0.7716528668303554,
                        ],
                    ),
                ],
            ),
            (
                InterpStyle::MonotoneConvex,
                [
                    (
                        0,
                        [
                            1.0,
                            0.9998503136559401,
                            0.9992420296398853,
                            0.995,
                            0.9703685937498476,
                            0.92393097827227,
                            0.7949967477963445,
                        ],
                    ),
                    (
                        1,
                        [
                            1.0,
                            0.9998502756192262,
                            0.999241170899877,
                            0.9949790946434507,
                            0.9703035987191884,
                            0.9238634764200442,
                            0.7949237087029812,
                        ],
                    ),
                    (
                        73,
                        [
                            1.0,
                            0.9998234504725432,
                            0.999058997306226,
                            0.9930866316467641,
                            0.9657139864541036,
                            0.9190554056501948,
                            0.7897253811984879,
                        ],
                    ),
                    (
                        365,
                        [
                            1.0,
                            0.9995158459534367,
                            0.9974239111066425,
                            0.9851457804566981,
                            0.953905925145788,
                            0.9056736479363194,
                            0.774186610804611,
                        ],
                    ),
                ],
            ),
            (
                InterpStyle::CubicHermite,
                [
                    (
                        0,
                        [
                            1.0,
                            0.9998947200000001,
                            0.9993733333333334,
                            0.995,
                            0.9708992981087932,
                            0.9238088785485719,
                            0.7962306236371566,
                        ],
                    ),
                    (
                        1,
                        [
                            1.0,
                            0.9998932822604804,
                            0.9993665816143923,
                            0.9949770519004477,
                            0.9708264692402465,
                            0.9237350030307478,
                            0.7961540609177371,
                        ],
                    ),
                    (
                        73,
                        [
                            1.0,
                            0.9998053652739387,
                            0.9989584585186074,
                            0.9931167693403629,
                            0.9659393387102754,
                            0.9188330404854143,
                            0.7910087928185757,
                        ],
                    ),
                    (
                        365,
                        [
                            1.0,
                            0.9995183078602511,
                            0.9974967661738319,
                            0.9856845666079118,
                            0.9538298093802059,
                            0.9055381487099554,
                            0.775875210583524,
                        ],
                    ),
                ],
            ),
            (
                InterpStyle::PiecewiseQuadraticForward,
                [
                    (
                        0,
                        [
                            1.0,
                            0.9998432071474918,
                            0.9992078849816086,
                            0.995,
                            0.9709191618138712,
                            0.9231735018000127,
                            0.7950010473113273,
                        ],
                    ),
                    (
                        1,
                        [
                            1.0,
                            0.9998431744324219,
                            0.9992071464062212,
                            0.9949820060186995,
                            0.9708558072887958,
                            0.9231069549811898,
                            0.7949287835016171,
                        ],
                    ),
                    (
                        73,
                        [
                            1.0,
                            0.9998201022974207,
                            0.9990504625958718,
                            0.993266526486217,
                            0.9662321528776,
                            0.9183775597738592,
                            0.7897768833257753,
                        ],
                    ),
                    (
                        365,
                        [
                            1.0,
                            0.9994919724832102,
                            0.9973970049406372,
                            0.9857047328059606,
                            0.9532954522907517,
                            0.905300617611754,
                            0.7741902744014618,
                        ],
                    ),
                ],
            ),
        ] {
            let source = shaped(style);
            assert!(
                source
                    .condition(sample_base_date() - time::Duration::days(1))
                    .is_err()
            );
            for (days, expected) in rows {
                let rolled = source
                    .condition(sample_base_date() + time::Duration::days(days))
                    .expect("condition");
                for (t, factor) in tenors.into_iter().zip(expected) {
                    close(rolled.df(t).unwrap(), factor);
                }
            }
        }
    }

    #[test]
    fn sparse_curve_key_rate_shock_acts_at_every_maturity() {
        let source = DiscountCurve::flat("SPARSE", sample_base_date(), 0.05, DayCount::Act365F)
            .expect("flat");
        let shocked = source
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                Some(3.0),
                5.0,
                Some(7.0),
                10.0,
            ))
            .expect("continuous key-rate shock");
        // Decimal factors for a flat 5% curve and the triangular 10 bp shock.
        for (time, base, expected, rate) in [
            (0.5, 0.9753099120283326, 0.9753099120283326, 0.05),
            (3.0, 0.8607079764250578, 0.8607079764250578, 0.05),
            (4.0, 0.8187307530779818, 0.8170949279422367, 0.0505),
            (5.0, 0.7788007830714049, 0.774916497961081, 0.051),
            (6.0, 0.7408182206817179, 0.7385990963704826, 0.0505),
            (7.0, 0.7046880897187134, 0.7046880897187134, 0.05),
            (10.0, 0.6065306597126334, 0.6065306597126334, 0.05),
        ] {
            close(source.df(time).unwrap(), base);
            close(shocked.df(time).unwrap(), expected);
            close(
                shocked
                    .zero_rate(time, finstack_quant_core::math::Compounding::Continuous)
                    .unwrap(),
                rate,
            );
        }
    }

    #[test]
    fn parallel_shock_preserves_continuous_definition_for_every_interpolation() {
        let tenors = [0.0, 0.2, 0.75, 1.5, 3.5, 7.5];
        for (style, expected) in [
            (
                InterpStyle::Linear,
                [
                    1.0,
                    0.9975011247292109,
                    0.9881454891472382,
                    0.9663693117950959,
                    0.899594014129954,
                    0.765511256443266,
                ],
            ),
            (
                InterpStyle::LogLinear,
                [
                    1.0,
                    0.997498118206754,
                    0.9881328864563069,
                    0.9662537596133808,
                    0.8983608858091077,
                    0.7614742539757563,
                ],
            ),
            (
                InterpStyle::MonotoneConvex,
                [
                    1.0,
                    0.9979245784920074,
                    0.9886681417937526,
                    0.9667365259068198,
                    0.9001611655790085,
                    0.7642653234149176,
                ],
            ),
            (
                InterpStyle::CubicHermite,
                [
                    1.0,
                    0.9980208647942002,
                    0.9887783593734156,
                    0.9672652438512744,
                    0.9000199951445056,
                    0.7657503284619042,
                ],
            ),
            (
                InterpStyle::PiecewiseQuadraticForward,
                [
                    1.0,
                    0.9978649048862632,
                    0.9888023493441682,
                    0.9672850332069506,
                    0.8995374972875424,
                    0.7642693598529126,
                ],
            ),
        ] {
            let shocked = shaped(style)
                .apply_bump(BumpSpec::parallel_bp(25.0))
                .expect("parallel shock");
            for (t, factor) in tenors.into_iter().zip(expected) {
                close(shocked.df(t).unwrap(), factor);
            }
        }
    }

    #[test]
    fn sparse_bucket_shocks_partition_the_parallel_log_discount_shift() {
        let source = DiscountCurve::flat("BUCKETS", sample_base_date(), 0.05, DayCount::Act365F)
            .expect("flat");
        let first = source
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                None,
                1.0,
                Some(5.0),
                1.0,
            ))
            .expect("first");
        let middle = first
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                Some(1.0),
                5.0,
                Some(10.0),
                1.0,
            ))
            .expect("middle");
        let all = middle
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                Some(5.0),
                10.0,
                None,
                1.0,
            ))
            .expect("last");
        let parallel = source
            .apply_bump(BumpSpec::parallel_bp(1.0))
            .expect("parallel");
        for (t, expected) in [
            (0.0, 1.0),
            (0.1, 0.9950025291176409),
            (0.5, 0.9752611477518484),
            (2.0, 0.9046564686478944),
            (4.5, 0.7981569672985763),
            (5.0, 0.778411480013744),
            (7.5, 0.6867740050836727),
            (15.0, 0.4716585340586684),
        ] {
            close(all.df(t).unwrap(), expected);
            close(parallel.df(t).unwrap(), expected);
        }
    }

    #[test]
    fn transformed_curves_preserve_roll_shock_serde_and_rename_composition() {
        let source = shaped(InterpStyle::MonotoneConvex);
        let shocked = source
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                Some(0.25),
                1.0,
                Some(3.0),
                17.0,
            ))
            .expect("shock");
        let rolled = shocked
            .condition(sample_base_date() + time::Duration::days(73))
            .expect("condition");
        let twice_rolled = rolled
            .condition(sample_base_date() + time::Duration::days(219))
            .expect("second condition");
        let rerolled = shocked
            .condition(sample_base_date() + time::Duration::days(219))
            .expect("combined condition");
        let final_curve = twice_rolled
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                None,
                0.3,
                Some(1.3),
                -6.0,
            ))
            .expect("shock after roll")
            .apply_bump(BumpSpec::parallel_bp(3.0))
            .expect("parallel after roll");
        let restored: DiscountCurve =
            serde_json::from_str(&serde_json::to_string(&final_curve).expect("serialize"))
                .expect("deserialize");
        let renamed = final_curve
            .to_builder_with_id("RENAMED")
            .build()
            .expect("rename builder");
        // Hagan–West worksheet with a 17 bp triangle before conditioning.
        // Columns are tenor, 73-day roll, 219-day roll and the subsequent
        // combined -6 bp triangle and +3 bp parallel shift.
        for (t, first, second, final_factor) in [
            (0.0, 1.0, 1.0, 1.0),
            (
                0.03,
                0.9997332033891849,
                0.9993962803188305,
                0.9994052749258291,
            ),
            (
                0.3,
                0.9962886073289855,
                0.9930410678385455,
                0.9931304455565879,
            ),
            (
                0.5,
                0.9923778208673291,
                0.9877321970880624,
                0.9878210969862358,
            ),
            (
                1.1,
                0.9762851451065274,
                0.9692644732792457,
                0.9690725779118047,
            ),
            (
                2.0,
                0.9489526858239752,
                0.9423465244695758,
                0.9417812861433491,
            ),
            (
                7.0,
                0.7897253811984879,
                0.7810344734106832,
                0.7793960219926406,
            ),
        ] {
            close(rolled.df(t).unwrap(), first);
            close(twice_rolled.df(t).unwrap(), second);
            close(rerolled.df(t).unwrap(), second);
            for curve in [&final_curve, &restored, &renamed] {
                close(curve.df(t).unwrap(), final_factor);
            }
        }
    }

    #[test]
    fn inverse_shocks_and_zero_bumps_preserve_exact_roll_economics() {
        let source = shaped(InterpStyle::CubicHermite)
            .condition(sample_base_date() + time::Duration::days(100))
            .expect("condition");
        let zero = source.apply_bump(BumpSpec::parallel_bp(0.0)).expect("zero");
        let up = source
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                Some(0.1),
                0.4,
                Some(2.0),
                50.0,
            ))
            .expect("up");
        let restored = up
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                Some(0.1),
                0.4,
                Some(2.0),
                -50.0,
            ))
            .expect("down");
        // Independently interpolated 100-day roll, with and without the 50 bp shock.
        for (t, base, shifted) in [
            (0.0, 1.0, 1.0),
            (0.05, 0.9994397113648975, 0.9994397113648975),
            (0.3, 0.9961359559539706, 0.9951403179000134),
            (0.4, 0.994371971354472, 0.9923852148305391),
            (1.0, 0.979948108451475, 0.9768905505350551),
            (2.0, 0.9486714511574229, 0.9486714511574229),
            (5.0, 0.853185897279966, 0.853185897279966),
        ] {
            for curve in [&source, &zero, &restored] {
                close(curve.df(t).unwrap(), base);
            }
            close(up.df(t).unwrap(), shifted);
        }
    }

    #[test]
    fn repeated_shocks_merge_instead_of_accumulating_a_serialized_history() {
        let source = shaped(InterpStyle::LogLinear);
        let first = source
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                Some(1.0),
                3.0,
                Some(5.0),
                1.0,
            ))
            .expect("first");
        let mut repeated = first.clone();
        for _ in 0..99 {
            repeated = repeated
                .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                    Some(1.0),
                    3.0,
                    Some(5.0),
                    1.0,
                ))
                .expect("repeat");
        }
        let first_json = serde_json::to_value(&first).expect("serialize");
        let repeated_json = serde_json::to_value(&repeated).expect("serialize");
        assert_eq!(
            first_json["transform"]["adjustment"]["segments"]
                .as_array()
                .expect("segments")
                .len(),
            repeated_json["transform"]["adjustment"]["segments"]
                .as_array()
                .expect("segments")
                .len()
        );
        for (t, expected) in [
            (0.5, 0.995),
            (2.0, 0.9454975912304555),
            (3.0, 0.8949653687597235),
            (4.0, 0.8729329129518324),
            (6.0, 0.8253123975913295),
        ] {
            let once = source
                .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                    Some(1.0),
                    3.0,
                    Some(5.0),
                    100.0,
                ))
                .expect("equivalent");
            close(repeated.df(t).unwrap(), expected);
            close(once.df(t).unwrap(), expected);
        }
    }

    #[test]
    fn discount_origin_is_validated_by_builder_and_serde() {
        for points in [[(0.0, 0.9), (1.0, 0.8)], [(-1.0, 1.1), (1.0, 0.9)]] {
            assert!(
                DiscountCurve::builder("INVALID")
                    .base_date(sample_base_date())
                    .knots(points)
                    .build()
                    .is_err()
            );
        }
        let source = shaped(InterpStyle::LogLinear);
        let mut json = serde_json::to_value(&source).expect("serialize");
        json["knot_points"][0][1] = serde_json::json!(0.9);
        assert!(serde_json::from_value::<DiscountCurve>(json).is_err());
        let anchored = DiscountCurve::builder("ANCHORED")
            .base_date(sample_base_date())
            .knots([(1.0, 0.95), (2.0, 0.90)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("automatic anchor");
        assert_eq!(anchored.df(0.0).unwrap(), 1.0);
    }

    #[test]
    fn serialized_transform_cannot_disagree_with_public_pillars() {
        let source = shaped(InterpStyle::MonotoneConvex)
            .condition(sample_base_date() + time::Duration::days(100))
            .expect("condition");
        let mut json = serde_json::to_value(&source).expect("serialize");
        json["transform"]["offset"] = serde_json::json!(0.5);
        assert!(serde_json::from_value::<DiscountCurve>(json).is_err());
    }

    #[test]
    fn transformed_restore_validates_visible_and_source_pillars_for_all_styles() {
        for style in [
            InterpStyle::Linear,
            InterpStyle::LogLinear,
            InterpStyle::MonotoneConvex,
            InterpStyle::CubicHermite,
            InterpStyle::PiecewiseQuadraticForward,
        ] {
            let curve = shaped(style)
                .condition(sample_base_date() + time::Duration::days(73))
                .expect("condition")
                .apply_bump(BumpSpec::parallel_bp(10.0))
                .expect("bump");
            let json = serde_json::to_value(&curve).expect("serialize");
            let restored: DiscountCurve = serde_json::from_value(json.clone()).expect("restore");
            let renamed = curve
                .to_builder_with_id("RESTORED")
                .build()
                .expect("rename");
            for time in [0.0, 0.1, 0.5, 1.5, 3.0, 8.0] {
                close(restored.df(time).unwrap(), curve.df(time).unwrap());
                close(renamed.df(time).unwrap(), curve.df(time).unwrap());
            }
            for field in ["knot_points", "source_points"] {
                for points in [
                    serde_json::json!([[0.0, 0.9], [1.0, 0.95]]),
                    serde_json::json!([[0.0, 1.0], [1.0, 0.0]]),
                    serde_json::json!([[0.0, 1.0], [1.0, 0.95], [1.0, 0.94]]),
                    serde_json::json!([[0.0, 1.0], [1e-12, 0.99], [1.0, 0.95]]),
                ] {
                    let mut invalid = json.clone();
                    if field == "knot_points" {
                        invalid[field] = points;
                    } else {
                        invalid["transform"][field] = points;
                    }
                    assert!(
                        serde_json::from_value::<DiscountCurve>(invalid).is_err(),
                        "{style:?}: {field}"
                    );
                }
            }
            let mut no_calendar = json;
            no_calendar["day_count"] = serde_json::to_value(DayCount::Bus252).expect("day count");
            assert!(serde_json::from_value::<DiscountCurve>(no_calendar).is_err());
        }
    }

    #[test]
    fn roll_rejects_overflow_and_handles_pqf_conditioning() {
        let extreme = DiscountCurve::builder("OVERFLOW")
            .base_date(sample_base_date())
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 1e-310), (2.0, 1.0)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("finite source");
        assert!(
            extreme
                .condition(sample_base_date() + time::Duration::days(365))
                .is_err()
        );
        let points = [
            (0.0, 1.0),
            (1.0, 0.9900498337491681),
            (2.0, 0.9890602787753687),
        ];
        let pqf = DiscountCurve::builder("PQF")
            .base_date(sample_base_date())
            .day_count(DayCount::Act365F)
            .knots(points)
            .interp(InterpStyle::PiecewiseQuadraticForward)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("source");
        let rolled = pqf
            .condition(sample_base_date() + time::Duration::days(693))
            .expect("pqf condition");
        let restored: DiscountCurve =
            serde_json::from_str(&serde_json::to_string(&rolled).expect("serialize"))
                .expect("restore");
        // Natural cubic log factors conditioned at 693 ACT/365F days.
        for (t, expected) in [
            (0.0, 1.0),
            (0.03, 1.0000359748595493),
            (0.08, 1.000097682990226),
        ] {
            close(rolled.df(t).unwrap(), expected);
            close(restored.df(t).unwrap(), expected);
        }
    }
}

#[test]
fn tiny_annual_zero_rate_avoids_subtractive_cancellation() {
    use finstack_quant_core::math::Compounding;
    let df = 0.99999999;
    let curve = DiscountCurve::builder("TINY")
        .base_date(sample_base_date())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, df)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .unwrap();
    // Decimal reciprocal of the exact binary64 input. The 1e-23 rate tolerance
    // allows rounding in the log and exponential near a zero yield.
    let expected = 1.0000000150247594e-08;
    assert!(
        (curve
            .zero_rate(1.0, Compounding::Periodic(std::num::NonZeroU32::MIN))
            .unwrap()
            - expected)
            .abs()
            < 1e-23
    );
    // Quarter-year factors round to binary64 before quote conversion.
    assert_eq!(curve.df(0.25).unwrap(), 0.9999999975);
    for (convention, reference) in [
        (
            Compounding::Periodic(std::num::NonZeroU32::MIN),
            1.000000000172529e-08,
        ),
        (Compounding::Continuous, 9.99999995172529e-09),
        (Compounding::Simple, 9.99999996422529e-09),
        (
            Compounding::Periodic(4.try_into().unwrap()),
            9.99999996422529e-09,
        ),
    ] {
        assert!(curve.zero_rate(0., convention).is_err());
        assert!(curve.zero_rate(2., convention).is_err());
        assert!((curve.zero_rate(0.25, convention).unwrap() - reference).abs() < 1e-23);
    }
}

// Moved from production_audit.rs: negative-rate stress and serde round trip.
mod negative_rate_stress {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::bumps::{BumpSpec, Bumpable};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;

    #[test]
    fn negative_rate_stress_keeps_mathematical_validation_and_roundtrips() {
        let base = date!(2025 - 01 - 02);
        let curve = DiscountCurve::builder("STRICT")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots([
                (0.0, 1.0),
                (1.0, 0.9900498337491681),
                (2.0, 0.9801986733067553),
            ])
            .build()
            .expect("positive-rate construction");
        let shocked = curve
            .apply_bump(BumpSpec::parallel_bp(-200.0))
            .expect("negative-rate stress");
        assert!((shocked.df(2.0).unwrap() - 1.0202013400267558).abs() < 1e-12);
        let roundtrip: DiscountCurve =
            serde_json::from_str(&serde_json::to_string(&shocked).expect("serialize"))
                .expect("stress roundtrip");
        assert_eq!(roundtrip.df(2.0).unwrap(), shocked.df(2.0).unwrap());
        assert!(curve.apply_bump(BumpSpec::parallel_bp(f64::NAN)).is_err());
        assert!(curve.apply_bump(BumpSpec::parallel_bp(-1e308)).is_err());
        assert!((curve.df(2.0).unwrap() - 0.9801986733067553).abs() < 1e-12);
        assert!(
            DiscountCurve::builder("NEGATIVE")
                .base_date(base)
                .day_count(DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Extend)
                .knots([(0.0, 1.0), (1.0, 1.01)])
                .build()
                .is_ok()
        );
    }
}

#[test]
fn conditioned_zero_rate_on_date_uses_source_clock_horizon() {
    use finstack_quant_core::math::Compounding;
    use time::macros::date;

    let curve = DiscountCurve::builder("30U-360-ROLL")
        .base_date(date!(2025 - 01 - 15))
        .day_count(DayCount::Thirty360)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (1.0, 0.9607894391523232)])
        .build()
        .expect("curve")
        .condition(date!(2025 - 02 - 28))
        .expect("condition");
    // Source coordinates are 43/360 and 76/360. The re-anchored
    // February month-end to March month-end fraction would be 30/360.
    let rate = curve
        .zero_rate_on_date(date!(2025 - 03 - 31), Compounding::Continuous)
        .expect("dated zero rate");
    assert!((rate - 0.04).abs() < 1e-13);
    assert!(
        curve
            .zero_rate_on_date(date!(2025 - 02 - 28), Compounding::Continuous)
            .is_err()
    );
}

#[test]
fn discount_uses_endpoint_logs_when_ratios_lose_range_or_precision() {
    // CORE-MARKET-01, 200-digit Decimal on the exact binary64 endpoints.
    // Permit up to two final-place roundings on these log differences.
    for (first, second, expected, tolerance) in [
        (f64::from_bits(1), 1e300, -1435.215599819595, 5e-13),
        (1e300, f64::from_bits(1), 1435.215599819595, 5e-13),
        (0.1, 0.10000000000000002, -1.3877787807814454e-16, 5e-32),
    ] {
        let curve = DiscountCurve::builder("ENDPOINTS")
            .base_date(sample_base_date())
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, first), (2.0, second)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Error)
            .build()
            .expect("source");
        let rate = curve.forward(1.0, 2.0).expect("finite log rate");
        assert!((rate - expected).abs() < tolerance, "{rate}");
        assert!(curve.df_between_times(-0.5, -0.5).is_err());
        assert!(curve.forward(1.0, 2.1).is_err());
    }
}

#[test]
fn discount_forward_uses_left_derivative_and_exact_bucket_width() {
    let curve = DiscountCurve::builder("LEFT")
        .base_date(sample_base_date())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.90), (3.0, 0.80)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .expect("source");
    // Left limit 1/18 rather than the right limit 1/9 at the kink.
    let rate = curve.instantaneous_forward(2.0).expect("interior kink");
    assert!((rate - 0.05555555555555555).abs() < 2e-16);
    assert_eq!(curve.instantaneous_forward(4.0).expect("flat tail"), 0.0);

    // A 100% triangular rate at one picoyear gives half the shift at
    // half a picoyear, log DF -2.5e-13 and local forward one. The left
    // derivative doubles at the peak and changes sign on the falling side.
    let flat = DiscountCurve::flat("NARROW", sample_base_date(), 0.0, DayCount::Act365F).unwrap();
    let narrow = flat
        .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
            Some(0.0),
            1e-12,
            Some(2e-12),
            10000.0,
        ))
        .unwrap();
    assert!((narrow.df(5e-13).unwrap() - 0.99999999999975).abs() < 2e-16);
    for (time, expected) in [(5e-13, 1.0), (1e-12, 2.0), (1.5e-12, -1.0)] {
        let forward = narrow.instantaneous_forward(time).unwrap();
        assert!((forward - expected).abs() < 1e-15, "{time}: {forward}");
    }
}

#[test]
fn discount_shock_anchor_survives_repeated_conditioning_and_restore() {
    // CORE-MARKET-03. A 1 bp first bucket at year one, ending at year two.
    // At source time 1.5 with a half-year anchor, the net log increments
    // are -0.000025 (shock first) and -0.0001 (roll first).
    let base = sample_base_date();
    let middle = base + time::Duration::days(90);
    let anchor = base + time::Duration::days(180);
    let payment = base + time::Duration::days(540);
    let curve = DiscountCurve::flat("ROLL", base, 0.0, DayCount::Act360).unwrap();
    let shock = BumpSpec::triangular_key_rate_bucket_bp(None, 1.0, Some(2.0), 1.0);
    let before = curve
        .apply_bump(shock)
        .unwrap()
        .condition(middle)
        .unwrap()
        .condition(anchor)
        .unwrap();
    let after = curve
        .condition(middle)
        .unwrap()
        .condition(anchor)
        .unwrap()
        .apply_bump(shock)
        .unwrap();
    for (view, expected) in [(before, 0.9999750003124974), (after, 0.9999000049998333)] {
        let state = serde_json::to_string(&view).unwrap();
        let restored: DiscountCurve = serde_json::from_str(&state).unwrap();
        assert!((restored.df_on_date(payment).unwrap() - expected).abs() < 5e-16);
    }
}
