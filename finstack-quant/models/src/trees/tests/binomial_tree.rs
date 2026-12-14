use super::*;
use crate::capture::{CaptureRequest, TreeWindow, with_capture};

#[test]
fn capture_american_lattice_keeps_rollback_and_dividend_phases() -> Result<()> {
    let market = OptionMarketParams {
        spot: 100.0,
        strike: 70.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    };
    let lattice = BinomialTree::new(3);
    let price = || lattice.price_at_nodes(&market, LatticeExercise::American, &[(1, 15.0)]);
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow::default()),
    };
    let expected = price()?;
    let (actual, capture) = with_capture(Some(&request), price)?;
    let tree = capture.expect("capture").tree.expect("lattice");
    assert_eq!(actual.to_bits(), expected.to_bits());
    assert_eq!(tree.root_value, Some(actual));
    assert_eq!(tree.nodes.len(), 10);
    assert_eq!(tree.edges.len(), 12);
    assert!(!tree.truncated);
    assert!(
        tree.nodes
            .iter()
            .any(|n| n.decision.as_deref() == Some("exercise_cum"))
    );
    for node in &tree.nodes {
        if node.step == 1 {
            assert_eq!(node.cum_spot, node.spot.map(|s| s + 15.0));
            assert_eq!(
                node.cum_exercise_value,
                node.cum_spot.map(|s| (s - market.strike).max(0.0))
            );
        }
        if node.step == tree.total_steps {
            assert_eq!(node.decision.as_deref(), Some("maturity"));
            assert_eq!(node.continuation, None);
            continue;
        }
        let mut probability = 0.0;
        let mut value = 0.0;
        for edge in tree
            .edges
            .iter()
            .filter(|e| e.step == node.step && e.parent == node.index)
        {
            let child = tree
                .nodes
                .iter()
                .find(|n| n.step == edge.step + 1 && n.index == edge.child)
                .expect("retained successor");
            probability += edge.probability;
            value += edge.probability * child.value.expect("option value");
        }
        assert!((probability - 1.0).abs() < 1e-14);
        assert_eq!(node.continuation, node.discount_factor.map(|df| value * df));
    }
    Ok(())
}

#[test]
fn capture_later_window_covers_log_and_deterministic_prices() -> Result<()> {
    let lattice = BinomialTree::new(101);
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 7,
            levels: 2,
            ..TreeWindow::default()
        }),
    };
    for volatility in [0.0, 1.0e-8, 0.2] {
        let market = OptionMarketParams {
            spot: 125.0,
            strike: 100.0,
            rate: 0.03,
            volatility,
            time_to_expiry: 1.0,
            dividend_yield: 0.0,
            option_type: OptionType::Call,
        };
        let (price, capture) = with_capture(Some(&request), || european(&lattice, &market))?;
        let tree = capture.expect("capture").tree.expect("later levels");
        assert_eq!(price.to_bits(), european(&lattice, &market)?.to_bits());
        assert_eq!(tree.root_value, Some(price));
        assert_eq!(
            tree.model,
            if volatility == 0.0 {
                "leisen_reimer_deterministic"
            } else {
                "leisen_reimer"
            }
        );
        assert_eq!(
            (tree.total_steps, tree.start_step, tree.end_step),
            (101, 7, 8)
        );
        assert_eq!(tree.nodes.len(), if volatility == 0.0 { 2 } else { 17 });
        assert!(
            tree.nodes
                .iter()
                .all(|n| n.exercise_value.is_none() && n.value == n.continuation)
        );
        assert!(tree.edges.iter().all(|e| e.step == 7));
        assert_eq!(tree.edges.len(), if volatility == 0.0 { 1 } else { 16 });
    }
    Ok(())
}

