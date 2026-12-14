use super::*;
use crate::monte_carlo::traits::state_keys;

fn create_state(step: usize, spot: f64) -> PathState {
    let mut state = PathState::new(step, step as f64 * 0.1);
    state.set(state_keys::SPOT, spot);
    state
}

#[test]
fn averaging_wire_accepts_only_canonical_names() {
    for method in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
        let name = method.to_string();
        let wire = serde_json::json!(name);
        assert_eq!(serde_json::to_value(method).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<AveragingMethod>(wire).unwrap(),
            method
        );
        for invalid in [name.to_uppercase(), name[..3].to_owned()] {
            assert!(serde_json::from_value::<AveragingMethod>(invalid.into()).is_err());
        }
    }
}

#[test]
fn observed_levels_qualify_the_target_and_control_separately() {
    let observed = |method, history: &[f64]| {
        Asian::with_history(OptionType::Call, 0.0, 1.0, method, vec![], history)
    };
    let signed = observed(AveragingMethod::Arithmetic, &[1e16, 1., -1e16]).unwrap();
    assert_eq!(signed.settlement().unwrap(), 1. / 3.);
    assert!(AsianPair::new(&signed).is_err());
    let zero = observed(AveragingMethod::Arithmetic, &[0., 100.]).unwrap();
    assert!(AsianPair::new(&zero).is_err());
    let product = observed(AveragingMethod::Geometric, &[0., 100.]).unwrap();
    assert_eq!(product.settlement().unwrap(), 0.);
    for invalid in [f64::INFINITY, f64::NAN, -1.] {
        assert!(observed(AveragingMethod::Geometric, &[0., invalid]).is_err());
    }
}

#[test]
fn asian_terms_are_finite_and_the_geometric_control_requires_a_positive_spot() {
    let arithmetic = |strike, quantity| {
        Asian::new(
            OptionType::Call,
            strike,
            quantity,
            AveragingMethod::Arithmetic,
            vec![1],
        )
    };
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(arithmetic(invalid, 1.0).is_err());
        assert!(arithmetic(1.0, invalid).is_err());
    }
    let mut paired = AsianPair::new(&arithmetic(-1.0, -2.0).unwrap()).unwrap();
    assert!(paired.on_event(&mut create_state(1, 0.0)).is_err());
    paired.on_event(&mut create_state(1, 2.0)).unwrap();
    assert_eq!(paired.arithmetic.settlement().unwrap(), -6.0);
    assert_eq!(paired.geometric.settlement().unwrap(), -6.0);
}

#[test]
fn arithmetic_gap_keeps_half_a_spacing_before_quantity_scaling() {
    let mut payoff = Asian::with_history(
        OptionType::Call,
        1.0,
        2.0,
        AveragingMethod::Arithmetic,
        vec![1],
        &[1.0],
    )
    .unwrap();
    payoff
        .on_event(&mut create_state(1, 1.0_f64.next_up()))
        .unwrap();
    assert_eq!(payoff.settlement().unwrap(), f64::EPSILON);
}

#[test]
fn observed_correction_survives_cancellation_with_a_future_fixing() {
    let mut call = Asian::with_history(
        OptionType::Call,
        0.,
        1.,
        AveragingMethod::Arithmetic,
        vec![1],
        &[-1e16, 1.],
    )
    .unwrap();
    for _ in 0..2 {
        call.reset();
        call.on_event(&mut create_state(1, 1e16)).unwrap();
        assert_eq!(call.settlement().unwrap(), 1. / 3.);
    }
}

#[test]
fn tied_scaled_levels_match_observed_levels_exactly() {
    let strike = 3e15;
    for direction in [OptionType::Call, OptionType::Put] {
        let mut payoff = Asian::with_history(
            direction,
            strike,
            1.,
            AveragingMethod::Geometric,
            vec![1, 1],
            &[strike, strike],
        )
        .unwrap()
        .with_fixing_multipliers(&[0.3, 0.3])
        .unwrap();
        for _ in 0..2 {
            payoff.reset();
            payoff.on_event(&mut create_state(1, 1e16)).unwrap();
            assert_eq!(payoff.settlement().unwrap(), 0.);
        }
    }
}

#[test]
fn asian_requires_ordered_rows_and_updates_a_whole_node_atomically() {
    let payoff = |steps| Asian::new(OptionType::Call, 0., 1., AveragingMethod::Arithmetic, steps);
    assert!(payoff(vec![1, 0]).is_err());
    let mut call = payoff(vec![1, 1])
        .unwrap()
        .with_fixing_multipliers(&[1., 3.])
        .unwrap();
    assert!(call.on_event(&mut create_state(1, f64::MAX)).is_err());
    assert!(call.settlement().is_err());
    call.on_event(&mut create_state(1, 3.)).unwrap();
    assert_eq!(call.settlement().unwrap(), 6.);
}

