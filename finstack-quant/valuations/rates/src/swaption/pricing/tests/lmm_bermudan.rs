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
    let (sr, ann) = compute_swap_rate_and_annuity(&forwards, &taus, 0, 3).unwrap();

    // Offline single-curve bootstrap, 2026-12-16. Annual unit
    // accruals, annuity per USD and decimal fixed par rate.
    assert!((ann - 2.810879847604204).abs() < 1e-10);
    assert!((sr - 0.034877422667180046).abs() < 1e-10);
}

#[test]
fn bond_projection_includes_only_unexpired_tenors() {
    let tenors = [0.0, 1.0, 2.0, 3.0];
    // Exact hit: T_1 == t → alive (T_j >= t).
    assert_eq!(first_alive_forward(&tenors, 1.0), 1);
    let tenors_perturbed = [0.0, 0.9999999999999999, 2.0, 3.0];
    assert_eq!(first_alive_forward(&tenors_perturbed, 1.), 2);
    // Genuinely expired tenor is excluded.
    assert_eq!(first_alive_forward(&tenors, 1.5), 2);
}

#[test]
fn test_exercise_aligned_grid() {
    let exercise_times = vec![1.0, 2.0, 3.0];
    let (grid, indices) =
        build_exercise_aligned_grid(&exercise_times, &test_lmm_params(), 4).expect("ok");
    assert!(grid.get_num_steps() >= 4);
    assert_eq!(indices.len(), 3);
    // Every exercise time is an exact critical grid point.
    for (i, &idx) in indices.iter().enumerate() {
        assert_eq!(grid.get_time(idx).unwrap(), exercise_times[i]);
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
        (vec![1.0, 1.00000000005], 4.0, "must coincide"),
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
        assert!(
            grid.get_times().contains(&time),
            "missing model time {time}"
        );
    }
    assert_eq!(grid.get_time(indices[0]).unwrap(), 0.7);
    assert_eq!(grid.get_time(indices[1]).unwrap(), 2.7);
    assert!(
        LmmProcess::new(params)
            .expect("valid LMM")
            .validate_time_grid(&grid)
            .is_ok()
    );
}

#[test]
fn near_tenor_exercise_times_do_not_snap() {
    for time in [0.9999999999999999, 1.0000000000000002] {
        assert_validation_contains(
            build_exercise_aligned_grid(&[time, 2.], &test_lmm_params(), 1),
            "must coincide",
        );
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

fn test_lmm_mc_config() -> Hw1fMcConfig {
    Hw1fMcConfig {
        num_paths: 25_000,
        seed: 42,
        antithetic: true,
        min_steps_between_events: 4,
        basis_degree: 3,
        oos_lsmc: true,
    }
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
            &Hw1fMcConfig {
                oos_lsmc: false,
                ..test_lmm_mc_config()
            },
        ),
        "must coincide with tenor starts",
    );
}

#[test]
fn test_bermudan_price_positive() {
    let params = test_lmm_params();
    let exercise_times = vec![1.0, 2.0, 3.0];
    let strike = 0.025; // ITM payer swaption (forwards ~3-3.6%)
    let df_terminal = 0.886_920_436_717_157_5;
    let config = test_lmm_mc_config();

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
/// forwards and a full ten-column cubic on swap rate and annuity. Offline
/// NumPy SVD and QR projection agree on all stops (MC-24). This in-sample
/// estimator checks the regression rule, not the value of a held-out policy.
#[test]
fn lmm_default_estimate_matches_independent_bermudan_reference() {
    let params = test_lmm_params();
    let df_terminal = 0.886_920_436_717_157_5;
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
        &Hw1fMcConfig {
            oos_lsmc: false,
            min_steps_between_events: 12,
            ..test_lmm_mc_config()
        },
    )
    .expect("default price");
    assert_eq!(estimate.num_paths, 25_000);
    assert_eq!(estimate.num_simulated_paths, 50_000);
    assert!((estimate.mean.amount() - 13_093.003_556_710_286).abs() < 3e-9);
    assert!((estimate.stderr.expect("sampled estimate") - 25.745_101_068_080_785).abs() < 2e-11);
}

