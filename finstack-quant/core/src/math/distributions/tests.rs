use super::*;

#[test]
fn test_chi_squared_quantile_roundtrip() {
    let df = 5.0;
    // 60-digit Decimal reference quantiles for chi-squared(df = 5).
    let refs = [
        (0.1_f64, 1.610_307_986_962_323_f64),
        (0.25_f64, 2.674_602_809_432_163_f64),
        (0.5_f64, 4.351_460_191_095_527_f64),
        (0.75_f64, 6.625_679_763_829_25_f64),
        (0.9_f64, 9.236_356_899_781_118_f64),
    ];

    for (p, expected) in refs {
        let x = chi_squared_quantile(p, df).expect("Valid p and df");
        assert!(
            (x - expected).abs() < 1e-11,
            "Quantile mismatch for p={p}, df={df}: got x={x}, expected={expected}"
        );
    }
}

#[test]
fn chi_squared_quantile_matches_exponential_closed_form_in_both_tails() {
    // Quantiles evaluated offline with 370-digit Decimal log complements
    // for the exact binary64 inputs, including the upper-tail complement.
    for (p, expected) in [
        (1e-300, 2e-300),
        (1e-100, 2e-100),
        (1e-12, 2.000000000001e-12),
        (1e-6, 2.0000010000006668e-6),
        (0.5, 1.3862943611198906),
        (0.99, 9.210340371976182),
        (0.999999999999, 55.26208647578672),
    ] {
        let actual = chi_squared_quantile(p, 2.0).expect("valid exponential quantile");
        assert!(
            (actual - expected).abs() < 1e-11 * expected,
            "p={p}, actual={actual}"
        );
    }
}

#[test]
fn chi_squared_quantile_resolves_four_degree_lower_tail_mass() {
    // The remaining quantiles use 65-digit lower gamma series inversion.
    // Check relative accuracy in the returned variate, down to 1e-240.
    for (p, expected) in [
        (1e-300, 2.8284271247461904e-150),
        (1e-100, 2.82842712474619e-50),
        (1e-12, 2.8284284580803877e-6),
        (1e-6, 0.002829761322958686),
    ] {
        let quantile = chi_squared_quantile(p, 4.0).expect("valid lower tail");
        assert!(
            (quantile - expected).abs() < 5e-11 * expected,
            "p={p}, quantile={quantile}"
        );
    }
}

#[test]
fn chi_squared_quantile_supports_fractional_degrees_and_checks_subnormal_results() {
    for (df, p, expected) in [
        (0.01, 0.5, 7.016667765235611e-61),
        (0.1, 0.5, 1.1147756881492495e-6),
        (0.1, 1e-12, 1.1689264114573353e-240),
        (2.00001, 1e-6, 2.0001433874619994e-6),
    ] {
        let quantile = chi_squared_quantile(p, df).expect("valid fractional df");
        assert!(
            (quantile - expected).abs() < 1e-10 * expected,
            "df={df}, p={p}, quantile={quantile}"
        );
    }
    assert_eq!(chi_squared_quantile(0.0, 0.01).expect("zero p"), 0.0);
    assert!(chi_squared_quantile(1e-12, 0.01).is_err());
    assert!(chi_squared_quantile(0.5, f64::from_bits(1)).is_err());
    let smallest = f64::from_bits(1);
    assert_eq!(
        chi_squared_quantile(smallest, 2.0).expect("subnormal quantile"),
        f64::from_bits(2)
    );
}

#[test]
fn chi_squared_quantile_verifies_relative_upper_tail_accuracy() {
    // 60-digit Decimal upper-tail reference quantiles for the exact IEEE-754
    // double `p = 1.0 - 1e-12` (whose complement is `9.999778782798785e-13`).
    let p = 1.0 - 1e-12;
    let refs = [
        (0.01_f64, 38.680_511_672_683_04_f64),
        (0.1_f64, 43.395_360_961_525_26_f64),
        (1.0_f64, 50.844_171_332_449_17_f64),
        (4.0_f64, 62.199_792_058_107_59_f64),
        (30.0_f64, 120.052_092_067_524_03_f64),
        (1_000.0_f64, 1_347.620_221_764_636_7_f64),
    ];
    for (df, expected) in refs {
        let x = chi_squared_quantile(p, df).expect("valid upper tail");
        assert!(
            (x - expected).abs() / expected < 1e-11,
            "df={df}: x={x}, expected={expected}"
        );
    }
}

#[test]
fn test_chi_squared_quantile_validation() {
    // Invalid p
    assert!(chi_squared_quantile(-0.1, 5.0).is_err());
    assert_eq!(
        chi_squared_quantile(1.0, 5.0).expect("upper endpoint"),
        f64::INFINITY
    );
    assert!(chi_squared_quantile(1.5, 5.0).is_err());

    // Invalid df
    assert!(chi_squared_quantile(0.5, 0.0).is_err());
    assert!(chi_squared_quantile(0.5, -1.0).is_err());
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(chi_squared_quantile(0.5, invalid).is_err());
        assert!(chi_squared_quantile(invalid, 5.0).is_err());
    }
    for unsupported in [1e8 + 1.0, 1e16, f64::MAX] {
        assert!(chi_squared_quantile(0.5, unsupported).is_err());
        assert_eq!(chi_squared_quantile(0.0, unsupported).expect("zero p"), 0.0);
    }
}

#[test]
fn chi_squared_quantile_checks_actual_cells_and_normalization_seams() -> crate::Result<()> {
    // CORE-NUMERICS-15 independent closed forms at the smallest positive
    // probability and nextDown(1). For df = 32 and 1e8, 55-digit Decimal
    // bisection/bracketing of the Poisson sums normalized at df / 2.
    // The tiny shape uses ln Γ(1+a) = -γa + O(a²), where O(a) after
    // division is below 2e-19 and q itself is below 1e-240.
    for (p, df, expected, tol) in [
        (f64::from_bits(1), 4.0, 6.286911138810515e-162, 2e-174),
        (0.9999999999999999, 2.0, 73.4736011393542, 2e-11),
        (0.9999999999999999, 4e-19, 9.29997495959718e-242, 2e-252),
        (0.5, 32.0, 31.3358590886345, 5e-12),
        (0.9999999999999999, 32.0, 147.05222164122774, 2e-11),
        (0.5, 1e8, 99999999.33333333, 1e-5),
    ] {
        let actual = chi_squared_quantile(p, df)?;
        assert!(
            (actual - expected).abs() <= tol,
            "df={df}, p={p}, q={actual}"
        );
    }
    // At 2^-537 the nearest df=1 cell misses the log-tail gate by
    // 0.120782. At 2^-538 the true quantile is below half a cell.
    for p in [2.2227587494850775e-162, 1.1113793747425387e-162] {
        assert!(matches!(
            chi_squared_quantile(p, 1.0),
            Err(crate::Error::Computation(_))
        ));
    }
    Ok(())
}