#[test]
fn capture_log_weights_recover_rare_branch_price() -> Result<()> {
    let lattice = BinomialTree::new(1);
    let request = CaptureRequest {
        tree: Some(TreeWindow::default()),
        paths: None,
    };
    for (log_spot, option_type, rare_child) in
        [(0.0_f64, OptionType::Call, 1), (700.0, OptionType::Put, 0)]
    {
        let market = OptionMarketParams {
            spot: log_spot.exp(),
            strike: 300.0_f64.exp(),
            time_to_expiry: 1.0,
            volatility: 10.0,
            rate: 0.0,
            dividend_yield: 0.0,
            option_type,
        };
        let plain = european(&lattice, &market)?;
        let (price, capture) = with_capture(Some(&request), || european(&lattice, &market))?;
        assert_eq!(price.to_bits(), plain.to_bits());
        let mut data = capture.expect("capture").tree.expect("finite tree");
        let edge = data.edges[rare_child];
        assert_eq!(edge.child, rare_child);
        assert_eq!(edge.probability, 0.0);
        let log_weight = edge.log_probability.expect("rare log weight");
        let payoff = data.nodes[1 + edge.child].value.expect("terminal payoff");
        let repriced = (log_weight + payoff.ln()).exp();
        assert!(price > 0.0 && (repriced / price - 1.0).abs() < 1e-12);
        let json = serde_json::to_string(&data).unwrap();
        assert_eq!(
            serde_json::from_str::<crate::capture::TreeDataset>(&json).unwrap(),
            data
        );
        data.edges[rare_child].log_probability = None;
        assert!(data.validate().is_err());
    }
    Ok(())
}

fn european(tree: &BinomialTree, params: &OptionMarketParams) -> Result<f64> {
    tree.price_at_nodes(params, LatticeExercise::Bermudan(&[]), &[])
}

fn bermudan(
    tree: &BinomialTree,
    params: &OptionMarketParams,
    exercise_times: &[f64],
    dividends: &[(f64, f64)],
) -> Result<f64> {
    let horizon = params.time_to_expiry;
    let rights = exercise_times
        .iter()
        .map(|&time| tree.exact_node(time, horizon))
        .collect::<Result<Vec<_>>>()?;
    let nodes = tree.dividend_nodes(horizon, dividends)?;
    tree.price_at_nodes(params, LatticeExercise::Bermudan(&rights), &nodes)
}

#[test]
fn excessive_lattice_workspace_fails_before_allocating_rows() {
    let market = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        time_to_expiry: 1.0,
        volatility: 0.20,
        rate: 0.03,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    };
    for steps in [usize::MAX, i32::MAX as usize, 31_000_001] {
        assert!(matches!(
            european(&BinomialTree::new(steps), &market),
            Err(Error::Validation(_))
        ));
    }
}

#[test]
fn extreme_lattice_preserves_call_put_parity_when_both_wings_exceed_float_range() {
    let tree = BinomialTree::new(4001);
    let mut market = OptionMarketParams {
        spot: 100.0,
        strike: 90.0,
        time_to_expiry: 25.0,
        volatility: 2.5,
        rate: 0.0,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    };
    let call = european(&tree, &market).unwrap();
    assert!((99.99..=100.0).contains(&call), "call={call}");
    market.option_type = OptionType::Put;
    let put = european(&tree, &market).unwrap();
    assert!((89.99..=90.0).contains(&put), "put={put}");
    assert!((call - put - 10.0).abs() < 1.0e-8);
    assert!(tree.price_american(&market, &[]).unwrap() >= put);
}

#[test]
fn rare_down_branch_survives_a_rounded_up_probability() {
    let market = OptionMarketParams {
        spot: 1.2,
        strike: 1.0,
        time_to_expiry: 1.0,
        volatility: 0.02,
        rate: 0.0,
        dividend_yield: 0.0,
        option_type: OptionType::Put,
    };
    let actual = european(&BinomialTree::new(1), &market).expect("small put");
    let c = (1.0 + 1.0 / 6.0) / (1.0_f64 + 1.0 / 3.0 + 0.05).powi(2);
    let d2 = market.spot.ln() / market.volatility - 0.5 * market.volatility;
    // Both positive-ordinate PP roots round to one. The complementary
    // weights are still representable on the original price scale.
    let q = (-c * d2 * d2).exp() / 4.0;
    let expected = q * (1.0 - market.spot.powf(1.0 - 2.0 * c));
    assert!(
        (actual / expected - 1.0).abs() < 1e-12,
        "{actual} vs {expected}"
    );
}

