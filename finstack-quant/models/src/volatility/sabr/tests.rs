//! SABR model, smile, parameter, and calibration support.
//!
//! Fixed quote panels use independent 80–100-digit Decimal evaluation of
//! MODELS-ANALYTIC-13 (see goldens/generators/academic/sabr_smile_reference.py).
//! Calibration tests use explicit per-quote budgets.
//! ATM-delta strikes use the independent NormalDist inverse CDF.
#![allow(clippy::expect_used, clippy::panic)]

use super::*;
use crate::volatility::VolatilityConvention;

#[test]
fn sabr_exact_cev_wings_and_limits() {
    use VolatilityConvention::{Lognormal as Black, Normal, ShiftedLognormal};
    let model = SabrParameters::new(0.03, 0.5, 0.65, -0.25, None).unwrap();
    let displaced = SabrParameters::new(0.03, 0.5, 0.65, -0.25, Some(0.02)).unwrap();
    let small_beta = SabrParameters::new(0.03, 0.00005, 0.65, -0.25, None).unwrap();
    let collision = SabrParameters::new(
        0.25,
        1.0,
        4503599627370496.0,
        0.0,
        Some(18014398509481984.0),
    )
    .unwrap();
    let tiny_alpha = SabrParameters::new(4e-17, 0.5, 0.0, 0.0, None).unwrap();
    let extreme_rho = SabrParameters::new(1.0, 0.0, 0.5, 0.9999999999999999, None).unwrap();
    let huge_z = SabrParameters::new(8.900295434028806e-308, 0.0, 128.0, 0.0, None).unwrap();
    let large_time_factor = SabrParameters::new(
        8.900295434028806e-308,
        1.0,
        6.668014432879854e240,
        0.0,
        None,
    )
    .unwrap();

    // The relative budget allows binary64 restoration and transcendental rounding
    // without favoring the more compact approximations used by the previous law.
    for (parameters, f, k, t, convention, expected) in [
        (&model, 0.015, 0.001, 4.0, Normal, 0.005034101000346911),
        (&model, 0.015, 0.115, 4.0, Normal, 0.022634988169036148),
        (&model, 0.015, 0.001, 4.0, Black, 1.0093553626405432),
        (&model, 0.015, 0.115, 4.0, Black, 0.46254409095254057),
        (
            &model,
            0.015,
            0.001,
            8.673617379884035e-19,
            Black,
            0.9191453535929405,
        ),
        (
            &displaced,
            -0.005,
            -0.019,
            4.0,
            ShiftedLognormal { shift: 0.02 },
            1.009355362640543,
        ),
        (
            &displaced,
            -0.005,
            0.095,
            4.0,
            ShiftedLognormal { shift: 0.02 },
            0.46254409095254057,
        ),
        (&small_beta, 0.015, 0.001, 4.0, Normal, 0.03548904266914726),
        (
            &collision,
            1.0,
            2.0,
            4.930380657631324e-32,
            ShiftedLognormal {
                shift: 18014398509481984.0,
            },
            0.30728551129968007,
        ),
        (&tiny_alpha, 1e-30, 1e-30, 1.0, Black, 0.04000066666666667),
        (&extreme_rho, 4.0, 0.0, 1.0, Normal, 0.05287655435356926),
        (
            &huge_z,
            1.0,
            0.0,
            6.103515625e-5,
            Normal,
            0.19460477853755148,
        ),
        (
            &large_time_factor,
            1.0,
            1.0,
            1.0,
            Black,
            3.29773868630806e173,
        ),
    ] {
        let actual = parameters.implied_vol(f, k, t, convention).unwrap();
        assert!(
            (actual - expected).abs() <= 5e-14 * expected,
            "{convention:?}: {actual} vs {expected}"
        );
    }
}

#[test]
fn sabr_exact_cev_refuses_unresolved_correction_and_range() {
    use finstack_quant_core::Error;
    let zero_bracket = SabrParameters::new(2.0, 1.0, 0.0, 0.0, None).unwrap();
    assert!(matches!(
        zero_bracket.implied_vol(0.02, 0.02, 6.0, VolatilityConvention::Normal),
        Err(Error::Internal(_))
    ));
    let underflow = SabrParameters::new(f64::from_bits(1), 0.5, 0.0, 0.0, None).unwrap();
    assert!(matches!(
        underflow.implied_vol(1e308, 1e308, 1.0, VolatilityConvention::Lognormal),
        Err(Error::Internal(_))
    ));
    let shifted = SabrParameters::new(0.25, 1.0, 0.0, 0.0, Some(f64::MAX)).unwrap();
    assert!(matches!(
        shifted.implied_vol(
            1.0,
            0.0,
            1.0,
            VolatilityConvention::ShiftedLognormal { shift: f64::MAX }
        ),
        Err(Error::Validation(_))
    ));
    assert_eq!(
        shifted
            .implied_vol(
                0.0,
                0.0,
                1.0,
                VolatilityConvention::ShiftedLognormal { shift: f64::MAX }
            )
            .unwrap(),
        0.25
    );
}

#[test]
fn sabr_exact_cev_prepared_gradients_on_wings_and_at_zero_nu() {
    let cases = [
        (
            SabrParameters::new(0.03, 0.5, 0.65, -0.25, None).unwrap(),
            0.015,
            0.001,
            4.0,
            VolatilityConvention::Normal,
            [
                0.06486638247026011,
                0.005619644814586579,
                -0.00026291344756147137,
            ],
        ),
        (
            SabrParameters::new(0.03, 0.5, 0.65, -0.25, None).unwrap(),
            0.015,
            0.001,
            4.0,
            VolatilityConvention::Lognormal,
            [15.48810553280252, 1.1155880226948816, -0.061528645140481696],
        ),
        (
            SabrParameters::new(0.05, 0.5, 0.4, -0.1, Some(0.02)).unwrap(),
            -0.005,
            -0.015,
            1.0,
            VolatilityConvention::ShiftedLognormal { shift: 0.02 },
            [10.136134926909586, 0.2927240303690854, -0.1525921666097889],
        ),
        (
            SabrParameters::new(0.02, 0.5, 0.0, -0.4, None).unwrap(),
            0.03,
            0.001,
            2.0,
            VolatilityConvention::Normal,
            [0.1010115682057765, 0.005718174056539578, 0.0],
        ),
    ];
    // Independent 100-digit Decimal differences using 1e-25 parameter increments.
    for (parameters, f, k, t, convention, expected) in cases {
        let prepared =
            super::expansion::PreparedSabrStrike::new(&parameters, f, k, t, convention).unwrap();
        let actual = prepared.gradient(&parameters).unwrap();
        for (actual, expected) in actual.into_iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-12, "{actual} vs {expected}");
        }
    }
}

#[test]
fn requested_quote_type_is_independent_of_sabr_beta() {
    let parameters = SabrParameters::new(0.01, 0.0, 0.2, -0.1, None).unwrap();
    let normal = parameters
        .implied_vol(0.03, 0.03, 1.0, VolatilityConvention::Normal)
        .unwrap();
    let black = parameters
        .implied_vol(0.03, 0.03, 1.0, VolatilityConvention::Lognormal)
        .unwrap();
    assert!((black - 0.335970987654321).abs() < 1e-14);
    assert!((normal - 0.010032833333333333).abs() < 1e-14);
    assert!(
        parameters
            .implied_vol(
                0.03,
                0.03,
                1.0,
                VolatilityConvention::ShiftedLognormal { shift: 0.0 }
            )
            .is_err()
    );

    let parameters = SabrParameters::new(0.01, 0.5, 0.2, -0.1, Some(-0.01)).unwrap();
    assert!(
        parameters
            .implied_vol(0.03, 0.03, 1.0, VolatilityConvention::Normal)
            .is_ok()
    );
    assert!(
        parameters
            .implied_vol(0.03, 0.03, 1.0, VolatilityConvention::Lognormal)
            .is_err()
    );
    assert!(
        parameters
            .implied_vol(
                0.03,
                0.03,
                1.0,
                VolatilityConvention::ShiftedLognormal { shift: -0.01 }
            )
            .is_ok()
    );
}

#[test]
fn exact_atm_black_preserves_small_positive_alpha() {
    let alpha = 1e-15;
    let parameters = SabrParameters::new(alpha, 1.0, 0.0, 0.0, None).unwrap();
    assert_eq!(
        parameters
            .implied_vol(0.03, 0.03, 1.0, VolatilityConvention::Lognormal)
            .unwrap(),
        alpha
    );
}

