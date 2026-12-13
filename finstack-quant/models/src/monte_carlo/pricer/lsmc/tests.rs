use super::*;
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
            engine::exercise_now(immediate, &values, false).unwrap(),
            expected
        );
    }
    assert!(!engine::exercise_now(10.0, &[0.0, 10.0, 10.0, 20.0], true).unwrap());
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
    let target = |s: f64| {
        let z = (s - 100.) / 100.;
        4. + z * (3. + 2. * z)
    };
    let responses = spots.map(target);
    let fit = |settings: &LsmcSettings, spots: &[f64], y: &[f64]| {
        ExerciseBoundaryPoint::fit(settings, 1, 0.5, 100., spots.len(), spots, y)
    };
    let mut config = settings();
    let point = fit(&config, &spots, &responses).unwrap();
    assert_eq!(point.column_scales, [1., 0.5, 0.25]);
    for spot in [20., 56., 80., 99.] {
        assert!((point.continuation(spot, 100.).unwrap() - target(spot)).abs() < 1e-11);
    }
    let zero = fit(&config, &spots, &[0.; 5]).unwrap();
    assert_eq!(zero.continuation(20., 100.).unwrap(), 0.);
    assert!(zero.rank_ratio.is_some());
    assert!(fit(&config, &[80.; 5], &[0.; 5]).is_err());
    config.rank_tolerance = point.rank_ratio.unwrap();
    assert!(fit(&config, &spots, &responses).is_err());
}

#[test]
fn exercise_uses_the_contractual_strike_even_at_small_scales() {
    let config = LsmcSettings {
        basis_degree: 4,
        ..settings()
    };
    let strike = 1.0e-18;
    let spots = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6].map(|x| x * strike);
    let point =
        ExerciseBoundaryPoint::fit(&config, 1, 0.5, strike, spots.len(), &spots, &[1.; 6]).unwrap();
    assert_eq!(point.column_scales.len(), 5);
    assert!((point.column_scales[1] - 0.9).abs() < 1e-14);
    assert!((point.column_scales[4] - 0.9_f64.powi(4)).abs() < 1e-14);
    assert!((point.continuation(0.8 * strike, strike).unwrap() - 1.).abs() < 1e-10);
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
    // Two half-year factors stay normal and reproduce the same single-date PV.
    let half = (-372.0_f64).exp();
    let expected = (option.spot - option.strike) * half * half;
    assert!((result.estimate.mean.amount() / expected - 1.).abs() < 1e-10);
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
    assert!(
        (result.estimate.mean.amount() - (100.0 * (-0.05_f64 * 0.03).exp() - 50.0)).abs() < 1e-11
    );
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
        (
            "/exercise_boundary/0/rank_ratio",
            json!(result.rank_tolerance),
        ),
        ("/exercise_boundary/0/column_scales", json!([])),
        ("/exercise_boundary/1/step", json!(1)),
        ("/exercise_boundary/1/time", json!(0.01)),
        ("/training_groups", json!(0)),
        ("/training_simulated_paths", json!(result.training_groups)),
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
    let european_call = crate::closed_form::bs_price(&call).unwrap();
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
    let european_put = crate::closed_form::bs_price(&put()).unwrap();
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