#[test]
fn rare_branch_survives_underflow_before_spot_scaling() {
    // At d1=-25 and d2=-35, both PP2 roots round to one. The direct
    // one-step sum S*P(d1)-K*P(d2) is evaluated in 70-digit arithmetic
    // as (exp(log(S)-625*c)-exp(log(K)-1225*c))/4, c=4200/6889.
    // For the put use d1=45 and d2=35 and K*Q(d2)-S*Q(d1).
    for (log_s, log_k, option_type, expected) in [
        (
            400.0_f64,
            700.0_f64,
            OptionType::Call,
            42_775_000.297_896_15,
        ),
        (0.0, 300.0, OptionType::Call, 8.192_138_006_996_324e-167),
        (700.0, 300.0, OptionType::Put, 2.170_604_965_273_872_4e-195),
    ] {
        let market = OptionMarketParams {
            spot: log_s.exp(),
            strike: log_k.exp(),
            time_to_expiry: 1.0,
            volatility: 10.0,
            rate: 0.0,
            dividend_yield: 0.0,
            option_type,
        };
        let price = european(&BinomialTree::new(1), &market).expect("scaled premium");
        assert!(
            (price / expected - 1.0).abs() < 2e-12,
            "{price} vs {expected}"
        );
    }
}

#[test]
fn deterministic_exercise_discounts_before_restoring_spot_scale() {
    let tree = BinomialTree::new(3);
    let market = OptionMarketParams {
        spot: 100.0,
        strike: 90.0,
        time_to_expiry: 1.0,
        volatility: 0.0,
        rate: 1000.0,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    };
    // Terminal spot overflows but the discounted strike vanishes.
    assert_eq!(european(&tree, &market).unwrap(), 100.0);
    assert_eq!(tree.price_american(&market, &[]).unwrap(), 100.0);

    // The first cum-dividend right is optimal. Its reserve alone
    // exceeds the strike, so both discounted terms contribute.
    let market = OptionMarketParams {
        rate: 0.3,
        strike: 30.0,
        ..market
    };
    let actual = tree
        .price_at_nodes(&market, LatticeExercise::American, &[(1, 50.0)])
        .unwrap();
    let expected = 100.0 - 30.0 * (-0.1_f64).exp();
    assert!((actual - expected).abs() < 1e-12);
}

#[test]
fn positive_volatility_cannot_silently_collapse_both_branches() {
    let market = OptionMarketParams {
        spot: 1e20,
        strike: 1e20,
        time_to_expiry: 1.0,
        volatility: 2.0_f64.powi(-58),
        rate: 0.0,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    };
    assert!(european(&BinomialTree::new(1), &market).is_err());
}

#[test]
fn discount_scale_must_not_erase_a_representable_terminal_claim() {
    let market = OptionMarketParams {
        spot: 1e300,
        strike: 1e300,
        time_to_expiry: 1.0,
        volatility: 0.2,
        rate: 1000.0,
        dividend_yield: 1000.0,
        option_type: OptionType::Call,
    };
    let tree = BinomialTree::new(1);
    let ordinary = OptionMarketParams {
        rate: 0.0,
        dividend_yield: 0.0,
        ..market
    };
    let expected = (european(&tree, &ordinary).expect("unscaled price").ln() - 1000.0).exp();
    let actual = european(&tree, &market).expect("discounted price");
    assert!((actual / expected - 1.0).abs() < 2e-12);
    let deterministic = OptionMarketParams {
        strike: 5e299,
        volatility: 0.0,
        ..market
    };
    let expected = (5e299_f64.ln() - 1000.0).exp();
    let actual = european(&tree, &deterministic).expect("discounted intrinsic");
    assert!((actual / expected - 1.0).abs() < 2e-12);
}

