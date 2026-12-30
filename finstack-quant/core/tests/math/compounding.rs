//! Compounding conventions, rate conversions and spread discount factors.

use finstack_quant_core::math::{Compounding, z_spread_discount_factor};
use std::num::NonZeroU32;

#[test]
fn test_compounding_constants() {
    assert_eq!(
        Compounding::SEMI_ANNUAL,
        Compounding::Periodic(NonZeroU32::new(2).expect("2 is non-zero"))
    );
    assert_eq!(
        Compounding::QUARTERLY,
        Compounding::Periodic(NonZeroU32::new(4).expect("4 is non-zero"))
    );
    assert_eq!(
        Compounding::MONTHLY,
        Compounding::Periodic(NonZeroU32::new(12).expect("12 is non-zero"))
    );
}

#[test]
fn test_periods_per_year() {
    assert_eq!(Compounding::Continuous.periods_per_year(), None);
    assert_eq!(
        Compounding::Periodic(std::num::NonZeroU32::MIN).periods_per_year(),
        Some(1)
    );
    assert_eq!(Compounding::SEMI_ANNUAL.periods_per_year(), Some(2));
    assert_eq!(Compounding::QUARTERLY.periods_per_year(), Some(4));
    assert_eq!(Compounding::MONTHLY.periods_per_year(), Some(12));
    assert_eq!(Compounding::Simple.periods_per_year(), None);
}

#[test]
fn test_display() {
    assert_eq!(format!("{}", Compounding::Continuous), "continuous");
    assert_eq!(
        format!("{}", Compounding::Periodic(std::num::NonZeroU32::MIN)),
        "periodic(1)"
    );
    assert_eq!(format!("{}", Compounding::SEMI_ANNUAL), "semi_annual");
    assert_eq!(format!("{}", Compounding::QUARTERLY), "quarterly");
    assert_eq!(format!("{}", Compounding::MONTHLY), "monthly");
    assert_eq!(format!("{}", Compounding::Simple), "simple");
}

