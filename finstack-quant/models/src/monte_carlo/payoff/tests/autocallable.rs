use super::*;
use crate::monte_carlo::traits::state_keys;

#[test]
fn test_autocallable_creation() {
    let observation_dates = vec![0.25, 0.5, 0.75, 1.0];
    let barriers = vec![1.05, 1.05, 1.05, 1.05];
    let coupons = vec![0.08, 0.08, 0.08, 0.10];

    let payoff = AutocallablePayoff::new(AutocallableParams {
        observation_dates,
        autocall_barriers: barriers.clone(),
        coupon_barriers: barriers,
        coupons,
        memory_coupons: false,
        final_barrier: 0.75,
        final_payoff_type: FinalPayoffType::CapitalProtection {
            floor: 0.9,
            participation_rate: 1.0,
        },
        cap_level: 1.2,
        notional: 100_000.0,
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
    let barriers = vec![1.05, 1.05];
    let coupons = vec![0.08, 0.10];

    let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons
        0.75, final_payoff_type: FinalPayoffType::CapitalProtection {
            floor: 0.9,
            participation_rate: 1.0,
        }, cap_level: 1.2, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0, 1.0] })
    .expect("test fixture is well-formed");

    let mut early = PathState::new(9, 0.25_f64.next_down());
    early.set(state_keys::SPOT, 106.0);
    payoff.on_event(&mut early).unwrap();
    assert!(payoff.autocalled_at.is_none());

    // Simulate first observation date with spot above barrier
    let mut state = PathState::new(10, 0.25);
    state.set(state_keys::SPOT, 106.0); // Above 105 barrier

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
        observation_dates: vec![0.25, 0.50, 0.75],
        autocall_barriers: vec![1.10; 3],
        coupon_barriers: vec![0.90; 3],
        coupons: vec![0.02, 0.03, 0.04],
        memory_coupons: true,
        final_barrier: 0.70,
        final_payoff_type: FinalPayoffType::Participation {
            participation_rate: 1.0,
        },
        cap_level: 1.5,
        notional: 1000.0,
        initial_spot: 100.0,
        payment_df_ratios: vec![1.02, 1.01, 1.00],
    })
    .unwrap()
    .with_payment_schedule(
        dates.into_iter().zip([0.969, 0.9595, 0.95]).collect(),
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
        let mut node = PathState::new(step, step as f64 * 0.25);
        node.set(state_keys::SPOT, spot);
        payoff.on_event(&mut node).unwrap();
        payoff.capture(&node, Currency::USD, &mut writer).unwrap();
    }
    assert_eq!(payoff.economic_end(), Some(2));
    let pv = path
        .cashflows
        .iter()
        .map(|flow| flow.amount.amount() * flow.discount_factor.unwrap())
        .sum::<f64>();
    assert!((pv - payoff.value(Currency::USD).unwrap().amount() * 0.95).abs() < 1e-10);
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
    assert!((payoff.value(Currency::USD).unwrap().amount() - 1050.0 * 1.01).abs() < 1e-10);
}

#[test]
fn test_autocallable_capital_protection() {
    let observation_dates = vec![1.0];
    let barriers = vec![1.20]; // Very high barrier, unlikely to hit
    let coupons = vec![0.0];

    let mut payoff = AutocallablePayoff::new(
        AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons
        0.75, final_payoff_type: FinalPayoffType::CapitalProtection {
            floor: 0.9,
            participation_rate: 1.0,
        }, cap_level: 1.2, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0] },
    )
    .expect("test fixture is well-formed");

    // Not autocalled, final spot is below initial
    let mut state = PathState::new(100, 1.0);
    state.set(state_keys::SPOT, 80.0); // Below initial

    // Verify spot is set correctly
    assert_eq!(state.spot(), Some(80.0), "Spot should be set to 80.0");

    payoff.on_event(&mut state).expect("valid payoff event");

    let value = payoff.value(Currency::USD).expect("valid payoff");

    // Capital protection: max(0.9, 1.0 * 0.8) = 0.9
    // Expected: 90_000.0 (0.9 * 100_000.0)
    assert!(
        (value.amount() - 90_000.0).abs() < 1e-6,
        "Expected 90_000.0 but got {}. final_spot={}",
        value.amount(),
        payoff.final_spot.unwrap()
    );
}

#[test]
fn missing_spot_event_returns_error() {
    let mut payoff = AutocallablePayoff::new(
        AutocallableParams { observation_dates: vec![1.0], autocall_barriers: vec![2.0], coupon_barriers: vec![2.0], coupons: vec![0.0], memory_coupons: false, final_barrier: // memory_coupons
        0.75, final_payoff_type: FinalPayoffType::Participation {
            participation_rate: 1.0,
        }, cap_level: 1.5, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0] },
    )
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
    let barriers = vec![1.05];
    let coupons = vec![0.08];

    let mut payoff = AutocallablePayoff::new(
        AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons
        0.75, final_payoff_type: FinalPayoffType::CapitalProtection {
            floor: 0.9,
            participation_rate: 1.0,
        }, cap_level: 1.2, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0] },
    )
    .expect("test fixture is well-formed");

    let mut state = PathState::new(10, 0.25);
    state.set(state_keys::SPOT, 106.0);
    payoff.on_event(&mut state).expect("valid payoff event");
    assert!(payoff.autocalled_at.is_some());

    payoff.reset();
    assert!(payoff.autocalled_at.is_none());
    assert_eq!(payoff.min_spot_observed, f64::INFINITY);
}