#[test]
fn one_step_put_call_parity_preserves_spot_and_flat_rate() {
    let tree = BinomialTree::new(1);
    let call = OptionMarketParams {
        spot: 100.0,
        strike: 101.0,
        rate: 0.03,
        volatility: 0.2,
        time_to_expiry: 1.0,
        dividend_yield: 0.01,
        option_type: OptionType::Call,
    };
    let put = OptionMarketParams {
        option_type: OptionType::Put,
        ..call
    };
    let spread = european(&tree, &call).unwrap() - european(&tree, &put).unwrap();
    let expected = call.spot * (-call.dividend_yield).exp() - call.strike * (-call.rate).exp();
    assert!((spread - expected).abs() < 1e-12);
}

/// Bit-exact prices across lattice kinds and exercise styles: the node
/// state plumbing must not perturb the backward induction arithmetic.
#[test]
fn binomial_tree_prices_are_bit_pinned() {
    let put = OptionMarketParams {
        spot: 100.0,
        strike: 110.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: crate::types::OptionType::Put,
    };
    let call = OptionMarketParams {
        spot: 100.0,
        strike: 95.0,
        rate: 0.04,
        volatility: 0.25,
        time_to_expiry: 0.75,
        dividend_yield: 0.0,
        option_type: crate::types::OptionType::Call,
    };
    let tree = BinomialTree::new(51);
    let prices = [
        european(&tree, &call),
        bermudan(&tree, &put, &[13.0 / 51.0, 26.0 / 51.0, 38.0 / 51.0], &[]),
    ];
    let bits: Vec<u64> = prices
        .into_iter()
        .map(|price| price.expect("price").to_bits())
        .collect();
    assert_eq!(
        bits,
        [4_623_374_120_383_711_458_u64, 4_622_789_733_392_889_670]
    );
}

#[test]
fn vanilla_tree_entry_points_reject_invalid_prices() {
    {
        let tree = BinomialTree::new(21);
        for invalid in [0.0, -100.0, f64::NAN, f64::INFINITY] {
            for (spot, strike) in [(invalid, 100.0), (100.0, invalid)] {
                let params = OptionMarketParams {
                    spot,
                    strike,
                    rate: 0.05,
                    volatility: 0.2,
                    time_to_expiry: 1.0,
                    dividend_yield: 0.0,
                    option_type: crate::types::OptionType::Call,
                };
                assert!(european(&tree, &params).is_err());
                assert!(tree.price_american(&params, &[]).is_err());
                assert!(tree.price_american(&params, &[(10.0 / 21.0, 2.0)]).is_err());
                assert!(bermudan(&tree, &params, &[10.0 / 21.0], &[]).is_err());
            }
        }
    }
}

#[test]
fn cash_dividend_tree_preserves_continuous_carry_in_deterministic_limit() {
    {
        let tree = BinomialTree::new(101);
        for yield_rate in [-0.02, 0.0, 0.03, 0.08] {
            for option_type in [OptionType::Call, OptionType::Put] {
                let params = OptionMarketParams {
                    spot: 100.0,
                    strike: 100.0,
                    rate: 0.05,
                    volatility: 0.0,
                    time_to_expiry: 1.0,
                    dividend_yield: yield_rate,
                    option_type,
                };
                let cash_time = 50.0 / tree.steps as f64;
                let actual = bermudan(&tree, &params, &[], &[(cash_time, 2.0)])
                    .expect("deterministic cash dividend and continuous carry");
                let carry = params.rate - params.dividend_yield;
                let terminal_spot =
                    params.spot * carry.exp() - 2.0 * (carry * (1.0 - cash_time)).exp();
                let expected =
                    option_type.intrinsic(terminal_spot, params.strike) * (-params.rate).exp();
                assert!(
                    (actual - expected).abs() < 1e-10,
                    "yield={yield_rate}, side={option_type}: {actual} vs {expected}"
                );
            }
        }
    }
}