#[test]
fn sabr_calibration_fits_an_explicit_normal_smile_at_fractional_beta() {
    let beta = 0.5;
    let forward = 0.035;
    let expiry = 1.5;
    let strikes = [0.020, 0.028, 0.035, 0.042, 0.052];
    let quote_type = VolatilityConvention::Normal;
    // Independent 100-digit Decimal, alpha=.02, nu=.52, rho=-.24.
    let quotes = [
        0.005443975984334511,
        0.00446991091630066,
        0.003845834110232814,
        0.004134714916532077,
        0.005461585146354541,
    ];
    let fit = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls")
    .calibrate(&SabrCalibrationRequest {
        forward,
        strikes: strikes.to_vec(),
        market_vols: quotes.to_vec(),
        time_to_expiry: expiry,
        beta,
        convention: quote_type,
        shift: None,
        mode: SabrFitMode::Free,
        max_abs_quote_error: 1e-4,
        companion_quotes: vec![],
    })
    .unwrap();
    assert_eq!(fit.parameters.beta(), beta);
    assert!(fit.max_abs_quote_error <= 1e-4);
    for (strike, expected) in strikes.into_iter().zip(quotes) {
        let quote = fit
            .parameters
            .implied_vol(forward, strike, expiry, quote_type)
            .unwrap();
        assert!((quote - expected).abs() <= 1e-4 * expected);
    }
}

#[test]
fn test_sabr_parameters_validation() {
    assert!(SabrParameters::new(0.2, 0.5, 0.3, 0.1, None).is_ok());
    assert!(SabrParameters::new(-0.1, 0.5, 0.3, 0.1, None).is_err());
    assert!(SabrParameters::new(0.2, 1.5, 0.3, 0.1, None).is_err());
    assert!(SabrParameters::new(0.2, 0.5, 0.3, 1.5, None).is_err());
}

#[test]
fn test_sabr_atm_implied_volatility_matches_hagan_eq_2_18() {
    let (alpha, beta, nu, rho) = (0.2, 0.5, 0.3, -0.1);
    let model = SabrParameters::new(alpha, beta, nu, rho, None)
        .expect("SABR parameters should be valid in test");

    let forward: f64 = 100.0;
    let time_to_expiry = 1.0;

    let expected = 0.020146333333333332;
    let atm_vol = model
        .implied_vol(
            forward,
            forward,
            time_to_expiry,
            VolatilityConvention::Lognormal,
        )
        .expect("ATM volatility calculation should succeed in test");
    assert!(
        (atm_vol - expected).abs() < 1e-14,
        "ATM vol {atm_vol} must equal Hagan eq. 2.18 {expected}"
    );
}

#[test]
fn test_sabr_validate_inputs_names_the_non_finite_input() {
    let model = SabrParameters::new(0.2, 0.5, 0.3, -0.1, None)
        .expect("SABR parameters should be valid in test");

    let err = model
        .implied_vol(f64::NAN, 100.0, 1.0, VolatilityConvention::Lognormal)
        .expect_err("NaN forward must be rejected")
        .to_string();
    assert!(
        err.contains("forward and strike must be finite") && !err.contains("time_to_expiry"),
        "non-finite forward must be reported as such, got: {err}"
    );

    let err = model
        .implied_vol(100.0, 100.0, -1.0, VolatilityConvention::Lognormal)
        .expect_err("negative expiry must be rejected")
        .to_string();
    assert!(
        err.contains("time_to_expiry must be positive"),
        "bad expiry must be reported as such, got: {err}"
    );
}

#[test]
fn test_sabr_smile_shape() {
    let model = SabrParameters::new(0.2, 0.7, 0.4, -0.3, None)
        .expect("SABR parameters should be valid in test");

    let forward = 100.0;
    let time_to_expiry = 1.0;

    let strikes = vec![80.0, 90.0, 100.0, 110.0, 120.0];
    let expected = [
        0.0761214863628948,
        0.061391309351633935,
        0.05076461215141455,
        0.049136841507989686,
        0.05431153932212202,
    ];
    for (strike, quote) in strikes.into_iter().zip(expected) {
        let actual = model
            .implied_vol(
                forward,
                strike,
                time_to_expiry,
                VolatilityConvention::Lognormal,
            )
            .unwrap();
        assert!((actual - quote).abs() < 1e-12, "K={strike} vol={actual}");
    }
}

#[test]
fn test_sabr_normal_model() {
    // Beta = 0 gives normal SABR
    let model = SabrParameters::new(20.0, 0.0, 0.3, 0.0, None)
        .expect("SABR parameters should be valid in test");

    let forward = 0.05; // 5% rate
    let strike = 0.06; // 6% strike
    let time_to_expiry = 2.0;

    let vol = model
        .implied_vol(
            forward,
            strike,
            time_to_expiry,
            VolatilityConvention::Normal,
        )
        .expect("Volatility calculation should succeed in test");

    assert!(vol > 0.0);
}

#[test]
fn test_sabr_lognormal_model() {
    // Beta = 1 gives lognormal SABR (like Black-Scholes)
    let model = SabrParameters::new(0.3, 1.0, 0.4, 0.2, None)
        .expect("SABR parameters should be valid in test");

    let forward = 100.0;
    let strike = 105.0;
    let time_to_expiry = 0.5;

    let vol = model
        .implied_vol(
            forward,
            strike,
            time_to_expiry,
            VolatilityConvention::Lognormal,
        )
        .expect("Volatility calculation should succeed in test");

    assert!(vol > 0.0);
    assert!(vol < 1.0); // Less than 100% vol
}

#[test]
fn test_sabr_calibration() {
    let forward = 100.0;
    let strikes = [90.0, 95.0, 100.0, 105.0, 110.0];
    let market_vols = [0.22, 0.20, 0.19, 0.195, 0.21];
    let time_to_expiry = 1.0;
    let beta = 0.5; // Fixed beta

    // These arbitrary quotes are not a SABR smile: tight quote acceptance must
    // fail, while an explicitly budgeted approximate fit remains available.
    assert!(
        SabrCalibrator::new(SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99]
        })
        .expect("fit controls")
        .calibrate(&SabrCalibrationRequest {
            forward,
            strikes: strikes.to_vec(),
            market_vols: market_vols.to_vec(),
            time_to_expiry,
            beta,
            convention: VolatilityConvention::Lognormal,
            shift: None,
            mode: SabrFitMode::Free,
            max_abs_quote_error: 1e-4,
            companion_quotes: vec![]
        })
        .is_err()
    );
    let calibrator = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls");
    let params = calibrator
        .calibrate(&SabrCalibrationRequest {
            forward,
            strikes: strikes.to_vec(),
            market_vols: market_vols.to_vec(),
            time_to_expiry,
            beta,
            convention: VolatilityConvention::Lognormal,
            shift: None,
            mode: SabrFitMode::Free,
            max_abs_quote_error: 0.05,
            companion_quotes: vec![],
        })
        .expect("Volatility calculation should succeed in test")
        .parameters;

    assert!(params.alpha() > 0.0);
    assert!(params.nu() >= 0.0);
    assert!(params.rho() >= -1.0 && params.rho() <= 1.0);

    for (i, &strike) in strikes.iter().enumerate() {
        let model_vol = params
            .implied_vol(
                forward,
                strike,
                time_to_expiry,
                VolatilityConvention::Lognormal,
            )
            .expect("Volatility calculation should succeed in test");
        let error = (model_vol - market_vols[i]).abs();
        assert!(error < 0.05 * market_vols[i]); // Within the requested relative quote budget
    }
}

#[test]
fn test_sabr_smile_generator() {
    let params = SabrParameters::new(0.25, 0.6, 0.35, -0.25, None)
        .expect("SABR parameters should be valid in test");
    let smile =
        SabrSmile::new(params, 100.0, 1.0, VolatilityConvention::Lognormal).expect("valid smile");

    let strikes = vec![85.0, 90.0, 95.0, 100.0, 105.0, 110.0, 115.0];
    let vols = smile
        .generate_smile(&strikes)
        .expect("Smile generation should succeed in test");

    assert_eq!(vols.len(), 7);
    for (vol, quote) in vols.iter().zip([
        0.05505387903449894,
        0.048931940128707246,
        0.04367050749813329,
        0.03996869733044559,
        0.038661669821277216,
        0.039673086251749874,
        0.04203530819576176,
    ]) {
        assert!((vol - quote).abs() < 1e-12);
    }
}

#[test]
fn test_sabr_negative_rates_shifted() {
    let forward = -0.005; // -50bps
    let strikes = vec![-0.01, -0.005, 0.0, 0.005, 0.01];
    let shift = 0.02; // 200bps shift

    let model = SabrParameters::new(0.2, 0.5, 0.3, -0.2, Some(shift))
        .expect("SABR parameters should be valid in test"); // Higher alpha for more reasonable vols

    for (strike, quote) in strikes.into_iter().zip([
        1.8675511148066475,
        1.6698666848091845,
        1.5402808780984723,
        1.4458912913090805,
        1.3727978532048284,
    ]) {
        let actual = model
            .implied_vol(
                forward,
                strike,
                1.0,
                VolatilityConvention::ShiftedLognormal { shift },
            )
            .unwrap();
        assert!((actual - quote).abs() < 1e-12);
    }
}

