//! Calibration quotes use the independent Decimal exact-CEV expansion.
//! Fit checks compare directly with quoted annual volatilities.
use super::super::parameters::SabrParameters;
use super::calibrator::{
    SabrCalibrationOutcome, SabrCalibrationRequest, SabrCalibrator, SabrFitControls, SabrFitMode,
};
use super::fit::normalized_quote_weights;
use super::multi_start::{axis, compute_sabr_jacobian, free_parameters};
use crate::volatility::VolatilityConvention;
use finstack_quant_core::Error;
use finstack_quant_core::math::scaled::ScaledFloat as Scale;

#[test]
fn sabr_preconditioned_starts_preserve_physical_quartiles() {
    let starts = axis([0.0, 1.0]).expect("open unit interval");
    for (actual, expected) in starts.into_iter().zip([0.25, 0.5, 0.75]) {
        assert!((actual - expected).abs() <= f64::EPSILON);
    }
    assert!(axis([1.0, 1.0_f64.next_up()]).is_err());
}

#[test]
fn sabr_flat_normal_smile_fits_without_rounding_to_the_lower_nu_bound() {
    // Constant annual normal quotes have zero vol of vol. With nu strictly
    // positive the fit may approach the boundary but cannot use it.
    let calibrator = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls");
    let fit = calibrator
        .calibrate(&SabrCalibrationRequest {
            forward: 0.03,
            strikes: vec![0.02, 0.025, 0.03, 0.035, 0.04],
            market_vols: vec![0.01; 5],
            time_to_expiry: 1.0,
            beta: 0.0,
            convention: VolatilityConvention::Normal,
            shift: None,
            mode: SabrFitMode::Free,
            max_abs_quote_error: 1e-6,
            companion_quotes: vec![],
        })
        .expect("interior fit within the native quote tolerance");
    assert!(fit.parameters.nu() > 0.001 && fit.parameters.nu() < 2.0);
    assert!(fit.parameters.rho().abs() < 0.99);
    assert!(fit.max_abs_quote_error <= 1e-6);
}

#[test]
fn sabr_rejects_repeated_original_strikes() {
    for (shift, quote_type) in [
        (None, VolatilityConvention::Lognormal),
        (
            Some(1.0),
            VolatilityConvention::ShiftedLognormal { shift: 1.0 },
        ),
    ] {
        let error = SabrCalibrator::new(SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
        })
        .expect("fit controls")
        .calibrate(&SabrCalibrationRequest {
            forward: 0.02,
            strikes: [0.01, 0.01, 0.03].to_vec(),
            market_vols: [0.2; 3].to_vec(),
            time_to_expiry: 1.0,
            beta: 1.0,
            convention: quote_type,
            shift,
            mode: SabrFitMode::Free,
            max_abs_quote_error: 1e-4,
            companion_quotes: vec![],
        })
        .expect_err("two inputs represent the same strike");
        assert!(error.to_string().contains("distinct"), "{error}");
    }
}

#[test]
fn sabr_shifted_vega_weights_keep_the_original_strike_gap() {
    let shift = 18_014_398_509_481_984.0;
    let template = SabrParameters::new(0.25, 1.0, 0.0, 0.0, Some(shift)).unwrap();
    let weights = normalized_quote_weights(
        1.0,
        &[0.0, 1.0, 2.0],
        &[0.25; 3],
        4.930_380_657_631_324e-32,
        &template,
        VolatilityConvention::ShiftedLognormal { shift },
    )
    .unwrap();
    // Independent 100-digit shifted Black vegas normalized by their sum.
    // Rounded shifted levels alone would give equal weights.
    for (weight, expected) in weights.into_iter().zip([
        2.094_062_536_071_726_7,
        2.688_829_520_449_687_5,
        2.094_062_536_071_726_7,
    ]) {
        assert!((weight.checked_value().unwrap() - expected).abs() <= 5e-14);
    }
}