#[test]
fn test_bermudan_geq_european() {
    // Bermudan (3 exercise dates) should be >= European (1 exercise date)
    let params = test_lmm_params();
    let strike = 0.030;
    let df_terminal = 0.886_920_436_717_157_5;
    let config = test_lmm_mc_config();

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
    let df_terminal = 0.886_920_436_717_157_5;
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
fn quadratic_policy_requires_six_distinct_eligible_groups() {
    let params = test_lmm_params();
    let df_terminal = 0.886_920_436_717_157_5;
    let swap = LmmBermudanSwap {
        strike: 0.025,
        payer: true,
        notional: 1_000_000.0,
        discount_factor_terminal: df_terminal,
        currency: Currency::USD,
    };
    // Offline Philox/NumPy panel (MC-24). At 12 groups, 12 and 11 rows
    // qualify at the two earlier dates. With five groups neither date can
    // support the six-column fit, so each must freeze continue-only.
    for (num_paths, last, policy) in [
        (12, 9_024.716_397_319_055, 22_580.848_627_842_108),
        (6, 10_811.702_010_224_823, 26_318.288_733_329_173),
        (5, 11_140.267_546_988_198, 11_140.267_546_988_198),
    ] {
        let settings = Hw1fMcConfig {
            num_paths,
            seed: 99,
            basis_degree: 2,
            antithetic: false,
            min_steps_between_events: 12,
            oos_lsmc: false,
        };
        let european =
            price_bermudan_lmm(&params, &[3.0], &swap, &settings).expect("last exercise");
        let bermudan =
            price_bermudan_lmm(&params, &[1.0, 2.0, 3.0], &swap, &settings).expect("Bermudan");
        assert!((european.mean.amount() - last).abs() < 1e-8);
        assert!((bermudan.mean.amount() - policy).abs() < 1e-8);
    }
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
        assert_eq!(path.settlement.map(|v| v.amount()), Some(0.0));
        assert_eq!(path.times.last(), Some(&3.0));
        assert_eq!(path.payoffs.last(), Some(&Some(0.0)));
        assert!(path.states.is_empty() && path.events.is_empty() && path.cashflows.is_empty());
    }
    Ok(())
}

#[test]
fn build_exercise_aligned_grid_honors_explicit_subdivisions_without_monthly_floor() {
    let params = test_lmm_params();
    let (grid_1, idx_1) = build_exercise_aligned_grid(&[1.0, 2.0, 3.0], &params, 1).expect("grid1");
    assert_eq!(grid_1.get_num_steps(), 4, "1 step per annual interval");
    assert_eq!(idx_1, vec![1, 2, 3]);
    let (grid_4, idx_4) = build_exercise_aligned_grid(&[1.0, 2.0, 3.0], &params, 4).expect("grid4");
    assert_eq!(grid_4.get_num_steps(), 16, "4 steps per annual interval");
    assert_eq!(idx_4, vec![4, 8, 12]);
}