#[test]
fn annual_uses_only_the_periodic_one_representation() {
    let annual = Compounding::Periodic(NonZeroU32::MIN);
    assert_eq!(
        "periodic(1)"
            .parse::<Compounding>()
            .expect("canonical label"),
        annual
    );
    assert!("annual".parse::<Compounding>().is_err());
    assert!(serde_json::from_str::<Compounding>(r#""annual""#).is_err());
    assert_eq!(
        serde_json::to_string(&annual).expect("serialize"),
        r#"{"periodic":1}"#
    );
    // Decimal (65 digits), times 0.25, 1 and 10 years. The tolerance
    // accommodates binary64 compounding and log/exp roundoff.
    for (rate, log_rate, factors) in [
        (
            -0.5,
            -std::f64::consts::LN_2,
            [1.189207115002721, 2.0, 1024.0],
        ),
        (
            -1e-12,
            -1.0000000000005e-12,
            [1.00000000000025, 1.000000000001, 1.00000000001],
        ),
        (0.0, 0.0, [1.0, 1.0, 1.0]),
        (
            1e-12,
            9.999999999995e-13,
            [0.99999999999975, 0.999999999999, 0.99999999999],
        ),
        (
            0.05,
            0.04879016416943201,
            [0.9878765474230741, 0.9523809523809523, 0.6139132535407593],
        ),
        (
            1.5,
            0.9162907318741551,
            [0.7952707287670506, 0.4, 0.0001048576],
        ),
    ] {
        for (time, expected) in [0.25, 1.0, 10.0].into_iter().zip(factors) {
            let df = annual.df_from_rate(rate, time).expect("valid df");
            assert!((df - expected).abs() <= 1e-13 * df.max(1.0));
            assert!((annual.rate_from_df(df, time).expect("valid rate") - rate).abs() < 1e-12);
        }
        let continuous = annual
            .convert_rate(rate, 0.0, &Compounding::Continuous)
            .expect("valid conversion");
        assert!((continuous - log_rate).abs() < 1e-14);
        assert!(
            (Compounding::Continuous
                .convert_rate(continuous, 0.0, &annual)
                .expect("valid back conversion")
                - rate)
                .abs()
                < 1e-12
        );
    }
}

#[test]
fn test_serde_roundtrip() {
    let variants = [
        Compounding::Continuous,
        Compounding::Periodic(std::num::NonZeroU32::MIN),
        Compounding::SEMI_ANNUAL,
        Compounding::Simple,
    ];

    for variant in variants {
        let json = serde_json::to_string(&variant).expect("serialize");
        let deserialized: Compounding = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(variant, deserialized);
    }
}

// ── Rate conversion tests ───────────────────────────────────────────

/// All compounding conventions used in round-trip tests.
fn all_conventions() -> Vec<Compounding> {
    vec![
        Compounding::Continuous,
        Compounding::Periodic(std::num::NonZeroU32::MIN),
        Compounding::SEMI_ANNUAL,
        Compounding::QUARTERLY,
        Compounding::MONTHLY,
        Compounding::Simple,
    ]
}

const TOL: f64 = 1e-12;

#[test]
fn test_df_rate_roundtrip_all_conventions() {
    let rate = 0.05;
    let t = 2.0;
    for conv in all_conventions() {
        let df = conv.df_from_rate(rate, t).expect("valid df");
        let recovered = conv.rate_from_df(df, t).expect("valid rate");
        assert!(
            (recovered - rate).abs() < TOL,
            "{conv}: rate round-trip failed: {recovered} vs {rate}",
        );
    }
}

#[test]
fn test_rate_df_roundtrip_all_conventions() {
    let df = 0.92;
    let t = 1.5;
    for conv in all_conventions() {
        let rate = conv.rate_from_df(df, t).expect("valid rate");
        let recovered = conv.df_from_rate(rate, t).expect("valid df");
        assert!(
            (recovered - df).abs() < TOL,
            "{conv}: DF round-trip failed: {recovered} vs {df}",
        );
    }
}

#[test]
fn test_convert_rate_roundtrip_cross_convention() {
    let rate = 0.06;
    let t = 3.0;
    let conventions = all_conventions();
    for from in &conventions {
        for to in &conventions {
            let converted = from.convert_rate(rate, t, to).expect("valid convert");
            let back = to.convert_rate(converted, t, from).expect("valid back");
            assert!(
                (back - rate).abs() < TOL,
                "{from}->{to}->{from}: convert round-trip failed: {back} vs {rate}",
            );
        }
    }
}

#[test]
fn test_convert_rate_same_convention_is_identity() {
    let rate = 0.04;
    let t = 5.0;
    for conv in all_conventions() {
        let converted = conv.convert_rate(rate, t, &conv).expect("valid convert");
        assert!(
            (converted - rate).abs() < TOL,
            "{conv}: self-conversion should be identity, got {converted}",
        );
    }
}

#[test]
fn test_known_value_continuous_5pct_1y() {
    let df = Compounding::Continuous
        .df_from_rate(0.05, 1.0)
        .expect("valid df");
    let expected = 0.951229424500714; // ≈ 0.951229424500714
    assert!(
        (df - expected).abs() < TOL,
        "Continuous 5% 1Y: DF = {df}, expected {expected}",
    );
}

#[test]
fn test_known_value_annual_5pct_1y() {
    let df = Compounding::Periodic(std::num::NonZeroU32::MIN)
        .df_from_rate(0.05, 1.0)
        .expect("valid df");
    let expected = 0.9523809523809523; // ≈ 0.952380952380952
    assert!(
        (df - expected).abs() < TOL,
        "Annual 5% 1Y: DF = {df}, expected {expected}",
    );
}

#[test]
fn test_known_value_simple_5pct_half_year() {
    let df = Compounding::Simple
        .df_from_rate(0.05, 0.5)
        .expect("valid df");
    let expected = 0.975609756097561; // = 1 / 1.025
    assert!(
        (df - expected).abs() < TOL,
        "Simple 5% 0.5Y: DF = {df}, expected {expected}",
    );
}

#[test]
fn test_known_value_semiannual_5pct_1y() {
    let df = Compounding::SEMI_ANNUAL
        .df_from_rate(0.05, 1.0)
        .expect("valid df");
    let expected = 0.9518143961927424; // (1.025)^-2
    assert!(
        (df - expected).abs() < TOL,
        "Semi-annual 5% 1Y: DF = {df}, expected {expected}",
    );
}

#[test]
fn test_edge_case_t_zero() {
    for conv in all_conventions() {
        let df = conv.df_from_rate(0.10, 0.0).expect("valid at t=0");
        assert_eq!(df, 1.0, "{conv}: df_from_rate(_, 0) should be 1.0");
        assert!(
            conv.rate_from_df(0.95, 0.0).is_err(),
            "{conv}: rate_from_df(_, 0) must reject t == 0.0"
        );
    }
}

#[test]
fn test_edge_case_zero_rate() {
    let t = 2.0;
    for conv in all_conventions() {
        let df = conv.df_from_rate(0.0, t).expect("valid df");
        assert!(
            (df - 1.0).abs() < TOL,
            "{conv}: zero rate should give DF = 1.0, got {df}",
        );
    }
}

#[test]
fn test_edge_case_high_rate() {
    let rate = 1.0; // 100%
    let t = 1.0;
    for conv in all_conventions() {
        let df = conv.df_from_rate(rate, t).expect("valid df");
        assert!(df > 0.0, "{conv}: DF must be positive for high rate");
        assert!(df < 1.0, "{conv}: DF must be < 1 for positive rate");
        let recovered = conv.rate_from_df(df, t).expect("valid rate");
        assert!(
            (recovered - rate).abs() < TOL,
            "{conv}: high-rate round-trip failed: {recovered} vs {rate}",
        );
    }
}

#[test]
fn test_convert_rate_t_zero_returns_limit() {
    // t → 0 limit of the conversion, not the old 0.0 sentinel.
    let rate = 0.05;
    let t = 0.0;

    // continuous → annual: e^r − 1
    let result = Compounding::Continuous
        .convert_rate(rate, t, &Compounding::Periodic(std::num::NonZeroU32::MIN))
        .expect("valid convert");
    assert!(
        (result - 0.05127109637602404).abs() < 1e-15,
        "continuous→annual at t=0 should be e^r - 1, got {result}"
    );

    // annual → continuous: ln(1 + r)
    let result = Compounding::Periodic(std::num::NonZeroU32::MIN)
        .convert_rate(rate, t, &Compounding::Continuous)
        .expect("valid convert");
    assert!(
        (result - 0.04879016416943201).abs() < 1e-15,
        "annual→continuous at t=0 should be ln(1+r), got {result}"
    );

    // continuous → semi-annual: 2(e^{r/2} − 1)
    let result = Compounding::Continuous
        .convert_rate(rate, t, &Compounding::SEMI_ANNUAL)
        .expect("valid convert");
    assert!(
        (result - 0.05063024104885768).abs() < 1e-15,
        "continuous→semi-annual at t=0 should be 2(e^(r/2)-1), got {result}"
    );

    // same convention: identity
    let result = Compounding::Continuous
        .convert_rate(rate, t, &Compounding::Continuous)
        .expect("valid convert");
    assert!((result - rate).abs() < 1e-15);

    let at_tiny_t = Compounding::Continuous
        .convert_rate(
            rate,
            1e-9,
            &Compounding::Periodic(std::num::NonZeroU32::MIN),
        )
        .expect("valid convert");
    let at_zero = Compounding::Continuous
        .convert_rate(rate, 0.0, &Compounding::Periodic(std::num::NonZeroU32::MIN))
        .expect("valid convert");
    assert!(
        (at_tiny_t - at_zero).abs() < 1e-7,
        "t=0 limit {at_zero} should match tiny-tenor conversion {at_tiny_t}"
    );
}

#[test]
fn test_simple_df_from_rate_rejects_non_positive_denominator() {
    assert!(Compounding::Simple.df_from_rate(-2.0, 0.5).is_err());
}

#[test]
fn test_simple_rate_from_df_rejects_non_positive_discount_factor() {
    assert!(Compounding::Simple.rate_from_df(0.0, 1.0).is_err());
    assert!(Compounding::Simple.rate_from_df(-0.5, 1.0).is_err());
}

#[test]
fn test_compounding_t_exactly_zero_contract() {
    for conv in all_conventions() {
        assert_eq!(
            conv.df_from_rate(0.10, 0.0).expect("valid at t=0"),
            1.0,
            "{conv}: df_from_rate(_, 0.0) must be 1.0"
        );
        assert!(
            conv.rate_from_df(0.95, 0.0).is_err(),
            "{conv}: rate_from_df(_, 0.0) must error"
        );
    }
}

#[test]
fn test_compounding_very_small_t_is_not_zero() {
    let t = 1.0e-10;
    for conv in all_conventions() {
        let df = conv.df_from_rate(0.10, t).expect("valid df");
        assert!(df.is_finite(), "{conv}: df must be finite for tiny t");
    }
}

#[test]
fn test_rate_ordering_simple_gt_annual_gt_continuous() {
    let df = 0.90;
    let t = 2.0;
    let r_cont = Compounding::Continuous
        .rate_from_df(df, t)
        .expect("valid rate");
    let r_ann = Compounding::Periodic(std::num::NonZeroU32::MIN)
        .rate_from_df(df, t)
        .expect("valid rate");
    let r_semi = Compounding::SEMI_ANNUAL
        .rate_from_df(df, t)
        .expect("valid rate");
    let r_simple = Compounding::Simple.rate_from_df(df, t).expect("valid rate");

    assert!(
        r_simple > r_ann,
        "r_simple ({r_simple}) should be > r_annual ({r_ann})",
    );
    assert!(
        r_ann > r_cont,
        "r_annual ({r_ann}) should be > r_continuous ({r_cont})",
    );
    assert!(
        r_ann > r_semi,
        "r_annual ({r_ann}) should be > r_semi ({r_semi})",
    );
    assert!(
        r_semi > r_cont,
        "r_semi ({r_semi}) should be > r_continuous ({r_cont})",
    );
}

#[test]
fn test_rate_from_df_errors_for_invalid_discount_factors() {
    let bad_dfs = [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
    let t = 1.0;
    for conv in all_conventions() {
        for &df in &bad_dfs {
            assert!(
                conv.rate_from_df(df, t).is_err(),
                "{conv}: rate_from_df({df}, {t}) should error",
            );
        }
    }
}

#[test]
fn test_all_conventions_agree_on_df() {
    let r_cont = 0.05;
    let t = 2.5;
    let df_expected = Compounding::Continuous
        .df_from_rate(r_cont, t)
        .expect("valid df");

    for conv in all_conventions() {
        let r_conv = Compounding::Continuous
            .convert_rate(r_cont, t, &conv)
            .expect("valid convert");
        let df_conv = conv.df_from_rate(r_conv, t).expect("valid df");
        assert!(
            (df_conv - df_expected).abs() < TOL,
            "{conv}: DF mismatch after conversion: {df_conv} vs {df_expected}",
        );
    }
}

#[test]
fn compounding_fromstr_display_roundtrip() {
    use std::str::FromStr;

    let variants = [
        Compounding::Continuous,
        Compounding::Simple,
        Compounding::Periodic(std::num::NonZeroU32::MIN),
        Compounding::SEMI_ANNUAL,
        Compounding::QUARTERLY,
        Compounding::MONTHLY,
    ];
    for v in variants {
        let s = v.to_string();
        let parsed = Compounding::from_str(&s).expect("roundtrip parse should succeed");
        assert_eq!(v, parsed, "roundtrip failed for {s}");
    }
    for rejected in ["semiannual", "Semi-Annual", " semi_annual", "SEMI_ANNUAL"] {
        assert!(rejected.parse::<Compounding>().is_err());
    }
    assert!(Compounding::from_str("invalid").is_err());
}

#[test]
fn periodic_label_round_trips_for_every_frequency() {
    for n in [1_u32, 3, 6, 52, 365] {
        let periodic = Compounding::Periodic(std::num::NonZeroU32::new(n).expect("non-zero"));
        let label = periodic.to_string();
        assert_eq!(
            label.parse::<Compounding>().expect("round trip"),
            periodic,
            "{label}"
        );
    }
    assert_eq!(
        Compounding::Periodic(std::num::NonZeroU32::MIN).to_string(),
        "periodic(1)"
    );
    for rejected in [
        "periodic(0)",
        "periodic(01)",
        "periodic(+2)",
        "periodic( 2)",
        "periodic()",
        "periodic(-2)",
        "periodic(2",
        "periodic 2",
    ] {
        assert!(rejected.parse::<Compounding>().is_err(), "{rejected}");
    }
}

#[test]
fn z_spread_discount_factor_short_tenor_periodic_does_not_overflow() {
    let df = z_spread_discount_factor(0.998, 1e-6, 0.01, NonZeroU32::new(2).unwrap())
        .expect("short-tenor periodic z-spread should remain finite");
    assert!(df.is_finite() && df > 0.0);
    assert!((df - 0.998).abs() < 1e-12);

    let df_neg = z_spread_discount_factor(1.002, 1e-6, 0.01, NonZeroU32::new(2).unwrap())
        .expect("short-tenor DF > 1 periodic z-spread should remain finite");
    assert!(df_neg.is_finite() && df_neg > 0.0);

    let df_1y = z_spread_discount_factor(0.95, 1.0, 0.01, NonZeroU32::new(2).unwrap())
        .expect("1Y periodic z-spread");
    // Independent periodic discount factors, including the extreme short tenor.
    assert!((df_neg - 1.0000105966908777).abs() < 1e-14);
    let expected_1y = 0.9408077957120534;
    assert!((df_1y - expected_1y).abs() < 1e-15);
}

#[test]
fn z_spread_discount_factor_validates_time_and_t_zero_df() {
    assert!(z_spread_discount_factor(0.99, -0.1, 0.01, NonZeroU32::MIN).is_err());
    assert!(z_spread_discount_factor(0.95, 0.0, 0.01, NonZeroU32::MIN).is_err());
    assert!(z_spread_discount_factor(1.0 + 1e-14, 0.0, 0.01, NonZeroU32::MIN).is_err());
    let at_zero = z_spread_discount_factor(1.0, 0.0, 0.01, NonZeroU32::new(2).unwrap())
        .expect("unit DF at t == 0 is valid");
    assert_eq!(at_zero, 1.0);
}

#[test]
fn df_from_rate_and_convert_rate_validate_domain_at_t_zero_and_extreme_tenors() {
    assert!(Compounding::SEMI_ANNUAL.df_from_rate(-2.0, 0.0).is_err());
    assert!(Compounding::SEMI_ANNUAL.df_from_rate(-2.5, 0.0).is_err());
    assert!(
        Compounding::SEMI_ANNUAL
            .convert_rate(-2.5, 0.0, &Compounding::Continuous)
            .is_err()
    );

    for conv in all_conventions() {
        assert!(conv.df_from_rate(0.05, -0.25).is_err());
        assert!(conv.rate_from_df(0.95, -0.25).is_err());
        assert!(
            conv.convert_rate(0.05, -0.25, &Compounding::Continuous)
                .is_err()
        );
    }

    // Long-horizon high-rate DF underflow to 0.0 is rejected, while analytical rate conversion succeeds.
    let r_semi = 5.0;
    let t_long = 500.0;
    assert!(
        Compounding::SEMI_ANNUAL
            .df_from_rate(r_semi, t_long)
            .is_err()
    );
    let r_quart = Compounding::SEMI_ANNUAL
        .convert_rate(r_semi, t_long, &Compounding::QUARTERLY)
        .expect("analytical convert preserves extreme tenors");
    assert!(r_quart.is_finite());
    let round_trip = Compounding::QUARTERLY
        .convert_rate(r_quart, t_long, &Compounding::SEMI_ANNUAL)
        .expect("round-trip convert");
    assert!((round_trip - r_semi).abs() < 1e-12);
}

// Offline 800-digit Decimal evaluation with exact binary64 inputs. The
// cancellation case has the exact denominator 2^-54, even though the rounded
// product is -1. Allow a few rounding steps for logarithms and division.
#[test]
fn compounding_fused_boundary_and_neighboring_factors() {
    let t = 0.3333333333333333;
    let simple = Compounding::Simple;
    assert_eq!(simple.df_from_rate(-3.0, t).unwrap(), 18014398509481984.0);
    let c = simple
        .convert_rate(-3.0, t, &Compounding::Continuous)
        .unwrap();
    assert!((c - (-112.28984325071114)).abs() < 5e-14);
    assert!(matches!(
        simple.convert_rate(-3.0, 0.33333333333333337, &Compounding::Continuous),
        Err(finstack_quant_core::Error::Validation(_))
    ));
    for (df, expected) in [
        (0.9999999999999999, 1.1102230246251565e-16),
        (1.0000000000000002, -2.2204460492503128e-16),
    ] {
        for basis in [Compounding::Continuous, Compounding::SEMI_ANNUAL] {
            let rate = basis.rate_from_df(df, 1.0).unwrap();
            assert!((rate - expected).abs() < 1e-31);
        }
    }
}

#[test]
fn compounding_spread_resolution_and_exact_frequency() {
    // Independent Decimal values, including an m*t overflowing binary64.
    let semi = NonZeroU32::new(2).unwrap();
    let shifted = z_spread_discount_factor(1.0, 1e308, 1e-308, semi).unwrap();
    assert!((shifted - 0.36787944117144233).abs() < 3e-16);
    let shifted = z_spread_discount_factor(0.82, 25.0, 1e-10, NonZeroU32::MAX).unwrap();
    assert!((shifted - 0.81999999795).abs() < 3e-16);
    let tiny = Compounding::SEMI_ANNUAL
        .continuous_spread_shift(0.05, 1e-17)
        .unwrap();
    assert!((tiny - 9.753099120283327e-18).abs() < 5e-33);
    assert_eq!(
        z_spread_discount_factor(0.95, 1.0, 1e-17, semi).unwrap(),
        0.95
    );
    assert_eq!(z_spread_discount_factor(1.0, 0.0, -5.0, semi).unwrap(), 1.0);
    assert_eq!(
        "periodic(4294967295)".parse::<Compounding>().unwrap(),
        Compounding::Periodic(NonZeroU32::MAX)
    );
    for invalid in ["periodic(4294967296)", "periodic(2.5)", "periodic(2e0)"] {
        assert!(invalid.parse::<Compounding>().is_err());
    }
}

#[test]
fn compounding_identifies_range_failures_without_losing_exact_identities() {
    use finstack_quant_core::Error;
    let tiny = f64::from_bits(1);
    let semi = Compounding::SEMI_ANNUAL;
    assert_eq!(semi.convert_rate(tiny, 1e308, &semi).unwrap(), tiny);
    assert_eq!(semi.df_from_rate(tiny, 0.0).unwrap(), 1.0);
    for failure in [
        semi.df_from_rate(tiny, 1e308),
        Compounding::Continuous.df_from_rate(800.0, 1.0),
        Compounding::Continuous.continuous_spread_shift(f64::MAX, f64::MAX),
        semi.rate_from_df(1e150, 1.0),
        Compounding::Simple.rate_from_df(1e150, 1.0),
        semi.convert_rate(-1.99, 100.0, &Compounding::Simple),
    ] {
        assert!(matches!(failure, Err(Error::Computation(_))), "{failure:?}");
    }
}
