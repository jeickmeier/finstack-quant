#[test]
fn logarithmic_normal_cdf_preserves_underflowed_tails() {
    // High-precision log(erfc(-x/sqrt(2))/2) reference values.
    for (x, expected) in [
        (-10.0, -53.231_285_150_512_47),
        (-40.0, -804.608_442_013_753_8),
        (-100.0, -5_005.524_208_694_205),
    ] {
        assert!((super::log_norm_cdf(x).expect("valid variate") - expected).abs() < 2e-12);
    }
    // 100-digit integration of the normal density series, including both
    // sides of the median. Compare in each function's own units. Allow a
    // few ulps on the larger log magnitudes near the asymptotic seam.
    for (x, log_target, probability) in [
        (-9.999, -53.221_187_552_555_53, 7.697185013083595e-24),
        (-5.0, -15.064_998_393_988_725, 2.866515718791939e-7),
        (-1.0, -1.841_021_645_009_263_6, 0.158_655_253_931_457_05),
        (0.0, -std::f64::consts::LN_2, 0.5),
        (1.0, -0.172_753_779_023_449_88, 0.841_344_746_068_542_9),
        (5.0, -2.866516129637636e-7, 0.999_999_713_348_428_1),
    ] {
        assert!(
            (super::log_norm_cdf(x).unwrap() - log_target).abs()
                <= 2e-15 * log_target.abs().max(1.0)
        );
        assert!((super::norm_cdf(x).unwrap() - probability).abs() < 2e-15);
    }
    assert_eq!(
        super::log_norm_cdf(f64::NEG_INFINITY).expect("valid variate"),
        f64::NEG_INFINITY
    );
    assert_eq!(
        super::log_norm_cdf(f64::INFINITY).expect("valid variate"),
        0.0
    );
    assert!(super::log_norm_cdf(f64::NAN).is_err());
    // The ordinary probability underflows. The finite log target for
    // -40 above still resolves the tail used by first-passage models.
    assert_eq!(super::norm_cdf(-40.0).unwrap(), 0.0);
}

use super::*;

#[test]
fn student_t_cdf_rejects_nan() {
    // NaN is outside the Student-t variate domain.
    assert!(student_t_cdf(f64::NAN, 5.0).is_err());
    assert!(student_t_cdf(f64::NAN, 0.0).is_err());
}

#[test]
fn test_standard_normal_inv_cdf_domain_boundaries_and_out_of_domain() {
    assert!(standard_normal_inv_cdf(f64::NAN).is_err());
    assert!(standard_normal_inv_cdf(-0.1).is_err());
    assert!(standard_normal_inv_cdf(-1e-15).is_err());
    assert_eq!(
        standard_normal_inv_cdf(0.0).expect("valid probability"),
        f64::NEG_INFINITY
    );
    assert_eq!(
        standard_normal_inv_cdf(1.0).expect("valid probability"),
        f64::INFINITY
    );
    assert!(standard_normal_inv_cdf(1.000_000_000_000_000_2).is_err());
}

#[test]
fn test_student_t_inv_cdf_domain_boundaries_and_out_of_domain() {
    for df in [5.0, 1000.0] {
        assert!(student_t_inv_cdf(f64::NAN, df).is_err(), "df={df}");
        assert!(student_t_inv_cdf(-0.1, df).is_err(), "df={df}");
        assert!(
            student_t_inv_cdf(1.000_000_000_000_000_2, df).is_err(),
            "df={df}"
        );
        assert_eq!(
            student_t_inv_cdf(0.0, df).expect("valid boundary 0.0"),
            f64::NEG_INFINITY,
            "df={df}"
        );
        assert_eq!(
            student_t_inv_cdf(1.0, df).expect("valid boundary 1.0"),
            f64::INFINITY,
            "df={df}"
        );
    }
}

#[test]
fn invalid_student_t_df_is_consistent_across_build_profiles() {
    for df in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(student_t_cdf(1.0, df).is_err());
        assert!(student_t_inv_cdf(0.95, df).is_err());
    }
}

#[test]
fn student_t_large_df_uses_exact_tail_not_normal_cutoff() {
    // 60-digit exact Student-t(df = 101) reference values.
    let exact_cdf = 1.700_240_800_340_542e-3_f64;
    let exact_quantile = -3.172_892_665_740_569_4_f64;

    assert!(
        (student_t_cdf(-3.0, 101.0).expect("valid checked inputs") - exact_cdf).abs() < 1e-14,
        "df=101 CDF should use exact Student-t tail"
    );
    assert!(
        (student_t_inv_cdf(0.001, 101.0).expect("valid checked inputs") - exact_quantile).abs()
            < 1e-12,
        "df=101 inverse CDF should use exact Student-t tail"
    );
}