#[test]
fn representable_arithmetic_averages_survive_oversized_sums_and_products() {
    for observed in 0..=2 {
        let mut call = Asian::with_history(
            OptionType::Call,
            0.,
            1.,
            AveragingMethod::Arithmetic,
            vec![1; 2 - observed],
            &[f64::MAX; 2][..observed],
        )
        .unwrap();
        call.on_event(&mut create_state(1, f64::MAX)).unwrap();
        assert_eq!(call.settlement().unwrap(), f64::MAX);
    }
    // Two individually unrepresentable products cancel. The remaining
    // level contributes one unit to the three-fixing average.
    let mut call = Asian::new(
        OptionType::Call,
        0.75,
        2.,
        AveragingMethod::Arithmetic,
        vec![1, 2, 3],
    )
    .unwrap()
    .with_fixing_multipliers(&[2., 2., 1.])
    .unwrap();
    for _ in 0..2 {
        call.reset();
        for (step, spot) in [(1, f64::MAX), (2, -f64::MAX), (3, 3.)] {
            call.on_event(&mut create_state(step, spot)).unwrap();
        }
        assert_eq!(call.settlement().unwrap(), 0.5);
    }
}

#[test]
fn asian_pair_matches_separate_payoffs_with_history_and_repeated_fixings() {
    for option_type in [OptionType::Call, OptionType::Put] {
        for notional in [1.0, 250.0] {
            let history = &[90.0, 103.0];
            let fixing_steps = vec![0, 2, 2, 4];
            let multipliers = [0.95, 1.0, 1.08, 1.03];
            let mut arithmetic = Asian::with_history(
                option_type,
                100.0,
                notional,
                AveragingMethod::Arithmetic,
                fixing_steps.clone(),
                history,
            )
            .expect("arithmetic contract")
            .with_fixing_multipliers(&multipliers)
            .expect("arithmetic multipliers");
            let mut geometric = Asian::with_history(
                option_type,
                100.0,
                notional,
                AveragingMethod::Geometric,
                fixing_steps,
                history,
            )
            .expect("geometric contract")
            .with_fixing_multipliers(&multipliers)
            .expect("geometric multipliers");
            let mut pair = AsianPair::new(&arithmetic).expect("arithmetic target");
            assert_eq!(pair.max_event_step(), Some(4));

            // Different paths after each reset expose leakage in either
            // accumulator while keeping historical fixings intact.
            for spots in [
                [100.0, 1_000.0, 140.0, 1_000.0, 120.0],
                [80.0, 1_000.0, 60.0, 1_000.0, 70.0],
            ] {
                pair.reset();
                arithmetic.reset();
                geometric.reset();
                for (step, spot) in spots.into_iter().enumerate() {
                    let mut paired_state = create_state(step, spot);
                    let mut arithmetic_state = paired_state.clone();
                    let mut geometric_state = paired_state.clone();
                    pair.on_event(&mut paired_state).expect("paired event");
                    arithmetic
                        .on_event(&mut arithmetic_state)
                        .expect("arithmetic event");
                    geometric
                        .on_event(&mut geometric_state)
                        .expect("geometric event");
                    assert_eq!(paired_state.step, step);
                    assert_eq!(paired_state.time.to_bits(), (step as f64 * 0.1).to_bits());
                    assert_eq!(paired_state.spot(), Some(spot));
                    if step < 4 {
                        assert!(pair.value(Currency::USD).is_err());
                        assert!(pair.control_value(Currency::USD).is_err());
                        assert_eq!(arithmetic.snapshot(Currency::USD).unwrap(), None);
                        continue;
                    }
                    for (actual, expected) in [
                        (
                            pair.value(Currency::USD).expect("paired target"),
                            arithmetic.value(Currency::USD).expect("separate target"),
                        ),
                        (
                            pair.control_value(Currency::USD).expect("paired control"),
                            geometric.value(Currency::USD).expect("separate control"),
                        ),
                    ] {
                        assert_eq!(actual.currency(), expected.currency());
                        assert_eq!(actual.amount().to_bits(), expected.amount().to_bits());
                    }
                }
                assert_eq!(pair.arithmetic.totals.count, 6);
                assert_eq!(pair.geometric.totals.count, 6);
            }
        }
    }
}

