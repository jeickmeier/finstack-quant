use super::*;
use crate::monte_carlo::traits::StateKey;

fn create_state(step: usize, spot: f64) -> PathState {
    let mut state = PathState::new(
        step,
        [
            0.,
            0.1,
            0.2,
            0.30000000000000004,
            0.4,
            0.5,
            0.6000000000000001,
            0.7000000000000001,
            0.8,
            0.9,
            1.,
        ][step],
    );
    state.set(StateKey::Spot, spot);
    state
}

#[test]
fn empty_history_differs_from_invalid_lookback_terms() {
    let grid = finstack_quant_core::math::time_grid::TimeGrid::uniform(1.0, 1).unwrap();
    let fresh = Lookback::new(OptionType::Call, 100., 1., 1);
    fresh.validate_events(&grid).unwrap();
    let invalid = Lookback::with_initial_extremum(OptionType::Call, 100., 1., 1, f64::NEG_INFINITY);
    assert!(invalid.validate_events(&grid).is_err());
    let invalid = FloatingStrikeLookback::with_initial_extremum(OptionType::Call, 1., 1, 0.)
        .with_continuous_monitoring(0.2)
        .unwrap();
    assert!(invalid.validate_events(&grid).is_err());
}

#[test]
fn test_lookback_errors_without_spot() {
    let mut lookback = Lookback::new(OptionType::Call, 100.0, 1.0, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );
    let mut state = PathState::new(0, 0.0);
    let error = lookback
        .on_event(&mut state)
        .expect_err("missing spot must fail");
    assert!(error.to_string().contains("payoff input 'SPOT' missing"));
}

#[test]
fn test_lookback_call_unified() {
    let mut lookback = Lookback::new(OptionType::Call, 100.0, 1.0, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );

    // Simulate path: max = 120
    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 120.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(10, 110.0))
        .expect("valid payoff event");

    let value = lookback.value(Currency::USD).expect("valid payoff");
    // max(120 - 100, 0) = 20
    assert_eq!(value.amount(), 20.0);
    assert_eq!(lookback.extreme_spot, Some(120.0));
}

#[test]
fn test_lookback_put_unified() {
    let mut lookback = Lookback::new(OptionType::Put, 100.0, 1.0, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );

    // Simulate path: min = 80
    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 80.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(10, 90.0))
        .expect("valid payoff event");

    let value = lookback.value(Currency::USD).expect("valid payoff");
    // max(100 - 80, 0) = 20
    assert_eq!(value.amount(), 20.0);
    assert_eq!(lookback.extreme_spot, Some(80.0));
}

#[test]
fn test_lookback_call_out_of_money() {
    let mut lookback = Lookback::new(OptionType::Call, 150.0, 1.0, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );

    // Path never exceeds strike
    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 120.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(10, 110.0))
        .expect("valid payoff event");

    let value = lookback.value(Currency::USD).expect("valid payoff");
    // max(120 - 150, 0) = 0
    assert_eq!(value.amount(), 0.0);
}

#[test]
fn test_lookback_put_out_of_money() {
    let mut lookback = Lookback::new(OptionType::Put, 50.0, 1.0, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );

    // Path never goes below strike
    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 80.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(10, 90.0))
        .expect("valid payoff event");

    let value = lookback.value(Currency::USD).expect("valid payoff");
    // max(50 - 80, 0) = 0
    assert_eq!(value.amount(), 0.0);
}

#[test]
fn test_lookback_call_reset() {
    let mut lookback = Lookback::new(OptionType::Call, 100.0, 1.0, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );

    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 120.0))
        .expect("valid payoff event");
    assert_eq!(lookback.extreme_spot, Some(120.0));

    lookback.reset();
    assert_eq!(lookback.extreme_spot, None);
}

#[test]
fn test_lookback_put_reset() {
    let mut lookback = Lookback::new(OptionType::Put, 100.0, 1.0, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );

    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 80.0))
        .expect("valid payoff event");
    assert_eq!(lookback.extreme_spot, Some(80.0));

    lookback.reset();
    assert_eq!(lookback.extreme_spot, None);
}

