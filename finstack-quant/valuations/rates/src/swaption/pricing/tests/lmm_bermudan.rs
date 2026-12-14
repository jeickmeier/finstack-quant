use super::*;

fn test_lmm_params() -> LmmParams {
    LmmParams {
        num_forwards: 4,
        num_factors: 2,
        tenors: vec![0.0, 1.0, 2.0, 3.0, 4.0],
        accrual_factors: vec![1.0, 1.0, 1.0, 1.0],
        displacements: vec![0.005; 4],
        vol_times: vec![],
        vol_values: vec![vec![
            [0.12, 0.04, 0.0],
            [0.11, 0.05, 0.0],
            [0.10, 0.06, 0.0],
            [0.09, 0.07, 0.0],
        ]],
        initial_forwards: vec![0.03, 0.032, 0.034, 0.036],
    }
}

fn test_config(num_paths: usize, antithetic: bool, oos_lsmc: bool) -> Hw1fMcConfig {
    Hw1fMcConfig {
        num_paths,
        seed: 7,
        basis_degree: 2,
        antithetic,
        min_steps_between_events: 1,
        oos_lsmc,
    }
}

fn assert_validation_contains<T: std::fmt::Debug>(result: Result<T>, expected: &str) {
    match result {
        Err(finstack_quant_core::Error::Validation(message)) => assert!(
            message.contains(expected),
            "validation message {message:?} did not contain {expected:?}"
        ),
        other => panic!("expected validation error containing {expected:?}, got {other:?}"),
    }
}

#[test]
fn test_swap_rate_computation() {
    let forwards = vec![0.03, 0.035, 0.04];
    let taus = vec![1.0, 1.0, 1.0];
    let (sr, ann) = compute_swap_rate_and_annuity(&forwards, &taus, 0, 3);

    // Annuity = τ_0 df_1 + τ_1 df_2 + τ_2 df_3
    let df1 = 1.0 / 1.03;
    let df2 = df1 / 1.035;
    let df3 = df2 / 1.04;
    let expected_ann = df1 + df2 + df3;
    assert!((ann - expected_ann).abs() < 1e-10);

    let expected_sr = (1.0 - df3) / expected_ann;
    assert!((sr - expected_sr).abs() < 1e-10);
}

#[test]
fn first_alive_forward_snaps_rounding_error_tenors() {
    let tenors = [0.0, 1.0, 2.0, 3.0];
    // Exact hit: T_1 == t → alive (T_j >= t).
    assert_eq!(first_alive_forward(&tenors, 1.0), 1);
    // Tenor perturbed a rounding error BELOW t must still count as alive.
    let tenors_perturbed = [0.0, 1.0 - 1e-12, 2.0, 3.0];
    assert_eq!(
        first_alive_forward(&tenors_perturbed, 1.0),
        1,
        "a 1e-12 perturbation must not expire the first forward"
    );
    // Genuinely expired tenor is excluded.
    assert_eq!(first_alive_forward(&tenors, 1.5), 2);
}

#[test]
fn test_exercise_aligned_grid() {
    let exercise_times = vec![1.0, 2.0, 3.0];
    let (grid, indices) =
        build_exercise_aligned_grid(&exercise_times, &test_lmm_params(), 4).expect("ok");
    assert!(grid.num_steps() >= 4);
    assert_eq!(indices.len(), 3);
    // Every exercise time is an exact critical grid point.
    for (i, &idx) in indices.iter().enumerate() {
        assert_eq!(grid.time(idx), exercise_times[i]);
    }
}

#[test]
fn exercise_schedule_rejects_invalid_times_without_normalizing() {
    let cases = [
        (Vec::new(), 4.0, "must not be empty"),
        (vec![f64::NAN], 4.0, "must be finite"),
        (vec![f64::INFINITY], 4.0, "must be finite"),
        (vec![0.0], 4.0, "strictly inside"),
        (vec![-0.5], 4.0, "strictly inside"),
        (vec![4.0], 4.0, "strictly inside"),
        (vec![4.5], 4.0, "strictly inside"),
        (vec![1.0, 1.0], 4.0, "duplicates"),
        (vec![1.0, 1.0 + 5e-11], 4.0, "duplicates"),
        (vec![2.0, 1.0], 4.0, "strictly increasing"),
    ];

    for (exercise_times, _maturity, expected) in cases {
        assert_validation_contains(
            build_exercise_aligned_grid(&exercise_times, &test_lmm_params(), 1),
            expected,
        );
    }
}

