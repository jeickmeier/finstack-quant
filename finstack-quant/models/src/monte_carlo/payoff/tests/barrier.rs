use super::*;
use crate::monte_carlo::traits::StateKey;
use finstack_quant_core::math::time_grid::TimeGrid;

fn create_path_state(step: usize, time: f64, spot: f64, uniform_random: f64) -> PathState {
    let mut state = PathState::new(step, time);
    state.set(StateKey::Spot, spot);
    state.set_uniform_random(uniform_random);
    state
}

fn up_out_cell(
    left: f64,
    right: f64,
    sigma: f64,
    u: f64,
) -> finstack_quant_core::Result<BarrierOptionPayoff> {
    let grid = TimeGrid::uniform(1.0, 1)?;
    let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        barrier: 100.0,
        strike: 50.0,
        notional: 1.0,
        rebate: Some(Money::new(1.0, Currency::USD).unwrap()),
        option_type: OptionType::Call,
        barrier_type: BarrierType::UpAndOut,
        bridge: BarrierBridge::Gbm { sigma },
        time_grid: &grid,
        maturity_step: 1,
        monitoring: BarrierMonitoring::Continuous { start_step: 0 },
    })
    .with_rebate_at_hit(0.10);
    payoff.on_event(&mut create_path_state(0, 0.0, left, 0.0))?;
    payoff.on_event(&mut create_path_state(1, 1.0, right, u))?;
    Ok(payoff)
}

#[test]
fn at_hit_rebate_uses_the_dated_node_factor() -> Result<()> {
    let grid = TimeGrid::uniform(1.0, 2)?;
    let payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        barrier: 100.0,
        strike: 50.0,
        notional: 2.0,
        rebate: Some(Money::from_decimal_str("10", Currency::USD)?),
        option_type: OptionType::Call,
        barrier_type: BarrierType::UpAndOut,
        bridge: BarrierBridge::Gbm { sigma: 0.20 },
        time_grid: &grid,
        maturity_step: 2,
        monitoring: BarrierMonitoring::Discrete {
            observation_steps: vec![1],
        },
    });
    assert!(
        payoff
            .clone()
            .with_rebate_discounts(vec![1.0, 0.95])
            .is_err()
    );
    let mut payoff = payoff.with_rebate_discounts(vec![1.0, 0.80, 0.95])?;
    payoff.validate_events(&grid)?;
    payoff.validate_settlement(Currency::USD, 0.95)?;
    assert!(payoff.validate_settlement(Currency::USD, 0.90).is_err());
    assert!(payoff.validate_settlement(Currency::EUR, 0.95).is_err());
    payoff.on_event(&mut create_path_state(1, 0.5, 100.0, 0.0))?;
    payoff.on_event(&mut PathState::new(2, 1.0))?;
    // MC-18 independent example, rounded to ten decimal places.
    let equivalent = payoff.value(Currency::USD)?;
    assert!((equivalent.amount() - 8.4210526316).abs() < 5e-11);
    Ok(())
}

#[test]
fn capture_preserves_interior_passage_and_original_rebate() {
    let payoff = up_out_cell(96.0, 106.0, 0.20, 0.50).unwrap();
    let node = create_path_state(1, 1.0, 106.0, 0.50);
    let mut path = crate::capture::CapturedPath::new(7);
    let request = crate::capture::PathRequest::all();
    let budget = std::sync::atomic::AtomicUsize::new(8192);
    let mut writer =
        crate::monte_carlo::traits::PayoffCapture::new(&mut path, &request, &budget, Some(0.93));
    payoff.capture(&node, Currency::USD, &mut writer).unwrap();
    let settlement = payoff.value(Currency::USD).unwrap();
    payoff
        .capture_settlement(node.step, node.time, settlement, &mut writer)
        .unwrap();
    // Independent inversion of the Brownian bridge first-passage CDF
    // using Python NormalDist. Allow 1e-12 for log/quantile roundoff.
    assert!((payoff.hit_time - 0.07447563231133175).abs() < 1e-12);
    assert!((settlement.amount() - 1.0969706616492456).abs() < 1e-12);
    assert!((path.cashflows[0].discount_factor.unwrap() - 1.0201827153337986).abs() < 1e-12);
    assert_eq!(path.events.len(), 1);
    assert_eq!(path.events[0].kind, "knock_out");
    assert_eq!(path.events[0].time, payoff.hit_time);
    assert!(payoff.hit_time > 0.0 && payoff.hit_time < node.time);
    assert_eq!(path.cashflows.len(), 1);
    assert_eq!(path.cashflows[0].time, node.time);
    assert_eq!(path.cashflows[0].payment_time, Some(payoff.hit_time));
    assert_eq!(path.cashflows[0].amount.amount(), 1.0);
    assert!(settlement.amount() > path.cashflows[0].amount.amount());
}

