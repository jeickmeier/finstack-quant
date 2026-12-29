//! Calibration quotes use the independent Decimal exact-CEV expansion.
//! Fit checks compare directly with quoted annual volatilities.
use super::super::parameters::SabrParameters;
use super::calibrator::{SabrCalibrationOutcome, SabrCalibrator};
use super::fit::normalized_quote_weights;
use super::multi_start::{
    compute_sabr_jacobian, sabr_termination_is_acceptable, select_sabr_start,
};
use finstack_quant_core::Error;
use finstack_quant_core::market_data::surfaces::VolQuoteType;
use finstack_quant_core::math::solver_multi::LmSolution;

#[test]
fn sabr_rejects_repeated_original_strikes() {
    for (shift, quote_type) in [
        (None, VolQuoteType::BlackLognormal),
        (Some(1.0), VolQuoteType::ShiftedBlackLognormal),
    ] {
        let error = SabrCalibrator::new()
            .with_shift(shift)
            .unwrap()
            .calibrate(0.02, &[0.01, 0.01, 0.03], &[0.2; 3], 1.0, 1.0, quote_type)
            .expect_err("two inputs represent the same strike");
        assert!(error.to_string().contains("distinct"), "{error}");
    }
}

#[test]
fn sabr_shifted_vega_weights_keep_the_original_strike_gap() {
    let shift = 18_014_398_509_481_984.0;
    let template = SabrParameters::shifted_lognormal(0.25, 0.0, 0.0, shift).unwrap();
    let weights = normalized_quote_weights(
        1.0,
        &[0.0, 1.0, 2.0],
        &[0.25; 3],
        4.930_380_657_631_324e-32,
        &template,
        VolQuoteType::ShiftedBlackLognormal,
    )
    .unwrap();
    // Independent 100-digit shifted Black vegas normalized by their sum.
    // Rounded shifted levels alone would give equal weights.
    for (weight, expected) in weights.into_iter().zip([
        2.094_062_536_071_726_7,
        2.688_829_520_449_687_5,
        2.094_062_536_071_726_7,
    ]) {
        assert!((weight - expected).abs() <= 5e-14);
    }
}

