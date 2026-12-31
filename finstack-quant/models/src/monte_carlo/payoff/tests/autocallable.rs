use super::*;
use crate::monte_carlo::traits::StateKey;

#[test]
fn test_autocallable_creation() {
    let observation_dates = vec![0.25, 0.5, 0.75, 1.0];
    let observations = vec![
        AutocallObservation {
            call: Some(1.05),
            coupon: Some((1.05, 0.08)),
        },
        AutocallObservation {
            call: Some(1.05),
            coupon: Some((1.05, 0.08)),
        },
        AutocallObservation {
            call: Some(1.05),
            coupon: Some((1.05, 0.08)),
        },
        AutocallObservation {
            call: Some(1.05),
            coupon: Some((1.05, 0.10)),
        },
    ];

    let payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates,
        observations,
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::CapitalProtection {
            cap_level: 1.2,
            floor: 0.9,
            participation_rate: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0, 1.0, 1.0, 1.0],
    })
    .expect("test fixture is well-formed");

    assert_eq!(payoff.observation_dates.len(), 4);
    assert_eq!(payoff.initial_spot, 100.0);
    assert!(payoff.autocalled_at.is_none());
}

#[test]
fn test_autocallable_early_exercise() {
    let observation_dates = vec![0.25, 0.5];
    let observations = vec![
        AutocallObservation {
            call: Some(1.05),
            coupon: Some((1.05, 0.08)),
        },
        AutocallObservation {
            call: Some(1.05),
            coupon: Some((1.05, 0.10)),
        },
    ];

    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates,
        observations,
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::CapitalProtection {
            cap_level: 1.2,
            floor: 0.9,
            participation_rate: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0, 1.0],
    })
    .expect("test fixture is well-formed");

    let mut early = PathState::new(9, 0.25_f64.next_down());
    early.set(StateKey::Spot, 106.0);
    payoff.on_event(&mut early).unwrap();
    assert!(payoff.autocalled_at.is_none());

    // Simulate first observation date with spot above barrier
    let mut state = PathState::new(10, 0.25);
    state.set(StateKey::Spot, 106.0); // Above 105 barrier

    payoff.on_event(&mut state).expect("valid payoff event");

    assert_eq!(payoff.autocalled_at, Some(0));

    let value = payoff.value(Currency::USD).expect("valid payoff");
    // Should be coupon (0.08) + principal (1.0) = 1.08 * notional
    assert!((value.amount() - 108_000.0).abs() < 1e-6);
}

#[test]
fn capture_preserves_coupon_memory_payment_dates_and_stops_at_call() {
    use time::macros::date;
    let dates = [
        date!(2026 - 04 - 03),
        date!(2026 - 07 - 03),
        date!(2026 - 10 - 05),
    ];
    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates: vec![0.25, 0.50, 0.75],
        observations: vec![
            AutocallObservation {
                call: Some(1.10),
                coupon: Some((0.90, 0.02)),
            },
            AutocallObservation {
                call: Some(1.10),
                coupon: Some((0.90, 0.03)),
            },
            AutocallObservation {
                call: Some(1.10),
                coupon: Some((0.90, 0.04)),
            },
        ],
        memory_coupons: true,
        final_payoff_type: FinalPayoffType::Participation {
            cap_level: 1.5,
            participation_rate: 1.0,
        },
        notional: Money::from((1000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.02, 1.01, 1.00],
    })
    .unwrap()
    .with_payment_schedule(
        dates
            .into_iter()
            .zip([0.969, 0.9595, 0.95])
            .map(Some)
            .collect(),
        dates[2],
        vec![],
    )
    .unwrap();
    let mut path = crate::capture::CapturedPath::new(0);
    let request = crate::capture::PathRequest::all();
    let budget = std::sync::atomic::AtomicUsize::new(8192);
    let mut writer =
        crate::monte_carlo::traits::PayoffCapture::new(&mut path, &request, &budget, Some(0.95));
    for (step, spot) in [100., 80., 120., 125.].into_iter().enumerate() {
        let mut node = PathState::new(step, [0., 0.25, 0.5, 0.75][step]);
        node.set(StateKey::Spot, spot);
        payoff.on_event(&mut node).unwrap();
        payoff.capture(&node, Currency::USD, &mut writer).unwrap();
    }
    assert_eq!(payoff.economic_end(), Some(2));
    // The missed and current coupons settle together on the second
    // payment date. The schedule supplies its own discount factor.
    assert!(
        path.cashflows
            .iter()
            .all(|flow| flow.discount_factor == Some(0.9595))
    );
    assert_eq!(path.cashflows.len(), 2);
    assert_eq!(path.cashflows[0].amount.amount(), 50.0);
    assert_eq!(path.cashflows[1].amount.amount(), 1000.0);
    assert!(
        path.cashflows
            .iter()
            .all(|f| f.step == 2 && f.payment_date == Some(dates[1]))
    );
    assert_eq!(
        path.events
            .iter()
            .map(|e| e.kind.as_str())
            .collect::<Vec<_>>(),
        ["missed_coupon", "continue", "coupon", "autocall"]
    );
    assert!((payoff.value(Currency::USD).unwrap().amount() - 1060.5).abs() < 1e-10);
}