#[test]
fn adjacent_start_and_last_open_draw_resolve_passage_survival() {
    // Scaled log gaps a=2^-53 and c=1/2. At this precision, solving
    // 2[φ(r/2) - (r/2)Φ(-r/2)] / r = 1 with r²=t/(1-t)
    // gives the upper quantile to better than a part in 10^12.
    let payoff = up_out_cell(
        100.0_f64.next_down(),
        189.64808793049514,
        1.28,
        1.0_f64.next_down(),
    )
    .unwrap();
    assert!((payoff.hit_time - 0.233_581_287_378_600_23).abs() < 1e-12);
}

#[test]
fn observation_order_and_rebate_cash_are_preserved_on_reset() -> Result<()> {
    let grid = TimeGrid::uniform(1.0, 3)?;
    let rebate = Money::from_decimal_str("3.000000000000000001", Currency::USD)?;
    let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: 110.0,
        barrier: 100.0,
        notional: 20.0,
        rebate: Some(rebate),
        option_type: OptionType::Put,
        barrier_type: BarrierType::UpAndOut,
        bridge: BarrierBridge::Heston,
        time_grid: &grid,
        maturity_step: 3,
        monitoring: BarrierMonitoring::Discrete {
            observation_steps: vec![1, 2],
        },
    });
    payoff.validate_events(&grid)?;
    assert!(payoff.value(Currency::USD).is_err());
    payoff.on_event(&mut PathState::new(0, 0.0))?;
    assert!(
        payoff
            .on_event(&mut create_path_state(
                2,
                grid.get_time(2).unwrap(),
                90.0,
                0.0
            ))
            .is_err()
    );
    assert!(
        payoff
            .on_event(&mut create_path_state(
                1,
                grid.get_time(1).unwrap().next_up(),
                90.0,
                0.0
            ))
            .is_err()
    );
    assert!(
        payoff
            .on_event(&mut create_path_state(
                1,
                grid.get_time(1).unwrap(),
                90.0,
                0.5
            ))
            .is_err()
    );
    payoff.on_event(&mut create_path_state(
        1,
        grid.get_time(1).unwrap(),
        100.0,
        0.0,
    ))?;
    assert!(
        payoff
            .on_event(&mut create_path_state(
                1,
                grid.get_time(1).unwrap(),
                90.0,
                0.0
            ))
            .is_err()
    );
    assert!(payoff.on_event(&mut PathState::new(3, 1.0)).is_err());
    payoff.on_event(&mut create_path_state(
        2,
        grid.get_time(2).unwrap(),
        90.0,
        0.0,
    ))?;
    assert!(payoff.value_amount(Currency::USD).is_err());
    payoff.on_event(&mut PathState::new(3, 1.0))?;
    assert_eq!(payoff.value(Currency::USD)?, rebate);
    payoff.reset();
    for step in 1..=3 {
        payoff.on_event(&mut create_path_state(
            step,
            grid.get_time(step).unwrap(),
            90.0,
            0.0,
        ))?;
    }
    assert_eq!(payoff.value_amount(Currency::USD)?, 400.0);
    Ok(())
}

