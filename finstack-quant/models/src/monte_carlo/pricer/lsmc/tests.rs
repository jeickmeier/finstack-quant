use super::*;
use crate::capture::{CaptureRequest, PathRequest, with_capture};
use crate::monte_carlo::simulate::TimeGridSpec;
use crate::types::{OptionMarketParams, OptionType};
use finstack_quant_core::currency::Currency;

fn settings() -> LsmcSettings {
    LsmcSettings {
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 8,
        },
        exercise_at_start: true,
        training_paths: 2048,
        num_paths: 2048,
        seed: 42,
        antithetic: true,
        use_parallel: false,
        basis_degree: 2,
        rank_tolerance: 1e-10,
        max_iterations: 100,
        currency: Currency::USD,
    }
}

/// Omitted numerical settings read the documented defaults, `new` gives the
/// same settings, and only the contract terms are required.
#[test]
fn omitted_numerical_settings_take_the_documented_defaults() {
    let contract = serde_json::json!({
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 50},
        "exercise_at_start": true,
        "currency": "USD",
    });
    let settings: LsmcSettings = serde_json::from_value(contract.clone()).unwrap();
    let wire = serde_json::to_value(&settings).unwrap();
    assert_eq!(
        wire,
        serde_json::json!({
            "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 50},
            "exercise_at_start": true,
            "training_paths": 20_000,
            "num_paths": 20_000,
            "seed": "42",
            "antithetic": true,
            "use_parallel": cfg!(not(target_arch = "wasm32")),
            "basis_degree": 3,
            "rank_tolerance": 1e-10,
            "max_iterations": 100,
            "currency": "USD",
        })
    );
    let built = LsmcSettings::new(
        TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 50,
        },
        true,
        Currency::USD,
    );
    assert_eq!(serde_json::to_value(built).unwrap(), wire);
    LsmcPricer::new(settings).unwrap();
    for term in ["time_grid", "exercise_at_start", "currency"] {
        let mut incomplete = contract.clone();
        incomplete.as_object_mut().unwrap().remove(term);
        let error = serde_json::from_value::<LsmcSettings>(incomplete).unwrap_err();
        assert!(error.to_string().contains(term), "{error}");
    }
}

fn put() -> OptionMarketParams {
    OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.0,
        volatility: 0.2,
        time_to_expiry: 1.0,
        option_type: OptionType::Put,
    }
}

/// Monthly put, 5,000 antithetic pairs per stage: legs in the money, pairs with
/// such a leg and exercised training legs on each date. The counts come from
/// NumPy on the same normals, with `Polynomial.fit` on the in-the-money legs.
#[test]
fn exercise_counts_match_an_independent_quadratic_regression() {
    let result = LsmcPricer::new(LsmcSettings {
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 12,
        },
        exercise_at_start: false,
        training_paths: 5000,
        num_paths: 5000,
        ..settings()
    })
    .unwrap()
    .price_american(&OptionMarketParams {
        dividend_yield: 0.02,
        ..put()
    })
    .unwrap();
    let counts: Vec<_> = result
        .exercise_boundary
        .iter()
        .map(|p| [p.step, p.itm_paths, p.itm_groups, p.exercised_paths])
        .collect();
    assert_eq!(
        counts,
        [
            [1, 4948, 4948, 10],
            [2, 4928, 4928, 0],
            [3, 4901, 4901, 452],
            [4, 4893, 4893, 484],
            [5, 4854, 4854, 1021],
            [6, 4842, 4842, 907],
            [7, 4848, 4848, 1164],
            [8, 4839, 4839, 1717],
            [9, 4820, 4820, 2027],
            [10, 4826, 4826, 2075],
            [11, 4822, 4822, 2745],
        ]
    );
}

// The host bindings turn this kind into the documented `ValueError`.
#[test]
fn an_exhausted_iteration_budget_is_a_validation_error() {
    let pricer = LsmcPricer::new(LsmcSettings {
        max_iterations: 1,
        ..settings()
    })
    .unwrap();
    let error = pricer.price_american(&put()).unwrap_err();
    assert_eq!(error.kind(), finstack_quant_core::ErrorKind::Validation);
    assert!(error.to_string().contains("did not converge"), "{error}");
}