#[test]
fn asian_pair_preserves_fully_observed_payoffs_on_reset() {
    for option_type in [OptionType::Call, OptionType::Put] {
        let observed = |averaging| {
            Asian::with_history(
                option_type,
                100.0,
                1.0,
                averaging,
                Vec::new(),
                &[64.0, 140.0],
            )
            .expect("fully observed contract")
        };
        let arithmetic = observed(AveragingMethod::Arithmetic);
        let geometric = observed(AveragingMethod::Geometric);
        let mut pair = AsianPair::new(&arithmetic).expect("arithmetic target");
        assert_eq!(pair.max_event_step(), None);
        for _ in 0..2 {
            pair.reset();
            // No future fixing needs a spot, even when events occur.
            pair.on_event(&mut PathState::new(0, 0.0))
                .expect("no fixing at event");
            assert_eq!(
                pair.value(Currency::USD).expect("paired target"),
                arithmetic.value(Currency::USD).expect("separate target")
            );
            assert_eq!(
                pair.control_value(Currency::USD).expect("paired control"),
                geometric.value(Currency::USD).expect("separate control")
            );
        }
    }
}

#[test]
fn asian_pair_rejects_geometric_target() {
    let geometric = Asian::new(
        OptionType::Call,
        100.0,
        1.0,
        AveragingMethod::Geometric,
        vec![1],
    )
    .expect("geometric contract");
    assert!(matches!(
        AsianPair::new(&geometric),
        Err(Error::Validation(_))
    ));
}

#[test]
fn test_asian_rejects_empty_fixings_without_history() {
    for option_type in [OptionType::Call, OptionType::Put] {
        for averaging in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
            let error = Asian::new(option_type, 100.0, 1.0, averaging, Vec::new())
                .expect_err("an average needs at least one fixing");
            assert!(matches!(error, Error::Validation(_)));

            let error = Asian::with_history(option_type, 100.0, 1.0, averaging, Vec::new(), &[])
                .expect_err("empty history does not supply a fixing");
            assert!(matches!(error, Error::Validation(_)));
        }
    }
}

#[test]
fn test_asian_duplicate_fixings_preserve_history_on_reset() {
    let fixing_steps = vec![0, 2, 2];
    let mut call = Asian::with_history(
        OptionType::Call,
        100.0,
        1.0,
        AveragingMethod::Arithmetic,
        fixing_steps.clone(),
        &[90.0],
    )
    .expect("historical and future fixings");
    let mut put = Asian::with_history(
        OptionType::Put,
        120.0,
        1.0,
        AveragingMethod::Arithmetic,
        fixing_steps,
        &[90.0],
    )
    .expect("historical and future fixings");

    for _ in 0..2 {
        call.reset();
        put.reset();
        for (step, spot) in [(0, 100.0), (1, 1_000.0), (2, 140.0)] {
            let mut state = create_state(step, spot);
            call.on_event(&mut state).expect("valid call fixing");
            put.on_event(&mut state).expect("valid put fixing");
        }
        assert_eq!(call.totals.count, 4);
        assert_eq!(put.totals.count, 4);
        assert_eq!(
            call.value(Currency::USD).expect("valid payoff").amount(),
            17.5
        );
        assert_eq!(
            put.value(Currency::USD).expect("valid payoff").amount(),
            2.5
        );
    }
}

#[test]
fn test_arithmetic_asian_call() {
    let fixing_steps = vec![0, 5, 10];
    let mut asian = Asian::new(
        OptionType::Call,
        100.0,
        1.0,
        AveragingMethod::Arithmetic,
        fixing_steps,
    )
    .expect("nonempty fixing schedule");

    // Simulate fixings: 90, 100, 110 -> average = 100
    let mut s0 = create_state(0, 90.0);
    let mut s1 = create_state(5, 100.0);
    let mut s2 = create_state(10, 110.0);
    asian.on_event(&mut s0).expect("valid payoff event");
    asian.on_event(&mut s1).expect("valid payoff event");
    asian.on_event(&mut s2).expect("valid payoff event");

    let value = asian.value(Currency::USD).expect("valid payoff");
    // Average = 100, strike = 100, payoff = 0
    assert_eq!(value.amount(), 0.0);
}

#[test]
fn test_arithmetic_asian_call_itm() {
    let fixing_steps = vec![0, 5, 10];
    let mut asian = Asian::new(
        OptionType::Call,
        100.0,
        1.0,
        AveragingMethod::Arithmetic,
        fixing_steps,
    )
    .expect("nonempty fixing schedule");

    // Average = (100 + 110 + 120) / 3 = 110
    let mut s1 = create_state(0, 100.0);
    asian.on_event(&mut s1).expect("valid payoff event");
    let mut s2 = create_state(5, 110.0);
    asian.on_event(&mut s2).expect("valid payoff event");
    let mut s3 = create_state(10, 120.0);
    asian.on_event(&mut s3).expect("valid payoff event");

    let value = asian.value(Currency::USD).expect("valid payoff");
    // max(110 - 100, 0) = 10
    assert_eq!(value.amount(), 10.0);
}