#[test]
fn bridge_checks_start_and_every_cell_even_after_a_hit() -> Result<()> {
    let mut p = up_out_cell(100.0, 100.0, 0.2, 0.5)?;
    p.reset();
    p.bridge = BarrierBridge::Heston;
    assert!(
        p.on_event(&mut create_path_state(0, 0.0, 0.0, 0.0))
            .is_err()
    );
    p.on_event(&mut create_path_state(0, 0.0, 100.0, 0.0))?;
    let mut end = create_path_state(1, 1.0, 105.0, 0.5);
    assert!(p.on_event(&mut end).is_err());
    end.set(StateKey::HestonIntegratedVariance, 0.0);
    end.set_uniform_random(0.0);
    assert!(p.on_event(&mut end).is_err());
    end.set_uniform_random(0.5);
    p.on_event(&mut end)?;
    assert_eq!(p.hit_time, 0.0);
    assert!(
        p.with_observed_barrier_breached(true)
            .validate_events(&TimeGrid::uniform(1.0, 1)?)
            .is_err()
    );
    Ok(())
}

#[test]
fn remediation_bridge_retains_rare_hits() {
    let s = 52.20457767610161;
    // Independent crossing probability exp(-21.125) lies between these draws.
    assert!(
        up_out_cell(s, s, 0.2, 1.1102230246251565e-16)
            .unwrap()
            .barrier_hit
    );
    assert!(!up_out_cell(s, s, 0.2, 1e-8).unwrap().barrier_hit);
    let mut payout = up_out_cell(s, s, 0.2, 1.1102230246251565e-16).unwrap();
    payout.notional = 500.0;
    assert!(payout.value(Currency::EUR).is_err());
    assert!(payout.value_amount(Currency::USD).unwrap() < 1.11);
    // A uniform exactly at the crossing probability is a miss.
    let tie = up_out_cell(50.0, 50.0, std::f64::consts::LN_2, 0.1353352832366127).unwrap();
    assert!(!tie.barrier_hit);
    for invalid in [0.0, 1.0, f64::NAN] {
        assert!(up_out_cell(s, s, 0.2, invalid).is_err());
    }
}

#[test]
fn remediation_first_passage_rebate() {
    // With a/sqrt(V)=1 and a right touch, F(1/2) = 2 Phi(-1).
    let left = 81.87307530779819;
    let stochastic = up_out_cell(left, 100.0, 0.2, 0.3173105078629141).unwrap();
    let deterministic = up_out_cell(80.0, 125.0, 0.0, 0.5).unwrap();
    // Opposite endpoint gives c=1, so F(1/2)=1/2 + exp(2) Φ(-2).
    let crossed = up_out_cell(left, 122.14027581601698, 0.2, 0.6681020012231706).unwrap();
    for payoff in [stochastic, deterministic, crossed] {
        assert!((payoff.hit_time - 0.5).abs() < 1e-13);
        assert!((payoff.value_amount(Currency::USD).unwrap() - 1.0512710963760241).abs() < 1e-13);
    }
}

fn barrier_hit_at_initial_spot(barrier_type: BarrierType, spot: f64) -> bool {
    let grid = TimeGrid::uniform(1.0, 1).expect("grid should build");
    let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: 100.0,
        barrier: 100.0,
        barrier_type,
        option_type: OptionType::Call,
        rebate: None,
        notional: 1.0,
        maturity_step: 1,
        bridge: BarrierBridge::Gbm { sigma: 0.2 },
        time_grid: &grid,
        monitoring: BarrierMonitoring::Continuous { start_step: 0 },
    });
    payoff
        .on_event(&mut create_path_state(0, 0.0, spot, 0.0))
        .expect("valid payoff event");
    payoff.barrier_hit
}