#[test]
fn test_erf() {
    // Test known values with reasonable tolerance for approximation
    assert!(
        (erf(0.0).expect("valid variate") - 0.0).abs() < 1e-6,
        "erf(0) should be 0, got {}",
        erf(0.0).expect("valid variate")
    );
    assert!(
        (erf(1.0).expect("valid variate") - 0.8427007929).abs() < 1e-4,
        "erf(1) should be ~0.8427, got {}",
        erf(1.0).expect("valid variate")
    );
    assert!(
        (erf(-1.0).expect("valid variate") - (-0.8427007929)).abs() < 1e-4,
        "erf(-1) should be ~-0.8427, got {}",
        erf(-1.0).expect("valid variate")
    );
    // Maclaurin series at 60 decimal digits.
    for (x, expected) in [(1.25, 0.9229001282564583), (-1.25, -0.9229001282564583)] {
        assert!((erf(x).expect("valid variate") - expected).abs() <= 1e-14);
    }
}

#[test]
fn test_norm_cdf() {
    // Test known values
    assert!((norm_cdf(0.0).expect("valid variate") - 0.5).abs() < 1e-6);
    assert!((norm_cdf(1.0).expect("valid variate") - 0.8413447460685429).abs() < 1e-6);
    assert!((norm_cdf(-1.0).expect("valid variate") - 0.15865525393145705).abs() < 1e-6);

    assert!((norm_cdf(-10.0).unwrap() - 7.619853024160526e-24).abs() < 1e-36);
    assert_eq!(norm_cdf(10.0).unwrap(), 1.0);
}

#[test]
fn test_norm_pdf() {
    // Test known values
    assert!((norm_pdf(0.0).expect("valid variate") - 0.3989422804014327).abs() < 1e-12);

    for x in [-1.0, 1.0] {
        assert!((norm_pdf(x).unwrap() - 0.241_970_724_519_143_37).abs() < 1e-14);
    }
    assert!((norm_pdf(5.0).unwrap() - 1.4867195147342979e-6).abs() < 1e-18);
}

#[test]
fn test_standard_normal_inv_cdf() {
    // Known values at the precision the Boost-derived erfc_inv delivers.
    assert!((standard_normal_inv_cdf(0.5).expect("valid probability") - 0.0).abs() < 1e-12);
    assert!(
        (standard_normal_inv_cdf(0.8413447460685429).expect("valid probability") - 1.0).abs()
            < 1e-9
    );
    assert!(
        (standard_normal_inv_cdf(0.15865525393145705).expect("valid probability") - (-1.0)).abs()
            < 1e-9
    );

    // Tail quantiles: reference values from scipy.special.ndtri
    // (double-precision evaluation of Φ⁻¹). The implementation delivers
    // ~1e-6 *relative* accuracy in the far tails; assert at 1e-7 relative
    // so a precision regression would be caught.
    let tail_cases: [(f64, f64); 4] = [
        (1e-12, -7.034483825301131),
        (1e-10, -6.361340902404056),
        (1e-8, -5.612001244174789),
        (1e-6, -4.753424308822899),
    ];
    for &(p, x_ref) in &tail_cases {
        let x = standard_normal_inv_cdf(p).expect("valid probability");
        let rel_err = ((x - x_ref) / x_ref).abs();
        assert!(
            rel_err < 1e-7,
            "tail quantile regression: p={p}, x={x}, ref={x_ref}, rel_err={rel_err:.3e}"
        );
    }
}

#[test]
fn test_extreme_tail_behavior() {
    // NormalDist inverse evaluated at each binary64 input independently.
    // The upper probabilities lose significant bits near 1.0, so their
    // quantiles differ measurably from negated lower-tail quantiles.
    for (p, expected) in [
        (1e-12, -7.034_483_825_301_132),
        (0.999_999_999_999, 7.034_486_910_047_835_6),
        (1e-10, -6.361_340_902_404_057),
        (0.999_999_999_9, 6.361_340_889_697_423),
        (1e-8, -5.612_001_244_174_788),
        (0.999_999_99, 5.612_001_243_305_506),
        (1e-6, -4.753_424_308_822_899),
        (0.999_999, 4.753_424_308_817_086),
    ] {
        let x = standard_normal_inv_cdf(p).unwrap();
        assert!((x - expected).abs() < 1e-13, "quantile at {p}");
        let probability = norm_cdf(x).unwrap();
        assert!((0.0..=1.0).contains(&probability));
        assert!((probability - p).abs() < 1e-4 * p);
    }
}