#[test]
fn sabr_replays_shifted_calibration_with_colliding_rounded_levels() {
    let shift = Some(1.0);
    let convention = VolatilityConvention::ShiftedLognormal { shift: 1.0 };
    let strikes = [0.0, 5.551115123125783e-17, 0.02, 0.1, 0.4];
    // Independent 90-digit Decimal with alpha=.05, beta=.5, nu=.4, rho=-.2.
    let quotes = [
        0.051345556703550156,
        0.051345556703550156,
        0.050104623780288564,
        0.04923345893898144,
        0.06763343613985331,
    ];
    for pinned in [false, true] {
        let fit = SabrCalibrator::new(SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
        })
        .expect("fit controls")
        .calibrate(&SabrCalibrationRequest {
            forward: 0.02,
            strikes: strikes.to_vec(),
            market_vols: quotes.to_vec(),
            time_to_expiry: 1.0,
            beta: 0.5,
            convention,
            shift,
            mode: if pinned {
                SabrFitMode::Pinned {
                    alpha_bracket: [1e-10, 1.0],
                    alpha_tolerance: 1e-15,
                    max_updates: 150,
                    quote_tolerance: 1e-12,
                }
            } else {
                SabrFitMode::Free
            },
            max_abs_quote_error: 1e-8,
            companion_quotes: vec![],
        })
        .unwrap();
        assert_eq!(fit.parameters.shift(), shift);
        for (strike, expected) in strikes.into_iter().zip(quotes) {
            let vol = fit
                .parameters
                .implied_vol(0.02, strike, 1.0, convention)
                .unwrap();
            assert!((vol - expected).abs() <= 1e-8 * expected);
        }
    }
}

#[test]
fn test_sabr_atm_pinning_rejects_missing_observed_forward() {
    let forward = 100.0;
    let expiry = 1.0;
    let strikes = [90.0, 98.0, 102.0, 110.0];
    // alpha 0.20, beta 0.5, nu 0.30, rho -0.25, excluding ATM.
    let market_vols = [
        0.02845289945831763,
        0.021244699521740868,
        0.01957488455885052,
        0.022045394565382903,
    ];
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
            time_to_expiry: expiry,
            beta: 0.5,
            convention: VolatilityConvention::Lognormal,
            shift: None,
            mode: SabrFitMode::Pinned {
                alpha_bracket: [1e-10, 1.0],
                alpha_tolerance: 1e-15,
                max_updates: 150,
                quote_tolerance: 1e-12
            },
            max_abs_quote_error: 1e-4,
            companion_quotes: vec![]
        })
        .is_err()
    );
}

#[test]
fn sabr_jacobian_matches_transformed_residuals() {
    // Decimal central partials at h=1e-20 of the weighted transformed
    // objective. The single rejected row has a negative time correction.
    type Row = (f64, [f64; 3], Option<[f64; 15]>);
    let rows: Vec<Row> =
        serde_json::from_str(include_str!("../../tests/sabr_jacobians.json")).unwrap();
    assert_eq!(rows.len(), 12);
    for (beta, coordinates, expected) in rows {
        let template = SabrParameters::new(0.3, beta, 0.5, 0.0, None).unwrap();
        let convention = if beta == 0.0 {
            VolatilityConvention::Normal
        } else {
            VolatilityConvention::Lognormal
        };
        let strikes = [0.005, 0.009999999, 0.01, 0.010000001, 0.02].map(|k| {
            super::super::expansion::PreparedSabrStrike::new(&template, 0.01, k, 2.0, convention)
                .unwrap()
        });
        let mut jacobian = [0.0; 15];
        let controls = SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
        };
        let p = free_parameters(&template, 1., controls, &coordinates).unwrap();
        let result = compute_sabr_jacobian(
            &strikes,
            &[0.25, 0.5, 1.0, 0.5, 0.25].map(Scale::new),
            &p,
            controls,
            None,
            &mut jacobian,
        );
        match expected {
            Some(row) => {
                result.unwrap();
                for (actual, target) in jacobian.into_iter().zip(row) {
                    assert!(
                        (actual - target).abs() < 2e-8 + 2e-6 * target.abs(),
                        "beta={beta} x={coordinates:?} actual={actual} target={target}"
                    );
                }
            }
            None => {
                let err = result.expect_err("nonpositive Hagan expansion");
                assert!(
                    matches!(err,Error::Internal(ref message) if message.contains("time correction")),
                    "{err}"
                );
            }
        }
    }
}