#[test]
fn barrier_type_serde_accepts_only_canonical_snake_case() {
    let barrier_type: BarrierType =
        serde_json::from_str("\"up_and_out\"").expect("canonical spelling should deserialize");
    assert_eq!(barrier_type, BarrierType::UpAndOut);
    assert_eq!(
        serde_json::to_string(&barrier_type).expect("barrier type should serialize"),
        "\"up_and_out\""
    );
    assert!(serde_json::from_str::<BarrierType>("\"UpAndOut\"").is_err());
}

#[test]
fn initial_barrier_touch_uses_non_strict_inequalities_for_all_variants() {
    for barrier_type in [BarrierType::UpAndOut, BarrierType::UpAndIn] {
        assert!(barrier_hit_at_initial_spot(barrier_type, 100.0));
        assert!(!barrier_hit_at_initial_spot(barrier_type, 99.99));
    }
    for barrier_type in [BarrierType::DownAndOut, BarrierType::DownAndIn] {
        assert!(barrier_hit_at_initial_spot(barrier_type, 100.0));
        assert!(!barrier_hit_at_initial_spot(barrier_type, 100.01));
    }
}

/// At-hit knock-out rebates are compounded forward from the hit time τ
/// to maturity at the configured rate, so the engine's DF(T) nets to
/// DF(τ): value = R·e^{r(T−τ)}.
#[test]
fn test_rebate_at_hit_grows_forward_from_hit_time() {
    let rate = 0.05;
    let rebate = 5.0;
    let grid = TimeGrid::uniform(1.0, 10).expect("grid should build");
    let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: 100.0,
        barrier: 120.0,
        barrier_type: BarrierType::UpAndOut,
        option_type: OptionType::Call,
        rebate: Some(Money::new(rebate, Currency::USD).unwrap()),
        notional: 1.0,
        maturity_step: 10,
        bridge: BarrierBridge::Gbm { sigma: 0.2 },
        time_grid: &grid,
        monitoring: BarrierMonitoring::Discrete {
            observation_steps: (1..=10).collect(),
        },
    })
    .with_rebate_at_hit(rate);

    // Discrete breach at step 4 ⇒ τ = 0.4 on the uniform 0.1 grid.
    payoff
        .on_event(&mut create_path_state(0, 0.0, 100.0, 0.0))
        .expect("valid payoff event");
    for step in 1..=10usize {
        let spot = if step >= 4 { 125.0 } else { 100.0 };
        payoff
            .on_event(&mut create_path_state(
                step,
                grid.get_time(step).unwrap(),
                spot,
                0.0,
            ))
            .expect("valid payoff event");
    }

    let expected = 5.1522726697675845;
    let value = payoff.value(Currency::USD).expect("valid payoff").amount();
    assert!(
        (value - expected).abs() < 1e-10,
        "at-hit rebate should compound forward: got {value}, expected {expected}"
    );

    // Without at-hit timing the same path pays the flat rebate.
    let mut payoff_expiry = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: 100.0,
        barrier: 120.0,
        barrier_type: BarrierType::UpAndOut,
        option_type: OptionType::Call,
        rebate: Some(Money::new(rebate, Currency::USD).unwrap()),
        notional: 1.0,
        maturity_step: 10,
        bridge: BarrierBridge::Gbm { sigma: 0.2 },
        time_grid: &grid,
        monitoring: BarrierMonitoring::Continuous { start_step: 0 },
    });
    payoff_expiry
        .on_event(&mut create_path_state(0, 0.0, 100.0, 0.0))
        .expect("valid payoff event");
    for step in 1..=10usize {
        let spot = if step >= 4 { 125.0 } else { 100.0 };
        payoff_expiry
            .on_event(&mut create_path_state(
                step,
                [0., 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.][step],
                spot,
                0.5,
            ))
            .expect("valid payoff event");
    }
    assert!(
        (payoff_expiry
            .value(Currency::USD)
            .expect("valid payoff")
            .amount()
            - rebate)
            .abs()
            < 1e-10
    );
}