#[test]
fn test_lookback_with_notional() {
    let mut call = Lookback::new(OptionType::Call, 100.0, 2.5, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5],
        },
    );
    let mut put = Lookback::new(OptionType::Put, 100.0, 2.5, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5],
        },
    );

    // Call path: max = 120
    call.on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    call.on_event(&mut create_state(5, 120.0))
        .expect("valid payoff event");

    // Put path: min = 80
    put.on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    put.on_event(&mut create_state(5, 80.0))
        .expect("valid payoff event");

    // Call: (120 - 100) * 2.5 = 50
    assert_eq!(
        call.value(Currency::USD).expect("valid payoff").amount(),
        50.0
    );

    // Put: (100 - 80) * 2.5 = 50
    assert_eq!(
        put.value(Currency::USD).expect("valid payoff").amount(),
        50.0
    );
}

#[test]
fn test_floating_strike_lookback() {
    let mut lookback = FloatingStrikeLookback::new(OptionType::Call, 1.0, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );

    // Path: starts 100, min 90, ends 110
    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 90.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(10, 110.0))
        .expect("valid payoff event");

    let value = lookback.value(Currency::USD).expect("valid payoff");
    // 110 - 90 = 20
    assert_eq!(value.amount(), 20.0);
}

#[test]
fn test_floating_strike_lookback_put() {
    let mut lookback = FloatingStrikeLookback::new(OptionType::Put, 1.0, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );

    // Path: starts 100, max 120, ends 105
    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 120.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(10, 105.0))
        .expect("valid payoff event");

    let value = lookback.value(Currency::USD).expect("valid payoff");
    // S_max - S_T = 120 - 105 = 15
    assert_eq!(value.amount(), 15.0);
}

#[test]
fn test_floating_strike_lookback_put_with_notional() {
    let mut lookback = FloatingStrikeLookback::new(OptionType::Put, 2.5, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );

    // Path: starts 100, max 130, ends 110
    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 130.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(10, 110.0))
        .expect("valid payoff event");

    let value = lookback.value(Currency::USD).expect("valid payoff");
    // (130 - 110) * 2.5 = 50
    assert_eq!(value.amount(), 50.0);
}

#[test]
fn test_floating_strike_lookback_put_reset() {
    let mut lookback = FloatingStrikeLookback::new(OptionType::Put, 1.0, 10).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 5, 10],
        },
    );

    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 120.0))
        .expect("valid payoff event");
    assert_eq!(lookback.extreme_spot, Some(120.0));

    lookback.reset();
    assert_eq!(lookback.extreme_spot, None);
    assert_eq!(lookback.terminal_spot, None);
}

#[test]
fn test_floating_strike_lookback_call_with_initial_min() {
    // Seasoned: historical min = 80, current spot starts at 100
    let mut lookback =
        FloatingStrikeLookback::with_initial_extremum(OptionType::Call, 1.0, 10, 80.0)
            .with_monitoring(BarrierMonitoring::Discrete {
                observation_steps: vec![0, 5, 10],
            });

    // Path never goes below 90, but historical min was 80
    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 90.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(10, 110.0))
        .expect("valid payoff event");

    let value = lookback.value(Currency::USD).expect("valid payoff");
    // S_T - S_min = 110 - 80 = 30 (uses historical min)
    assert_eq!(value.amount(), 30.0);

    // Reset preserves historical min
    lookback.reset();
    assert_eq!(lookback.extreme_spot, Some(80.0));
}