#[test]
fn test_geometric_asian_call() {
    let fixing_steps = vec![0, 5, 10];
    let mut asian = Asian::new(
        OptionType::Call,
        100.0,
        1.0,
        AveragingMethod::Geometric,
        fixing_steps,
    )
    .expect("nonempty fixing schedule");

    // Geometric average of (80, 100, 125) = (80*100*125)^(1/3) = 100
    let mut s4 = create_state(0, 80.0);
    asian.on_event(&mut s4).expect("valid payoff event");
    let mut s5 = create_state(5, 100.0);
    asian.on_event(&mut s5).expect("valid payoff event");
    let mut s6 = create_state(10, 125.0);
    asian.on_event(&mut s6).expect("valid payoff event");

    let value = asian.value(Currency::USD).expect("valid payoff");
    let expected_avg = (80.0 * 100.0 * 125.0_f64).powf(1.0 / 3.0);
    let expected_payoff = (expected_avg - 100.0).max(0.0);
    assert!((value.amount() - expected_payoff).abs() < 0.01);
}

#[test]
fn test_asian_put() {
    let fixing_steps = vec![0, 5, 10];
    let mut asian = Asian::new(
        OptionType::Put,
        100.0,
        1.0,
        AveragingMethod::Arithmetic,
        fixing_steps,
    )
    .expect("nonempty fixing schedule");

    // Average = (90 + 95 + 100) / 3 = 95
    let mut s7 = create_state(0, 90.0);
    asian.on_event(&mut s7).expect("valid payoff event");
    let mut s8 = create_state(5, 95.0);
    asian.on_event(&mut s8).expect("valid payoff event");
    let mut s9 = create_state(10, 100.0);
    asian.on_event(&mut s9).expect("valid payoff event");

    let value = asian.value(Currency::USD).expect("valid payoff");
    // max(100 - 95, 0) = 5
    assert_eq!(value.amount(), 5.0);
}

#[test]
fn asian_requires_all_distinct_nodes_once_before_settlement() {
    let mut payoff = Asian::new(
        OptionType::Put,
        100.0,
        1.0,
        AveragingMethod::Arithmetic,
        vec![1, 1, 3],
    )
    .unwrap();
    assert!(payoff.on_event(&mut create_state(3, 100.0)).is_err());
    payoff.on_event(&mut create_state(1, 70.0)).unwrap();
    assert!(payoff.on_event(&mut create_state(1, 70.0)).is_err());
    assert!(payoff.value(Currency::USD).is_err());
    assert!(payoff.snapshot(Currency::USD).unwrap().is_none());
    payoff.on_event(&mut create_state(3, 100.0)).unwrap();
    assert_eq!(payoff.snapshot(Currency::USD).unwrap(), Some(20.0));
    assert_eq!(payoff.value(Currency::USD).unwrap().amount(), 20.0);
}

#[test]
fn reset_discards_a_partially_observed_path() {
    let mut asian = Asian::new(
        OptionType::Call,
        100.0,
        1.0,
        AveragingMethod::Arithmetic,
        vec![0, 5, 10],
    )
    .unwrap();
    asian.on_event(&mut create_state(0, 100.0)).unwrap();
    asian.on_event(&mut create_state(5, 110.0)).unwrap();
    asian.reset();
    assert!(asian.snapshot(Currency::USD).unwrap().is_none());
    for step in [0, 5, 10] {
        asian.on_event(&mut create_state(step, 120.0)).unwrap();
    }
    assert_eq!(asian.value_amount(Currency::USD).unwrap(), 20.0);
}

#[test]
fn repeated_asian_fixings_allow_distinct_forward_multipliers() {
    for averaging in [AveragingMethod::Arithmetic, AveragingMethod::Geometric] {
        let mut call =
            Asian::with_history(OptionType::Call, 95.0, 1.0, averaging, vec![2, 2], &[90.0])
                .expect("call")
                .with_fixing_multipliers(&[1.0, 1.1])
                .expect("scales");
        let average = match averaging {
            AveragingMethod::Arithmetic => 100.0,
            AveragingMethod::Geometric => {
                ((90.0_f64.ln() + 100.0_f64.ln() + 110.0_f64.ln()) / 3.0).exp()
            }
        };
        for _ in 0..2 {
            call.reset();
            call.on_event(&mut create_state(2, 100.0)).expect("fixings");
            assert_eq!(call.totals.count, 3);
            assert!(
                (call.value(Currency::USD).expect("payoff").amount() - (average - 95.0)).abs()
                    < 1e-12
            );
        }
    }
}

#[test]
fn asian_fixing_multipliers_reject_malformed_vectors() {
    for multipliers in [
        vec![],
        vec![0.0],
        vec![-1.0],
        vec![f64::NAN],
        vec![f64::INFINITY],
    ] {
        assert!(
            Asian::new(
                OptionType::Call,
                100.0,
                1.0,
                AveragingMethod::Arithmetic,
                vec![1]
            )
            .expect("call")
            .with_fixing_multipliers(&multipliers)
            .is_err()
        );
    }
}