/// A knock-in has no hit-conditioned cash entitlement.
#[test]
fn knock_in_rebate_requires_expiry_timing() {
    let rebate = 5.0;
    let grid = TimeGrid::uniform(1.0, 10).expect("grid should build");
    let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: 100.0,
        barrier: 120.0,
        barrier_type: BarrierType::UpAndIn,
        option_type: OptionType::Call,
        rebate: Some(Money::new(rebate, Currency::USD).unwrap()),
        notional: 1.0,
        maturity_step: 10,
        bridge: BarrierBridge::Gbm { sigma: 0.2 },
        time_grid: &grid,
        monitoring: BarrierMonitoring::Continuous { start_step: 0 },
    });
    assert!(
        payoff
            .clone()
            .with_rebate_at_hit(0.05)
            .validate_events(&grid)
            .is_err()
    );

    payoff
        .on_event(&mut create_path_state(0, 0.0, 100.0, 0.0))
        .expect("valid payoff event");
    for step in 1..=10usize {
        payoff
            .on_event(&mut create_path_state(
                step,
                [0., 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.][step],
                100.0,
                0.5,
            ))
            .expect("valid payoff event");
    }
    assert!((payoff.value(Currency::USD).expect("valid payoff").amount() - rebate).abs() < 1e-10);
}

#[test]
fn test_barrier_put_payoff() {
    let mut barrier_put = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: 100.0,
        barrier: 120.0,
        barrier_type: BarrierType::UpAndOut,
        option_type: OptionType::Put,
        rebate: None,
        notional: 1.0,
        maturity_step: 10,
        bridge: BarrierBridge::Gbm { sigma: 0.2 },
        time_grid: &TimeGrid::uniform(1.0, 10).expect("grid should build"),
        monitoring: BarrierMonitoring::Continuous { start_step: 0 },
    });

    // Path that never hits barrier (active)
    for step in 0..=10 {
        let spot = 90.0; // Below barrier, below strike (ITM put)
        let mut state = create_path_state(
            step,
            [0., 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.][step],
            spot,
            if step == 0 { 0.0 } else { 0.5 },
        );
        barrier_put
            .on_event(&mut state)
            .expect("valid payoff event");
    }

    // Should get put payoff (100 - 90 = 10)
    let value = barrier_put.value(Currency::USD).expect("valid payoff");
    assert_eq!(value.amount(), 10.0);
}

#[test]
fn test_barrier_rebate() {
    let rebate = 5.0;
    let mut barrier_call = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: 100.0,
        barrier: 120.0,
        barrier_type: BarrierType::UpAndOut,
        option_type: OptionType::Call,
        rebate: Some(Money::new(rebate, Currency::USD).unwrap()),
        notional: 1.0,
        maturity_step: 10,
        bridge: BarrierBridge::Gbm { sigma: 0.2 },
        time_grid: &TimeGrid::uniform(1.0, 10).expect("grid should build"),
        monitoring: BarrierMonitoring::Continuous { start_step: 0 },
    });

    // Hit barrier
    let mut s1 = create_path_state(0, 0.0, 105.0, 0.0);
    barrier_call.on_event(&mut s1).expect("valid payoff event");
    let mut s2 = create_path_state(1, 0.1, 125.0, 0.5); // Hit
    barrier_call.on_event(&mut s2).expect("valid payoff event");
    for step in 2..=10 {
        let mut state = create_path_state(
            step,
            [0., 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.][step],
            130.0,
            0.5,
        );
        barrier_call
            .on_event(&mut state)
            .expect("valid payoff event");
    }

    let value = barrier_call.value(Currency::USD).expect("valid payoff");
    assert_eq!(value.amount(), 5.0);
}