#[test]
fn test_numerical_stability_at_extreme_normal_arguments() {
    // Independent NormalDist quantile and erfc values. The 40 arguments
    // span the 5% threshold with factors -3, -1, 0, 1, 3 and the correlations
    // 1e-10, 1e-8, 1e-6, .001, .999, .999999, .99999999, .9999999999.
    let cutoff = standard_normal_inv_cdf(0.05).expect("valid probability");
    assert!((cutoff + 1.6448536269514729).abs() < 1e-14);
    let rows: Vec<(f64, f64)> = serde_json::from_str(include_str!(
        "../../../tests/math/fixtures/conditional_normal.json"
    ))
    .expect("normal references");
    assert_eq!(rows.len(), 40);
    for (x, expected) in rows {
        let actual = norm_cdf(x).expect("valid variate");
        assert!((0.0..=1.0).contains(&actual));
        assert!((actual - expected).abs() < 1e-14, "normal at {x}");
    }
}

#[test]
fn test_student_t_cdf() {
    // Test CDF at zero (should be 0.5 for symmetric distribution)
    assert!((student_t_cdf(0.0, 5.0).expect("valid checked inputs") - 0.5).abs() < 1e-6);
    assert!((student_t_cdf(0.0, 10.0).expect("valid checked inputs") - 0.5).abs() < 1e-6);

    // Independent 96-node Gauss–Legendre integration after the Student
    // angle substitution. Allow for binary64 incomplete-beta evaluation.
    for (x, expected) in [
        (-2.0, 0.050_969_739_414_928_94),
        (-1.5, 0.096_951_840_121_236_53),
        (1.5, 0.903_048_159_878_763_5),
    ] {
        assert!((student_t_cdf(x, 5.0).unwrap() - expected).abs() < 1e-12);
    }
}

#[test]
fn test_student_t_cdf_approaches_normal() {
    assert!((norm_cdf(-1.5).unwrap() - 0.066_807_201_268_858_09).abs() < 1e-14);
    for (df, expected) in [
        (200.0, 0.067_595_660_613_511_3),
        (1000.0, 0.066_965_019_411_033_78),
    ] {
        assert!((student_t_cdf(-1.5, df).unwrap() - expected).abs() < 1e-11);
    }
}

#[test]
fn test_student_t_inv_cdf() {
    // Test inverse of median should be zero
    assert!((student_t_inv_cdf(0.5, 5.0).expect("valid checked inputs") - 0.0).abs() < 1e-6);
    assert!((student_t_inv_cdf(0.5, 10.0).expect("valid checked inputs") - 0.0).abs() < 1e-6);

    // Test round-trip
    let p = 0.95;
    let df = 10.0;
    let x = student_t_inv_cdf(p, df).expect("valid checked inputs");
    assert!((x - 1.812_461_122_811_676).abs() < 1e-10);
    let p_back = student_t_cdf(x, df).expect("valid checked inputs");
    assert!(
        (p_back - p).abs() < 1e-6,
        "Round-trip failed: p={}, x={}, p_back={}",
        p,
        x,
        p_back
    );
}

#[test]
fn test_student_t_roundtrip() {
    let test_probs = [0.1, 0.25, 0.5, 0.75, 0.9, 0.95];
    // Fixed inverse controls via bisection on the angle-integral CDF.
    for (df, targets) in [
        (
            3.0,
            [
                -1.637_744_353_696_209_3,
                -0.764_892_328_404_345_3,
                0.0,
                0.764_892_328_404_344_8,
                1.637_744_353_696_209_3,
                2.353_363_434_801_819_3,
            ],
        ),
        (
            5.0,
            [
                -1.475_884_048_824_479_3,
                -0.726_686_843_800_422_5,
                0.0,
                0.726_686_843_800_422,
                1.475_884_048_824_479_3,
                2.015_048_373_333_017,
            ],
        ),
        (
            10.0,
            [
                -1.372_183_641_110_332,
                -0.699_812_061_312_430_9,
                0.0,
                0.699_812_061_312_430_5,
                1.372_183_641_110_332,
                1.812_461_122_811_667,
            ],
        ),
        (
            30.0,
            [
                -1.310_415_025_391_387,
                -0.682_755_693_321_289_8,
                0.0,
                0.682_755_693_321_289_6,
                1.310_415_025_391_387,
                1.697_260_886_593_939_6,
            ],
        ),
    ] {
        for (p, expected) in test_probs.into_iter().zip(targets) {
            let x = student_t_inv_cdf(p, df).expect("valid checked inputs");
            assert!((x - expected).abs() < 1e-10, "df={df}, p={p}");
            let p_back = student_t_cdf(x, df).unwrap();
            assert!((p_back - p).abs() < 1e-5);
        }
    }
}