#[test]
fn prepared_sabr_fits_match_independent_quotes_and_report_work() {
    type Panel = (f64, f64, Option<f64>, f64, Vec<(f64, f64)>, Vec<(f64, f64)>);
    let panels: Vec<Panel> =
        serde_json::from_str(include_str!("../../tests/sabr_fits.json")).unwrap();
    assert_eq!(panels.len(), 6);
    for (beta, alpha, shift, forward, observations, off_grid) in panels {
        let quote_type = if beta == 0.0 {
            VolatilityConvention::Normal
        } else if let Some(shift) = shift {
            VolatilityConvention::ShiftedLognormal { shift }
        } else {
            VolatilityConvention::Lognormal
        };
        let (strikes, quotes): (Vec<_>, Vec<_>) = observations.into_iter().unzip();
        assert_eq!(strikes.len(), 9);
        assert_eq!(off_grid.len(), 41);
        for pinned in [false, true] {
            let calibrator = SabrCalibrator::new(SabrFitControls {
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 2000,
                nu_bounds: [0.001, 2.0],
                rho_bounds: [-0.99, 0.99],
            })
            .expect("fit controls");
            let calibrate = || {
                calibrator
                    .calibrate(&SabrCalibrationRequest {
                        forward,
                        strikes: strikes.to_vec(),
                        market_vols: quotes.to_vec(),
                        time_to_expiry: 2.0,
                        beta,
                        convention: quote_type,
                        shift,
                        mode: if pinned {
                            SabrFitMode::Pinned {
                                alpha_bracket: [1e-10, 1.0],
                                alpha_tolerance: 1e-15,
                                max_updates: 150,
                                quote_tolerance: 1e-12,
                            }
                        } else {
                            SabrFitMode::Free
                        },
                        max_abs_quote_error: 1e-4,
                        companion_quotes: vec![],
                    })
                    .unwrap()
            };
            let fit = calibrate();
            let repeat = calibrate();
            let wire = serde_json::to_string(&fit).unwrap();
            let restored: SabrCalibrationOutcome = serde_json::from_str(&wire).unwrap();
            assert_eq!(serde_json::to_string(&restored).unwrap(), wire);
            assert_eq!(wire, serde_json::to_string(&repeat).unwrap());
            if pinned {
                let mut changed = serde_json::to_value(&fit).unwrap();
                changed["atm_evaluations"] = serde_json::json!(0);
                assert!(serde_json::from_value::<SabrCalibrationOutcome>(changed).is_err());
            }
            assert!(fit.winning_iterations > 0 && fit.winning_iterations <= 2000);
            assert!(
                fit.total_iterations
                    .is_none_or(|n| n >= fit.winning_iterations && n <= 18000)
            );
            assert!(fit.residual_evaluations >= 9);
            assert_eq!(fit.parameters.shift(), shift);
            assert_eq!(fit.parameters.beta(), beta);
            assert!(fit.winning_index < 9);
            assert!((fit.parameters.alpha() - alpha).abs() < 1e-6);
            assert!((fit.parameters.nu() - 0.5).abs() < 1e-6);
            assert!((fit.parameters.rho() + 0.3).abs() < 1e-6);
            assert_eq!(fit.quote_errors.len(), 9);
            assert!(fit.max_abs_quote_error <= 1e-8);

            for ((&strike, &quote), &error) in strikes.iter().zip(&quotes).zip(&fit.quote_errors) {
                let actual = fit
                    .parameters
                    .implied_vol(forward, strike, 2.0, quote_type)
                    .unwrap();
                assert!((actual - quote).abs() <= 1e-8 * quote);
                assert!(error.abs() <= 1e-8 * quote);
                // The reported signed error is exactly the fitted smile's
                // own volatility less the observed quote.
                assert_eq!(error, actual - quote, "signed error at K={strike}");
            }
            for &(strike, expected) in &off_grid {
                let actual = fit
                    .parameters
                    .implied_vol(forward, strike, 2.0, quote_type)
                    .unwrap();
                assert!((actual - expected).abs() < 1e-8 * expected.abs().max(0.01));
            }
        }
    }
}