#[test]
fn reject_oversize_dimensions_and_invalid_controls_before_simulation() {
    for degree in [5, 10_000, usize::MAX] {
        assert!(
            LsmcPricer::new(LsmcSettings {
                basis_degree: degree,
                ..settings()
            })
            .is_err()
        );
    }
    for tolerance in [f64::NAN, 0.0, 1.0] {
        assert!(
            LsmcPricer::new(LsmcSettings {
                rank_tolerance: tolerance,
                ..settings()
            })
            .is_err()
        );
    }
    for settings in [
        LsmcSettings {
            max_iterations: 0,
            ..settings()
        },
        LsmcSettings {
            num_paths: 1,
            ..settings()
        },
        LsmcSettings {
            training_paths: 1,
            ..settings()
        },
        LsmcSettings {
            training_paths: 2_500_000,
            basis_degree: 4,
            ..settings()
        },
        LsmcSettings {
            num_paths: 10_000_000,
            ..settings()
        },
        LsmcSettings {
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: usize::MAX,
            },
            ..settings()
        },
    ] {
        assert!(LsmcPricer::new(settings).is_err());
    }
}

#[test]
fn origin_exercises_only_for_a_strict_win() {
    for (immediate, values, expected) in [
        (0.0, [0.0, 0.0], false),
        (10.0, [5.0, 15.0], false),
        (10.0, [4.0, 15.0], true),
        (10.0, [6.0, 15.0], false),
    ] {
        assert_eq!(
            engine::origin_decision(immediate, &values, false)
                .unwrap()
                .0,
            expected
        );
    }
    assert_eq!(
        engine::origin_decision(10.0, &[0.0, 10.0, 10.0, 20.0], true).unwrap(),
        (false, Some(10.))
    );
}

#[test]
fn sparse_gate_counts_pairs_once_and_intercept_requires_no_svd() {
    let pricer = LsmcPricer::new(LsmcSettings {
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 2,
        },
        exercise_at_start: false,
        training_paths: 2,
        basis_degree: 2,
        ..settings()
    })
    .unwrap();
    let market = OptionMarketParams {
        spot: 20.0,
        ..put()
    };
    let point = &pricer.price_american(&market).unwrap().exercise_boundary[0];
    assert_eq!((point.itm_groups, point.itm_paths), (2, 4));
    assert!(point.continue_only);
    assert!(point.continuation_coeffs.is_empty());
    let intercept = LsmcPricer::new(LsmcSettings {
        basis_degree: 0,
        ..pricer.settings().clone()
    })
    .unwrap();
    let point = &intercept.price_american(&market).unwrap().exercise_boundary[0];
    assert!(!point.continue_only);
    assert_eq!(point.continuation_coeffs.len(), 1);
    assert_eq!(point.rank_ratio, None);
}

#[test]
fn dense_fit_preserves_scaled_quadratic_and_rejects_rank_loss() {
    let spots = [50., 60., 70., 80., 90.];
    // Independent quadratic data in relative moneyness, with coefficients
    // 4, 3 and 2. NumPy SVD on the column-normalized matrix gives the
    // rank ratio below. Check admission on both sides of that ratio.
    let responses = [3.0, 3.12, 3.28, 3.48, 3.72];
    let fit = |settings: &LsmcSettings, spots: &[f64], y: &[f64]| {
        ExerciseBoundaryPoint::fit(settings, 1, 0.5, 100., spots.len(), spots, y)
    };
    let mut config = settings();
    let point = fit(&config, &spots, &responses).unwrap();
    assert_eq!(point.column_scales, [1., 0.5, 0.25]);
    assert!((point.rank_ratio.unwrap() - 0.03280671640360793).abs() < 1e-14);
    for (spot, expected) in [(20., 2.88), (56., 3.0672), (80., 3.48), (99., 3.9702)] {
        assert!((point.continuation(spot, 100.).unwrap() - expected).abs() < 1e-11);
    }
    let zero = fit(&config, &spots, &[0.; 5]).unwrap();
    assert_eq!(zero.continuation(20., 100.).unwrap(), 0.);
    assert!(zero.rank_ratio.is_some());
    assert!(fit(&config, &[80.; 5], &[0.; 5]).is_err());
    config.rank_tolerance = 0.0328067164035;
    assert!(fit(&config, &spots, &responses).is_ok());
    config.rank_tolerance = 0.0328067164037;
    assert!(fit(&config, &spots, &responses).is_err());
}

#[test]
fn exercise_uses_the_contractual_strike_even_at_small_scales() {
    let config = LsmcSettings {
        basis_degree: 4,
        ..settings()
    };
    let strike = 1.0e-18;
    let spots = [1e-19, 2e-19, 3e-19, 4e-19, 5e-19, 6e-19];
    let point =
        ExerciseBoundaryPoint::fit(&config, 1, 0.5, strike, spots.len(), &spots, &[1.; 6]).unwrap();
    assert_eq!(point.column_scales.len(), 5);
    assert!((point.column_scales[1] - 0.9).abs() < 1e-14);
    assert!((point.column_scales[4] - 0.6561).abs() < 1e-14);
    assert!((point.continuation(8e-19, strike).unwrap() - 1.).abs() < 1e-10);
}