#[test]
fn test_general_normal_helpers_match_standardized_formula() {
    let x = 1.75;
    let mean = 1.2;
    let std_dev = 0.4;
    // Independently tabulated with Python statistics.NormalDist(1.2, 0.4).
    let expected_cdf = 0.9154342776486643;
    let expected_pdf = 0.387530663645733;
    let actual_cdf = match norm_cdf_with_params(x, mean, std_dev) {
        Ok(value) => value,
        Err(err) => panic!("norm_cdf_with_params should succeed for positive std_dev: {err}"),
    };
    let actual_pdf = match norm_pdf_with_params(x, mean, std_dev) {
        Ok(value) => value,
        Err(err) => panic!("norm_pdf_with_params should succeed for positive std_dev: {err}"),
    };

    assert!((actual_cdf - expected_cdf).abs() < 1e-12);
    assert!((actual_pdf - expected_pdf).abs() < 1e-12);
}

#[test]
fn test_general_normal_helpers_reject_non_positive_std_dev() {
    assert!(norm_cdf_with_params(0.0, 0.0, 0.0).is_err());
    assert!(norm_pdf_with_params(0.0, 0.0, -1.0).is_err());
    assert!(norm_cdf_with_params(f64::NAN, 0.0, 1.0).is_err());
    assert!(norm_pdf_with_params(f64::NAN, 0.0, 1.0).is_err());
    assert!(norm_cdf_with_params(0.0, f64::NAN, 1.0).is_err());
    assert!(norm_pdf_with_params(0.0, f64::INFINITY, 1.0).is_err());
    assert_eq!(norm_cdf_with_params(f64::INFINITY, 0.0, 1.0).unwrap(), 1.0);
    assert_eq!(norm_pdf_with_params(f64::INFINITY, 0.0, 1.0).unwrap(), 0.0);
    // Overflow-safe standardization when `x - mean` would overflow f64
    assert!(
        (norm_cdf_with_params(f64::MAX, -f64::MAX, f64::MAX).unwrap() - 0.977_249_868_051_820_8)
            .abs()
            < 1e-12
    );
}

#[test]
fn norm_cdf_is_monotonic_and_smooth_across_former_statrs_knots() {
    use std::f64::consts::SQRT_2;

    // Former statrs erfc knot boundaries scaled by ±sqrt(2) where norm_cdf
    // previously jumped non-monotonically (including ±1/sqrt(2) -> x = ±1.0 and ±0.5*sqrt(2)).
    let knots = [
        -10.0,
        -8.485_281_374_238_571,
        -5.656_854_249_492_381,
        -2.828_427_124_746_190_3,
        -SQRT_2,
        -1.0,
        -std::f64::consts::FRAC_1_SQRT_2,
        -0.5,
        0.0,
        0.5,
        std::f64::consts::FRAC_1_SQRT_2,
        1.0,
        SQRT_2,
        2.828_427_124_746_190_3,
        5.656_854_249_492_381,
        8.485_281_374_238_571,
        10.0,
    ];
    for &k in &knots {
        let mut prev = norm_cdf(k.next_down().next_down()).unwrap();
        for x in [k.next_down(), k, k.next_up(), k.next_up().next_up()] {
            let cur = norm_cdf(x).unwrap();
            assert!(
                cur >= prev,
                "norm_cdf non-monotonic near {k}: {prev} > {cur} at {x}"
            );
            prev = cur;
        }
    }

    // Standard normal probabilities and densities from statistics.NormalDist
    // for all six CDF arguments in the seam regression. Allow libm roundoff.
    for (z, cdf, pdf) in [
        (0.7071017678890695, 0.7602483812894798, 0.31069766177459723),
        (0.5071017678890695, 0.6939582926819771, 0.35080855393477756),
        (0.7071067678915693, 0.7602499347758193, 0.31069656329777656),
        (0.5071067678915693, 0.6939600467234, 0.35080766445288597),
        (0.7071117678890704, 0.760251488255113, 0.3106954648181704),
        (0.5071117678890704, 0.6939618007586219, 0.3508067749653687),
    ] {
        assert!((norm_cdf(z).unwrap() - cdf).abs() < 1e-14);
        assert!((norm_pdf(z).unwrap() - pdf).abs() < 1e-14);
    }

    // Smoothness of log_norm_cdf across the -10.0 seam.
    let left = log_norm_cdf((-10.0_f64).next_down()).unwrap();
    let mid = log_norm_cdf(-10.0).unwrap();
    let right = log_norm_cdf((-10.0_f64).next_up()).unwrap();
    assert!((mid - left).abs() < 1e-13);
    assert!((right - mid).abs() < 1e-13);
}