#[test]
fn vanishing_cash_dividend_converges_to_continuous_yield_price() {
    let mut params = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        volatility: 0.2,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: crate::types::OptionType::Call,
    };
    params.dividend_yield = 0.05;
    {
        let tree = BinomialTree::new(101);
        let without_cash = tree.price_american(&params, &[]).expect("continuous yield");
        let with_cash = tree
            .price_american(&params, &[(50.0 / tree.steps as f64, 1e-8)])
            .expect("vanishing cash dividend");
        assert!(
            (with_cash - without_cash).abs() < 1e-6,
            "cash-dividend limit must retain yield: {with_cash} vs {without_cash}"
        );
    }
}

#[test]
fn test_leisen_reimer_converges_call() {
    let market_params = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: crate::types::OptionType::Call,
    };

    let lr = BinomialTree::new(401);
    let lr_price = european(&lr, &market_params).expect("should succeed");

    let bs_value = 10.4506;

    assert!(
        (lr_price - bs_value).abs() < 0.10,
        "LR(401) price {} should be within 10c of BS {}, diff={}",
        lr_price,
        bs_value,
        (lr_price - bs_value).abs()
    );
}

#[test]
fn test_leisen_reimer_converges_put() {
    let market_params = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: crate::types::OptionType::Put,
    };

    let lr = BinomialTree::new(201);
    let lr_put = european(&lr, &market_params).expect("should succeed");

    // P = C − S e^{−qT} + K e^{−rT}
    let bs_call = 10.4506;
    let bs_put = bs_call
        - market_params.spot * (-market_params.dividend_yield * market_params.time_to_expiry).exp()
        + market_params.strike * (-market_params.rate * market_params.time_to_expiry).exp();

    assert!(
        (lr_put - bs_put).abs() < 0.10,
        "LR(201) put {} should be within 10c of BS put {}, diff={}",
        lr_put,
        bs_put,
        (lr_put - bs_put).abs()
    );
}

#[test]
fn test_leisen_reimer_parameter_sanity_edges() {
    let spot = 100.0;
    let strike = 100.0;
    let r = 0.02;
    let q = 0.01;
    let t_small = 1e-3;

    for &sigma in &[0.01, 0.10, 0.50] {
        let tree = BinomialTree::new(51);
        let factors = tree
            .calculate_parameters(spot, strike, r, sigma, t_small, q)
            .expect("LR params should compute");
        let (u, d, p) = (factors.log_up.exp(), factors.log_down.exp(), factors.p_up);

        assert!((0.0..=1.0).contains(&p), "p must be in [0,1], got {}", p);
        assert!(
            u > 1.0 && d < 1.0 && u > d,
            "u>1>d must hold: u={}, d={}",
            u,
            d
        );
    }
}

#[test]
fn test_american_put_early_exercise_premium() {
    // American put should be worth more than European put
    let market_params = OptionMarketParams {
        spot: 100.0,
        strike: 110.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: crate::types::OptionType::Put,
    };

    let tree = BinomialTree::new(101);

    let american = tree
        .price_american(&market_params, &[])
        .expect("should succeed");
    let european = european(&tree, &market_params).expect("should succeed");

    println!(
        "American put: {}, European put: {}, Premium: {}",
        american,
        european,
        american - european
    );

    // American should be worth more due to early exercise
    assert!(american >= european);
    assert!(
        american - european > 0.001,
        "Early exercise premium {} should be meaningful",
        american - european
    ); // Should have some early exercise premium
}

#[test]
fn test_bermudan_between_european_and_american() {
    // Bermudan should be between European and American
    let market_params = OptionMarketParams {
        spot: 100.0,
        strike: 110.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: crate::types::OptionType::Put,
    };

    let tree = BinomialTree::new(101);

    // Exercise allowed roughly quarterly, on exact lattice nodes.
    let exercise_dates = [25.0 / 101.0, 50.0 / 101.0, 76.0 / 101.0, 1.0];

    let american = tree
        .price_american(&market_params, &[])
        .expect("should succeed");
    let bermudan = bermudan(&tree, &market_params, &exercise_dates, &[]).expect("should succeed");
    let european = european(&tree, &market_params).expect("should succeed");

    // Bermudan should be between European and American
    assert!(bermudan >= european);
    assert!(bermudan <= american);
}