#[test]
fn test_autocallable_capital_protection() {
    let observation_dates = vec![1.0];
    let observations = vec![AutocallObservation {
        call: Some(1.20),
        coupon: Some((1.20, 0.0)),
    }];

    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates,
        observations,
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::CapitalProtection {
            cap_level: 1.2,
            floor: 0.9,
            participation_rate: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0],
    })
    .expect("test fixture is well-formed");

    // Not autocalled, final spot is below initial
    let mut state = PathState::new(100, 1.0);
    state.set(StateKey::Spot, 80.0); // Below initial

    // Verify spot is set correctly
    assert_eq!(state.spot(), Some(80.0), "Spot should be set to 80.0");

    payoff.on_event(&mut state).expect("valid payoff event");

    let value = payoff.value(Currency::USD).expect("valid payoff");

    // Capital protection: max(0.9, 1.0 * 0.8) = 0.9
    // Expected: 90_000.0 (0.9 * 100_000.0)
    assert!(
        (value.amount() - 90_000.0).abs() < 1e-6,
        "Expected 90_000.0 but got {}",
        value.amount()
    );
}

#[test]
fn missing_spot_event_returns_error() {
    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates: vec![1.0],
        observations: vec![AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.0)),
        }],
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::Participation {
            cap_level: 1.5,
            participation_rate: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0],
    })
    .expect("test fixture is well-formed");

    let mut state = PathState::new(100, 1.0);
    let error = payoff
        .on_event(&mut state)
        .expect_err("missing spot must fail the path");
    assert!(error.to_string().contains("requires SPOT"));
}

#[test]
fn test_autocallable_reset() {
    let observation_dates = vec![0.25];
    let observations = vec![AutocallObservation {
        call: Some(1.05),
        coupon: Some((1.05, 0.08)),
    }];

    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates,
        observations,
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::CapitalProtection {
            cap_level: 1.2,
            floor: 0.9,
            participation_rate: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0],
    })
    .expect("test fixture is well-formed");

    let mut state = PathState::new(10, 0.25);
    state.set(StateKey::Spot, 106.0);
    payoff.on_event(&mut state).expect("valid payoff event");
    assert!(payoff.autocalled_at.is_some());

    payoff.reset();
    assert!(payoff.autocalled_at.is_none());
    assert_eq!(payoff.min_spot_observed, None);
}

#[test]
fn test_final_knock_in_barrier_scales_from_initial_spot() {
    let notional = Money::from((100_000_i64, Currency::USD));
    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates: vec![1.0],
        observations: vec![AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.0)),
        }],
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::KnockInPut {
            final_barrier: 0.6,
            strike_ratio: 1.0,
        },
        notional,
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0],
    })
    .expect("test fixture is well-formed");

    let mut state = PathState::new(100, 1.0);
    state.set(StateKey::Spot, 55.0);
    payoff.on_event(&mut state).expect("valid payoff event");

    let value = payoff.value(Currency::USD).expect("valid payoff");
    // Knocked in at spot=55, strike_ratio=1.0, S0=100: put loss = max(1.0 - 0.55, 0)
    // = 0.45, and the note pays principal - put_loss = 1.0 - 0.45 = 0.55.
    let expected = 55_000.;
    assert!(
        (value.amount() - expected).abs() < 1e-6,
        "A 60% final barrier should knock in when spot hits 55 on a 100 initial spot, \
         paying principal minus the put loss (0.55 x notional); got {}",
        value.amount()
    );
}