#[test]
fn test_final_knock_in_barrier_scales_from_initial_spot() {
    let notional = 100_000.0;
    let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates: vec![1.0], autocall_barriers: vec![2.0], coupon_barriers: vec![2.0], coupons: vec![0.0], memory_coupons: false, final_barrier: // memory_coupons
        0.6, final_payoff_type: FinalPayoffType::KnockInPut { strike_ratio: 1.0 }, cap_level: 1.2, notional, initial_spot: 100.0, payment_df_ratios: vec![1.0] })
    .expect("test fixture is well-formed");

    let mut state = PathState::new(100, 1.0);
    state.set(state_keys::SPOT, 55.0);
    payoff.on_event(&mut state).expect("valid payoff event");

    let value = payoff.value(Currency::USD).expect("valid payoff");
    // Knocked in at spot=55, strike_ratio=1.0, S0=100: put loss = max(1.0 - 0.55, 0)
    // = 0.45, and the note pays principal - put_loss = 1.0 - 0.45 = 0.55.
    let expected = 0.55 * notional;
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
    let notional = 100_000.0;
    let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates: vec![1.0], autocall_barriers: vec![2.0], coupon_barriers: vec![2.0], coupons: vec![0.0], memory_coupons: false, final_barrier: // memory_coupons
        0.6, final_payoff_type: FinalPayoffType::KnockInPut { strike_ratio: 1.0 }, cap_level: 1.2, notional, initial_spot: 200.0, payment_df_ratios: vec![1.0] })
    .expect("test fixture is well-formed");

    let mut state = PathState::new(100, 1.0);
    state.set(state_keys::SPOT, 110.0);
    payoff.on_event(&mut state).expect("valid payoff event");

    let value = payoff.value(Currency::USD).expect("valid payoff");
    let expected = (1.0 - (1.0 - 110.0 / 200.0)) * notional;
    assert!(
        (value.amount() - expected).abs() <= 1e-9 * expected,
        "strike_ratio 1.0 on S0=200 must strike at 200: got {}, expected {expected}",
        value.amount()
    );
}

#[test]
fn skipped_observations_are_not_filled_from_a_later_spot() {
    let observation_dates = vec![0.25, 0.5, 0.75, 1.0];
    let barriers = vec![2.0, 2.0, 1.05, 2.0];
    let coupons = vec![0.05, 0.06, 0.07, 0.08];

    let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons
        0.75, final_payoff_type: FinalPayoffType::CapitalProtection {
            floor: 0.9,
            participation_rate: 1.0,
        }, cap_level: 1.2, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0, 1.0, 1.0, 1.0] })
    .expect("test fixture is well-formed");

    let mut state = PathState::new(1, 0.75);
    state.set(state_keys::SPOT, 106.0);
    assert!(payoff.on_event(&mut state).is_err());
    assert_eq!(payoff.next_obs_idx, 0);
    assert!(payoff.value(Currency::USD).is_err());
}