#[test]
fn free_and_atm_pinned_multi_start_outputs_are_repeatable_and_fit() {
    let forward = 0.03;
    let strikes = [0.02, 0.025, 0.03, 0.035, 0.04];
    let time_to_expiry = 2.0;
    let beta = 0.5;
    // Independent slice from alpha 0.02, nu 0.4 and rho -0.3.
    let market_vols = [
        0.17149520525529774,
        0.13924620708615837,
        0.11776563809474161,
        0.10959626938874582,
        0.11187419041115026,
    ];
    let calibrator = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls");
    let calibrate_free = || {
        calibrator
            .calibrate(&SabrCalibrationRequest {
                forward,
                strikes: strikes.to_vec(),
                market_vols: market_vols.to_vec(),
                time_to_expiry,
                beta,
                convention: VolatilityConvention::Lognormal,
                shift: None,
                mode: SabrFitMode::Free,
                max_abs_quote_error: 1.0e-8,
                companion_quotes: vec![],
            })
            .expect("free-alpha calibration")
    };
    let calibrate_pinned = || {
        calibrator
            .clone()
            .calibrate(&SabrCalibrationRequest {
                forward,
                strikes: strikes.to_vec(),
                market_vols: market_vols.to_vec(),
                time_to_expiry,
                beta,
                convention: VolatilityConvention::Lognormal,
                shift: None,
                mode: SabrFitMode::Pinned {
                    alpha_bracket: [1e-10, 1.0],
                    alpha_tolerance: 1e-15,
                    max_updates: 150,
                    quote_tolerance: 1e-12,
                },
                max_abs_quote_error: 1.0e-8,
                companion_quotes: vec![],
            })
            .expect("ATM-pinned calibration")
    };
    let free_first = calibrate_free();
    let free_second = calibrate_free();
    let pinned_first = calibrate_pinned();
    let pinned_second = calibrate_pinned();

    let assert_repeatable = |first: &SabrCalibrationOutcome, second: &SabrCalibrationOutcome| {
        assert_eq!(first.parameters.alpha(), second.parameters.alpha());
        assert_eq!(first.parameters.beta(), second.parameters.beta());
        assert_eq!(first.parameters.nu(), second.parameters.nu());
        assert_eq!(first.parameters.rho(), second.parameters.rho());
        assert_eq!(first.parameters.shift(), second.parameters.shift());
        assert_eq!(first.total_iterations, second.total_iterations);
        assert_eq!(first.winning_iterations, second.winning_iterations);
        assert_eq!(first.residual_evaluations, second.residual_evaluations);
        assert_eq!(first.winning_start, second.winning_start);
        assert_eq!(first.rejections, second.rejections);
    };
    assert_repeatable(&free_first, &free_second);
    assert_repeatable(&pinned_first, &pinned_second);

    // Reprice every original observation, including the pinned ATM strike.
    for outcome in [&free_first, &pinned_first] {
        assert_eq!(outcome.quote_errors.len(), strikes.len());

        for ((&strike, &quote), &reported) in
            strikes.iter().zip(&market_vols).zip(&outcome.quote_errors)
        {
            let actual = outcome
                .parameters
                .implied_vol(
                    forward,
                    strike,
                    time_to_expiry,
                    VolatilityConvention::Lognormal,
                )
                .unwrap();
            assert!((actual - quote).abs() <= 1e-8 * quote);
            assert!(reported.abs() <= 1e-8 * quote);
            // The reported signed error is exactly the fitted smile's own
            // volatility less the observed quote.
            assert_eq!(reported, actual - quote, "signed error at K={strike}");
        }
        assert!(outcome.max_abs_quote_error <= 1e-8);
        if matches!(outcome.request.mode, SabrFitMode::Free) {
            assert!((outcome.winning_start[0] - 0.020397606856586134).abs() <= 1e-15);
        } else {
            assert!(outcome.pin_solves > 0);
        }
        assert!(outcome.winning_index < 9);
        assert!(outcome.winning_start[1] > 0.001 && outcome.winning_start[1] < 2.);
        assert!(outcome.winning_start[2] > -0.99 && outcome.winning_start[2] < 0.99);
        assert_eq!(outcome.parameters.beta(), beta);
        assert_eq!(outcome.parameters.shift(), None);

        assert!((outcome.parameters.alpha() - 0.02).abs() <= 2e-6);
        assert!((outcome.parameters.nu() - 0.4).abs() <= 5e-4);
        assert!((outcome.parameters.rho() + 0.3).abs() <= 2e-4);
    }
    let pinned_atm = pinned_first
        .parameters
        .implied_vol(
            forward,
            forward,
            time_to_expiry,
            VolatilityConvention::Lognormal,
        )
        .expect("pinned ATM volatility");
    assert!((pinned_atm - market_vols[2]).abs() <= 1e-8);
}