#[test]
fn test_sabr_atm_stability() {
    let model = SabrParameters::new(0.2, 0.5, 0.3, -0.1, None)
        .expect("SABR parameters should be valid in test");

    let forward = 0.025;
    // Decimal exact-CEV pins inside the old 1e-8 relative ATM collar.
    for (strike, expected) in [
        (0.0249999999, 1.2893374470075984),
        (0.024999999999, 1.2893374456348052),
        (0.025, 1.2893374456209385),
        (0.025000000001, 1.2893374456070719),
        (0.0250000001, 1.2893374442342789),
    ] {
        let actual = model
            .implied_vol(forward, strike, 1.0, VolatilityConvention::Lognormal)
            .unwrap();
        assert!((actual - expected).abs() < 1e-13);
    }
}

#[test]
fn explicit_normal_shift_allows_cross_zero_additive_dynamics() {
    let forward = -0.002; // Negative forward
    let strikes = vec![-0.005, -0.002, 0.0, 0.002, 0.005];
    let market_vols = [
        0.010283473958561534,
        0.010097916666666666,
        0.010013120846478131,
        0.00996181073511547,
        0.009949138285995791,
    ];
    let time_to_expiry = 0.5;
    let beta = 0.0; // Normal model for rates

    let calibrator = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls");
    let params = calibrator
        .calibrate(&SabrCalibrationRequest {
            forward,
            strikes: strikes.to_vec(),
            market_vols: market_vols.to_vec(),
            time_to_expiry,
            beta,
            convention: VolatilityConvention::Normal,
            shift: Some(-0.001),
            mode: SabrFitMode::Free,
            max_abs_quote_error: 1e-6,
            companion_quotes: vec![],
        })
        .expect("Volatility calculation should succeed in test")
        .parameters;

    assert!(params.is_shifted());
    assert_eq!(params.shift(), Some(-0.001));

    for (strike, quote) in strikes.into_iter().zip(market_vols) {
        let actual = params
            .implied_vol(
                forward,
                strike,
                time_to_expiry,
                VolatilityConvention::Normal,
            )
            .unwrap();
        assert!((actual - quote).abs() <= 1e-6 * quote);
    }
}

#[test]
fn test_sabr_numerical_stability_extreme_parameters() {
    let model = SabrParameters::new(0.01, 0.1, 0.1, 0.9, None)
        .expect("SABR parameters should be valid in test");

    let forward = 0.001; // Very low rate
    let strikes = vec![0.0005, 0.001, 0.002];

    for &strike in &strikes {
        let vol = model.implied_vol(forward, strike, 5.0, VolatilityConvention::Lognormal); // Long maturity
        assert!(vol.is_ok());
        let vol_val = vol.expect("Volatility should be Some in test");
        assert!(vol_val > 0.0);
        assert!(vol_val.is_finite());
    }
}

#[test]
fn test_sabr_chi_function_stability() {
    let model = SabrParameters::new(0.2, 0.5, 0.3, 0.95, None)
        .expect("SABR parameters should be valid in test"); // High rho

    // Test small z values
    let small_z_values = vec![1e-8, 1e-6, 1e-4];
    for z in small_z_values {
        let chi = super::expansion::skew_values(z, model.rho()).map(|values| values.0);
        assert!(chi.is_ok());
        assert!(chi.expect("Chi should be Some").is_finite());
    }

    // Test rho ≈ 1 case
    let model_rho_one = SabrParameters::new(0.2, 0.5, 0.3, 0.999, None)
        .expect("SABR parameters should be valid in test");
    let chi_rho_one = super::expansion::skew_values(0.1, model_rho_one.rho());
    assert!(chi_rho_one.is_ok());

    // Test rho ≈ -1 case
    let model_rho_minus_one = SabrParameters::new(0.2, 0.5, 0.3, -0.999, None)
        .expect("SABR parameters should be valid in test");
    let chi_rho_minus_one = super::expansion::skew_values(0.1, model_rho_minus_one.rho());
    assert!(chi_rho_minus_one.is_ok());
}

/// The ρ→1 branch of χ(z) must use the exact analytic limit −ln(1−z) (the
/// ρ=1 discriminant is (1−z)², making the generic formula 0/0), not the old
/// `z/(1+z/2)` Padé guess; and it must reject z ≥ 1 where the limit diverges.
#[test]
fn test_sabr_chi_rho_one_uses_exact_log_limit() {
    for (z, exact) in [
        (0.05, 0.051293294387550536),
        (0.3, 0.3566749439387324),
        (0.7, 1.203972804325936),
        (0.95, 2.995732273553991),
    ] {
        let actual = super::expansion::skew_values(z, 1.0 - f64::EPSILON / 2.0)
            .unwrap()
            .0;
        assert!((actual - exact).abs() < 1e-12);
    }
    // Continuity with the near-limit generic formula.
    let near = SabrParameters::new(0.2, 0.5, 0.3, 1.0 - 1e-9, None).expect("valid params");
    let z = 0.4_f64;
    let chi_near = super::expansion::skew_values(z, near.rho())
        .expect("chi near rho=1")
        .0;
    let chi_limit = 0.5108256237659907;
    assert!(
        (chi_near - chi_limit).abs() < 1e-4,
        "generic formula at rho=1-1e-9 ({chi_near}) must approach the limit ({chi_limit})"
    );

    // z ≥ 1 is outside the Hagan expansion's domain at rho=1.
    assert!(super::expansion::skew_values(1.0, 1.0).is_err());
    assert!(super::expansion::skew_values(1.5, 1.0).is_err());
}

/// The `z/χ(z)` correction (`factor2`) must use the well-defined `z→0` limit
/// for small z and must NOT fabricate `1.0` for an arbitrary tiny χ.
///
/// Failure mode under test: the old `factor2` was `if x.abs() < 1e-14 { 1.0 }`.
/// `z/χ(z) → 1` only as `z → 0`; a tiny χ with a non-tiny z is a genuine
/// numerical pathology, not a `1.0` limit. The fix uses the Taylor ratio
/// `1 − (ρ/2)z + ((2−ρ²)/12)z² − (ρ/24)z³` for small z and errors otherwise.
#[test]
fn test_sabr_z_over_chi_uses_series_not_fabricated_one() {
    let rho = -0.35_f64;
    let model = SabrParameters::new(0.2, 0.5, 0.3, rho, None).expect("valid params");

    // For a small but non-zero z, the ratio must follow the Taylor series,
    // i.e. it must be measurably different from a fabricated 1.0.
    let z = 1e-6_f64;
    // χ(z) for this z (exact formula) — well above the 1e-14 underflow guard.
    let ratio = super::expansion::skew_values(z, model.rho())
        .expect("small z")
        .1;

    let expected = 1.000000175000136;
    assert!(
        (ratio - expected).abs() < 1e-13,
        "z/χ(z) small-z branch must use the Taylor ratio: got {ratio:.15}, expected {expected:.15}"
    );
    // It must NOT be the fabricated constant 1.0 (ρ≠0 ⇒ first-order term ≠ 0).
    assert!(
        (ratio - 1.0).abs() > 1e-9,
        "z/χ(z) must not fabricate 1.0 for a small but non-zero z (ratio={ratio})"
    );

    // Exact-division branch for a normal (non-small) z still works.
    let z_big = 0.3_f64;
    let ratio_big = super::expansion::skew_values(z_big, model.rho())
        .expect("moderate z")
        .1;
    assert!(
        (ratio_big - 1.0630418340542125).abs() < 1e-14,
        "z/χ(z) moderate-z branch must be exact division"
    );
}

#[test]
fn test_sabr_rejects_negative_alpha() {
    let result = SabrParameters::new(-0.1, 0.5, 0.3, 0.1, None);
    assert!(result.is_err(), "Negative alpha should be rejected");

    let err = result.expect_err("should fail");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_)),
        "Should return Validation error"
    );

    let err_str = format!("{}", err);
    assert!(err_str.contains("alpha") || err_str.contains("α"));
}

#[test]
fn test_sabr_rejects_zero_alpha() {
    let result = SabrParameters::new(0.0, 0.5, 0.3, 0.1, None);
    assert!(result.is_err(), "Zero alpha should be rejected");

    let err = result.expect_err("should fail");
    assert!(matches!(err, finstack_quant_core::Error::Validation(_)));
}

#[test]
fn test_sabr_rejects_invalid_rho() {
    // Rho > 1
    let result1 = SabrParameters::new(0.2, 0.5, 0.3, 1.5, None);
    assert!(result1.is_err(), "Rho > 1 should be rejected");
    assert!(matches!(
        result1.expect_err("should fail"),
        finstack_quant_core::Error::Validation(_)
    ));

    // Rho < -1
    let result2 = SabrParameters::new(0.2, 0.5, 0.3, -1.5, None);
    assert!(result2.is_err(), "Rho < -1 should be rejected");
    assert!(matches!(
        result2.expect_err("should fail"),
        finstack_quant_core::Error::Validation(_)
    ));

    // Rho = exactly 1.0 is outside the admitted parameter domain.
    let result3 = SabrParameters::new(0.2, 0.5, 0.3, 1.0, None);
    assert!(result3.is_err(), "Rho = 1.0 must be rejected");

    // Rho = exactly -1.0 is also outside that domain.
    let result4 = SabrParameters::new(0.2, 0.5, 0.3, -1.0, None);
    assert!(result4.is_err(), "Rho = -1.0 must be rejected");
}