#[test]
fn ln_gamma_matches_high_precision_references() {
    // 50-digit references for ln(Gamma(x)) across [1e-10, 1e300].
    let cases = [
        (1e-10_f64, 23.025_850_929_882_734_f64),
        (0.5_f64, 0.572_364_942_924_700_1_f64),
        (1.0_f64, 0.0_f64),
        (2.0_f64, 0.0_f64),
        (10.0_f64, 12.801_827_480_081_47_f64),
        (1e6_f64, 12_815_504.569_147_611_f64),
        (1e300_f64, 6.897_755_278_982_137e302_f64),
    ];
    for (x, expected) in cases {
        let got = ln_gamma(x).unwrap();
        let scale = expected.abs().max(1.0);
        assert!(
            (got - expected).abs() <= 1e-13 * scale,
            "ln_gamma({x}) = {got}, expected {expected}"
        );
    }
    assert!(ln_gamma(0.0).is_err());
    assert!(ln_gamma(-1.0).is_err());
    assert!(ln_gamma(f64::NAN).is_err());
    assert!(ln_gamma(f64::INFINITY).is_err());
    assert!(ln_gamma(f64::MAX).is_err());
}

#[test]
fn erf_inv_erfc_inv_and_norm_inv_hit_double_precision() {
    // Domain edges and out-of-domain rejection.
    assert_eq!(erf_inv(0.0).unwrap(), 0.0);
    assert_eq!(erf_inv(1.0).unwrap(), f64::INFINITY);
    assert_eq!(erf_inv(-1.0).unwrap(), f64::NEG_INFINITY);
    assert!(erf_inv(1.0_f64.next_up()).is_err());
    assert!(erf_inv((-1.0_f64).next_down()).is_err());
    assert!(erf_inv(f64::NAN).is_err());

    assert_eq!(erfc_inv(1.0).unwrap(), 0.0);
    assert_eq!(erfc_inv(0.0).unwrap(), f64::INFINITY);
    assert_eq!(erfc_inv(2.0).unwrap(), f64::NEG_INFINITY);
    assert!(erfc_inv(-1e-16).is_err());
    assert!(erfc_inv(2.0_f64.next_up()).is_err());
    assert!(erfc_inv(f64::NAN).is_err());

    // 60-digit Decimal reference values for standard_normal_inv_cdf across central,
    // near-median, and far-tail probabilities.
    let norm_refs = [
        (1e-300_f64, -37.047_096_299_361_2_f64),
        (1e-100_f64, -21.273_453_560_965_326_f64),
        (1e-12_f64, -7.034_483_825_301_132_f64),
        (1e-6_f64, -4.753_424_308_822_899_f64),
        (0.1_f64, -1.281_551_565_544_600_4_f64),
        (0.499_999_999_999, -2.506_572_823_701_860_3e-12_f64),
        (0.500_000_000_001, 2.506_572_823_701_860_3e-12_f64),
        (1.0_f64.next_down(), 8.209_536_151_601_387_f64),
    ];
    for (p, expected) in norm_refs {
        let got = standard_normal_inv_cdf(p).unwrap();
        let ulp_tol = 4.0 * f64::EPSILON * expected.abs();
        assert!(
            (got - expected).abs() <= ulp_tol,
            "standard_normal_inv_cdf({p}) = {got:.17e}, expected {expected:.17e}"
        );
    }

    // Round-trip accuracy across central and tail regions (< 2e-15).
    for p in [
        1e-6,
        0.01,
        0.1,
        0.25,
        0.499_999_999_999,
        0.5,
        0.500_000_000_001,
        0.75,
        0.9,
        0.999_999,
    ] {
        let x = standard_normal_inv_cdf(p).unwrap();
        let p_back = norm_cdf(x).unwrap();
        assert!(
            (p_back - p).abs() < 2e-15,
            "norm_cdf(inv({p})) = {p_back}, diff = {:e}",
            (p_back - p).abs()
        );
    }

    // Subnormal and extreme-tail finiteness for erfc_inv and standard_normal_inv_cdf.
    assert!(erfc_inv(f64::from_bits(1)).unwrap().is_finite());
    assert!(
        standard_normal_inv_cdf(f64::from_bits(1))
            .unwrap()
            .is_finite()
    );
    // Normal quantiles at 0.75 and 0.125 in error-function units.
    assert!((erf_inv(0.5).unwrap() - 0.476_936_276_204_469_9).abs() < 5e-16);
    assert!((erfc_inv(0.5).unwrap() - 0.476_936_276_204_469_9).abs() < 5e-16);
    assert!((erf_inv(-0.75).unwrap() - (-0.813_419_847_597_618_5)).abs() < 5e-16);
    assert!((erfc_inv(0.25).unwrap() - 0.813_419_847_597_618_5).abs() < 5e-16);
    assert!((erfc_inv(1.75).unwrap() - (-0.813_419_847_597_618_5)).abs() < 5e-16);
}