/// `KnockInPut.strike_ratio` is a ratio of the initial level, like
/// `final_barrier`: on a 200 initial spot a 1.0 strike ratio puts the
/// strike at 200. Reference: the term-sheet payoff
/// `1 - max(K/S0 - S_T/S0, 0)` evaluated by hand, 1 - (1.0 - 110/200) =
/// 0.55; 1e-9 relative covers the two f64 divisions.
#[test]
fn knock_in_put_strike_is_a_ratio_of_initial_spot() {
    let notional = Money::from((100_000_i64, Currency::USD));
    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates: vec![1.0],
        observations: vec![AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.0)),
        }],
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::KnockInPut {
            final_barrier: 0.6,
            strike_ratio: 1.0,
        },
        notional,
        initial_spot: 200.0,
        payment_df_ratios: vec![1.0],
    })
    .expect("test fixture is well-formed");

    let mut state = PathState::new(100, 1.0);
    state.set(StateKey::Spot, 110.0);
    payoff.on_event(&mut state).expect("valid payoff event");

    let value = payoff.value(Currency::USD).expect("valid payoff");
    let expected = 55_000.;
    assert!(
        (value.amount() - expected).abs() <= 1e-9 * expected,
        "strike_ratio 1.0 on S0=200 must strike at 200: got {}, expected {expected}",
        value.amount()
    );
}

#[test]
fn skipped_observations_are_not_filled_from_a_later_spot() {
    let observation_dates = vec![0.25, 0.5, 0.75, 1.0];
    let observations = vec![
        AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.05)),
        },
        AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.06)),
        },
        AutocallObservation {
            call: Some(1.05),
            coupon: Some((1.05, 0.07)),
        },
        AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.08)),
        },
    ];

    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates,
        observations,
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::CapitalProtection {
            cap_level: 1.2,
            floor: 0.9,
            participation_rate: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0, 1.0, 1.0, 1.0],
    })
    .expect("test fixture is well-formed");

    let mut state = PathState::new(1, 0.75);
    state.set(StateKey::Spot, 106.0);
    assert!(payoff.on_event(&mut state).is_err());
    assert_eq!(payoff.next_obs_idx, 0);
    assert!(payoff.value(Currency::USD).is_err());
}

#[test]
fn participation_caps_the_spot_ratio_before_applying_the_rate() {
    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates: vec![1.0],
        observations: vec![AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.0)),
        }],
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::Participation {
            cap_level: 1.2,
            participation_rate: 0.5,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0],
    })
    .expect("test fixture is well-formed");

    let mut state = PathState::new(100, 1.0);
    state.set(StateKey::Spot, 150.0);
    payoff.on_event(&mut state).expect("valid payoff event");

    let value = payoff.value(Currency::USD).expect("valid payoff");
    let expected = 110_000.;
    assert!(
        (value.amount() - expected).abs() < 1e-6,
        "50% of 20% capped upside should pay 110% of notional: expected {expected}, got {}",
        value.amount()
    );
}