#[test]
fn heston_crossing_uses_only_qe_integrated_variance() {
    let grid = TimeGrid::uniform(1.0, 1).expect("grid");
    let run = |variance: Option<f64>| -> Result<f64> {
        let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 100.0,
            barrier: 120.0,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            rebate: None,
            notional: 1.0,
            maturity_step: 1,
            bridge: BarrierBridge::Heston,
            time_grid: &grid,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });
        payoff.on_event(&mut create_path_state(0, 0.0, 110.0, 0.0))?;
        let mut end = create_path_state(1, 1.0, 115.0, 0.5);
        end.set(StateKey::Variance, 2.0);
        if let Some(v) = variance {
            end.set(StateKey::HestonIntegratedVariance, v);
        }
        payoff.on_event(&mut end)?;
        payoff.value_amount(Currency::USD)
    };
    for invalid in [None, Some(-1.0), Some(f64::NAN)] {
        assert!(run(invalid).is_err());
    }
    assert_eq!(run(Some(0.0)).unwrap(), 15.0);
    assert_eq!(run(Some(0.1)).unwrap(), 0.0);
}

#[test]
fn gbm_crossing_uses_the_declared_volatility() {
    let time_grid = TimeGrid::uniform(1.0, 4).expect("grid should build");

    let build = |flat_sigma: f64| {
        BarrierOptionPayoff::new(BarrierOptionParams {
            strike: 100.0,
            barrier: 120.0,
            barrier_type: BarrierType::UpAndOut,
            option_type: OptionType::Call,
            rebate: None,
            notional: 1.0,
            maturity_step: 4,
            bridge: BarrierBridge::Gbm { sigma: flat_sigma },
            time_grid: &time_grid,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        })
    };

    let mut p_low = build(0.01);
    let mut p_high = build(1.0);

    let feed = |payoff: &mut BarrierOptionPayoff| {
        for (step, spot) in [
            (0usize, 95.0),
            (1, 105.0),
            (2, 115.0),
            (3, 110.0),
            (4, 118.0),
        ] {
            let mut state = PathState::new(step, [0., 0.25, 0.5, 0.75, 1.][step]);
            state.set(StateKey::Spot, spot);
            if step > 0 {
                state.set_uniform_random(0.5);
            }
            payoff.on_event(&mut state).expect("valid payoff event");
        }
    };

    feed(&mut p_low);
    feed(&mut p_high);

    let v_low = p_low.value(Currency::USD).expect("valid payoff").amount();
    let v_high = p_high.value(Currency::USD).expect("valid payoff").amount();
    // At sigma 0.01 even the narrowest gap has probability below 1/2.
    // At sigma 1 the first interval alone crosses with probability above 1/2.
    assert_eq!(v_low, 18.0);
    assert_eq!(v_high, 0.0);
}