#[test]
fn exercise_schedule_rejects_invalid_maturity() {
    for maturity in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let mut params = test_lmm_params();
        params.tenors[4] = maturity;
        assert_validation_contains(
            build_exercise_aligned_grid(&[0.5], &params, 1),
            "maturity must be finite and positive",
        );
    }
}

#[test]
fn lmm_grid_includes_unexercised_fixings_and_volatility_knots() {
    let mut params = test_lmm_params();
    params.tenors = vec![0.0, 0.7, 1.6, 2.7, 4.0];
    params.vol_times = vec![0.31, 1.13];
    params.vol_values = vec![params.vol_values[0].clone(); 3];
    let (grid, indices) =
        build_exercise_aligned_grid(&[0.7, 2.7], &params, 1).expect("aligned grid");
    for time in [0.31, 0.7, 1.13, 1.6, 2.7] {
        assert!(grid.times().contains(&time), "missing model time {time}");
    }
    assert_eq!(grid.time(indices[0]), 0.7);
    assert_eq!(grid.time(indices[1]), 2.7);
    assert!(LmmProcess::new(params).validate_time_grid(&grid).is_ok());
}

#[test]
fn near_tenor_exercise_times_use_canonical_model_nodes() {
    for offset in [-1e-12, 1e-12] {
        let mut params = test_lmm_params();
        params.tenors[1] = 1.0 + offset;
        let (grid, indices) = build_exercise_aligned_grid(&[1.0, 2.0], &params, 1)
            .expect("near-tenor exercise must not introduce a tiny interval");
        assert_eq!(grid.time(indices[0]), params.tenors[1]);
        assert_eq!(grid.time(indices[1]), 2.0);
        assert!(!grid.times().contains(&1.0));
        assert!(LmmProcess::new(params).validate_time_grid(&grid).is_ok());
    }
}

#[test]
fn path_config_requires_two_independent_pricing_observations() {
    let invalid = [
        (test_config(usize::MAX, true, false), "exceeds maximum"),
        (test_config(0, false, false), "at least two"),
        (test_config(1, false, false), "at least two"),
        (test_config(2, false, true), "at least two"),
        (test_config(3, false, true), "at least two"),
        (test_config(1, true, false), "at least two"),
        (test_config(3, true, true), "at least two"),
        (
            test_config(MAX_NUM_PATHS / 2 + 1, true, false),
            "exceeds maximum",
        ),
        (
            test_config(MAX_NUM_PATHS + 1, false, false),
            "exceeds maximum",
        ),
    ];
    for (config, expected) in invalid {
        assert_validation_contains(validate_path_config(&config), expected);
    }

    for config in [
        test_config(2, false, false),
        test_config(2, true, false),
        test_config(4, false, true),
        test_config(4, true, true),
    ] {
        assert!(
            validate_path_config(&config).is_ok(),
            "minimum valid configuration should be accepted: {config:?}"
        );
    }
}

#[test]
fn public_pricer_rejects_invalid_path_config_before_simulation() {
    let params = test_lmm_params();
    let config = test_config(0, false, false);
    assert_validation_contains(
        price_bermudan_lmm(
            &params,
            &[1.0],
            &LmmBermudanSwap {
                strike: 0.03,
                payer: true,
                notional: 1_000_000.0,
                discount_factor_terminal: 0.9,
                currency: Currency::USD,
            },
            &config,
        ),
        "at least two independent pricing observations",
    );
}

#[test]
fn lmm_rejects_exercise_between_tenor_starts() {
    let params = test_lmm_params();
    assert_validation_contains(
        price_bermudan_lmm(
            &params,
            &[1.5],
            &LmmBermudanSwap {
                strike: 0.03,
                payer: true,
                notional: 1_000_000.0,
                discount_factor_terminal: 0.9,
                currency: Currency::USD,
            },
            &test_config(2, false, false),
        ),
        "must coincide with tenor starts",
    );
}

#[test]
fn test_bermudan_price_positive() {
    let params = test_lmm_params();
    let exercise_times = vec![1.0, 2.0, 3.0];
    let strike = 0.025; // ITM payer swaption (forwards ~3-3.6%)
    let df_terminal = (-0.03 * 4.0_f64).exp();
    let config = Hw1fMcConfig {
        num_paths: 2500,
        seed: 123,
        basis_degree: 2,
        antithetic: true,
        min_steps_between_events: 4,
        oos_lsmc: false,
    };

    let result = price_bermudan_lmm(
        &params,
        &exercise_times,
        &LmmBermudanSwap {
            strike,
            payer: true,
            notional: 1_000_000.0,
            discount_factor_terminal: df_terminal,
            currency: Currency::USD,
        },
        &config,
    );

    assert!(result.is_ok(), "pricing failed: {result:?}");
    let estimate = result.expect("ok");
    assert!(
        estimate.mean.amount() > 0.0,
        "ITM payer swaption should have positive value: {}",
        estimate.mean.amount()
    );
}