#[test]
fn free_alpha_path_reports_rejected_stalled_starts() {
    let calibrator = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 1,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls");
    let error = calibrator
        .calibrate(&SabrCalibrationRequest {
            forward: 0.03,
            strikes: [0.02, 0.025, 0.03, 0.035, 0.04].to_vec(),
            market_vols: [0.02, 0.015, 0.01, 0.015, 0.02].to_vec(),
            time_to_expiry: 5.0,
            beta: 0.0,
            convention: VolatilityConvention::Lognormal,
            shift: None,
            mode: SabrFitMode::Free,
            max_abs_quote_error: 1.0e-12,
            companion_quotes: vec![],
        })
        .expect_err("one iteration cannot accept this bounded SABR smile");
    let message = error.to_string();

    assert!(message.contains("no deterministic SABR start fits every quote"));
}

#[test]
fn atm_pinned_path_reports_rejected_stalled_starts() {
    let calibrator = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 1,
        nu_bounds: [0.001, 2.0],
        rho_bounds: [-0.99, 0.99],
    })
    .expect("fit controls");
    let error = calibrator
        .calibrate(&SabrCalibrationRequest {
            forward: 0.03,
            strikes: [0.02, 0.025, 0.03, 0.035, 0.04].to_vec(),
            market_vols: [0.02, 0.015, 0.01, 0.015, 0.02].to_vec(),
            time_to_expiry: 5.0,
            beta: 0.0,
            convention: VolatilityConvention::Lognormal,
            shift: None,
            mode: SabrFitMode::Pinned {
                alpha_bracket: [1e-10, 1.0],
                alpha_tolerance: 1e-15,
                max_updates: 150,
                quote_tolerance: 1e-12,
            },
            max_abs_quote_error: 1.0e-12,
            companion_quotes: vec![],
        })
        .expect_err("one iteration cannot accept this bounded ATM-pinned smile");
    let message = error.to_string();

    assert!(message.contains("no deterministic SABR start fits every quote"));
}
#[test]
fn test_solve_alpha_for_atm_round_trips_target_vol() {
    let forward = 100.0;
    let time_to_expiry = 2.0;
    let beta = 0.55;
    let nu = 0.42;
    let rho = -0.18;
    let original_alpha = 0.28;

    let target_atm = 0.03621079882590126;
    let request = SabrCalibrationRequest {
        forward,
        strikes: vec![95., 100., 105.],
        market_vols: vec![0.04, target_atm, 0.04],
        time_to_expiry,
        beta,
        convention: VolatilityConvention::Lognormal,
        shift: None,
        mode: SabrFitMode::Pinned {
            alpha_bracket: [1e-10, 1.0],
            alpha_tolerance: 1e-15,
            max_updates: 150,
            quote_tolerance: 1e-12,
        },
        max_abs_quote_error: 1e-4,
        companion_quotes: vec![],
    };
    let fit = super::fit::PreparedSabrFit::new(
        &request,
        SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
        },
    )
    .unwrap();
    let solved_alpha = fit.pin(nu, rho).expect("alpha solve should succeed");

    let solved = SabrParameters::new(solved_alpha, beta, nu, rho, None)
        .expect("solved params should be valid");
    let solved_atm = solved
        .implied_vol(
            forward,
            forward,
            time_to_expiry,
            VolatilityConvention::Lognormal,
        )
        .expect("ATM vol should compute");

    assert!((solved_alpha - original_alpha).abs() < 1e-8);
    assert!((solved_atm - target_atm).abs() < 1e-10);
}