#[test]
fn test_bridge_uses_unshifted_barrier_no_double_correction() {
    // W-43: when the Brownian bridge is active (it always is inside
    // `bridge_hit`), the barrier passed to it must be the TRUE,
    // unshifted barrier. Layering the BGK `exp(±βσ√Δt)` shift on top of
    // the exact bridge crossing law over-corrects.
    //
    // Construct a down-and-out path whose closing spot is strictly
    // *below* the true barrier — that is an unconditional discrete
    // knockout. A BGK-shifted barrier would move the
    // barrier DOWN (away from spot) so the close lands *above* the
    // shifted barrier, turning a definite hit into a mere bridge
    // probability that a high uniform draw rejects.
    let time_grid = TimeGrid::uniform(1.0, 4).expect("grid should build");
    let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: 110.0,
        barrier: 100.0,
        barrier_type: BarrierType::DownAndOut,
        option_type: OptionType::Put,
        rebate: None,
        notional: 1.0,
        maturity_step: 4,
        bridge: BarrierBridge::Gbm { sigma: 0.2 },
        time_grid: &time_grid,
        monitoring: BarrierMonitoring::Continuous { start_step: 0 },
    });

    // step 0: spot 105, above barrier (no initial breach).
    let mut s0 = PathState::new(0, 0.0);
    s0.set(StateKey::Spot, 105.0);
    payoff.on_event(&mut s0).expect("valid payoff event");

    // step 1: spot 95 — strictly below the true barrier of 100, so the
    // option must knock out unconditionally. A high uniform draw of
    // 0.999 ensures the bridge probability path cannot register the hit
    // if the (wrongly) shifted barrier were used.
    let mut s1 = PathState::new(1, 0.25);
    s1.set(StateKey::Spot, 95.0);
    s1.set_uniform_random(0.999);
    payoff.on_event(&mut s1).expect("valid payoff event");

    // Remaining steps stay below barrier; terminal spot 95.
    for (step, spot) in [(2usize, 96.0), (3, 97.0), (4, 95.0)] {
        let mut s = PathState::new(step, [0., 0.25, 0.5, 0.75, 1.][step]);
        s.set(StateKey::Spot, spot);
        s.set_uniform_random(0.999);
        payoff.on_event(&mut s).expect("valid payoff event");
    }

    // The option is knocked out: value must be 0 (no rebate).
    let value = payoff.value(Currency::USD).expect("valid payoff").amount();
    assert_eq!(
        value, 0.0,
        "a down-and-out path closing below the true barrier must knock \
         out; a non-zero value means the BGK shift was applied on top of \
         the bridge and moved the barrier away from spot (W-43)",
    );
}
#[test]
fn discrete_monitoring_ignores_between_observation_crossings() {
    let time_grid = TimeGrid::from_times(vec![0.0, 0.5, 1.0]).expect("grid should build");
    let mut payoff = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: 80.0,
        barrier: 100.0,
        barrier_type: BarrierType::UpAndOut,
        option_type: OptionType::Call,
        rebate: None,
        notional: 1.0,
        maturity_step: 2,
        bridge: BarrierBridge::Gbm { sigma: 0.2 },
        time_grid: &time_grid,
        monitoring: BarrierMonitoring::Discrete {
            observation_steps: vec![2],
        },
    });

    let mut initial = create_path_state(0, 0.0, 90.0, 0.0);
    payoff
        .on_event(&mut initial)
        .expect("initial state should be valid");
    let mut between_observations = create_path_state(1, 0.5, 110.0, 0.0);
    payoff
        .on_event(&mut between_observations)
        .expect("unobserved crossing should be ignored");
    let mut observation = create_path_state(2, 1.0, 90.0, 0.0);
    payoff
        .on_event(&mut observation)
        .expect("contractual observation should be valid");

    assert_eq!(
        payoff.value(Currency::USD).expect("valid payoff").amount(),
        10.0
    );
    assert!(!payoff.needs_uniform_random());
}

#[test]
fn test_barrier_uses_step_dt_for_irregular_grid() {
    let time_grid = TimeGrid::from_times(vec![0.0, 0.2, 1.0]).expect("grid should build");
    let mut barrier_call = BarrierOptionPayoff::new(BarrierOptionParams {
        strike: 80.0,
        barrier: 100.0,
        barrier_type: BarrierType::UpAndOut,
        option_type: OptionType::Call,
        rebate: None,
        notional: 1.0,
        maturity_step: 2,
        bridge: BarrierBridge::Gbm { sigma: 0.2 },
        time_grid: &time_grid,
        monitoring: BarrierMonitoring::Continuous { start_step: 0 },
    });

    let mut s0 = create_path_state(0, 0.0, 90.0, 0.0);
    barrier_call.on_event(&mut s0).expect("valid payoff event");
    let mut s1 = create_path_state(1, 0.2, 95.0, 0.65);
    barrier_call.on_event(&mut s1).expect("valid payoff event");
    let mut s2 = create_path_state(2, 1.0, 90.0, 0.65);
    barrier_call.on_event(&mut s2).expect("valid payoff event");

    assert_eq!(
        barrier_call
            .value(Currency::USD)
            .expect("valid payoff")
            .amount(),
        0.0
    );
}