#[test]
fn test_sabr_rejects_negative_nu() {
    let result = SabrParameters::new(0.2, 0.5, -0.1, 0.1, None);
    assert!(result.is_err(), "Negative nu should be rejected");

    let err = result.expect_err("should fail");
    assert!(matches!(err, finstack_quant_core::Error::Validation(_)));

    let err_str = format!("{}", err);
    assert!(err_str.contains("nu") || err_str.contains("ν"));
}

#[test]
fn test_sabr_rejects_invalid_beta() {
    // Beta > 1
    let result1 = SabrParameters::new(0.2, 1.5, 0.3, 0.1, None);
    assert!(result1.is_err(), "Beta > 1 should be rejected");
    assert!(matches!(
        result1.expect_err("should fail"),
        finstack_quant_core::Error::Validation(_)
    ));

    // Beta < 0
    let result2 = SabrParameters::new(0.2, -0.1, 0.3, 0.1, None);
    assert!(result2.is_err(), "Beta < 0 should be rejected");
    assert!(matches!(
        result2.expect_err("should fail"),
        finstack_quant_core::Error::Validation(_)
    ));

    // Beta = 0 should be OK (normal SABR)
    let result3 = SabrParameters::new(0.2, 0.0, 0.3, 0.1, None);
    assert!(result3.is_ok(), "Beta = 0 is valid (normal SABR)");

    // Beta = 1 should be OK (lognormal SABR)
    let result4 = SabrParameters::new(0.2, 1.0, 0.3, 0.1, None);
    assert!(result4.is_ok(), "Beta = 1 is valid (lognormal SABR)");
}

#[test]
fn test_sabr_accepts_boundary_values() {
    assert!(SabrParameters::new(1e-10, 0.0, 0.0, -0.99, None).is_ok());
    assert!(SabrParameters::new(1e-10, 1.0, 0.0, 0.99, None).is_ok());
    assert!(SabrParameters::new(0.001, 0.5, 0.0, 0.0, None).is_ok());
}

#[test]
fn test_normal_inverse_cdf_precision() {
    // These values are from high-precision statistical tables.

    // Standard values
    assert!(
        (finstack_quant_core::math::special_functions::standard_normal_inv_cdf(0.5)
            .expect("valid probability")
            - 0.0)
            .abs()
            < 1e-12,
        "CDF^-1(0.5) should be 0"
    );
    assert!(
        (finstack_quant_core::math::special_functions::standard_normal_inv_cdf(0.84134474606854)
            .expect("valid probability")
            - 1.0)
            .abs()
            < 1e-8,
        "CDF^-1(0.84134...) should be ~1.0"
    );
    assert!(
        (finstack_quant_core::math::special_functions::standard_normal_inv_cdf(0.97724986805182)
            .expect("valid probability")
            - 2.0)
            .abs()
            < 1e-8,
        "CDF^-1(0.97724...) should be ~2.0"
    );

    // Tail precision test: p = 1e-8 should give approximately -5.6120
    // (from scipy.stats.norm.ppf(1e-8) = -5.612001244174965)
    let tail_result = finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1e-8)
        .expect("valid probability");
    assert!(
        (tail_result - (-5.612001244174965)).abs() < 1e-6,
        "Tail precision: CDF^-1(1e-8) = {} should be ~-5.612",
        tail_result
    );

    // Upper tail: p = 1 - 1e-8 should give approximately +5.6120
    let upper_tail_result =
        finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1.0 - 1e-8)
            .expect("valid probability");
    assert!(
        (upper_tail_result - 5.612001244174965).abs() < 1e-6,
        "Upper tail precision: CDF^-1(1-1e-8) = {} should be ~5.612",
        upper_tail_result
    );

    // Extreme tail: p = 1e-15 should give approximately -7.941
    let extreme_tail = finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1e-15)
        .expect("valid probability");
    assert!(
        (extreme_tail - (-7.941397804)).abs() < 1e-4,
        "Extreme tail: CDF^-1(1e-15) = {} should be ~-7.941",
        extreme_tail
    );
}

#[test]
fn test_normal_inverse_cdf_boundary_behavior() {
    // Edge cases: boundaries should return appropriate infinity values
    assert!(
        finstack_quant_core::math::special_functions::standard_normal_inv_cdf(0.0)
            .expect("valid probability")
            .is_infinite()
            && finstack_quant_core::math::special_functions::standard_normal_inv_cdf(0.0)
                .expect("valid probability")
                < 0.0,
        "CDF^-1(0) should be -infinity"
    );
    assert!(
        finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1.0)
            .expect("valid probability")
            .is_infinite()
            && finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1.0)
                .expect("valid probability")
                > 0.0,
        "CDF^-1(1) should be +infinity"
    );

    // Values very close to boundaries
    let near_zero = finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1e-300)
        .expect("valid probability");
    assert!(near_zero < -30.0, "CDF^-1(1e-300) should be very negative");

    let near_one =
        finstack_quant_core::math::special_functions::standard_normal_inv_cdf(1.0 - 1e-300)
            .expect("valid probability");
    assert!(near_one > 30.0, "CDF^-1(1-1e-300) should be very positive");
}

#[test]
fn test_sabr_arbitrage_validation_clean_smile() {
    // Well-behaved SABR parameters should produce arbitrage-free smile
    let params = SabrParameters::new(0.2, 0.5, 0.3, -0.2, None).expect("Valid SABR parameters");
    let smile =
        SabrSmile::new(params, 100.0, 1.0, VolatilityConvention::Lognormal).expect("valid smile");

    let strikes: Vec<f64> = (70..=130).step_by(5).map(|k| k as f64).collect();
    let price_abs_tol = 1e-10;

    let result = smile
        .validate_no_arbitrage(&strikes, price_abs_tol)
        .expect("Validation should succeed");

    assert!(
        result.status == crate::volatility::arbitrage::ArbitrageStatus::Passed,
        "Standard SABR parameters should be arbitrage-free: {:?}",
        result.violations
    );
}

#[test]
fn test_two_black_strikes_cover_the_spread_and_anchor_triple() {
    // The Black support anchor provides the third point for a convexity check.
    let params = SabrParameters::new(0.2, 0.5, 0.3, -0.2, None).expect("Valid SABR parameters");
    let smile =
        SabrSmile::new(params, 100.0, 1.0, VolatilityConvention::Lognormal).expect("valid smile");

    let strikes = vec![95.0, 100.0]; // Only 2 strikes

    let result = smile
        .validate_no_arbitrage(&strikes, 1e-10)
        .expect("Validation should succeed");

    assert!(
        result.status == crate::volatility::arbitrage::ArbitrageStatus::Passed,
        "Clean two-strike Black smile passes the sampled inequalities"
    );
}

#[test]
fn extreme_short_smile_passes_arbitrage_checks() {
    // Independent QuantLib Black calls on the Decimal Hagan quotes
    // decrease with strike, with positive second differences. The smallest
    // interior difference is about 2.845e-9 at K=55.
    let params = SabrParameters::new(0.5, 0.9, 1.5, 0.8, None).unwrap();
    let smile =
        SabrSmile::new(params, 100.0, 0.1, VolatilityConvention::Lognormal).expect("valid smile");
    let strikes: Vec<_> = (50..=150).step_by(5).map(f64::from).collect();
    let result = smile.validate_no_arbitrage(&strikes, 1e-10).unwrap();
    assert_eq!(
        result.status,
        crate::volatility::arbitrage::ArbitrageStatus::Passed
    );
    assert!(result.violations.is_empty());
}

#[test]
fn signed_displacement_is_validated_on_effective_rates() {
    for shift in [0.0, -0.01] {
        let params = SabrParameters::new(0.2, 0.5, 0.3, -0.2, Some(shift)).unwrap();
        assert!(
            params
                .implied_vol(
                    0.04,
                    0.04,
                    1.0,
                    VolatilityConvention::ShiftedLognormal { shift }
                )
                .is_ok()
        );
        assert!(
            params
                .implied_vol(0.0, 0.0, 1.0, VolatilityConvention::Normal)
                .is_err()
        );
        assert!(
            params
                .implied_vol(
                    0.0,
                    0.0,
                    1.0,
                    VolatilityConvention::ShiftedLognormal { shift }
                )
                .is_err()
        );
        let wire = serde_json::to_string(&params).unwrap();
        assert_eq!(
            serde_json::from_str::<SabrParameters>(&wire).unwrap(),
            params
        );
    }
}