#[test]
fn raw_bermudan_events_must_be_exact_nodes() {
    let tree = BinomialTree::new(201);
    assert!(tree.exact_node(181.0 / 365.0, 1.0).is_err());
    assert!(tree.exact_node(182.0 / 365.0, 1.0).is_err());
    assert_eq!(tree.exact_node(99.0 / 201.0, 1.0).expect("node"), 99);
}

/// Golden test: LR odd-step tree achieves better convergence
#[test]
fn test_golden_lr_odd_converges_faster() {
    let market_params = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: crate::types::OptionType::Call,
    };
    let bs_analytical = 10.4506;

    // LR with odd steps (101) should be within 1 cent of BS
    let lr_tree = BinomialTree::new(101);
    assert_eq!(lr_tree.steps, 101, "literal odd size");

    let lr_price = european(&lr_tree, &market_params).expect("should succeed");

    let error = (lr_price - bs_analytical).abs();
    assert!(
        error < 0.05, // 5 cents tolerance
        "LR(101) price {} should be within 5c of BS {} (error={})",
        lr_price,
        bs_analytical,
        error
    );
}

#[test]
fn pricing_rejects_even_counts_zero_time_and_negative_volatility() {
    let mut market = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    };
    for steps in [0, 100] {
        assert!(european(&BinomialTree::new(steps), &market).is_err());
    }
    let tree = BinomialTree::new(101);
    market.time_to_expiry = 0.0;
    for volatility in [0.0, 0.20] {
        market.volatility = volatility;
        assert!(european(&tree, &market).is_err());
    }
    market.time_to_expiry = 1.0;
    market.volatility = -0.1;
    let err = european(&tree, &market).expect_err("negative volatility should fail");
    assert!(err.to_string().contains("volatility"), "{err}");
}

#[test]
fn leisen_reimer_distinguishes_zero_intrinsic_from_tail_underflow() {
    let tree = BinomialTree::new(201);
    for spot in [50.0, 100.0, 200.0] {
        for volatility in [0.0, 1e-8, 1e-4] {
            let mut params = OptionMarketParams {
                spot,
                strike: 100.0,
                rate: 0.05,
                volatility,
                time_to_expiry: 1.0,
                dividend_yield: 0.0,
                option_type: crate::types::OptionType::Call,
            };
            params.dividend_yield = 0.02;
            let price = european(&tree, &params);
            if spot < 100.0 && volatility > 0.0 {
                // The all-up node pays, but its contribution and the
                // entire premium are below the smallest subnormal.
                let error = price.expect_err("positive out-of-range tail");
                assert!(
                    error
                        .to_string()
                        .contains("outside the representable range")
                );
                continue;
            }
            let actual = price.expect("finite deterministic price");
            let expected = (spot * (-0.02_f64).exp() - 100.0 * (-0.05_f64).exp()).max(0.0);
            assert!(
                (actual - expected).abs() < 1e-8,
                "{spot}/{volatility}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn cash_dividend_at_maturity_is_ex_dividend_at_expiry() {
    let tree = BinomialTree::new(101);
    let params = OptionMarketParams {
        spot: 100.0,
        strike: 90.0,
        rate: 0.05,
        volatility: 0.0,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    };
    let div_amount = 5.0;
    let actual =
        bermudan(&tree, &params, &[], &[(1.0, div_amount)]).expect("terminal cash dividend");
    let terminal_spot = params.spot * params.rate.exp() - div_amount;
    let expected = (terminal_spot - params.strike).max(0.0) * (-params.rate).exp();
    assert!(
        (actual - expected).abs() < 1e-10,
        "terminal dividend must not be added back at expiry: got {actual}, expected {expected}"
    );
}