#[test]
fn capture_observes_actual_lmm_forward_curves_and_exercise() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let params = test_lmm_params();
    let config = Hw1fMcConfig {
        min_steps_between_events: 12,
        ..test_config(64, true, true)
    };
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
    // Independent terminal-bond ratio estimator, 2026-12-16. Seed 7,
    // monthly predictor-corrector, 64 antithetic pairs with odd pairs
    // held out, NumPy SVD fit on [1,S,A,S²,S·A]. Entries are exercise
    // time, physical exercise value and discounted USD path PV.
    let references = [
        (1.0, 15520.28035728254, 15286.89831091957),
        (1.0, 33908.63728270001, 34050.41735450563),
        (1.0, 2866.32804275471, 2786.51724685001),
        (1.0, 50359.26071971928, 51467.8208234409),
        (1.0, 4547.69820075908, 4428.73242069225),
        (1.0, 47948.14093666876, 48876.28506313553),
        (1.0, 29644.77609153474, 29634.19011780503),
        (1.0, 19330.16761773594, 19115.58662217654),
        (1.0, 20523.28201249451, 20320.70008069778),
        (1.0, 28357.25691802104, 28308.78470272955),
        (1.0, 49000.17369485468, 50008.83759001265),
        (1.0, 3801.98916842716, 3699.52080661524),
        (1.0, 37930.88724374963, 38253.79316411842),
        (1.0, 12145.56814010709, 11920.78636987455),
        (1.0, 18819.76873996342, 18601.07113023863),
        (1.0, 30210.47252988078, 30217.48244417683),
        (1.0, 4622.19066564296, 4501.52305474619),
        (1.0, 47822.03053045455, 48742.72032058017),
        (1.0, 10152.49072433157, 9944.17744276127),
        (1.0, 40421.39699856223, 40873.21230835758),
        (1.0, 19731.55427085038, 19520.10415346955),
        (1.0, 29203.09643881385, 29180.04405886896),
        (1.0, 45341.12819615629, 46090.19496598111),
        (1.0, 6416.85381865343, 6260.96994663839),
        (1.0, 28518.88538773718, 28475.2721612613),
        (1.0, 20367.8103931728, 20163.29836710173),
        (1.0, 34328.75248156954, 34488.67905374378),
        (1.0, 15159.99985231112, 14926.06986957271),
        (1.0, 44703.81208748347, 45412.06635919613),
        (1.0, 6883.50862426762, 6719.44052936234),
        (1.0, 30835.4102350382, 30862.85971137099),
        (1.0, 18255.71383773345, 18032.98803652441),
        (1.0, 21503.4522847913, 21313.55908304501),
        (1.0, 27347.05107110691, 27270.56859030877),
        (1.0, 14715.05905560689, 14481.68996053753),
        (1.0, 34849.78032994373, 35030.34274759549),
        (1.0, 30568.15005816995, 30587.75723923141),
        (1.0, 18476.57928666933, 18254.81611736781),
        (1.0, 24148.77129208061, 24001.62796518189),
        (1.0, 24611.47074123291, 24472.53838428787),
        (1.0, 10196.75846820658, 9988.29677636102),
        (1.0, 40407.900525615, 40857.3301832759),
        (1.0, 29767.1704032054, 29761.15792759103),
        (1.0, 19208.50831594628, 18992.4178967662),
        (1.0, 2022.41890185539, 1964.36534255785),
        (1.0, 51578.33427083863, 52784.76672295712),
        (1.0, 18652.97272147074, 18433.05023512567),
        (1.0, 30397.32185804256, 30410.28873293087),
        (1.0, 16862.60970196533, 16631.94289586517),
        (1.0, 32372.82349485175, 32456.07248888103),
        (1.0, 28845.83191654997, 28813.38535553507),
        (1.0, 20110.31656252611, 19901.93113800068),
        (1.0, 19620.16132668364, 19407.76067461642),
        (1.0, 29321.32110360792, 29301.64161711243),
        (1.0, 25518.41983655692, 25398.99534234565),
        (1.0, 23245.53427699559, 23081.61431154288),
        (1.0, 28469.77967589092, 28426.24659231429),
        (1.0, 20449.61866879951, 20245.04425942716),
        (1.0, 29098.44505268963, 29072.15668494757),
        (1.0, 19827.40297470031, 19616.9567351999),
        (1.0, 18899.11432917034, 18680.82076989322),
        (1.0, 30110.9950270357, 30115.21515346663),
        (3.0, 1304.11941991297, 1204.6211346851),
        (1.0, 56499.85862257161, 58129.6889078766),
    ];
    assert_eq!(paths.paths.len(), references.len());
    for (path, (time, exercise, pv)) in paths.paths.into_iter().zip(references) {
        assert_eq!(
            path.state(0, params.num_forwards),
            Some(params.initial_forwards.as_slice())
        );
        let last = path.events.last().unwrap();
        assert_eq!(path.times.last(), Some(&last.time));
        assert_eq!(last.time, time);
        assert_eq!(last.kind, "exercise");
        assert!((last.exercise.unwrap() - exercise).abs() < 1e-8);
        assert!((path.pv - pv).abs() < 1e-8);
    }
}

#[test]
fn rejects_unsupported_basis_degree_above_three() {
    let params = test_lmm_params();
    let mut config = test_config(16, false, false);
    config.basis_degree = 4;
    let swap = LmmBermudanSwap {
        strike: 0.03,
        payer: true,
        notional: 1_000_000.0,
        discount_factor_terminal: 0.886_920_436_717_157_5,
        currency: Currency::USD,
    };
    assert_validation_contains(
        price_bermudan_lmm(&params, &[1.0, 2.0, 3.0], &swap, &config),
        "basis_degree",
    );
}

#[test]
fn rejects_non_positive_terminal_numeraire() {
    let mut params = test_lmm_params();
    // Valid at t=0 (F_3 + d_3 = 1.5 > 0, 1 + tau*F_3 = 0.5 > 0); high vol with
    // displacement 2.0 drives simulated F_3 below -1/tau = -1.0.
    params.displacements[3] = 2.0;
    params.initial_forwards[3] = -0.5;
    params.vol_values[0][3] = [1.5, 0.0, 0.0];
    let config = test_config(16, false, false);
    let swap = LmmBermudanSwap {
        strike: 0.03,
        payer: true,
        notional: 1_000_000.0,
        discount_factor_terminal: 0.886_920_436_717_157_5,
        currency: Currency::USD,
    };
    assert_validation_contains(
        price_bermudan_lmm(&params, &[1.0, 2.0, 3.0], &swap, &config),
        "numeraire",
    );
}