#[test]
fn test_floating_strike_lookback_put_with_initial_max() {
    // Seasoned: historical max = 150, current spot starts at 100
    let mut lookback =
        FloatingStrikeLookback::with_initial_extremum(OptionType::Put, 1.0, 10, 150.0)
            .with_monitoring(BarrierMonitoring::Discrete {
                observation_steps: vec![0, 5, 10],
            });

    // Path max is 110, but historical max was 150
    lookback
        .on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(5, 110.0))
        .expect("valid payoff event");
    lookback
        .on_event(&mut create_state(10, 95.0))
        .expect("valid payoff event");

    let value = lookback.value(Currency::USD).expect("valid payoff");
    // S_max - S_T = 150 - 95 = 55 (uses historical max)
    assert_eq!(value.amount(), 55.0);

    // Reset preserves historical max
    lookback.reset();
    assert_eq!(lookback.extreme_spot, Some(150.0));
}

#[test]
fn test_fixed_strike_with_initial_extremum() {
    // Seasoned call: historical max = 130
    let mut call = Lookback::with_initial_extremum(OptionType::Call, 100.0, 1.0, 10, 130.0)
        .with_monitoring(BarrierMonitoring::Discrete {
            observation_steps: vec![0, 10],
        });
    call.on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    call.on_event(&mut create_state(10, 110.0))
        .expect("valid payoff event");

    // max(130, 110) - 100 = 30
    let value = call.value(Currency::USD).expect("valid payoff");
    assert_eq!(value.amount(), 30.0);

    // Reset preserves initial extremum
    call.reset();
    assert_eq!(call.extreme_spot, Some(130.0));

    // Seasoned put: historical min = 70
    let mut put = Lookback::with_initial_extremum(OptionType::Put, 100.0, 1.0, 10, 70.0)
        .with_monitoring(BarrierMonitoring::Discrete {
            observation_steps: vec![0, 10],
        });
    put.on_event(&mut create_state(0, 100.0))
        .expect("valid payoff event");
    put.on_event(&mut create_state(10, 90.0))
        .expect("valid payoff event");

    // 100 - min(70, 90) = 30
    let value = put.value(Currency::USD).expect("valid payoff");
    assert_eq!(value.amount(), 30.0);

    put.reset();
    assert_eq!(put.extreme_spot, Some(70.0));
}

#[test]
fn lookbacks_reject_missing_and_out_of_range_observations_before_execution() {
    use finstack_quant_core::math::time_grid::TimeGrid;
    let grid = TimeGrid::uniform(1.0, 3).expect("grid");
    for schedule in [
        BarrierMonitoring::Continuous { start_step: 3 },
        BarrierMonitoring::Discrete {
            observation_steps: vec![],
        },
        BarrierMonitoring::Discrete {
            observation_steps: vec![0, 3],
        },
        BarrierMonitoring::Discrete {
            observation_steps: vec![2, 1],
        },
    ] {
        let fixed =
            Lookback::new(OptionType::Call, 100.0, 1.0, 2).with_monitoring(schedule.clone());
        let floating =
            FloatingStrikeLookback::new(OptionType::Call, 1.0, 2).with_monitoring(schedule);
        assert!(fixed.validate_events(&grid).is_err());
        assert!(floating.validate_events(&grid).is_err());
    }
}

#[test]
fn completed_lookback_monitoring_requires_history_and_still_settles_at_maturity() {
    use finstack_quant_core::math::time_grid::TimeGrid;
    let grid = TimeGrid::uniform(1.0, 1).expect("grid");
    let completed = BarrierMonitoring::Discrete {
        observation_steps: vec![],
    };
    let mut fixed = Lookback::with_initial_extremum(OptionType::Call, 100.0, 1.0, 1, 120.0)
        .with_monitoring(completed.clone());
    fixed.validate_events(&grid).expect("historical maximum");
    fixed.on_event(&mut create_state(1, 150.0)).expect("settle");
    assert_eq!(fixed.value(Currency::USD).expect("fixed").amount(), 20.0);
    let mut floating =
        FloatingStrikeLookback::with_initial_extremum(OptionType::Call, 1.0, 1, 80.0)
            .with_monitoring(completed.clone());
    floating.validate_events(&grid).expect("historical minimum");
    floating
        .on_event(&mut create_state(1, 150.0))
        .expect("settle");
    assert_eq!(
        floating.value(Currency::USD).expect("floating").amount(),
        70.0
    );
    let missing_terminal =
        FloatingStrikeLookback::with_initial_extremum(OptionType::Call, 1.0, 2, 80.0)
            .with_monitoring(completed);
    assert!(missing_terminal.validate_events(&grid).is_err());
}