#[test]
fn one_step_out_of_the_money_tie_keeps_independent_pricing_paths() {
    let controls = LsmcSettings {
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.,
            num_steps: 1,
        },
        training_paths: 2,
        antithetic: false,
        ..settings()
    };
    let option = OptionMarketParams {
        spot: 120.,
        rate: 0.,
        ..put()
    };
    let result = LsmcPricer::new(controls)
        .unwrap()
        .price_american(&option)
        .unwrap();
    assert!(!result.exercised_at_start);
    assert_eq!(result.pricing_start, Some(2));
    assert!(result.estimate.mean.amount() > 0.);
    assert!(result.estimate.stderr.is_some_and(|se| se > 0.));
}

#[test]
fn deterministic_discount_preserves_large_cash_when_factor_is_subnormal() {
    let option = OptionMarketParams {
        spot: 1e307,
        strike: 1.,
        rate: 744.,
        dividend_yield: 744.,
        volatility: 0.,
        time_to_expiry: 1.,
        option_type: OptionType::Call,
    };
    let config = LsmcSettings {
        exercise_at_start: false,
        ..settings()
    };
    let result = LsmcPricer::with_exercise_dates(config, vec![8])
        .unwrap()
        .price_american(&option)
        .unwrap();
    // Decimal evaluation of the subnormal-discount cashflow. The bound
    // includes the final 28-decimal-place money conversion.
    assert!((result.estimate.mean.amount() - 7.671944704179979e-17).abs() < 7.67e-27);
}

#[test]
fn a_strict_origin_win_can_round_to_zero_at_the_money_boundary() {
    let result = LsmcPricer::new(settings())
        .unwrap()
        .price_american(&OptionMarketParams {
            spot: 1e-30,
            strike: 2e-30,
            volatility: 0.,
            ..put()
        })
        .unwrap();
    assert!(result.exercised_at_start);
    assert_eq!(result.estimate.mean.amount(), 0.);
    let wire = serde_json::to_value(result).unwrap();
    assert!(
        serde_json::from_value::<LsmcResult>(wire)
            .unwrap()
            .exercised_at_start
    );
}

#[test]
fn continuation_preserves_a_tiny_scaled_feature_before_restoring_units() {
    let config = LsmcSettings {
        basis_degree: 1,
        ..settings()
    };
    let mut point =
        ExerciseBoundaryPoint::fit(&config, 1, 0.5, 1., 2, &[2., 3.], &[1., 2.]).unwrap();
    // The feature scale and response scale cancel exactly. Dividing the
    // feature by the former first would retain only a few subnormal bits.
    point.column_scales = vec![1., 1e307];
    point.continuation_coeffs = vec![0., 1.];
    point.response_scale = Some(1e307);
    assert_eq!(
        point.continuation(1. + f64::EPSILON, 1.).unwrap(),
        f64::EPSILON
    );
}

#[test]
fn exact_exercise_dates_and_deterministic_timing() {
    for dates in [vec![0, 2], vec![0, 2, 2, 8], vec![0, 9, 8], vec![8]] {
        assert!(LsmcPricer::with_exercise_dates(settings(), dates).is_err());
    }
    let params = OptionMarketParams {
        spot: 50.0,
        volatility: 0.0,
        ..put()
    };
    let pricer = LsmcPricer::new(LsmcSettings {
        exercise_at_start: false,
        time_grid: TimeGridSpec::Times {
            times: vec![0.0, 0.03, 0.8, 1.0],
        },
        ..settings()
    })
    .unwrap();
    let result = pricer.price_american(&params).unwrap();
    assert!((result.estimate.mean.amount() - 49.85011244377108).abs() < 1e-11);
    assert_eq!(result.estimate.stderr, None);
    assert_eq!((result.training_groups, result.estimate.num_paths), (0, 0));
    let tied = OptionMarketParams {
        rate: 0.0,
        ..params
    };
    let result = LsmcPricer::new(settings())
        .unwrap()
        .price_american(&tied)
        .unwrap();
    assert!(!result.exercised_at_start);
    assert_eq!(result.deterministic_step, Some(8));
}

#[test]
fn origin_exercise_skips_pricing_and_maturity_only_skips_training() {
    let market = OptionMarketParams {
        spot: 10.,
        rate: 0.2,
        ..put()
    };
    let config = LsmcSettings {
        time_grid: TimeGridSpec::Uniform {
            expiry: 1.0,
            num_steps: 1,
        },
        ..settings()
    };
    let result = LsmcPricer::new(config.clone())
        .unwrap()
        .price_american(&market)
        .unwrap();
    assert!(result.exercised_at_start);
    assert_eq!(result.estimate.mean.amount(), 90.);
    assert_eq!(result.estimate.num_paths, 0);
    assert_eq!(result.training_groups, 2048);
    let result = LsmcPricer::new(LsmcSettings {
        exercise_at_start: false,
        ..config
    })
    .unwrap()
    .price_american(&market)
    .unwrap();
    assert_eq!(
        (result.training_groups, result.estimate.num_paths),
        (0, 2048)
    );
    assert!(result.estimate.mean.amount() < 90.);
}