#[test]
fn test_sabr_validate_inputs_covers_standard_and_shifted_branches() {
    let standard = SabrParameters::new(0.2, 0.5, 0.3, -0.2, None).expect("valid standard params");
    assert!(standard.validate_inputs(100.0, 110.0, 1.0).is_ok());

    let time_err = standard
        .validate_inputs(100.0, 110.0, 0.0)
        .expect_err("non-positive expiry should fail");
    assert!(time_err.to_string().contains("time_to_expiry"));

    let standard_rate_err = standard
        .validate_inputs(-0.01, 0.02, 1.0)
        .expect_err("unshifted SABR should reject non-positive rates");
    assert!(
        standard_rate_err
            .to_string()
            .contains("effective forward must be positive")
    );

    let shifted =
        SabrParameters::new(0.2, 0.5, 0.3, -0.2, Some(0.02)).expect("valid shifted params");
    assert!(shifted.validate_inputs(-0.005, 0.0, 1.0).is_ok());

    let additive = SabrParameters::new(0.01, 0.0, 0.0, 0.0, Some(f64::MAX)).expect("finite shift");
    assert!(additive.validate_inputs(0.01, f64::MAX, 1.0).is_ok());
    assert!(
        additive
            .implied_vol(
                0.01,
                f64::MAX,
                1.0,
                VolatilityConvention::ShiftedLognormal { shift: f64::MAX }
            )
            .is_err()
    );
    let shifted_rate_err = shifted
        .validate_inputs(-0.03, -0.02, 1.0)
        .expect_err("effective non-positive shifted rates should fail");
    assert!(
        shifted_rate_err
            .to_string()
            .contains("effective forward must be positive")
    );
}

#[test]
fn test_sabr_implied_volatility_rejects_nonpositive_time_to_expiry() {
    // `implied_vol` must wire in `validate_inputs`: a non-positive
    // `time_to_expiry` is rejected up front with a clear error rather than
    // flowing silently into the time-correction factor.
    let model = SabrParameters::new(0.2, 0.5, 0.3, -0.2, None).expect("valid standard params");

    let forward = 100.0;
    let strike = 110.0;

    for bad_expiry in [0.0, -1.0] {
        let err = model
            .implied_vol(forward, strike, bad_expiry, VolatilityConvention::Lognormal)
            .expect_err("non-positive time_to_expiry must error");
        assert!(
            err.to_string().contains("time_to_expiry"),
            "error should name the degenerate input, got: {err}"
        );
    }

    // A positive expiry on the same model still succeeds.
    assert!(
        model
            .implied_vol(forward, strike, 1.0, VolatilityConvention::Lognormal)
            .is_ok()
    );
}

/// Regression: the ν→0 (pure CEV) limit must produce a **non-flat** smile for
/// β≠1.
///
/// Failure mode under test (the deleted `test_sabr_nu_zero_short_circuit_*`
/// asserted the *opposite*, incorrect behavior): the old code short-circuited
/// `implied_vol` to the ATM vol for *every* strike whenever
/// `nu.abs() < 1e-14`, fabricating a perfectly flat smile. For β≠1 the SABR/CEV
/// smile is genuinely non-flat: the exact CEV divided difference depends
/// on strike, and the skew ratio is exactly one at ν=0.
#[test]
fn test_sabr_nu_zero_smile_is_non_flat_for_beta_half() {
    // β = 0.5 (rates-standard CEV), ν exactly 0 → pure CEV smile.
    let model = SabrParameters::new(0.24, 0.5, 0.0, -0.35, None).expect("valid params");

    let forward = 100.0;
    let expiry = 1.5;

    let vol_itm = model
        .implied_vol(forward, 80.0, expiry, VolatilityConvention::Lognormal)
        .expect("ITM vol should compute");
    let vol_atm = model
        .implied_vol(forward, forward, expiry, VolatilityConvention::Lognormal)
        .expect("ATM vol should compute");
    let vol_otm = model
        .implied_vol(forward, 120.0, expiry, VolatilityConvention::Lognormal)
        .expect("OTM vol should compute");

    for (actual, expected) in [vol_itm, vol_atm, vol_otm].into_iter().zip([
        0.025364007884193508,
        0.024000216,
        0.02292287726180537,
    ]) {
        assert!((actual - expected).abs() < 1e-14);
    }
}

/// The β=0 (normal SABR) time correction is `(2-3ρ²)/24·ν²` ONLY — it must
/// NOT carry an `α²/(24·f_mid²)` leverage term.
///
/// Context: an audit flagged the β=0 branch as "dropping" the
/// `(1-β)²α²/(24·f_mid^(2(1-β)))` leverage term of Hagan eq. 2.17a. That is a
/// false positive — eq. 2.17a is the *lognormal/Black* σ_B expansion. This
/// β=0 code path outputs *normal* (Bachelier) vol: `factor1 = α` is the
/// normal-vol prefactor (not the Black-vol prefactor `α/F^(1-β)`). The β=0
/// *normal*-SABR time correction is the vol-of-vol term only; the α²-leverage
/// term is the normal→Black convexity conversion and lives solely in the
/// Black σ_B formula. Including it would break the exact Bachelier identity
/// (next test) and over-state the normal smile.
///
/// Reference (β=0 normal-SABR, Hagan/Obloj normal-vol expansion), computed
/// independently in Python for α=0.012, β=0, ν=0.25, ρ=-0.20, F=0.03, T=2.0:
///
///   OFF-ATM K=0.045:
///     z       = (ν/α)·(F−K)            = -0.3125
///     χ(z)    = ln((√disc+z−ρ)/(1−ρ))  = -0.317301581174726
///     factor1 = α (f_mid^(1-β)=1)      = 0.012
///     factor2 = z/χ(z)                 = 0.984867452733927
///     tc      = (2-3ρ²)/24·ν²          = 0.004895833333333  (no leverage term)
///     vol     = factor1·factor2·(1+T·tc) = 0.011934131358503
///   ATM K=F=0.03:
///     vol_atm = α·(1+T·tc)             = 0.012117500000000
#[test]
fn test_sabr_beta_zero_time_correction_is_vol_of_vol_only() {
    let model = SabrParameters::new(0.012, 0.0, 0.25, -0.20, None).expect("valid β=0 params");

    let forward = 0.03_f64;
    let expiry = 2.0_f64;

    // Off-ATM: locks the β=0 branch of `implied_vol`.
    let off_atm = model
        .implied_vol(forward, 0.045, expiry, VolatilityConvention::Normal)
        .expect("β=0 off-ATM vol should compute");
    assert!(
        (off_atm - 0.011_934_131_358_503).abs() < 1e-12,
        "β=0 off-ATM normal-SABR time correction is vol-of-vol only \
         (no α²/(24·f_mid²) leverage term): got {off_atm:.15}, expected 0.011934131358503"
    );

    // ATM: locks the β=0 branch at K = F.
    let atm = model
        .implied_vol(forward, forward, expiry, VolatilityConvention::Normal)
        .expect("β=0 ATM vol should compute");
    assert!(
        (atm - 0.012_117_500_000_000).abs() < 1e-12,
        "β=0 ATM normal-SABR time correction is vol-of-vol only: \
         got {atm:.15}, expected 0.012117500000000"
    );
}

/// Bachelier identity: β=0, ν=0 ⇒ normal implied vol equals α exactly, flat
/// across strikes and maturities.
///
/// The β=0 SABR SDE is `dF = α·F^0·dW = α·dW` — pure arithmetic Brownian
/// motion with *constant* normal volatility α. Its normal implied vol is
/// therefore exactly α everywhere, with NO time correction. This identity is
/// what makes the (false-positive) "add the α² leverage term to β=0" audit
/// item provably wrong: a leverage term would push β=0/ν=0 ATM vol away from
/// α. This test pins the identity so the β=0 normal branch cannot regress.
#[test]
fn test_sabr_beta_zero_nu_zero_is_flat_bachelier_alpha() {
    let alpha = 0.012_f64;
    let model = SabrParameters::new(alpha, 0.0, 0.0, 0.0, None).expect("β=0, ν=0 params are valid");

    for &forward in &[0.02_f64, 0.03, 0.05] {
        for &expiry in &[0.5_f64, 2.0, 10.0] {
            let atm = model
                .implied_vol(forward, forward, expiry, VolatilityConvention::Normal)
                .expect("β=0,ν=0 ATM vol should compute");
            assert!(
                (atm - alpha).abs() < 1e-12,
                "β=0,ν=0 ATM normal vol must equal α={alpha} (Bachelier): \
                 got {atm} at F={forward}, T={expiry}"
            );
            // Off-ATM strikes: the normal smile is flat at α.
            for &strike in &[forward * 0.7, forward * 1.4] {
                let vol = model
                    .implied_vol(forward, strike, expiry, VolatilityConvention::Normal)
                    .expect("β=0,ν=0 off-ATM vol should compute");
                assert!(
                    (vol - alpha).abs() < 1e-12,
                    "β=0,ν=0 normal vol must be flat at α={alpha}: got {vol} \
                     at F={forward}, K={strike}, T={expiry}"
                );
            }
        }
    }
}