/// The knock-in barrier is monitored *discretely* at the observation dates
/// only (see `types.rs` barrier-monitoring convention). A spot excursion
/// below the barrier on a non-observation time step must NOT knock the note
/// in. Before the fix, `on_event` updated `min_spot_observed` on every MC
/// time step, so an intermediate-step dip wrongly triggered the knock-in.
#[test]
fn knock_in_barrier_monitored_only_at_discrete_observation_dates() {
    // Single observation date at t = 1.0; final knock-in barrier 60%.
    let observation_dates = vec![1.0];
    let observations = vec![AutocallObservation {
        call: Some(2.0),
        coupon: Some((2.0, 0.0)),
    }];

    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates,
        observations,
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::KnockInPut {
            final_barrier: 0.6,
            strike_ratio: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0],
    })
    .expect("test fixture is well-formed");

    // Intermediate (non-observation) time step at t = 0.5 with spot = 40,
    // which is *below* the 60.0 knock-in barrier. Because t = 0.5 is not an
    // observation date, this excursion must be ignored for knock-in.
    let mut mid = PathState::new(1, 0.5);
    mid.set(StateKey::Spot, 40.0);
    payoff.on_event(&mut mid).expect("valid payoff event");

    // The dip must NOT have been recorded — discrete monitoring only.
    assert_eq!(
        payoff.min_spot_observed, None,
        "an intermediate-step dip must not be recorded for discrete knock-in monitoring"
    );

    // Observation date at t = 1.0 with spot = 95 (well above the barrier).
    let mut obs = PathState::new(1, 1.0);
    obs.set(StateKey::Spot, 95.0);
    payoff.on_event(&mut obs).expect("valid payoff event");

    let value = payoff.value(Currency::USD).expect("valid payoff");
    // Knock-in monitored only at t=1.0 where spot=95 > 60 barrier => NOT
    // knocked in => full principal returned.
    assert!(
        (value.amount() - 100_000.0).abs() < 1e-6,
        "with discrete monitoring the note is not knocked in (obs-date spot 95 \
         > 60 barrier); expected full principal 100_000, got {}",
        value.amount()
    );
}

/// Memory ("Phoenix") feature: when the product autocalls at a later
/// observation date, every coupon from earlier observation dates whose
/// barrier was not met must be accrued and paid in full on the autocall
/// date. Before the fix, only the coupon at the autocall date was paid and
/// the earlier missed coupons were silently lost, underpricing the note.
#[test]
fn memory_coupons_accrue_unpaid_earlier_coupons_on_autocall() {
    // Three observation dates. Barriers 0 and 1 are unreachable (200%),
    // barrier 2 is 105%. The path breaches only at observation 2.
    let observation_dates = vec![0.25, 0.5, 0.75];
    let observations = vec![
        AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.03)),
        },
        AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.04)),
        },
        AutocallObservation {
            call: Some(1.05),
            coupon: Some((1.05, 0.05)),
        },
    ];

    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates,
        observations,
        memory_coupons: true,
        final_payoff_type: FinalPayoffType::Participation {
            cap_level: 1.5,
            participation_rate: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0, 1.0, 1.0],
    })
    .expect("test fixture is well-formed");

    for (step, time) in [(1, 0.25), (2, 0.5)] {
        let mut state = PathState::new(step, time);
        state.set(StateKey::Spot, 100.0);
        payoff.on_event(&mut state).unwrap();
    }
    let mut state = PathState::new(3, 0.75);
    state.set(StateKey::Spot, 110.0); // above the 105% barrier at index 2
    payoff.on_event(&mut state).expect("valid payoff event");
    assert_eq!(payoff.autocalled_at, Some(2));

    let value = payoff.value(Currency::USD).expect("valid payoff");
    // Memory: accrued coupons = 0.03 + 0.04 + 0.05 = 0.12, plus principal.
    // Payoff = (0.12 + 1.0) * 100_000 = 112_000.
    let expected = 112_000.;
    assert!(
        (value.amount() - expected).abs() < 1e-6,
        "memory autocallable must pay the cumulative accrued coupons \
         (0.12 + principal); expected {expected}, got {}",
        value.amount()
    );
}