#[test]
fn sabr_replays_shifted_calibration_with_colliding_rounded_levels() {
    let shift = Some(1.0);
    let convention = VolQuoteType::ShiftedBlackLognormal;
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
        let fit = SabrCalibrator::high_precision()
            .with_atm_pinning(pinned)
            .with_shift(shift)
            .unwrap()
            .calibrate(0.02, &strikes, &quotes, 1.0, 0.5, convention)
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
fn test_sabr_atm_pinning_interpolates_when_grid_lacks_forward() {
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
    // Interpolation supplies an approximate ATM target, so pinning it perturbs
    // the original exact smile. Require explicit acceptance of that quote error.
    assert!(
        SabrCalibrator::new()
            .with_atm_pinning(true)
            .calibrate(
                forward,
                &strikes,
                &market_vols,
                expiry,
                0.5,
                VolQuoteType::BlackLognormal
            )
            .is_err()
    );
    let calibrated_atm = SabrCalibrator::new()
        .find_atm_vol(forward, &strikes, &market_vols)
        .expect("interpolated ATM quote");
    // Independently interpolated total variance between strikes 98 and 102.
    assert!((calibrated_atm - 0.020426861766573212).abs() < 1e-14);
}

use finstack_quant_core::math::solver_multi::{LmStats, LmTerminationReason};

#[test]
fn sabr_acceptance_requires_finite_residual_within_tolerance() {
    let tolerance = 1.0e-4;
    assert!(!sabr_termination_is_acceptable(
        LmTerminationReason::ConvergedResidualNorm,
        1.0e-3,
        tolerance
    ));
    assert!(!sabr_termination_is_acceptable(
        LmTerminationReason::ConvergedResidualNorm,
        f64::NAN,
        tolerance
    ));
    assert!(sabr_termination_is_acceptable(
        LmTerminationReason::ConvergedResidualNorm,
        1.0e-5,
        tolerance
    ));
    assert!(sabr_termination_is_acceptable(
        LmTerminationReason::StepTooSmall,
        1.0e-5,
        tolerance
    ));
    assert!(!sabr_termination_is_acceptable(
        LmTerminationReason::MaxIterations,
        1.0e-5,
        tolerance
    ));
    assert!(!sabr_termination_is_acceptable(
        LmTerminationReason::DampingLimit,
        1.0e-5,
        tolerance
    ));
}

#[test]
fn deterministic_runner_filters_before_selection_and_retains_rejections() {
    // Input records exercise selection only. End-to-end tests below use
    // the production optimizer and all nine deterministic starts.
    let rejected = LmSolution {
        params: vec![0.02, 0.15, -0.6],
        stats: LmStats {
            iterations: 2,
            accepted_steps: 2,
            residual_evals: 3,
            jacobian_evals: 2,
            termination_reason: LmTerminationReason::MaxIterations,
            final_residual_norm: 1e-2,
            last_step_norm: Some(0.0),
            last_lambda: Some(1.0),
        },
    };
    let accepted = LmSolution {
        params: vec![0.02, 0.4, 0.0],
        stats: LmStats {
            iterations: 3,
            accepted_steps: 3,
            residual_evals: 4,
            jacobian_evals: 3,
            termination_reason: LmTerminationReason::ConvergedResidualNorm,
            final_residual_norm: 1e-5,
            last_step_norm: Some(0.0),
            last_lambda: Some(1.0),
        },
    };
    let result = select_sabr_start(
        [
            ([0.02, 0.15, -0.6], (Ok(rejected), 3)),
            ([0.02, 0.4, 0.0], (Ok(accepted), 4)),
        ],
        1e-4,
        "SABR",
        0.5,
        |s| s.params.as_slice().try_into().ok(),
    )
    .unwrap();
    assert_eq!(result.outcome.winning_start, [0.02, 0.4, 0.0]);
    assert_eq!(result.outcome.residual_evaluations, 7);
    assert_eq!(result.outcome.parameters.alpha, 0.02);
    assert_eq!(result.outcome.parameters.nu, 0.4);
    assert_eq!(result.outcome.parameters.rho, 0.0);
    assert_eq!(result.rejected.rejected_starts, 1);
    assert_eq!(result.rejected.solver_failures, 0);
    assert!(matches!(
        result.rejected.best_rejected,
        Some((score, LmTerminationReason::MaxIterations, 2))
            if score == 1.0e-2
    ));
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
        let template = SabrParameters::new(0.3, beta, 0.5, 0.0).unwrap();
        let convention = if beta == 0.0 {
            VolQuoteType::Normal
        } else {
            VolQuoteType::BlackLognormal
        };
        let strikes = [0.005, 0.009999999, 0.01, 0.010000001, 0.02].map(|k| {
            super::super::expansion::PreparedSabrStrike::new(&template, 0.01, k, 2.0, convention)
                .unwrap()
        });
        let mut jacobian = [0.0; 15];
        let result = compute_sabr_jacobian(
            &strikes,
            &[0.25, 0.5, 1.0, 0.5, 0.25],
            &template,
            &coordinates,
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
            VolQuoteType::Normal
        } else if shift.is_some() {
            VolQuoteType::ShiftedBlackLognormal
        } else {
            VolQuoteType::BlackLognormal
        };
        let (strikes, quotes): (Vec<_>, Vec<_>) = observations.into_iter().unzip();
        assert_eq!(strikes.len(), 9);
        assert_eq!(off_grid.len(), 41);
        for pinned in [false, true] {
            let calibrator = SabrCalibrator::new()
                .with_atm_pinning(pinned)
                .with_shift(shift)
                .unwrap();
            let calibrate = || {
                calibrator
                    .calibrate(forward, &strikes, &quotes, 2.0, beta, quote_type)
                    .unwrap()
            };
            let fit = calibrate();
            let repeat = calibrate();
            assert_eq!(
                serde_json::to_string(&fit).unwrap(),
                serde_json::to_string(&repeat).unwrap()
            );
            assert!(fit.winning_iterations > 0 && fit.winning_iterations <= 2000);
            assert!(
                fit.total_iterations >= fit.winning_iterations && fit.total_iterations <= 18000
            );
            assert!(fit.residual_evaluations >= 9);
            assert_eq!(fit.parameters.shift(), shift);
            assert_eq!(fit.parameters.beta, beta);
            assert!(fit.parameters_at_bounds.is_empty());
            assert!((fit.parameters.alpha - alpha).abs() < 1e-6);
            assert!((fit.parameters.nu - 0.5).abs() < 1e-6);
            assert!((fit.parameters.rho + 0.3).abs() < 1e-6);
            assert_eq!(fit.quote_errors.len(), 9);
            assert!(fit.max_relative_quote_error <= 1e-8);
            let mut max_relative_error = 0.0_f64;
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
                max_relative_error = max_relative_error.max(error.abs() / quote);
            }
            // The reported maximum is the largest reported relative error.
            assert_eq!(fit.max_relative_quote_error, max_relative_error);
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
fn deterministic_runner_counts_failed_rejected_and_tied_attempts() {
    // The 999 internal residuals distinguish solver statistics from
    // actual objective invocations. The incomplete parameter vector
    // cannot be reconstructed and the accepted scores tie.
    let converged = |params: Vec<f64>| LmSolution {
        params,
        stats: LmStats {
            iterations: 2,
            accepted_steps: 2,
            residual_evals: 999,
            jacobian_evals: 1,
            termination_reason: LmTerminationReason::ConvergedResidualNorm,
            final_residual_norm: 1e-5,
            last_step_norm: Some(0.0),
            last_lambda: Some(1.0),
        },
    };
    let attempts = [
        (
            [0.02, 0.15, -0.6],
            (Err(Error::Validation("solver failure".into())), 5),
        ),
        ([0.02, 0.4, 0.0], (Ok(converged(vec![0.02, 0.4, 0.0])), 6)),
        ([0.02, 0.9, 0.6], (Ok(converged(vec![0.02, 0.9])), 9)),
        ([0.02, 0.4, 0.6], (Ok(converged(vec![0.02, 0.4, 0.6])), 12)),
    ];
    let result = select_sabr_start(attempts, 1e-4, "SABR", 0.5, |s| {
        s.params.as_slice().try_into().ok()
    })
    .unwrap();
    assert_eq!(result.outcome.residual_evaluations, 32);
    assert_eq!(
        result.outcome.winning_start,
        [0.02, 0.4, 0.0],
        "strict score ties retain first"
    );
    assert_eq!(result.outcome.total_iterations, 6);
    assert_eq!(result.outcome.winning_iterations, 2);
    assert_eq!(result.rejected.solver_failures, 1);
    assert_eq!(result.rejected.rejected_starts, 1);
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
    let calibrator = SabrCalibrator::new().with_tolerance(1.0e-8);
    let calibrate_free = || {
        calibrator
            .calibrate(
                forward,
                &strikes,
                &market_vols,
                time_to_expiry,
                beta,
                VolQuoteType::BlackLognormal,
            )
            .expect("free-alpha calibration")
    };
    let calibrate_pinned = || {
        calibrator
            .clone()
            .with_atm_pinning(true)
            .calibrate(
                forward,
                &strikes,
                &market_vols,
                time_to_expiry,
                beta,
                VolQuoteType::BlackLognormal,
            )
            .expect("ATM-pinned calibration")
    };
    let free_first = calibrate_free();
    let free_second = calibrate_free();
    let pinned_first = calibrate_pinned();
    let pinned_second = calibrate_pinned();

    let assert_repeatable = |first: &SabrCalibrationOutcome, second: &SabrCalibrationOutcome| {
        assert_eq!(first.parameters.alpha, second.parameters.alpha);
        assert_eq!(first.parameters.beta, second.parameters.beta);
        assert_eq!(first.parameters.nu, second.parameters.nu);
        assert_eq!(first.parameters.rho, second.parameters.rho);
        assert_eq!(first.parameters.shift, second.parameters.shift);
        assert_eq!(first.total_iterations, second.total_iterations);
        assert_eq!(first.winning_iterations, second.winning_iterations);
        assert_eq!(first.residual_evaluations, second.residual_evaluations);
        assert_eq!(first.winning_start, second.winning_start);
        assert_eq!(first.parameters_at_bounds, second.parameters_at_bounds);
    };
    assert_repeatable(&free_first, &free_second);
    assert_repeatable(&pinned_first, &pinned_second);

    // Reprice every original observation, including the pinned ATM strike.
    for outcome in [&free_first, &pinned_first] {
        assert_eq!(outcome.quote_errors.len(), strikes.len());
        let mut max_relative_error = 0.0_f64;
        for ((&strike, &quote), &reported) in
            strikes.iter().zip(&market_vols).zip(&outcome.quote_errors)
        {
            let actual = outcome
                .parameters
                .implied_vol(
                    forward,
                    strike,
                    time_to_expiry,
                    VolQuoteType::BlackLognormal,
                )
                .unwrap();
            assert!((actual - quote).abs() <= 1e-8 * quote);
            assert!(reported.abs() <= 1e-8 * quote);
            // The reported signed error is exactly the fitted smile's own
            // volatility less the observed quote.
            assert_eq!(reported, actual - quote, "signed error at K={strike}");
            max_relative_error = max_relative_error.max(reported.abs() / quote);
        }
        assert!(outcome.max_relative_quote_error <= 1e-8);
        // The reported maximum is the largest reported relative error.
        assert_eq!(outcome.max_relative_quote_error, max_relative_error);
        // Leading ATM alpha, with nu and rho on the nine-start lattice.
        assert!((outcome.winning_start[0] - 0.020397606856586134).abs() <= 1e-15);
        assert!([0.15, 0.4, 0.9].contains(&outcome.winning_start[1]));
        assert!([-0.6, 0.0, 0.6].contains(&outcome.winning_start[2]));
        assert_eq!(outcome.parameters.beta, beta);
        assert_eq!(outcome.parameters.shift, None);
        assert!(outcome.parameters_at_bounds.is_empty());
        assert!((outcome.parameters.alpha - 0.02).abs() <= 2e-6);
        assert!((outcome.parameters.nu - 0.4).abs() <= 5e-4);
        assert!((outcome.parameters.rho + 0.3).abs() <= 2e-4);
    }
    let atm_vol = calibrator
        .find_atm_vol(forward, &strikes, &market_vols)
        .unwrap();
    assert!((atm_vol - market_vols[2]).abs() < 1e-14);
    let pinned_atm = pinned_first
        .parameters
        .implied_vol(
            forward,
            forward,
            time_to_expiry,
            VolQuoteType::BlackLognormal,
        )
        .expect("pinned ATM volatility");
    assert!((pinned_atm - market_vols[2]).abs() <= 1e-8);
}

#[test]
fn free_alpha_path_reports_rejected_stalled_starts() {
    let calibrator = SabrCalibrator::new()
        .with_tolerance(1.0e-12)
        .with_max_iterations(1);
    let error = calibrator
        .calibrate(
            0.03,
            &[0.02, 0.025, 0.03, 0.035, 0.04],
            &[0.02, 0.015, 0.01, 0.015, 0.02],
            5.0,
            0.0,
            VolQuoteType::BlackLognormal,
        )
        .expect_err("one iteration cannot accept this bounded SABR smile");
    let message = error.to_string();

    assert!(message.contains("no deterministic SABR start fits every quote"));
    assert!(message.contains("relative tolerance 1.0e-12"));
    assert!(message.contains("raise the calibrator's tolerance"));
    assert!(message.contains("rejected_starts="));
}

#[test]
fn atm_pinned_path_reports_rejected_stalled_starts() {
    let calibrator = SabrCalibrator::new()
        .with_tolerance(1.0e-12)
        .with_max_iterations(1);
    let error = calibrator
        .with_atm_pinning(true)
        .calibrate(
            0.03,
            &[0.02, 0.025, 0.03, 0.035, 0.04],
            &[0.02, 0.015, 0.01, 0.015, 0.02],
            5.0,
            0.0,
            VolQuoteType::BlackLognormal,
        )
        .expect_err("one iteration cannot accept this bounded ATM-pinned smile");
    let message = error.to_string();

    assert!(message.contains("no deterministic ATM-pinned SABR start fits every quote"));
    assert!(message.contains("raise the calibrator's tolerance"));
    assert!(message.contains("rejected_starts="));
}