#[test]
fn complete_slice_checks_companions_and_restored_evidence() {
    // Independent exact CEV quotes, deliberately ordered by neither strike nor volatility.
    let request = SabrCalibrationRequest {
        forward: 0.03,
        strikes: vec![0.04, 0.02, 0.03, 0.025, 0.035],
        market_vols: vec![
            0.11187419041115026,
            0.17149520525529774,
            0.11776563809474161,
            0.13924620708615837,
            0.10959626938874582,
        ],
        time_to_expiry: 2.,
        beta: 0.5,
        convention: VolatilityConvention::Lognormal,
        shift: None,
        mode: SabrFitMode::Free,
        max_abs_quote_error: 1e-8,
        companion_quotes: vec![],
    };
    let calibrator = SabrCalibrator::new(SabrFitControls {
        residual_tolerance: 1e-12,
        step_tolerance: 1e-12,
        max_iterations: 2000,
        nu_bounds: [0.001, 2.],
        rho_bounds: [-0.99, 0.99],
    })
    .unwrap();
    let outcome = calibrator.calibrate(&request).unwrap();
    assert_eq!(outcome.request, request);
    assert_eq!(outcome.quote_errors.len(), 5);
    assert!(outcome.max_abs_quote_error <= 1e-8);
    // A companion 5e-9 below the exact CEV ATM has the largest error.
    // The 1e-12 margin covers numerical convergence on the original panel.
    let companion = SabrCalibrationRequest {
        companion_quotes: vec![(0.03, 0.11776563309474161)],
        ..request.clone()
    };
    let outcome = calibrator.calibrate(&companion).unwrap();
    assert!((outcome.max_abs_quote_error - 5e-9).abs() < 1e-12);
    let mut wire = serde_json::to_value(&outcome).unwrap();
    serde_json::from_value::<SabrCalibrationOutcome>(wire.clone()).unwrap();
    for (field, value) in [
        ("weighted_norm", serde_json::json!(12.0)),
        ("max_abs_quote_error", serde_json::json!(1e-8)),
        (
            "quote_errors",
            serde_json::json!([1e-10, 0.0, 0.0, 0.0, 0.0]),
        ),
    ] {
        let mut changed = wire.clone();
        changed[field] = value;
        let error = serde_json::from_value::<SabrCalibrationOutcome>(changed).unwrap_err();
        assert!(
            error.to_string().contains("reported evidence disagree"),
            "{field}: {error}"
        );
    }
    let mut changed = wire.clone();
    changed["winning_start"][0] = serde_json::json!(0.1);
    assert!(serde_json::from_value::<SabrCalibrationOutcome>(changed).is_err());
    let mut changed = wire.clone();
    changed["termination"] = serde_json::json!("MaxIterations");
    changed["winning_iterations"] = serde_json::json!(0);
    changed["accepted_steps"] = serde_json::json!(0);
    assert!(serde_json::from_value::<SabrCalibrationOutcome>(changed).is_err());
    wire["quote_errors"] = serde_json::json!([0.0]);
    assert!(serde_json::from_value::<SabrCalibrationOutcome>(wire).is_err());

    let inconsistent = SabrCalibrationRequest {
        companion_quotes: vec![(0.03, 0.15)],
        ..request
    };
    assert!(matches!(
        calibrator.calibrate(&inconsistent),
        Err(Error::Calibration { .. })
    ));
}

#[test]
fn pin_rejects_a_turning_atm_branch_even_with_positive_endpoints() {
    // At beta=0.5 in Normal units the cubic term is negative, so the
    // upper endpoint can retain positive variance on a decreasing branch.
    let model = SabrParameters::new(1., 0.5, 0., 0., None).unwrap();
    let atm = super::super::expansion::PreparedSabrStrike::new(
        &model,
        1.,
        1.,
        1.,
        VolatilityConvention::Normal,
    )
    .unwrap();
    assert!(atm.check_pin_branch(0.1, 4., 0., 0.).is_err());
}