/// Regression guard: with `memory_coupons = false` (the default), an
/// autocall must still pay ONLY the coupon at the autocall date — earlier
/// missed coupons are not accrued. This pins the non-memory pricing so the
/// memory feature cannot leak into ordinary autocallables.
#[test]
fn non_memory_autocall_pays_only_the_autocall_date_coupon() {
    let observation_dates = vec![0.25, 0.5, 0.75];
    let observations = vec![
        AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.03)),
        },
        AutocallObservation {
            call: Some(2.0),
            coupon: Some((2.0, 0.04)),
        },
        AutocallObservation {
            call: Some(1.05),
            coupon: Some((1.05, 0.05)),
        },
    ];

    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates,
        observations,
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::Participation {
            cap_level: 1.5,
            participation_rate: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0, 1.0, 1.0],
    })
    .expect("test fixture is well-formed");

    for (step, time) in [(1, 0.25), (2, 0.5)] {
        let mut state = PathState::new(step, time);
        state.set(StateKey::Spot, 100.0);
        payoff.on_event(&mut state).unwrap();
    }
    let mut state = PathState::new(3, 0.75);
    state.set(StateKey::Spot, 110.0);
    payoff.on_event(&mut state).expect("valid payoff event");
    assert_eq!(payoff.autocalled_at, Some(2));

    let value = payoff.value(Currency::USD).expect("valid payoff");
    // Non-memory: only coupon[2] = 0.05 is paid, plus principal.
    let expected = 105_000.;
    assert!(
        (value.amount() - expected).abs() < 1e-6,
        "non-memory autocallable must pay only the autocall-date coupon \
         (0.05 + principal); expected {expected}, got {}",
        value.amount()
    );
}
#[test]
fn coupon_barrier_releases_memory_without_autocall() {
    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates: vec![0.5, 1.0],
        observations: vec![
            AutocallObservation {
                call: Some(2.0),
                coupon: Some((0.95, 0.03)),
            },
            AutocallObservation {
                call: Some(2.0),
                coupon: Some((0.95, 0.04)),
            },
        ],
        memory_coupons: true,
        final_payoff_type: FinalPayoffType::Participation {
            cap_level: 1.5,
            participation_rate: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0, 1.0],
    })
    .expect("payoff");

    let mut first = PathState::new(1, 0.5);
    first.set(StateKey::Spot, 90.0);
    payoff.on_event(&mut first).expect("first observation");
    assert_eq!(payoff.autocalled_at, None);

    let mut second = PathState::new(2, 1.0);
    second.set(StateKey::Spot, 100.0);
    payoff.on_event(&mut second).expect("second observation");
    assert_eq!(payoff.autocalled_at, None);
    assert_eq!(
        payoff.value(Currency::USD).expect("valid payoff").amount(),
        107_000.0
    );
}

#[test]
fn autocall_redemption_uses_contractual_payment_discount_ratio() {
    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates: vec![0.5],
        observations: vec![AutocallObservation {
            call: Some(1.0),
            coupon: Some((2.0, 0.0)),
        }],
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::Participation {
            cap_level: 1.5,
            participation_rate: 1.0,
        },
        notional: Money::from((100_000_i64, Currency::USD)),
        initial_spot: 100.0,
        payment_df_ratios: vec![0.97],
    })
    .expect("payoff");
    let mut state = PathState::new(1, 0.5);
    state.set(StateKey::Spot, 110.0);
    payoff.on_event(&mut state).expect("autocall observation");

    assert_eq!(
        payoff.value(Currency::USD).expect("valid payoff").amount(),
        97_000.0
    );
}

#[test]
fn live_trigger_geometry_distinguishes_contract_decimal_from_binary() {
    // 70% of the contractual 100 level is exactly 70. The nearest binary
    // 0.7 is strictly smaller, so 70 exceeds the raw binary threshold.
    for (convention, level, expected) in [
        (
            TriggerConvention::ContractDecimal,
            69.999_999_999_999_99,
            699.999_999_999_999_9,
        ),
        (TriggerConvention::ContractDecimal, 70., 700.),
        (
            TriggerConvention::ContractDecimal,
            70.000_000_000_000_01,
            1000.,
        ),
        (TriggerConvention::Binary, 70., 1000.),
    ] {
        let mut payoff = AutocallablePayoff::new(AutocallableParams {
            trigger_convention: convention,
            observation_dates: vec![1.],
            observations: vec![AutocallObservation {
                call: None,
                coupon: None,
            }],
            memory_coupons: false,
            final_payoff_type: FinalPayoffType::KnockInPut {
                final_barrier: 0.7,
                strike_ratio: 1.,
            },
            notional: Money::from((1000_i64, Currency::USD)),
            initial_spot: 100.,
            payment_df_ratios: vec![1.],
        })
        .unwrap();
        let mut state = PathState::new(1, 1.);
        state.set(StateKey::Spot, level);
        payoff.on_event(&mut state).unwrap();
        assert!((payoff.value(Currency::USD).unwrap().amount() - expected).abs() < 1e-12);
    }
    // In the opposite direction binary 0.1 exceeds the published 10%.
    let row = AutocallObservation {
        call: Some(0.1),
        coupon: Some((0.1, 0.02)),
    };
    let decision = row
        .observe(100., 1000., None, TriggerConvention::ContractDecimal)
        .unwrap();
    assert!(decision.called);
    assert_eq!(decision.earned, Some(Decimal::new(2, 2)));
}