#[test]
fn discrete_monitoring_ignores_unobserved_steps() {
    // Path 100 -> 150 (step 1, unobserved) -> 110 (step 2, observed).
    let path = [(0, 100.0), (1, 150.0), (2, 110.0)];
    let monitoring = BarrierMonitoring::Discrete {
        observation_steps: vec![2],
    };

    let mut fixed =
        Lookback::new(OptionType::Call, 100.0, 1.0, 2).with_monitoring(monitoring.clone());
    let mut floating_put =
        FloatingStrikeLookback::new(OptionType::Put, 1.0, 2).with_monitoring(monitoring.clone());
    let mut floating_call =
        FloatingStrikeLookback::new(OptionType::Call, 1.0, 2).with_monitoring(monitoring);
    for (step, spot) in path {
        let mut state = create_state(step, spot);
        fixed.on_event(&mut state).expect("valid payoff event");
        floating_put
            .on_event(&mut state)
            .expect("valid payoff event");
        floating_call
            .on_event(&mut state)
            .expect("valid payoff event");
    }

    // Only step 2 is observed: max = min = 110 and S_T = 110.
    assert_eq!(
        fixed.value(Currency::USD).expect("valid payoff").amount(),
        10.0
    );
    assert_eq!(
        floating_put
            .value(Currency::USD)
            .expect("valid payoff")
            .amount(),
        0.0
    );
    assert_eq!(
        floating_call
            .value(Currency::USD)
            .expect("valid payoff")
            .amount(),
        0.0
    );
}

/// Fixed- and floating-strike payoffs on fixed paths, fresh and seasoned,
/// with continuous and discrete monitoring, across two resets.
#[test]
fn lookback_payoffs_on_fixed_paths_are_bit_stable() {
    let path = [100.0, 112.5, 87.25, 131.0, 96.5, 104.75];
    let discrete = BarrierMonitoring::Discrete {
        observation_steps: vec![1, 2, 5],
    };
    type TrackedPayoff = Box<dyn FnMut(&mut PathState) -> Option<f64>>;
    let mut payoffs: Vec<TrackedPayoff> = Vec::new();
    macro_rules! track {
        ($payoff:expr_2021) => {{
            let mut payoff = $payoff;
            payoffs.push(Box::new(move |state: &mut PathState| {
                if state.step == 0 {
                    payoff.reset();
                }
                payoff.on_event(state).expect("finite spot");
                (state.step == 5).then(|| payoff.value(Currency::USD).expect("payoff").amount())
            }));
        }};
    }
    track!(Lookback::new(OptionType::Call, 100.0, 2.0, 5));
    track!(Lookback::new(OptionType::Put, 100.0, 2.0, 5));
    track!(Lookback::with_initial_extremum(
        OptionType::Call,
        100.0,
        2.0,
        5,
        140.0
    ));
    track!(Lookback::with_initial_extremum(
        OptionType::Put,
        100.0,
        2.0,
        5,
        70.0
    ));
    track!(Lookback::new(OptionType::Call, 100.0, 2.0, 5).with_monitoring(discrete.clone()));
    track!(FloatingStrikeLookback::new(OptionType::Call, 2.0, 5));
    track!(FloatingStrikeLookback::new(OptionType::Put, 2.0, 5));
    track!(FloatingStrikeLookback::with_initial_extremum(
        OptionType::Call,
        2.0,
        5,
        80.0
    ));
    track!(FloatingStrikeLookback::with_initial_extremum(
        OptionType::Put,
        2.0,
        5,
        150.0
    ));
    track!(FloatingStrikeLookback::new(OptionType::Call, 2.0, 5).with_monitoring(discrete.clone()));
    track!(FloatingStrikeLookback::new(OptionType::Put, 2.0, 5).with_monitoring(discrete));

    let expected = [
        62.0, 25.5, 80.0, 60.0, 25.0, 35.0, 52.5, 49.5, 90.5, 35.0, 15.5,
    ];
    for _ in 0..2 {
        let mut finals = vec![None; payoffs.len()];
        for (step, &spot) in path.iter().enumerate() {
            let mut state = create_state(step, spot);
            for (value, payoff) in finals.iter_mut().zip(payoffs.iter_mut()) {
                *value = payoff(&mut state);
            }
        }
        assert_eq!(finals, expected.map(Some));
    }
}
#[test]
fn continuous_bridge_resets_and_samples_both_sides() {
    let mut call = Lookback::new(OptionType::Call, 100.0, 1.0, 1)
        .with_continuous_monitoring(0.2)
        .unwrap();
    let mut put = Lookback::new(OptionType::Put, 100.0, 1.0, 1)
        .with_continuous_monitoring(0.2)
        .unwrap();
    for _ in 0..2 {
        let mut start = PathState::new(0, 0.0);
        start.set(StateKey::Spot, 100.0);
        let mut end = PathState::new(1, 1.0);
        end.set(StateKey::Spot, 100.0);
        end.set_uniform_random(0.5);
        call.on_event(&mut start).unwrap();
        call.on_event(&mut end).unwrap();
        put.on_event(&mut start).unwrap();
        put.on_event(&mut end).unwrap();
        // Independent log-bridge median extrema with two equal endpoints,
        // 20% volatility and a one-year interval. Allow exponential roundoff.
        assert!((call.value(Currency::USD).unwrap().amount() - 12.49527134133746).abs() < 1e-10);
        assert!((put.value(Currency::USD).unwrap().amount() - 11.107374729933163).abs() < 1e-10);
        call.reset();
        put.reset();
    }
}