#[test]
fn beta_quantile_handles_endpoints_validation_and_diverse_shapes() {
    use crate::math::stats::OnlineStats;

    // Exact endpoints and invalid inputs.
    assert_eq!(beta_quantile(0.0, 2.0, 3.0).unwrap(), 0.0);
    assert_eq!(beta_quantile(1.0, 2.0, 3.0).unwrap(), 1.0);
    for (p, a, b) in [
        (-0.1, 2.0, 2.0),
        (1.1, 2.0, 2.0),
        (f64::NAN, 2.0, 2.0),
        (0.5, 0.0, 2.0),
        (0.5, -1.0, 2.0),
        (0.5, 2.0, 0.0),
        (0.5, f64::INFINITY, 2.0),
        (0.5, 2.0, f64::NAN),
    ] {
        assert!(
            beta_quantile(p, a, b).is_err(),
            "expected err for ({p}, {a}, {b})"
        );
    }

    // Closed-form arcsine law Beta(0.5, 0.5): Q(p) = sin²(π p / 2).
    for (p, expected) in [
        (1e-6, 2.46740110027031e-12),
        (0.05, 0.0061558297024311365),
        (0.25, 0.14644660940672624),
        (0.5, 0.5),
        (0.75, 0.8535533905932737),
        (0.95, 0.9938441702975689),
        (0.9999, 0.999999975325989),
    ] {
        let actual = beta_quantile(p, 0.5, 0.5).unwrap();
        assert!(
            (actual - expected).abs() < 1e-11,
            "Beta(0.5, 0.5) at p={p}: got {actual}, expected {expected}"
        );
    }
    // Near 1.0 where 1 - x ≈ 2.47e-12, f64 ULP quantization alone exceeds the
    // 1e-8 log-tail residual gate, so CORE-NUMERICS-12 requires failing closed.
    assert!(beta_quantile(0.999_999, 0.5, 0.5).is_err());

    // Decimal bisection of the finite binomial tail for the integer shapes
    // and of the integrated polynomial in fifth-root coordinates for 0.2.
    // Each reflected input was evaluated independently at binary64 precision.
    type BetaCase = (f64, f64, f64, f64, f64, f64);
    let references: Vec<BetaCase> =
        serde_json::from_str(include_str!("../../../tests/math/fixtures/beta_pairs.json")).unwrap();
    assert_eq!(references.len(), 21);
    for block in references.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
        let mut prev = 0.0;
        for &(a, b, p, expected, q, expected_mirror) in block {
            let x = beta_quantile(p, a, b).unwrap();
            let mirror = beta_quantile(q, b, a).unwrap();
            assert!(prev < x && x < 1.0);
            assert!((x - expected).abs() < 5e-10);
            assert!((mirror - expected_mirror).abs() < 5e-10);
            prev = x;
        }
    }
    assert!(beta_quantile(0.99, 5.0, 0.2).is_err());
    let small_tail = beta_quantile(1e-6, 0.2, 5.0).unwrap();
    assert!((small_tail - 1.4159249372753063e-31).abs() < 1e-38);

    // OnlineStats::get_ci_half_width must succeed at count = 20_000_000 (df = 19_999_999).
    let mut base = OnlineStats::new();
    for v in [1.0, 2.0, 3.0, 4.0, 5.0] {
        base.update(v).unwrap();
    }
    let mut total = OnlineStats::new();
    let mut chunk = base;
    let mut remaining = 4_000_000_usize; // 4_000_000 * 5 = 20_000_000
    while remaining > 0 {
        if remaining & 1 == 1 {
            total.merge(&chunk).unwrap();
        }
        remaining >>= 1;
        if remaining > 0 {
            let copy = chunk;
            chunk.merge(&copy).unwrap();
        }
    }
    assert_eq!(total.get_count(), 20_000_000);
    let half_width = total
        .get_ci_half_width(0.05)
        .expect("CI half-width should succeed at 20M observations")
        .expect("non-empty half-width");
    // Sample standard error for four million identical blocks of 1..=5
    // with the 97.5th percentile of Student t at 19,999,999 degrees of freedom.
    assert!((total.get_stderr().unwrap().unwrap() - 0.0003162277739225324).abs() < 1e-14);
    let expected_hw = 0.0006197950852597629;
    assert!((half_width - expected_hw).abs() / expected_hw < 1e-6);
}