/// Independent pinned quotes with alpha 0.22, nu 0.35 and rho -0.25.
#[test]
fn test_sabr_calibrate_with_atm_pinning_matches_independent_smile() {
    let forward = 100.0;
    let expiry = 1.25;
    let beta = 0.6;
    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let market_vols = [
        0.057169392079165424,
        0.04438958208967209,
        0.03525127149627706,
        0.035585683922660524,
        0.04142154141160883,
    ];
    let prepared_model = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 200,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls")
    .calibrate(&SabrCalibrationRequest {
        forward,
        strikes: strikes.to_vec(),
        market_vols: market_vols.to_vec(),
        time_to_expiry: expiry,
        beta,
        convention: VolatilityConvention::Lognormal,
        shift: None,
        mode: SabrFitMode::Pinned {
            alpha_bracket: [1e-10, 1.0],
            alpha_tolerance: 1e-15,
            max_updates: 150,
            quote_tolerance: 1e-12,
        },
        max_abs_quote_error: 1e-10,
        companion_quotes: vec![],
    })
    .expect("ATM-pinned calibration should succeed")
    .parameters;

    let atm_market = market_vols[2];
    let calibrated_atm = prepared_model
        .implied_vol(forward, forward, expiry, VolatilityConvention::Lognormal)
        .expect("ATM vol should compute");
    assert!((calibrated_atm - atm_market).abs() < 1e-8);

    for (strike, market_vol) in strikes.iter().zip(market_vols.iter()) {
        let fitted = prepared_model
            .implied_vol(forward, *strike, expiry, VolatilityConvention::Lognormal)
            .expect("fitted vol should compute");
        assert!(
            (fitted - market_vol).abs() < 1e-3,
            "bad fit at strike {strike}: fitted={fitted}, market={market_vol}"
        );
    }
}

/// Normal SABR calibrates a negative forward with strikes crossing zero.
#[test]
fn test_sabr_beta_zero_calibrates_negative_cross_zero_forward() {
    let forward = -0.0025;
    let expiry = 2.0;
    let strikes = [-0.0075, -0.005, -0.0025, 0.0, 0.0025];
    let market_vols = [
        0.005789343812538012,
        0.005669236023761488,
        0.00557755,
        0.005518229326397972,
        0.00549366762651872,
    ];
    let prepared_model = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 500,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls")
    .calibrate(&SabrCalibrationRequest {
        forward,
        strikes: strikes.to_vec(),
        market_vols: market_vols.to_vec(),
        time_to_expiry: expiry,
        beta: 0.0,
        convention: VolatilityConvention::Normal,
        shift: None,
        mode: SabrFitMode::Pinned {
            alpha_bracket: [1e-10, 1.0],
            alpha_tolerance: 1e-15,
            max_updates: 150,
            quote_tolerance: 1e-12,
        },
        max_abs_quote_error: 1e-10,
        companion_quotes: vec![],
    })
    .expect("β=0 negative-forward calibration should succeed")
    .parameters;

    let atm_market = market_vols[2];
    let calibrated_atm = prepared_model
        .implied_vol(forward, forward, expiry, VolatilityConvention::Normal)
        .expect("ATM normal vol should compute");
    assert!(
        (calibrated_atm - atm_market).abs() < 1e-8,
        "ATM pin failed: {calibrated_atm} vs {atm_market}"
    );

    for (strike, market_vol) in strikes.iter().zip(market_vols.iter()) {
        let fitted = prepared_model
            .implied_vol(forward, *strike, expiry, VolatilityConvention::Normal)
            .expect("fitted vol should compute");
        assert!(
            (fitted - market_vol).abs() < 5e-5,
            "bad β=0 fit at strike {strike}: fitted={fitted}, market={market_vol}"
        );
    }
}

// Nine-month equity smile, alpha 0.25, beta 0.5, nu 0.45, rho -0.3.
const RECOVERY_STRIKES: [f64; 5] = [85.0, 95.0, 100.0, 105.0, 115.0];
const RECOVERY_QUOTES: [f64; 5] = [
    0.04654230498208944,
    0.03108118679094417,
    0.0252659033203125,
    0.024840625528232435,
    0.03301110608044205,
];

#[test]
fn strict_sabr_recovery_budget() {
    let fit = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 200,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls")
    .calibrate(&SabrCalibrationRequest {
        forward: 100.0,
        strikes: RECOVERY_STRIKES.to_vec(),
        market_vols: RECOVERY_QUOTES.to_vec(),
        time_to_expiry: 0.75,
        beta: 0.5,
        convention: VolatilityConvention::Lognormal,
        shift: None,
        mode: SabrFitMode::Free,
        max_abs_quote_error: 1e-9,
        companion_quotes: vec![],
    })
    .expect("exact synthetic smile under strict quote controls");
    assert!(fit.max_abs_quote_error <= 1e-9);
    // Retain one part per billion accuracy at each independent quote
    // separately from the calibrator's absolute annual volatility cap.
    for (strike, quote) in RECOVERY_STRIKES.into_iter().zip(RECOVERY_QUOTES) {
        let sigma = fit
            .parameters
            .implied_vol(100.0, strike, 0.75, VolatilityConvention::Lognormal)
            .expect("recovered smile");
        assert!((sigma - quote).abs() <= 1e-9 * quote);
    }
    assert!(fit.winning_iterations <= 200);
}

#[test]
fn test_sabr_calibrate_recovers_known_smile() {
    // Use the production calibrator's default nine-start iteration budget.
    // Require the recovered strike quotes to match at one part in 100,000.
    let outcome = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls")
    .calibrate(&SabrCalibrationRequest {
        forward: 100.0,
        strikes: RECOVERY_STRIKES.to_vec(),
        market_vols: RECOVERY_QUOTES.to_vec(),
        time_to_expiry: 0.75,
        beta: 0.5,
        convention: VolatilityConvention::Lognormal,
        shift: None,
        mode: SabrFitMode::Free,
        max_abs_quote_error: 1e-4,
        companion_quotes: vec![],
    })
    .expect("calibration with standard controls");
    let model = outcome.parameters;
    assert!((model.alpha() - 0.25).abs() < 1e-5);
    assert!((model.nu() - 0.45).abs() < 1e-5);
    assert!((model.rho() + 0.3).abs() < 1e-5);
    for (strike, quote) in RECOVERY_STRIKES.into_iter().zip(RECOVERY_QUOTES) {
        let fitted = model
            .implied_vol(100.0, strike, 0.75, VolatilityConvention::Lognormal)
            .unwrap();
        assert!(
            (fitted - quote).abs() <= 1e-5 * quote,
            "K={strike} vol={fitted}"
        );
    }
}

#[test]
fn atm_delta_strikes_match_independent_black_inversion() {
    let model = SabrParameters::new(0.2, 0.5, 0.3, -0.2, None).unwrap();
    let smile =
        SabrSmile::new(model, 100.0, 1.0, VolatilityConvention::Lognormal).expect("valid smile");
    assert!((smile.atm_vol().unwrap() - 0.020138083333333334).abs() < 1e-14);
    for (delta, call, put) in [
        (0.5, 100.02027917596395, 100.02027917596395),
        (0.25, 101.3881162947876, 98.67089568318652),
    ] {
        assert!((smile.strike_from_atm_delta(delta, true, 1e-10).unwrap() - call).abs() < 1e-12);
        assert!((smile.strike_from_atm_delta(delta, false, 1e-10).unwrap() - put).abs() < 1e-12);
    }
}

/// At β=1 (lognormal SABR), ν=0 (no vol-of-vol), ρ=0, the model reduces to
/// dF = α·F·dW, i.e. a pure GBM with constant log-vol α.
///
/// Hagan et al. (2002) eq. 2.18 (ATM formula):
///
///   σ_ATM = α / F^(1-β) · [1 + ((1-β)²α²/(24·F^(2(1-β))) + ρβνα/(4·F^(1-β)) + (2-3ρ²)ν²/24)·T]
///
/// At β=1: F^(1-β) = F^0 = 1, (1-β)² = 0, ν=0 so all time-correction terms vanish:
///
///   σ_ATM = α · 1 · [1 + 0] = α   (for any forward F)
///
/// The buggy code uses F^β = F^1 = F in the denominator instead of F^(1-β) = 1,
/// so it returns α/F, which equals α only at F=1.
#[test]
fn sabr_beta_one_atm_recovers_alpha() {
    let alpha = 0.20_f64;
    let beta = 1.0_f64;
    let nu = 0.0_f64; // no vol-of-vol: forces ATM path, pure GBM
    let rho = 0.0_f64;

    let model = SabrParameters::new(alpha, beta, nu, rho, None)
        .expect("β=1 lognormal SABR params should be valid");

    for &fwd in &[0.01_f64, 1.0, 100.0, 4000.0] {
        let vol = model
            .implied_vol(fwd, fwd, 1.0, VolatilityConvention::Lognormal)
            .expect("ATM vol should compute for β=1, ν=0");
        assert!(
            (vol - alpha).abs() < 1e-10,
            "β=1, ν=0 ATM vol should equal α={alpha} for F={fwd}, got {vol}"
        );
    }
}