#[test]
fn anchored_excursion_survives_rounding_and_rejects_invalid_draws() {
    // Decision 19. V=2^-120, Q=2^120. Rounded standalone maximum equals strike.
    let mut call = Lookback::new(OptionType::Call, 2.0, 1.329227995784916e36, 1)
        .with_continuous_monitoring(8.673617379884035e-19)
        .unwrap();
    assert!(!call.needs_uniform_at(0));
    assert!(call.needs_uniform_at(1));
    let mut start = PathState::new(0, 0.0);
    start.set(StateKey::Spot, 1.0);
    call.on_event(&mut start).unwrap();
    let mut end = PathState::new(1, 1.0);
    end.set(StateKey::Spot, 2.0);
    for u in [0.0, 1.0, f64::NAN] {
        end.set_uniform_random(u);
        assert!(call.on_event(&mut end).is_err());
        assert!(call.value(Currency::USD).is_err());
    }
    end.set_uniform_random(0.5);
    call.on_event(&mut end).unwrap();
    assert!((call.value(Currency::USD).unwrap().amount() - 1.0).abs() < 1e-14);
}

#[test]
fn floating_terminal_is_separate_from_discrete_observations() {
    let mut call = FloatingStrikeLookback::new(OptionType::Call, 1.0, 4).with_monitoring(
        BarrierMonitoring::Discrete {
            observation_steps: vec![1, 2],
        },
    );
    assert!(call.supports_lrm_greeks());
    call.on_event(&mut PathState::new(0, 0.0)).unwrap();
    assert!(call.on_event(&mut create_state(2, 110.0)).is_err());
    call.on_event(&mut create_state(1, 90.0)).unwrap();
    call.on_event(&mut create_state(2, 110.0)).unwrap();
    call.on_event(&mut PathState::new(3, 0.3)).unwrap();
    assert!(call.value(Currency::USD).is_err());
    call.on_event(&mut create_state(4, 120.0)).unwrap();
    assert_eq!(call.value_amount(Currency::USD).unwrap(), 30.0);
    assert!(call.on_event(&mut create_state(4, 110.0)).is_err());
}
