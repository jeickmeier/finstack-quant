//! Property-based tests for curve monotonicity and no-arbitrage.
//!
//! Key Properties:
//! - Discount factors: DF(t2) ≤ DF(t1) for t2 > t1 (strictly decreasing)
//! - Forward rates: f(t1, t2) ≥ minimum floor (e.g., -50bp)
//! - Zero rates: z(t2) can be ≥ or ≤ z(t1) (depends on curve shape)

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use proptest::prelude::*;
use time::Month;

/// Generate ordered positive input factors without a test discounting model.
fn valid_discount_factors() -> impl Strategy<Value = Vec<(f64, f64)>> {
    prop::collection::btree_set(0.5_f64.to_bits()..0.999999_f64.to_bits(), 2..=6).prop_map(
        |points| {
            let times = [1.5, 3., 4.5, 6., 7.5, 9.];
            std::iter::once((0., 1.))
                .chain(
                    times
                        .into_iter()
                        .zip(points.into_iter().rev().map(f64::from_bits)),
                )
                .collect()
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(50))]

    #[test]
    fn prop_discount_factors_decrease(
        knots in valid_discount_factors(),
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();

        // Build curve - should succeed with valid monotonic data
        let curve = DiscountCurve::builder("PROP-TEST")
            .base_date(base_date)
            .knots(knots.clone())
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build();

        prop_assert!(curve.is_ok(), "Valid monotonic curve should build: {:?}", curve.err());

        let curve = curve.unwrap();

        // Property: DF(t2) < DF(t1) for all t2 > t1
        for i in 0..knots.len() - 1 {
            let (t1, _df1) = knots[i];
            let (t2, _df2) = knots[i + 1];

            let evaluated_df1 = curve.df(t1).expect("valid");
            let evaluated_df2 = curve.df(t2).expect("valid");

            prop_assert!(
                evaluated_df2 < evaluated_df1,
                "DF({}) = {:.6} should be < DF({}) = {:.6}",
                t2, evaluated_df2, t1, evaluated_df1
            );
        }
    }

    #[test]
    fn prop_invalid_curves_rejected(
        valid_knots in valid_discount_factors(),
        bad_index in 1usize..10,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();

        // Positive factors above par are valid under negative rates. Zero is invalid.
        let mut invalid_knots = valid_knots;
        let idx = 1 + (bad_index % (invalid_knots.len() - 1));
        invalid_knots[idx].1 = 0.0;

        // Build curve - should fail validation
        let result = DiscountCurve::builder("INVALID-PROP")
            .base_date(base_date)
            .knots(invalid_knots)
            .build();

        prop_assert!(
            result.is_err(),
            "A zero discount factor must be rejected"
        );
    }

    #[test]
    fn prop_zero_rates_positive_for_normal_curves(
        knots in valid_discount_factors(),
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();

        let curve = DiscountCurve::builder("ZERO-PROP")
            .base_date(base_date)
            .knots(knots.clone())
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

        // Property: For normal (decreasing DF) curves, zero rates are typically positive
        for (t, _df) in &knots {
            if *t > 0.0 {
                let zero = curve.zero_rate(*t, finstack_quant_core::math::Compounding::Continuous).expect("valid");

                prop_assert!(zero > 0.0 && zero < 0.50);
            }
        }
    }
}

// Edge Case Tests for Rate Environments

/// Negative one-year zero, factor tabulated as exp(0.005) to machine precision.
#[test]
fn test_negative_rate_curve_via_zero_rates() {
    let curve = DiscountCurve::from_zero_rates(
        "NEG",
        time::macros::date!(2025 - 01 - 15),
        &[(1., -0.005), (2., -0.004), (5., 0.001)],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("negative yields");
    let zero = curve
        .zero_rate(1., finstack_quant_core::math::Compounding::Continuous)
        .expect("1y");
    assert!((zero + 0.005).abs() < 1e-14);
    assert!((curve.df(1.).expect("DF") - 1.005012520859401).abs() < 1e-14);
}

/// Test near-zero rate flat curve.
#[test]
fn test_flat_near_zero_rate_curve() {
    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();

    // Near-zero flat curve (~0.01% rate)
    let knots = vec![
        (0.0, 1.0),
        (1.0, 0.9999),  // ~0.01% rate
        (5.0, 0.9995),  // ~0.01% rate
        (10.0, 0.9990), // ~0.01% rate
    ];

    let curve = DiscountCurve::builder("FLAT-ZERO")
        .base_date(base_date)
        .knots(knots)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build();

    assert!(curve.is_ok(), "Near-zero flat curve should build");

    let curve = curve.unwrap();

    // Verify zero rates are small but positive
    let z5 = curve
        .zero_rate(5.0, finstack_quant_core::math::Compounding::Continuous)
        .expect("valid");
    // Continuous spot yields tabulated as -ln(quoted DF) / tenor.
    assert!((z5 - 0.00010002500833645).abs() < 1e-14);
}

/// Test steep high rate (EM-style) curve.
#[test]
fn test_steep_high_rate_curve() {
    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();

    // EM-style high rate curve
    let knots = vec![
        (0.0, 1.0),
        (1.0, 0.90),  // 10% rate
        (5.0, 0.50),  // ~14% average
        (10.0, 0.25), // ~14% average
    ];

    let curve = DiscountCurve::builder("HIGH-RATE")
        .base_date(base_date)
        .knots(knots)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build();

    assert!(curve.is_ok(), "High rate curve should build");

    let curve = curve.unwrap();

    // Verify DFs are monotonically decreasing
    assert!(
        curve.df(1.0).expect("valid") < curve.df(0.0).expect("valid"),
        "DF should decrease"
    );
    assert!(
        curve.df(5.0).expect("valid") < curve.df(1.0).expect("valid"),
        "DF should decrease"
    );
    assert!(
        curve.df(10.0).expect("valid") < curve.df(5.0).expect("valid"),
        "DF should decrease"
    );

    // Verify zero rates are high
    let z10 = curve
        .zero_rate(10.0, finstack_quant_core::math::Compounding::Continuous)
        .expect("valid");
    assert!((z10 - 0.13862943611198905).abs() < 1e-14);
}

/// Test inverted curve shape (short rates > long rates).
#[test]
fn test_inverted_curve_shape() {
    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();

    // Inverted curve: steep short-end, flatter long-end
    // This models a curve where short rates are higher than long rates
    let knots = vec![
        (0.0, 1.0),
        (1.0, 0.92),  // 8% 1Y rate
        (2.0, 0.85),  // 7.5% 2Y rate
        (5.0, 0.70),  // 7% 5Y rate
        (10.0, 0.50), // 7% 10Y rate
    ];

    let curve = DiscountCurve::builder("INVERTED")
        .base_date(base_date)
        .knots(knots)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build();

    assert!(curve.is_ok(), "Inverted curve should build");

    let curve = curve.unwrap();

    // Verify zero rates are higher at short end
    let z1 = curve
        .zero_rate(1.0, finstack_quant_core::math::Compounding::Continuous)
        .expect("valid");
    let z10 = curve
        .zero_rate(10.0, finstack_quant_core::math::Compounding::Continuous)
        .expect("valid");
    assert!(z1 > z10);
    assert!((z1 - 0.08338160893905101).abs() < 1e-14);
    assert!((z10 - 0.06931471805599453).abs() < 1e-14);
}
