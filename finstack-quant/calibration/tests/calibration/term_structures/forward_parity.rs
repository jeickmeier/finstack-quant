//! Continuous zero and interval forward rates equal the quoted flat rate,
//! including during extrapolation. Absolute tolerances cover log/exp roundoff.

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence::WithSource;
use time::Month;

fn create_discount_curve_for_parity(base_date: Date, rate: f64, curve_id: &str) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        curve_id,
        base_date,
        &[(0.5, rate), (1.0, rate), (2.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("flat continuously compounded curve")
}

#[test]
fn continuous_discount_controls() {
    // Independently tabulated exp(-r * 3), three-year horizon beyond the last input pillar.
    let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
    for (rate, expected) in [
        (-0.02, 1.0618365465453596),
        (0., 1.),
        (0.05, 0.8607079764250578),
    ] {
        let curve = create_discount_curve_for_parity(base_date, rate, "FLAT");
        assert!((curve.df(3.0).expect("DF") - expected).abs() < 1e-13);
        assert!((curve.forward(0.25, 3.0).expect("forward") - rate).abs() < 1e-13);
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 100,
        ..ProptestConfig::with_failure_persistence(WithSource("proptest-regressions"))
    })]

    #[test]
    fn prop_discount_factor_monotonicity(
        rate in 0.01..0.10,
        t1 in 0.5..2.0,
        t2 in 2.5..5.0,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();

        let curve = create_discount_curve_for_parity(base_date, rate, "TEST-DISC");

        let df_t1 = curve.df(t1).expect("valid");
        let df_t2 = curve.df(t2).expect("valid");

        // Property: DF(t2) < DF(t1) for t2 > t1 (strictly decreasing)
        prop_assert!(
            df_t2 < df_t1,
            "DF({}) = {:.6} should be < DF({}) = {:.6}",
            t2, df_t2, t1, df_t1
        );

        // Property: Both DFs should be positive
        prop_assert!(df_t1 > 0.0 && df_t2 > 0.0,
            "DFs must be positive: DF({}) = {:.6}, DF({}) = {:.6}",
            t1, df_t1, t2, df_t2
        );
    }

    #[test]
    fn prop_zero_rate_from_discount_factor(
        rate in 0.01..0.10,
        time in 0.5..10.0,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();

        let curve = create_discount_curve_for_parity(base_date, rate, "ZERO-CURVE");

        let zero = curve.zero_rate(time, finstack_quant_core::math::Compounding::Continuous).expect("valid");
        prop_assert!((zero-rate).abs()<1e-12);
    }

    /// Interest rate forward parity: continuous compounding relationship.
    ///
    /// The forward rate for period [t1, t2] with continuous compounding:
    ///     f = (z2 × t2 - z1 × t1) / (t2 - t1)
    ///
    /// where z1, z2 are zero rates at t1, t2 respectively.
    #[test]
    fn prop_interest_rate_forward_parity(
        rate in 0.01..0.10,
        t1 in 0.25..2.0,
        t2 in 2.5..5.0,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let curve = create_discount_curve_for_parity(base_date, rate, "FWD-PARITY");

        let fwd = curve.forward(t1,t2).expect("interval forward");
        prop_assert!((fwd-rate).abs()<1e-12);
    }

    #[test]
    fn prop_forward_parity_near_zero_and_negative_rates(
        rate in -0.02..0.02,
        t1 in 0.25..2.0,
        t2 in 2.5..5.0,
    ) {
        let base_date = Date::from_calendar_date(2025, Month::January, 15).unwrap();
        let curve = create_discount_curve_for_parity(base_date, rate, "FWD-PARITY-ZERO");

        let zero = curve.zero_rate(t2, finstack_quant_core::math::Compounding::Continuous).expect("zero rate");
        prop_assert!((zero-rate).abs()<1e-12);
        prop_assert!((curve.forward(t1,t2).expect("forward")-rate).abs()<1e-12);
    }
}