/// References are roots of the 50-digit finite binomial tail
/// `P(Bin(a + b - 1, x) >= a) = I_x(a, b)` for integer shapes.
#[test]
fn log_beta_quantile_matches_high_precision_binomial_tails() {
    for (log_p, a, b, expected) in [
        (-std::f64::consts::LN_2, 1.0, 2.0, -1.227_947_177_299_515_7),
        (-std::f64::consts::LN_2, 26.0, 25.0, -0.673_475_784_508_103),
        (-3.0, 101.0, 102.0, -0.821_257_853_421_816_7),
        (-0.7, 101.0, 100.0, -0.688_769_601_818_719),
        (-40.0, 182.0, 183.0, -1.256_320_202_068_775_7),
        (-900.0, 101.0, 102.0, -10.268_624_720_263_017),
        (-1e6, 101.0, 102.0, -9_902.347_867_006_466),
        (
            -std::f64::consts::LN_2,
            2235.0,
            2236.0,
            -0.693_370_902_547_030_7,
        ),
        (-20.0, 50_000.0, 50_001.0, -0.711_922_373_747_444_4),
    ] {
        let actual = log_beta_quantile(log_p, a, b).unwrap();
        assert!(
            (actual / expected - 1.0).abs() < 1e-13,
            "log_p={log_p} a={a} b={b}: {actual} vs {expected}"
        );
    }
    for (log_p, a, b) in [
        (-0.5, 2.0, 2.0),
        (f64::NAN, 2.0, 2.0),
        (f64::NEG_INFINITY, 2.0, 2.0),
        (-1.0, 0.0, 2.0),
        (-1.0, 2.0, 0.5),
        (-1.0, f64::INFINITY, 2.0),
    ] {
        assert!(log_beta_quantile(log_p, a, b).is_err());
    }
}

#[test]
fn scaled_normal_density_uses_the_requested_output_range() -> crate::Result<()> {
    // CORE-NUMERICS-12. Offline 100-digit Decimal evaluations of the
    // normal density at z=2, scale=MAX and z=40, scale=2^-1000.
    let wide = norm_pdf_with_params(f64::MAX, -f64::MAX, f64::MAX)?;
    assert!((wide - 3.0033472046008e-310).abs() <= 1e-322);
    let narrow = norm_pdf_with_params(3.7330544740128755e-300, 0., 9.332636185032189e-302)?;
    assert!((narrow - 1.5679066684128503e-47).abs() <= 5e-60);
    assert_eq!(
        norm_pdf_with_params(0., 0., f64::from_bits(1))
            .unwrap_err()
            .kind(),
        crate::ErrorKind::Computation
    );
    assert_eq!(
        norm_pdf_with_params(f64::INFINITY, 0., 0.)
            .unwrap_err()
            .kind(),
        crate::ErrorKind::Validation
    );
    Ok(())
}