#[test]
fn boundary_restoration_rejects_malformed_rules_and_invalid_predictors() {
    use serde_json::json;

    let mut point = ExerciseBoundaryPoint::fit(
        &settings(),
        1,
        0.5,
        100.,
        3,
        &[60., 70., 80.],
        &[8., 7., 6.],
    )
    .unwrap();
    let valid = serde_json::to_value(&point).unwrap();
    for (field, value) in [
        ("continuation_coeffs", json!([])),
        ("column_scales", json!([1., 0.])),
        ("column_scales", json!([1., 0., 0.3])),
        ("column_scales", json!([2., 1., 1.])),
        ("response_scale", json!(-1.)),
        ("rank_ratio", json!(null)),
        ("rank_ratio", json!(1.01)),
        ("itm_groups", json!(2)),
        ("continue_only", json!(true)),
        ("critical_spot", json!(0.)),
        ("step", json!(0)),
    ] {
        let mut malformed = valid.clone();
        malformed[field] = value;
        assert!(
            serde_json::from_value::<ExerciseBoundaryPoint>(malformed).is_err(),
            "{field}"
        );
    }
    assert!(point.continuation(f64::NAN, 100.).is_err());
    point.continuation_coeffs[0] = f64::INFINITY;
    assert!(serde_json::to_string(&point).is_err());
    point.continuation_coeffs.clear();
    assert!(point.continuation(90., 100.).is_err());
    let mut sparse = ExerciseBoundaryPoint::fit(&settings(), 1, 0.5, 100., 0, &[], &[]).unwrap();
    let text = serde_json::to_string(&sparse).unwrap();
    assert_eq!(
        serde_json::from_str::<ExerciseBoundaryPoint>(&text).unwrap(),
        sparse
    );
    sparse.rank_ratio = Some(0.1);
    assert!(serde_json::to_string(&sparse).is_err());
}

#[test]
fn intercept_restoration_rejects_impossible_holder_continuation() {
    let result = LsmcPricer::new(LsmcSettings {
        basis_degree: 0,
        ..settings()
    })
    .unwrap()
    .price_american(&put())
    .unwrap();
    let mut point = result.exercise_boundary[0].clone();
    assert!(point.continuation_coeffs[0] > 0.);
    point.continuation_coeffs[0] = -1.;
    assert!(serde_json::to_value(&point).is_err());
    let mut invalid = serde_json::to_value(&result).unwrap();
    invalid["exercise_boundary"][0]["continuation_coeffs"][0] = serde_json::json!(-1.);
    assert!(serde_json::from_value::<LsmcResult>(invalid).is_err());

    point.continuation_coeffs[0] = 0.;
    point.exercised_paths = 0;
    point.critical_spot = None;
    assert!(serde_json::to_value(&point).is_err());
    point.exercised_paths = point.itm_paths;
    assert!(serde_json::to_value(&point).is_ok());
}

#[test]
fn result_restoration_checks_nested_coverage_rank_order_and_sampling() {
    use serde_json::json;

    let result = LsmcPricer::new(settings())
        .unwrap()
        .price_american(&put())
        .unwrap();
    let valid = serde_json::to_value(&result).unwrap();
    let restored: LsmcResult = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(restored.exercise_boundary, result.exercise_boundary);
    // A zero continuation exercises every strictly ITM training leg.
    let mut impossible = valid.clone();
    let rule = &mut impossible["exercise_boundary"][0];
    rule["response_scale"] = json!(0.);
    rule["continuation_coeffs"] = json!([0., 0., 0.]);
    rule["critical_spot"] = json!(null);
    rule["exercised_paths"] = json!(0);
    assert!(serde_json::from_value::<LsmcResult>(impossible).is_err());
    for (path, value) in [
        ("/basis_degree", json!(1)),
        ("/rank_tolerance", json!(0.)),
        ("/exercise_boundary/0/rank_ratio", json!(1e-10)),
        ("/exercise_boundary/0/column_scales", json!([])),
        ("/exercise_boundary/1/step", json!(1)),
        ("/exercise_boundary/1/time", json!(0.01)),
        ("/training_groups", json!(0)),
        ("/training_simulated_paths", json!(2048)),
        ("/pricing_start", json!("0")),
        ("/exercised_at_start", json!(true)),
        ("/estimate/stderr", json!(-1.)),
        ("/estimate/stderr", json!(1e-200)),
        ("/estimate/std_dev", json!(0.)),
    ] {
        let mut malformed = valid.clone();
        *malformed.pointer_mut(path).unwrap() = value;
        assert!(
            serde_json::from_value::<LsmcResult>(malformed).is_err(),
            "{path}"
        );
    }
}