#[test]
fn participation_caps_the_spot_ratio_before_applying_the_rate() {
    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        observation_dates: vec![1.0],
        autocall_barriers: vec![2.0],
        coupon_barriers: vec![2.0],
        coupons: vec![0.0],
        memory_coupons: false,
        final_barrier: 0.6,
        final_payoff_type: FinalPayoffType::Participation {
            participation_rate: 0.5,
        },
        cap_level: 1.2,
        notional: 100_000.0,
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0],
    })
    .expect("test fixture is well-formed");

    let mut state = PathState::new(100, 1.0);
    state.set(state_keys::SPOT, 150.0);
    payoff.on_event(&mut state).expect("valid payoff event");

    let value = payoff.value(Currency::USD).expect("valid payoff");
    let expected = 1.1 * 100_000.0;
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
    let barriers = vec![2.0]; // unreachable autocall barrier
    let coupons = vec![0.0];

    let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: 0.6, final_payoff_type: // 60% knock-in barrier => barrier level = 60.0
        FinalPayoffType::KnockInPut { strike_ratio: 1.0 }, cap_level: 1.5, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0] })
    .expect("test fixture is well-formed");

    // Intermediate (non-observation) time step at t = 0.5 with spot = 40,
    // which is *below* the 60.0 knock-in barrier. Because t = 0.5 is not an
    // observation date, this excursion must be ignored for knock-in.
    let mut mid = PathState::new(1, 0.5);
    mid.set(state_keys::SPOT, 40.0);
    payoff.on_event(&mut mid).expect("valid payoff event");

    // The dip must NOT have been recorded — discrete monitoring only.
    assert_eq!(
        payoff.min_spot_observed,
        f64::INFINITY,
        "an intermediate-step dip must not be recorded for discrete knock-in monitoring"
    );

    // Observation date at t = 1.0 with spot = 95 (well above the barrier).
    let mut obs = PathState::new(1, 1.0);
    obs.set(state_keys::SPOT, 95.0);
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
    let barriers = vec![2.0, 2.0, 1.05];
    let coupons = vec![0.03, 0.04, 0.05];

    let mut payoff = AutocallablePayoff::new(AutocallableParams {
        observation_dates,
        autocall_barriers: barriers.clone(),
        coupon_barriers: barriers,
        coupons,
        memory_coupons: true,
        final_barrier: 0.6,
        final_payoff_type: FinalPayoffType::Participation {
            participation_rate: 1.0,
        },
        cap_level: 1.5,
        notional: 100_000.0,
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0, 1.0, 1.0],
    })
    .expect("test fixture is well-formed");

    for (step, time) in [(1, 0.25), (2, 0.5)] {
        let mut state = PathState::new(step, time);
        state.set(state_keys::SPOT, 100.0);
        payoff.on_event(&mut state).unwrap();
    }
    let mut state = PathState::new(3, 0.75);
    state.set(state_keys::SPOT, 110.0); // above the 105% barrier at index 2
    payoff.on_event(&mut state).expect("valid payoff event");
    assert_eq!(payoff.autocalled_at, Some(2));

    let value = payoff.value(Currency::USD).expect("valid payoff");
    // Memory: accrued coupons = 0.03 + 0.04 + 0.05 = 0.12, plus principal.
    // Payoff = (0.12 + 1.0) * 100_000 = 112_000.
    let expected = (0.03 + 0.04 + 0.05 + 1.0) * 100_000.0;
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
    let barriers = vec![2.0, 2.0, 1.05];
    let coupons = vec![0.03, 0.04, 0.05];

    let mut payoff = AutocallablePayoff::new(AutocallableParams { observation_dates, autocall_barriers: barriers.clone(), coupon_barriers: barriers, coupons, memory_coupons: false, final_barrier: // memory_coupons DISABLED
        0.6, final_payoff_type: FinalPayoffType::Participation {
            participation_rate: 1.0,
        }, cap_level: 1.5, notional: 100_000.0, initial_spot: 100.0, payment_df_ratios: vec![1.0, 1.0, 1.0] })
    .expect("test fixture is well-formed");

    for (step, time) in [(1, 0.25), (2, 0.5)] {
        let mut state = PathState::new(step, time);
        state.set(state_keys::SPOT, 100.0);
        payoff.on_event(&mut state).unwrap();
    }
    let mut state = PathState::new(3, 0.75);
    state.set(state_keys::SPOT, 110.0);
    payoff.on_event(&mut state).expect("valid payoff event");
    assert_eq!(payoff.autocalled_at, Some(2));

    let value = payoff.value(Currency::USD).expect("valid payoff");
    // Non-memory: only coupon[2] = 0.05 is paid, plus principal.
    let expected = (0.05 + 1.0) * 100_000.0;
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
        observation_dates: vec![0.5, 1.0],
        autocall_barriers: vec![2.0, 2.0],
        coupon_barriers: vec![0.95, 0.95],
        coupons: vec![0.03, 0.04],
        memory_coupons: true,
        final_barrier: 0.6,
        final_payoff_type: FinalPayoffType::Participation {
            participation_rate: 1.0,
        },
        cap_level: 1.5,
        notional: 100_000.0,
        initial_spot: 100.0,
        payment_df_ratios: vec![1.0, 1.0],
    })
    .expect("payoff");

    let mut first = PathState::new(1, 0.5);
    first.set(state_keys::SPOT, 90.0);
    payoff.on_event(&mut first).expect("first observation");
    assert_eq!(payoff.autocalled_at, None);

    let mut second = PathState::new(2, 1.0);
    second.set(state_keys::SPOT, 100.0);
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
        observation_dates: vec![0.5],
        autocall_barriers: vec![1.0],
        coupon_barriers: vec![2.0],
        coupons: vec![0.0],
        memory_coupons: false,
        final_barrier: 0.6,
        final_payoff_type: FinalPayoffType::Participation {
            participation_rate: 1.0,
        },
        cap_level: 1.5,
        notional: 100_000.0,
        initial_spot: 100.0,
        payment_df_ratios: vec![0.97],
    })
    .expect("payoff");
    let mut state = PathState::new(1, 0.5);
    state.set(state_keys::SPOT, 110.0);
    payoff.on_event(&mut state).expect("autocall observation");

    assert_eq!(
        payoff.value(Currency::USD).expect("valid payoff").amount(),
        97_000.0
    );
}