/// Reference value derivation for α=0.20, β=1, ν=0.30, ρ=-0.30, F=100, K=120, T=1.
///
/// Hagan et al. (2002) eq. 2.17a (off-ATM, with Obloj correction absorbed into
/// the β=1 exact formula):
///
///   σ_B = (α / f_mid^(1-β)) · (z / χ(z)) · factor3
///
///   where:
///     f_mid = sqrt(F·K)    = sqrt(100·120) = 109.5445115...
///     At β=1: f_mid^(1-β) = f_mid^0       = 1.0
///     z      = (ν/α)·ln(F/K)               = (0.30/0.20)·ln(100/120)
///            = 1.5·(-0.18232155...)         = -0.27348233519...
///     disc   = 1 - 2ρz + z²  = 1 - 2(-0.30)(-0.27348...) + (-0.27348...)²
///            = 1 - 0.16409...  + 0.07479... = 0.91071...
///     χ(z)   = ln((sqrt(disc) + z - ρ)/(1-ρ))
///            = ln((0.95431...  + (-0.27348...) - (-0.30)) / (1 - (-0.30)))
///            = ln(0.98083... / 1.30)          = ln(0.75448...)
///            = -0.28173...
///     z/χ(z) = (-0.27348...) / (-0.28173...) = 0.97074...
///
///   factor3 at β=1 (the (1-β)² and (1-β)⁴ log-moneyness terms vanish):
///     term_a = (1-β)²α²/(24·f_mid^(2(1-β))) = 0
///     term_b = 0.25·ρ·β·ν·α / f_mid^(1-β)   = 0.25·(-0.30)·1·0.30·0.20 / 1
///            = -0.0045
///     term_c = (2 - 3ρ²)·ν² / 24             = (2 - 3·0.09)·0.09/24
///            = 1.73·0.09/24                   = 0.0064875
///     time_correction = 0 + (-0.0045) + 0.0064875 = 0.0019875
///     factor3 = 1 + 1.0 · 0.0019875           = 1.0019875
///
///   σ_B = (0.20 / 1.0) · 0.97074... · 1.0019875 = 0.19453422...
///
/// Computed independently in Python (no codebase dependency):
///   >>> import math
///   >>> alpha,beta,nu,rho,F,K,T = 0.20,1.0,0.30,-0.30,100.0,120.0,1.0
///   >>> f_mid=math.sqrt(F*K); z=(nu/alpha)*math.log(F/K)
///   >>> disc=1-2*rho*z+z*z; chi=math.log((disc**0.5+z-rho)/(1-rho))
///   >>> tc=0.25*rho*beta*nu*alpha+(2-3*rho**2)*nu**2/24
///   >>> vol=(alpha/(f_mid**(1-beta)))*(z/chi)*(1+T*tc)
///   >>> round(vol,10)   →  0.1945342213
#[test]
fn sabr_beta_one_smile_matches_hagan_reference() {
    let alpha = 0.20_f64;
    let beta = 1.0_f64;
    let nu = 0.30_f64;
    let rho = -0.30_f64;
    let forward = 100.0_f64;
    let strike = 120.0_f64;
    let expiry = 1.0_f64;

    // Reference: 0.1945342213 (see derivation in doc-comment above)
    let reference_vol = 0.194_534_221_258_664_37_f64;

    let model = SabrParameters::new(alpha, beta, nu, rho, None)
        .expect("β=1 lognormal SABR params should be valid");

    let vol = model
        .implied_vol(forward, strike, expiry, VolatilityConvention::Lognormal)
        .expect("OTM vol should compute for β=1");

    assert!(
        (vol - reference_vol).abs() < 1e-6,
        "β=1 Hagan reference mismatch: got {vol:.10}, expected {reference_vol:.10}"
    );
}

/// Normal-convention (β=0) calibration must actually fit the smile wings.
///
/// Regression for the vega-weighting convention bug: ~1% normal vols fed to
/// the *lognormal* Black vega collapse every wing weight to the 1e-10 floor,
/// so LM declares convergence at the initial guess (ν=0.3, ρ=0.0) without
/// fitting anything. With Bachelier vega the calibration must recover a
/// synthetic skewed β=0 smile to sub-bp accuracy **unweighted**.
#[test]
fn test_sabr_normal_convention_calibration_reprices_wings_unweighted() {
    // Independent beta-zero skew with alpha=0.0085, nu=0.55, rho=-0.4.
    let forward = 0.03;
    let expiry = 1.0;
    let strikes = [0.01, 0.02, 0.03, 0.04, 0.05];
    let market_vols = [
        0.011799857282631153,
        0.010100789854365763,
        0.008662845833333334,
        0.008123137823687976,
        0.008706449249848636,
    ];
    let calibrated = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 300,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls")
    .calibrate(&SabrCalibrationRequest {
        forward,
        strikes: strikes.to_vec(),
        market_vols: market_vols.to_vec(),
        time_to_expiry: expiry,
        beta: 0.0,
        convention: VolatilityConvention::Normal,
        shift: None,
        mode: SabrFitMode::Pinned {
            alpha_bracket: [1e-10, 1.0],
            alpha_tolerance: 1e-15,
            max_updates: 150,
            quote_tolerance: 1e-12,
        },
        max_abs_quote_error: 1e-10,
        companion_quotes: vec![],
    })
    .expect("normal-convention calibration should succeed")
    .parameters;

    assert!((calibrated.nu() - 0.55).abs() < 1e-6);
    assert!((calibrated.rho() + 0.4).abs() < 1e-6);
    // Unweighted wing repricing: every strike within 0.5 normal bp.
    for (strike, market_vol) in strikes.iter().zip(market_vols.iter()) {
        let fitted = calibrated
            .implied_vol(forward, *strike, expiry, VolatilityConvention::Normal)
            .expect("fitted normal vol should compute");
        assert!(
            (fitted - market_vol).abs() < 5e-5,
            "wing not repriced at strike {strike}: fitted={fitted:.8}, market={market_vol:.8}"
        );
    }
}

/// The χ(z) Taylor series must agree with the exact formula near the series
/// crossover (`|z| ≈ 1e-5`) and through the blend region, for a range of ρ.
/// Guards the c3 = (3ρ²−1)/6 and c4 = ρ(5ρ²−3)/8 coefficients.
#[test]
fn test_chi_series_matches_exact_near_crossover() {
    let cases: Vec<[f64; 4]> =
        serde_json::from_str(include_str!("../tests/sabr_chi.json")).unwrap();
    assert_eq!(cases.len(), 56);
    for [rho, z, exact, ratio] in cases {
        let (actual, actual_ratio) = super::expansion::skew_values(z, rho).unwrap();
        assert!((actual - exact).abs() < 1e-10 * z.abs() + 1e-14);
        assert!((actual_ratio - ratio).abs() < 1e-10);
    }
}

/// At ρ≈−1 the χ(z) limit is ln(1+z), defined only for z > −1. The z ≤ −1
/// domain must be rejected with a clear error (mirroring the ρ≈+1 / z ≥ 1
/// guard) instead of letting a −∞/NaN log propagate to the generic
/// "produced invalid volatility" failure.
#[test]
fn chi_rho_minus_one_rejects_z_at_or_below_minus_one() {
    assert!(
        super::expansion::skew_values(-1.5, -1.0).is_err(),
        "z < -1 at rho=-1 must be a domain error"
    );
    assert!(
        super::expansion::skew_values(-1.0, -1.0).is_err(),
        "z = -1 at rho=-1 must be a domain error"
    );
    // Inside the domain the stable form equals ln(1+z) exactly.
    let chi = super::expansion::skew_values(0.5, -1.0 + f64::EPSILON / 2.0)
        .expect("interior correlation should compute")
        .0;
    assert!(
        (chi - 0.4054651081081644).abs() < 1e-12,
        "rho=-1 chi(0.5) should be ln(1.5), got {chi}"
    );
}

/// Fixed Decimal fractional-β Black quotes using the exact CEV distance:
///   F=0.03, T=2, α=0.02, β=0.5, ν=0.4, ρ=−0.25.
#[test]
fn fractional_beta_smile_matches_independent_exact_cev_reference() {
    let model =
        SabrParameters::new(0.02, 0.5, 0.4, -0.25, None).expect("SABR parameters should be valid");
    let forward = 0.03;
    let expiry = 2.0;

    for (strike, expected) in [
        (0.02, 0.1693288890939756),
        (0.025, 0.1380143353516163),
        (0.035, 0.1113899470523798),
        (0.04, 0.1146268469186855),
    ] {
        let vol = model
            .implied_vol(forward, strike, expiry, VolatilityConvention::Lognormal)
            .expect("smile vol should compute");
        assert!(
            (vol - expected).abs() < 1e-9,
            "Exact CEV β=0.5 mismatch at K={strike}: got {vol:.12}, want {expected:.12}"
        );
    }
}