#[test]
fn eight_exercise_dates_preserve_call_value_and_add_put_exercise_value() {
    let pricer = LsmcPricer::new(LsmcSettings {
        training_paths: 8192,
        num_paths: 8192,
        ..settings()
    })
    .unwrap();
    let call = OptionMarketParams {
        option_type: OptionType::Call,
        ..put()
    };
    // With positive rates and no dividends a call gains nothing from early exercise.
    let call_value = pricer.price_american(&call).unwrap().estimate.mean.amount();
    // Independent Black-Scholes values using Python NormalDist.
    let european_call = 10.450583572185565;
    assert!(
        (call_value - european_call).abs() < 0.40,
        "call = {call_value}, European = {european_call}"
    );

    // Independent CRR backward induction with exercise every 1/8 year gives
    // 6.019919 on 4096 steps and 6.020001 on 8192. The fixed-seed allowance
    // covers both sampling and fitted-policy error while excluding the
    // terminal-only price (5.573526). Neither threshold floors the estimator.
    let put_value = pricer
        .price_american(&put())
        .unwrap()
        .estimate
        .mean
        .amount();
    let european_put = 5.573526022256971;
    assert!(
        put_value > european_put,
        "put = {put_value}, European = {european_put}"
    );
    assert!((put_value - 6.020_001).abs() < 0.25, "put = {put_value}");
}

#[test]
fn replay_is_disjoint_and_does_not_refit() {
    let pricer = LsmcPricer::new(settings()).unwrap();
    let result = pricer.price_american(&put()).unwrap();
    assert_eq!(result.exercise_boundary.len(), 7);
    assert_eq!(result.training_simulated_paths, 4096);
    assert_eq!(result.estimate.num_simulated_paths, 4096);
    let replay = pricer.price_american_unbiased(&put(), 2048).unwrap();
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        serde_json::to_value(&replay).unwrap()
    );
    let policy = pricer.fit_exercise_policy(&put()).unwrap();
    assert!(policy.price(2047).is_err());
    assert!(policy.price(u64::MAX).is_err());
    let fresh = policy.price(4096).unwrap();
    assert_eq!(result.exercise_boundary, fresh.exercise_boundary);
    assert_ne!(result.estimate.mean, fresh.estimate.mean);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let parallel = LsmcPricer::new(LsmcSettings {
            use_parallel: true,
            ..settings()
        })
        .unwrap();
        let other = parallel.price_american(&put()).unwrap();
        assert_eq!(result.estimate.mean, other.estimate.mean);
        assert_eq!(result.exercise_boundary, other.exercise_boundary);
    }
}