#[test]
fn rejected_final_payment_does_not_consume_the_observation() {
    // At 200 the note owes twice the largest representable principal.
    // A rejected callback must leave this same fixing available at par.
    let notional = Money::from_decimal_str("79228162514264337593543950335", Currency::USD).unwrap();
    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        trigger_convention: TriggerConvention::Binary,
        observation_dates: vec![1.],
        observations: vec![AutocallObservation {
            call: None,
            coupon: None,
        }],
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::Participation {
            participation_rate: 1.,
            cap_level: 2.,
        },
        notional,
        initial_spot: 100.,
        payment_df_ratios: vec![1.],
    })
    .unwrap();
    let mut state = PathState::new(1, 1.);
    state.set(StateKey::Spot, 200.);
    assert!(payoff.on_event(&mut state).is_err());
    assert!(payoff.value(Currency::USD).is_err());
    state.set(StateKey::Spot, 100.);
    payoff.on_event(&mut state).unwrap();
    assert_eq!(payoff.value(Currency::USD).unwrap(), notional);
}

#[test]
fn rounded_trigger_must_not_fabricate_an_inclusive_call() {
    // Binary64 0.1 is just above 1/10. Its exact product with 1000
    // exceeds 100, even though the nearest binary64 product equals 100.
    let row = AutocallObservation {
        call: Some(0.1),
        coupon: Some((0.1, 0.02)),
    };
    let decision = row
        .observe(100., 1000., Some(Decimal::ZERO), TriggerConvention::Binary)
        .unwrap();
    assert!(!decision.called);
    assert_eq!(decision.earned, None);
    assert_eq!(decision.memory, Decimal::new(2, 2));
}

#[test]
fn capital_protection_caps_before_oversized_performance() {
    // MC-20 capital protection pays 150% at the capped performance.
    let ratio = FinalPayoffType::CapitalProtection {
        cap_level: 1.2,
        floor: 0.9,
        participation_rate: 1.25,
    }
    .redemption_ratio(1e300, Some(1e300), 1e-300, TriggerConvention::Binary)
    .unwrap();
    assert_eq!(ratio, 1.5);
}

#[test]
fn call_and_memory_release_have_independent_triggers() {
    // Record 20. An absent coupon lapses on call, a qualifying zero
    // coupon releases prior memory, and a separate coupon can also fail.
    for (coupon, expected) in [
        (None, 970.),
        (Some((1.0, 0.0)), 989.4),
        (Some((1.125, 0.03)), 1018.5),
        (Some((1.125, -0.03)), 960.3),
        (Some((1.25, 0.03)), 970.),
    ] {
        let mut payoff = AutocallablePayoff::new(AutocallableParams {
            trigger_convention: TriggerConvention::Binary,
            observation_dates: vec![0.25, 0.5],
            observations: vec![
                AutocallObservation {
                    call: None,
                    coupon: Some((1.0, 0.02)),
                },
                AutocallObservation {
                    call: Some(1.125),
                    coupon,
                },
            ],
            memory_coupons: true,
            final_payoff_type: FinalPayoffType::KnockInPut {
                final_barrier: 0.6,
                strike_ratio: 1.0,
            },
            notional: Money::from((1000_i64, Currency::USD)),
            initial_spot: 100.,
            payment_df_ratios: vec![1.0, 0.97],
        })
        .unwrap();
        for (step, time, spot) in [(1, 0.25, 90.), (2, 0.5, 112.5)] {
            let mut state = PathState::new(step, time);
            state.set(StateKey::Spot, spot);
            payoff.on_event(&mut state).unwrap();
        }
        assert_eq!(payoff.economic_end(), Some(2));
        assert!((payoff.value_amount(Currency::USD).unwrap() - expected).abs() < 1e-10);
        assert!(payoff.value(Currency::EUR).is_err());
    }
}