#[test]
fn beta_near_one_is_not_rounded_and_retains_atm_continuity() {
    let forward = 100.0;
    let t = 2.0;
    let snapped = SabrParameters::new(0.2, 1.0 - 5e-5, 0.4, -0.3, None)
        .expect("SABR parameters should be valid");
    let exact_one =
        SabrParameters::new(0.2, 1.0, 0.4, -0.3, None).expect("SABR parameters should be valid");

    let atm_snapped = snapped
        .implied_vol(forward, forward, t, VolatilityConvention::Lognormal)
        .expect("ATM vol should compute");
    let atm_exact = exact_one
        .implied_vol(forward, forward, t, VolatilityConvention::Lognormal)
        .expect("ATM vol should compute");
    assert!((atm_snapped - atm_exact).abs() > 1e-7);

    let near_atm = snapped
        .implied_vol(
            forward,
            forward * (1.0 + 1e-6),
            t,
            VolatilityConvention::Lognormal,
        )
        .expect("near-ATM vol should compute");
    assert!(
        (atm_snapped - near_atm).abs() < 5e-6,
        "ATM smile discontinuity for fractional β: ATM {atm_snapped} vs K=F(1+1e-6) {near_atm}"
    );
}

#[test]
fn normal_and_shifted_delta_strikes_follow_active_vol_convention() {
    let normal = SabrParameters::new(0.008, 0.0, 0.0, 0.0, None).expect("normal");
    let smile =
        SabrSmile::new(normal, -0.002, 1.0, VolatilityConvention::Normal).expect("valid smile");
    let strike = smile
        .strike_from_atm_delta(0.25, true, 1e-10)
        .expect("normal strike");
    assert!((strike - 0.003395918001568654).abs() < 1e-12);
    let shifted = SabrSmile::new(
        SabrParameters::new(0.2, 1.0, 0.0, 0.0, Some(0.03)).expect("shifted"),
        -0.002,
        1.0,
        VolatilityConvention::ShiftedLognormal { shift: 0.03 },
    )
    .expect("valid smile");
    let unshifted = SabrSmile::new(
        SabrParameters::new(0.2, 1.0, 0.0, 0.0, None).expect("unshifted"),
        0.028,
        1.0,
        VolatilityConvention::Lognormal,
    )
    .expect("valid smile");
    assert!(
        (shifted.strike_from_atm_delta(0.25, true, 1e-10).unwrap() - 0.002691086616604846).abs()
            < 1e-12
    );
    assert!(
        (unshifted.strike_from_atm_delta(0.25, true, 1e-10).unwrap() - 0.032691086616604845).abs()
            < 1e-12
    );
}

#[test]
fn shifted_black_requires_an_explicit_finite_shift_even_at_zero() {
    let forward = 0.03;
    let strikes = [0.025, forward, 0.035];
    let quotes = [
        0.12567486696927202,
        0.11635211674918708,
        0.11501051993957842,
    ];
    let fit = |shift, quote_type| {
        SabrCalibrator::new(SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
        })
        .expect("fit controls")
        .calibrate(&SabrCalibrationRequest {
            forward,
            strikes: strikes.to_vec(),
            market_vols: quotes.to_vec(),
            time_to_expiry: 1.0,
            beta: 0.5,
            convention: quote_type,
            shift,
            mode: SabrFitMode::Free,
            max_abs_quote_error: 1e-4,
            companion_quotes: vec![],
        })
    };
    assert!(fit(None, VolatilityConvention::ShiftedLognormal { shift: 0.0 }).is_err());
    assert!(
        fit(
            Some(f64::NAN),
            VolatilityConvention::ShiftedLognormal { shift: 0.0 }
        )
        .is_err()
    );
    assert!(fit(Some(0.0), VolatilityConvention::Lognormal).is_err());
    assert!(
        fit(
            Some(0.01),
            VolatilityConvention::ShiftedLognormal { shift: 0.02 }
        )
        .is_err()
    );
    let p = SabrParameters::new(0.1, 0.5, 0.3, -0.2, Some(0.)).unwrap();
    assert!(SabrSmile::new(p, forward, 1., VolatilityConvention::Lognormal).is_err());
    let fit = fit(
        Some(0.0),
        VolatilityConvention::ShiftedLognormal { shift: 0.0 },
    )
    .unwrap();
    assert_eq!(fit.parameters.shift(), Some(0.0));
}

#[test]
fn sabr_smile_implied_vol_matches_generate_smile() {
    let params = SabrParameters::new(0.2, 0.5, 0.3, -0.2, None).expect("Valid SABR parameters");
    let smile =
        SabrSmile::new(params, 100.0, 1.0, VolatilityConvention::Lognormal).expect("valid smile");
    let strikes = [80.0, 100.0, 120.0];
    let grid = smile.generate_smile(&strikes).expect("smile");
    for ((strike, vol), expected) in strikes.iter().zip(grid).zip([
        0.03861786331105466,
        0.020138083333333334,
        0.028563920145348875,
    ]) {
        assert!((vol - expected).abs() < 1e-12);
        assert_eq!(smile.implied_vol(*strike).expect("vol"), vol);
    }
    assert!(smile.implied_vol(f64::NAN).is_err());
}

#[test]
fn sabr_arbitrage_report_serializes_its_verdict() {
    let params = SabrParameters::new(0.2, 0.5, 0.3, -0.2, None).expect("Valid SABR parameters");
    let smile =
        SabrSmile::new(params, 100.0, 1.0, VolatilityConvention::Lognormal).expect("valid smile");
    for strikes in [vec![95.0, 100.0], vec![80.0, 90.0, 100.0, 110.0, 120.0]] {
        let result = smile
            .validate_no_arbitrage(&strikes, 0.0)
            .expect("validate");
        assert!(result.status == crate::volatility::arbitrage::ArbitrageStatus::Passed);
        let json = serde_json::to_value(&result).expect("serialize");
        assert_eq!(json["status"], "passed");
        assert!(json.get("passed").is_none());
    }
}

/// Keep direct/prepared bit equality and independently anchor all 126
/// original ATM, close-strike and wing cases, including domain failures.
#[test]
fn sabr_model_implied_volatility_is_bit_stable() {
    type Case = (f64, Option<f64>, f64, f64, f64, Option<f64>);
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../tests/sabr_stability.json")).unwrap();
    assert_eq!(cases.len(), 126);
    for (beta, shift, forward, strike, t, expected) in cases {
        let (model, black) = match shift {
            Some(d) => (
                SabrParameters::new(0.03, beta, 0.45, -0.25, Some(d)),
                VolatilityConvention::ShiftedLognormal { shift: d },
            ),
            None => (
                SabrParameters::new(0.03, beta, 0.45, -0.25, None),
                VolatilityConvention::Lognormal,
            ),
        };
        let model = model.unwrap();
        let quote_type = if beta == 0.0 {
            VolatilityConvention::Normal
        } else {
            black
        };
        let actual = model.implied_vol(forward, strike, t, quote_type);
        let prepared =
            super::expansion::PreparedSabrStrike::new(&model, forward, strike, t, quote_type)
                .and_then(|p| p.evaluate(&model));
        assert_eq!(
            actual
                .as_ref()
                .map(|x| x.to_bits())
                .map_err(ToString::to_string),
            prepared
                .as_ref()
                .map(|x| x.to_bits())
                .map_err(ToString::to_string)
        );
        match expected {
            Some(v) => assert!((actual.unwrap() - v).abs() < 1e-12),
            None => assert!(actual.unwrap_err().to_string().contains("must be positive")),
        }
    }
}

#[test]
fn atm_delta_rejects_lost_coordinates_and_backbone_violations() {
    // Independent represented-strike counterexamples in MODELS-ANALYTIC-15.
    let flat = SabrParameters::new(0.25, 0., 0., 0., None).unwrap();
    let normal = SabrSmile::new(
        flat,
        18_014_398_509_481_984.,
        1.,
        VolatilityConvention::Normal,
    )
    .unwrap();
    assert!(normal.strike_from_atm_delta(0.25, true, 1e-10).is_err());

    let displaced = SabrParameters::new(12., 1., 0., 0., Some(1.)).unwrap();
    let shifted = SabrSmile::new(
        displaced,
        0.,
        1.,
        VolatilityConvention::ShiftedLognormal { shift: 1. },
    )
    .unwrap();
    assert!(shifted.strike_from_atm_delta(1e-20, false, 1e-10).is_err());

    let backbone = SabrParameters::new(0.1, 0.5, 0., 0., None).unwrap();
    let positive = SabrSmile::new(backbone, 0.001, 1., VolatilityConvention::Normal).unwrap();
    assert!(positive.strike_from_atm_delta(0.25, false, 1e-10).is_err());
}