#[test]
fn capture_contains_only_held_out_paths_through_the_actual_exercise_date() {
    let pricer = LsmcPricer::new(settings()).unwrap();
    let plain = pricer.price_american(&put()).unwrap();
    let captured = pricer
        .with_capture(crate::capture::PathRequest::sample(63, 13).with_payoffs())
        .price_american(&put())
        .unwrap();
    assert_eq!(plain.estimate, captured.estimate);
    assert_eq!(plain.pricing_start, captured.pricing_start);
    assert_eq!(plain.training_groups, captured.training_groups);
    assert!(plain.capture.is_none());
    let wire = serde_json::to_value(captured).unwrap();
    let restored: LsmcResult = serde_json::from_value(wire).unwrap();
    let data = restored.capture.unwrap().paths.unwrap();
    assert_eq!(data.paths.len(), 63);
    assert_eq!(data.num_paths_total, 4096);
    // Independent Random123 seed 42 and NumPy Polynomial.fit on streams
    // 0..2048, followed by first exercise on streams 2048..4096. Each row
    // lists the physical path ID, step, time, cash, payment factor and PV.
    // Allow 1e-12 for double-precision path evolution and money conversion.
    assert!((restored.estimate.mean.amount() - 5.958800640168375).abs() < 1e-12);
    assert!((restored.estimate.stderr.unwrap() - 0.07120575023585138).abs() < 1e-12);
    let ledger = [
        (15, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            72,
            6,
            0.75,
            17.156739726524847,
            0.9631944177208218,
            16.525275930877793,
        ),
        (268, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            282,
            2,
            0.25,
            16.846921168470544,
            0.9875778004938814,
            16.63764535265195,
        ),
        (305, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (349, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (419, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            449,
            2,
            0.25,
            18.078724596780788,
            0.9875778004938814,
            17.854147073023405,
        ),
        (
            486,
            8,
            1.0,
            3.2967420021458906,
            0.951229424500714,
            3.135957997428567,
        ),
        (566, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (572, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (626, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (630, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (656, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (750, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            853,
            7,
            0.875,
            11.770100375688997,
            0.9571932258697183,
            11.266260347416136,
        ),
        (900, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            901,
            8,
            1.0,
            8.835349344084705,
            0.951229424500714,
            8.404444271836455,
        ),
        (1039, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            1221,
            3,
            0.375,
            19.2785725611689,
            0.9814246877477771,
            18.920467056068052,
        ),
        (1233, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (1253, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (1440, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            1510,
            7,
            0.875,
            20.755679662594716,
            0.9571932258697183,
            19.867195971357543,
        ),
        (1523, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            1573,
            4,
            0.5,
            14.369268969598863,
            0.9753099120283326,
            14.014490454650916,
        ),
        (1615, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            1683,
            2,
            0.25,
            15.043418944558368,
            0.9875778004938814,
            14.85654659317494,
        ),
        (
            1731,
            8,
            1.0,
            0.32033639718049756,
            0.951229424500714,
            0.3047134067366368,
        ),
        (1734, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (1758, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            1762,
            4,
            0.5,
            14.132664048385791,
            0.9753099120283326,
            13.783727329757125,
        ),
        (
            1900,
            8,
            1.0,
            4.352959252761892,
            0.951229424500714,
            4.140662924879752,
        ),
        (1901, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            2024,
            7,
            0.875,
            12.301923660590802,
            0.9571932258697183,
            11.775317993083924,
        ),
        (2029, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            2196,
            3,
            0.375,
            23.43217526148142,
            0.9814246877477771,
            22.99691528925059,
        ),
        (2220, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            2240,
            2,
            0.25,
            13.416157447412118,
            0.9875778004938814,
            13.249499262994867,
        ),
        (
            2285,
            3,
            0.375,
            16.117355129420346,
            0.9814246877477771,
            15.817970225211397,
        ),
        (
            2296,
            5,
            0.625,
            17.571879523499135,
            0.9692332344763441,
            17.031249626389705,
        ),
        (2340, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            2346,
            5,
            0.625,
            17.07139362611136,
            0.9692332344763441,
            16.54616206125476,
        ),
        (2463, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (2477, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            2523,
            6,
            0.75,
            12.933699915798613,
            0.9631944177208218,
            12.457667559373487,
        ),
        (2524, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            2576,
            8,
            1.0,
            9.97127540736362,
            0.951229424500714,
            9.48497056728462,
        ),
        (2628, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            2662,
            8,
            1.0,
            8.261547951207334,
            0.951229424500714,
            7.858627503112005,
        ),
        (
            2850,
            7,
            0.875,
            13.907313749721453,
            0.9571932258697183,
            13.311986511278166,
        ),
        (
            2951,
            7,
            0.875,
            18.409081400041273,
            0.9571932258697183,
            17.621048010603737,
        ),
        (
            2952,
            8,
            1.0,
            5.194558229061641,
            0.951229424500714,
            4.941216634765754,
        ),
        (
            3111,
            8,
            1.0,
            3.350717770071327,
            0.951229424500714,
            3.187301336089264,
        ),
        (
            3238,
            2,
            0.25,
            13.88871043230968,
            0.9875778004938814,
            13.716182100436818,
        ),
        (3518, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            3546,
            2,
            0.25,
            13.352935190819977,
            0.9875778004938814,
            13.187062365887341,
        ),
        (
            3583,
            8,
            1.0,
            11.231864373992579,
            0.951229424500714,
            10.684079884543033,
        ),
        (
            3590,
            7,
            0.875,
            13.062472614727625,
            0.9571932258697183,
            12.503310299925989,
        ),
        (3624, 8, 1.0, 0.0, 0.951229424500714, 0.0),
        (
            3691,
            4,
            0.5,
            15.802546347250797,
            0.9753099120283326,
            15.412380087760823,
        ),
        (
            3837,
            4,
            0.5,
            14.726562457141597,
            0.9753099120283326,
            14.362962334554517,
        ),
        (3974, 8, 1.0, 0.0, 0.951229424500714, 0.0),
    ];
    assert_eq!(data.paths.len(), ledger.len());
    for (path, (id, step, time, cash, df, pv)) in data.paths.into_iter().zip(ledger) {
        assert_eq!(path.path_id, id);
        assert_eq!(path.partner, Some(path.path_id ^ 1));
        assert_eq!(path.states.first(), Some(&put().spot));
        let event = path.events.last().unwrap();
        assert_eq!((event.step, event.time), (step, time));
        assert_eq!(step + 1, path.times.len());
        assert_eq!(path.termination_step, (step < 8).then_some(step));
        assert_eq!(path.payoffs[step], path.settlement.map(|v| v.amount()));
        assert!((path.settlement.unwrap().amount() - cash).abs() < 1e-12);
        assert_eq!(path.cashflows.len(), 1);
        let payment = &path.cashflows[0];
        assert_eq!(payment.payment_time, Some(time));
        assert!((payment.amount.amount() - cash).abs() < 1e-12);
        assert_eq!(payment.discount_factor, Some(df));
        assert!((path.pv - pv).abs() < 1e-12);
    }
}

#[test]
fn capture_preserves_deterministic_exercise() {
    let mut market = put();
    market.volatility = 0.;
    market.spot = 80.;
    let price = LsmcPricer::new(settings())
        .unwrap()
        .with_capture(crate::capture::PathRequest::all())
        .price_american(&market)
        .unwrap();
    assert!(price.exercised_at_start);
    let data = price.capture.unwrap();
    assert!(data.paths.is_none() && data.error.is_none());
    assert_eq!(data.events.len(), 1);
    assert_eq!(data.events[0].value, Some(20.));
    assert!(data.events[0].continuation.is_some_and(|v| v < 20.));
}

fn scalar_request() -> PathRequest {
    PathRequest {
        states: false,
        events: false,
        cashflows: false,
        ..PathRequest::all()
    }
}

#[test]
fn frozen_origin_exercise_publishes_only_the_training_comparison() {
    let market = OptionMarketParams { spot: 10., ..put() };
    let pricer = LsmcPricer::new(settings()).unwrap();
    let plain = pricer.price_american(&market).unwrap();
    assert!(plain.exercised_at_start);
    assert_eq!(plain.estimate.mean.amount(), 90.);
    let policy = pricer.fit_exercise_policy(&market).unwrap();
    let request = CaptureRequest {
        paths: Some(PathRequest::all()),
        tree: None,
    };
    let (replayed, aggregate) = crate::capture::with_path_chunks(
        |_| panic!("origin exercise has no pricing legs to export"),
        || with_capture(Some(&request), || policy.price(2048)),
    )
    .unwrap();
    assert_eq!(replayed.estimate, plain.estimate);
    let aggregate = aggregate.unwrap();
    assert!(aggregate.error.is_none() && aggregate.paths.is_none());
    assert_eq!(aggregate.events.len(), 1);
    assert_eq!(aggregate.streamed_paths, 0);
    for request in [
        PathRequest::all(),
        PathRequest::sample(3, 42),
        scalar_request(),
    ] {
        let price = pricer
            .clone()
            .with_capture(request)
            .price_american(&market)
            .unwrap();
        assert_eq!(price.estimate, plain.estimate);
        assert_eq!(price.estimate.num_simulated_paths, 0);
        assert_eq!(price.training_simulated_paths, 4096);
        assert_eq!(price.exercise_boundary, plain.exercise_boundary);
        let wire = serde_json::to_value(&price).unwrap();
        let restored: LsmcResult = serde_json::from_value(wire).unwrap();
        let mut data = restored.capture.unwrap();
        assert!(data.paths.is_none());
        assert_eq!(data.streamed_paths, 0);
        if request.events {
            assert!(data.error.is_none());
            assert_eq!(data.events.len(), 1);
            let event = &data.events[0];
            assert_eq!(
                (event.step, event.time, event.kind.as_str()),
                (0, 0., "exercise")
            );
            assert_eq!(event.exercise, Some(90.));
            assert_eq!(event.value, event.exercise);
            assert!(event.continuation.is_some_and(|v| v > 0. && v < 90.));
            data.events[0].continuation = Some(90.);
            assert!(
                serde_json::to_value(LsmcResult {
                    capture: Some(data),
                    ..price
                })
                .is_err()
            );
        } else {
            assert!(data.events.is_empty() && data.error.is_some());
        }
    }
}

#[test]
fn aggregate_origin_continuation_uses_training_streams_once() {
    let market = OptionMarketParams {
        spot: 101.,
        option_type: OptionType::Call,
        ..put()
    };
    // With no interior exercise dates, the training comparison uses the
    // same discounted expiry payoffs as the maturity-only stream 0 price.
    let training = LsmcPricer::with_exercise_dates(
        LsmcSettings {
            exercise_at_start: false,
            ..settings()
        },
        vec![8],
    )
    .unwrap()
    .price_american(&market)
    .unwrap();
    let price = LsmcPricer::with_exercise_dates(settings(), vec![0, 8])
        .unwrap()
        .with_capture(PathRequest::sample(3, 42))
        .price_american(&market)
        .unwrap();
    assert!(!price.exercised_at_start);
    let data = price.capture.unwrap();
    assert_eq!(data.events.len(), 1);
    let event = &data.events[0];
    assert_eq!(
        (event.kind.as_str(), event.exercise),
        ("continue", Some(1.))
    );
    // NumPy Philox4x32-10 streams 0..2048, antithetic, exact GBM.
    // The tolerance covers rounding in expiry and sample reductions.
    assert!((training.estimate.mean.amount() - 11.171000672258845).abs() < 1e-12);
    assert!((event.continuation.unwrap() - 11.171000672258845).abs() < 1e-12);
    assert!((event.continuation.unwrap() - training.estimate.mean.amount()).abs() < 1e-12);
    assert!(
        data.paths
            .unwrap()
            .paths
            .iter()
            .all(|p| p.events.iter().all(|e| e.step > 0))
    );
}

#[test]
fn zero_volatility_replay_can_request_capture_after_fitting() {
    let market = OptionMarketParams {
        volatility: 0.,
        option_type: OptionType::Call,
        ..put()
    };
    let pricer = LsmcPricer::new(settings()).unwrap();
    let policy = pricer.fit_exercise_policy(&market).unwrap();
    let plain = policy.price(0).unwrap();
    assert_eq!(plain.deterministic_step, Some(8));
    for request in [
        PathRequest::all().with_payoffs(),
        PathRequest::sample(1, 42),
        scalar_request(),
        PathRequest::sample(3, 42),
    ] {
        let request_envelope = CaptureRequest {
            paths: Some(request),
            tree: None,
        };
        let (price, capture) = with_capture(Some(&request_envelope), || policy.price(0)).unwrap();
        assert_eq!(price.estimate, plain.estimate);
        assert_eq!(price.estimate.num_simulated_paths, 0);
        let data = capture.unwrap();
        if request.count == Some(3) {
            assert!(data.paths.is_none() && data.error.is_some());
            continue;
        }
        assert!(data.error.is_none(), "{:?}", data.error);
        assert_eq!(data.events.len(), usize::from(request.events));
        let paths = data.paths.unwrap();
        assert_eq!(paths.paths.len(), 1);
        let path = &paths.paths[0];
        // Zero-volatility forward curve at eighth-year intervals and its
        // maturity cash/PV from the independent lognormal worksheet.
        assert!((path.settlement.unwrap().amount() - 5.127109637602412).abs() < 1e-11);
        assert!((path.pv - 4.877057549928598).abs() < 1e-12);
        assert!((price.estimate.mean.amount() - 4.877057549928598).abs() < 1e-12);
        if request.states {
            assert_eq!(
                path.times,
                [0., 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.]
            );
            let levels = [
                100.,
                100.6269572003762,
                101.25784515406345,
                101.89268850520263,
                102.53151205244289,
                103.17434074991027,
                103.8211997081825,
                104.47211419526991,
                105.12710963760242,
            ];
            assert_eq!(path.states.len(), levels.len());
            for (&spot, expected) in path.states.iter().zip(levels) {
                assert!((spot - expected).abs() < 1e-11);
            }
            assert_eq!(path.cashflows[0].discount_factor, Some(0.951229424500714));
        } else {
            assert!(path.states.is_empty() && path.cashflows.is_empty() && path.events.is_empty());
        }
        if request.payoffs {
            assert_eq!(path.payoffs[8], path.settlement.map(|v| v.amount()));
        }
    }
}

#[test]
fn held_out_half_year_put_agrees_with_independent_exercise_grid_integral() {
    // Record 23. Independent integration over the half-year exercise
    // boundary and terminal payoff gives 6.4896326729. The $0.10 band
    // covers over four held-out SEs (unpaired SD below 10) on 200k
    // pairs, plus small exercise-policy approximation error.
    let config = LsmcSettings {
        time_grid: TimeGridSpec::Times {
            times: vec![0., 0.5, 1.],
        },
        exercise_at_start: false,
        training_paths: 20_000,
        num_paths: 200_000,
        basis_degree: 3,
        ..settings()
    };
    let market = OptionMarketParams {
        dividend_yield: 0.02,
        ..put()
    };
    let result = LsmcPricer::new(config)
        .unwrap()
        .price_american(&market)
        .unwrap();
    assert_eq!(result.training_groups, 20_000);
    assert_eq!(result.estimate.num_paths, 200_000);
    assert!((result.estimate.mean.amount() - 6.4896326729).abs() < 0.10);
}