/// The registry prices 25,000 independent antithetic pairs. The reference
/// uses integer Philox, reflected Box–Muller, terminal-measure displaced
/// forwards and a NumPy SVD fit of the co-terminal exercise policy.
#[test]
fn lmm_default_estimate_matches_independent_bermudan_reference() {
    let params = test_lmm_params();
    let df_terminal = (-0.03 * 4.0_f64).exp();
    let estimate = price_bermudan_lmm(
        &params,
        &[1.0, 2.0, 3.0],
        &LmmBermudanSwap {
            strike: 0.030,
            payer: true,
            notional: 1_000_000.0,
            discount_factor_terminal: df_terminal,
            currency: Currency::USD,
        },
        &crate::swaption::lmm_bermudan_mc_config(),
    )
    .expect("default price");
    assert_eq!(estimate.num_paths, 25_000);
    assert_eq!(estimate.num_simulated_paths, 50_000);
    assert!((estimate.mean.amount() - 13_094.093_557_288_317).abs() < 3e-9);
    assert!((estimate.stderr.expect("sampled estimate") - 25.752_437_242_585_245).abs() < 2e-11);
}

#[test]
fn test_bermudan_geq_european() {
    // Bermudan (3 exercise dates) should be >= European (1 exercise date)
    let params = test_lmm_params();
    let strike = 0.030;
    let df_terminal = (-0.03 * 4.0_f64).exp();
    let config = Hw1fMcConfig {
        num_paths: 5000,
        seed: 42,
        basis_degree: 2,
        antithetic: true,
        min_steps_between_events: 4,
        oos_lsmc: false,
    };

    let european = price_bermudan_lmm(
        &params,
        &[1.0],
        &LmmBermudanSwap {
            strike,
            payer: true,
            notional: 1_000_000.0,
            discount_factor_terminal: df_terminal,
            currency: Currency::USD,
        },
        &config,
    )
    .expect("european ok");

    let bermudan = price_bermudan_lmm(
        &params,
        &[1.0, 2.0, 3.0],
        &LmmBermudanSwap {
            strike,
            payer: true,
            notional: 1_000_000.0,
            discount_factor_terminal: df_terminal,
            currency: Currency::USD,
        },
        &config,
    )
    .expect("bermudan ok");

    // Allow for MC noise: Bermudan should be approximately >= European
    let euro_val = european.mean.amount();
    let berm_val = bermudan.mean.amount();
    let tolerance = 3.0
        * (european.stderr.expect("sampled estimate") + bermudan.stderr.expect("sampled estimate"));
    assert!(
        berm_val >= euro_val - tolerance,
        "Bermudan ({berm_val:.2}) should be >= European ({euro_val:.2}) within MC noise"
    );
}

/// Split-sample (out-of-sample) LSMC aggregates over the pricing half
/// only and stays consistent with the in-sample estimate within MC noise.
#[test]
fn test_bermudan_oos_lsmc_uses_pricing_half() {
    let params = test_lmm_params();
    let exercise_times = vec![1.0, 2.0, 3.0];
    let strike = 0.025;
    let df_terminal = (-0.03 * 4.0_f64).exp();
    let base = Hw1fMcConfig {
        num_paths: 8_000,
        seed: 123,
        basis_degree: 2,
        antithetic: false,
        min_steps_between_events: 4,
        oos_lsmc: false,
    };
    let oos = Hw1fMcConfig {
        oos_lsmc: true,
        ..base
    };

    let in_sample = price_bermudan_lmm(
        &params,
        &exercise_times,
        &LmmBermudanSwap {
            strike,
            payer: true,
            notional: 1_000_000.0,
            discount_factor_terminal: df_terminal,
            currency: Currency::USD,
        },
        &base,
    )
    .expect("in-sample ok");
    let out_sample = price_bermudan_lmm(
        &params,
        &exercise_times,
        &LmmBermudanSwap {
            strike,
            payer: true,
            notional: 1_000_000.0,
            discount_factor_terminal: df_terminal,
            currency: Currency::USD,
        },
        &oos,
    )
    .expect("oos ok");

    assert_eq!(in_sample.num_paths, 8_000);
    assert_eq!(out_sample.num_paths, 4_000, "OOS prices on half the paths");
    let tol = 4.0
        * (in_sample.stderr.expect("sampled estimate")
            + out_sample.stderr.expect("sampled estimate"));
    assert!(
        (in_sample.mean.amount() - out_sample.mean.amount()).abs() <= tol,
        "in-sample {} and OOS {} should agree within MC noise {tol}",
        in_sample.mean.amount(),
        out_sample.mean.amount()
    );
}

#[test]
fn sparse_itm_date_retains_continuation_without_lookahead_bias() {
    let params = test_lmm_params();
    let df_terminal = (-0.03 * 4.0_f64).exp();
    let config = Hw1fMcConfig {
        num_paths: 12,
        seed: 99,
        basis_degree: 2,
        antithetic: false,
        min_steps_between_events: 4,
        oos_lsmc: false,
    };
    let swap = LmmBermudanSwap {
        strike: 0.025,
        payer: true,
        notional: 1_000_000.0,
        discount_factor_terminal: df_terminal,
        currency: Currency::USD,
    };
    let euro_last = price_bermudan_lmm(&params, &[3.0], &swap, &config).expect("last exercise");
    let bermudan =
        price_bermudan_lmm(&params, &[1.0, 2.0, 3.0], &swap, &config).expect("sparse itm bermudan");
    assert!(
        (bermudan.mean.amount() - euro_last.mean.amount()).abs() < 1e-8,
        "sparse ITM dates (< num_basis + 10) must keep continuation without lookahead exercise: \
         berm={}, euro_last={}",
        bermudan.mean.amount(),
        euro_last.mean.amount()
    );
}

#[test]
fn capture_lmm_expiry_is_zero_without_economic_events() -> Result<()> {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let params = test_lmm_params();
    let config = test_config(64, true, true);
    let swap = LmmBermudanSwap {
        strike: 10.0,
        payer: true,
        notional: 1_000_000.0,
        discount_factor_terminal: 0.9,
        currency: Currency::USD,
    };
    let request = CaptureRequest {
        paths: Some(PathRequest {
            events: false,
            states: false,
            ..PathRequest::all().with_payoffs()
        }),
        tree: None,
    };
    let (price, capture) = with_capture(Some(&request), || {
        price_bermudan_lmm(&params, &[1., 2., 3.], &swap, &config)
    })?;
    assert_eq!(price.mean.amount(), 0.0);
    for path in capture.expect("requested").paths.expect("paths").paths {
        assert_eq!(path.settlement, Some(0.0));
        assert_eq!(path.times.last(), Some(&3.0));
        assert_eq!(path.payoffs.last(), Some(&Some(0.0)));
        assert!(path.states.is_empty() && path.events.is_empty() && path.cashflows.is_empty());
    }
    Ok(())
}

#[test]
fn capture_observes_actual_lmm_forward_curves_and_exercise() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let params = test_lmm_params();
    let config = test_config(64, true, true);
    let swap = LmmBermudanSwap {
        strike: 0.025,
        payer: true,
        notional: 1_000_000.0,
        discount_factor_terminal: 0.9,
        currency: Currency::USD,
    };
    let price = || price_bermudan_lmm(&params, &[1., 2., 3.], &swap, &config);
    let plain = price().unwrap();
    let request = CaptureRequest {
        paths: Some(PathRequest::all()),
        tree: None,
    };
    let (estimate, result) = with_capture(Some(&request), price).unwrap();
    assert_eq!(estimate.mean, plain.mean);
    assert_eq!(estimate.stderr, plain.stderr);
    let paths = result.unwrap().paths.unwrap();
    assert_eq!(paths.paths.len(), 64);
    for path in paths.paths {
        assert_eq!(
            path.state(0, params.num_forwards),
            Some(params.initial_forwards.as_slice())
        );
        let last = path.events.last().unwrap();
        assert_eq!(path.times.last(), Some(&last.time));
        if last.kind == "exercise" {
            let forwards = path.state(last.step, params.num_forwards).unwrap();
            let bond = pathwise_terminal_numeraire(forwards, &params, last.time);
            assert!((last.exercise.unwrap() / bond * 0.9 - path.pv).abs() < 1e-8);
        } else {
            assert_eq!(last.kind, "expire");
        }
    }
}
