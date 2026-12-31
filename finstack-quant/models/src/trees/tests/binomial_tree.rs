//! The fixed Leisen–Reimer controls were calculated offline with 80-digit
//! Decimal Peizer–Pratt inversion (method 2), escrowed dividends and contractual
//! exercise nodes. Analytic Black–Scholes controls were obtained with QuantLib.
//! Absolute bounds allow floating point rollback and interpolation rounding.
//! Relative bounds keep the same precision for extreme price scales.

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
    let lattice = BinomialTree::new(3, 10_000_000).expect("valid lattice count");
    let price = || lattice.price_at_nodes(&market, LatticeExercise::American, &[(1, 15.0)]);
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow::default()),
    };
    let uncaptured = price()?;
    let (actual, capture) = with_capture(Some(&request), price)?;
    let tree = capture.expect("capture").tree.expect("lattice");
    assert_eq!(actual.to_bits(), uncaptured.to_bits());
    assert!((actual - 31.156998232486774).abs() < 1e-12);
    assert_eq!(tree.root_value, Some(actual));
    assert_eq!(tree.nodes.len(), 10);
    assert_eq!(tree.edges.len(), 12);
    assert!(!tree.truncated);
    // (step, index), ex-dividend spot, exercise value, rollback value, decision.
    let nodes = [
        ((0, 0), 100.0, 30.0, 31.156998232486774, "hold"),
        (
            (1, 0),
            71.90349579851183,
            1.903495798511831,
            16.90349579851183,
            "exercise_cum",
        ),
        (
            (1, 1),
            90.95782131934777,
            20.957821319347776,
            35.95782131934778,
            "exercise_cum",
        ),
        ((2, 0), 60.64795728948648, 0.0, 0.0, "hold"),
        (
            (2, 1),
            76.71958089462903,
            6.719580894629027,
            9.044383389186908,
            "hold",
        ),
        (
            (2, 2),
            97.05016220996228,
            27.05016220996228,
            28.207160442449055,
            "hold",
        ),
        ((3, 0), 51.15432403584893, 0.0, 0.0, "maturity"),
        ((3, 1), 64.71014814638629, 0.0, 0.0, "maturity"),
        (
            (3, 2),
            81.8582466301916,
            11.858246630191603,
            11.858246630191603,
            "maturity",
        ),
        (
            (3, 3),
            103.55056715696111,
            33.55056715696111,
            33.55056715696111,
            "maturity",
        ),
    ];
    for (node, (key, spot, intrinsic, value, decision)) in tree.nodes.iter().zip(nodes) {
        assert_eq!((node.step, node.index), key);
        assert!((node.spot.expect("spot") - spot).abs() < 1e-12);
        assert!((node.exercise_value.expect("exercise") - intrinsic).abs() < 1e-12);
        assert!((node.value.expect("value") - value).abs() < 1e-12);
        assert_eq!(node.decision.as_deref(), Some(decision));
    }
    for (node, hold) in tree.nodes[..6].iter().zip([
        31.156998232486774,
        6.8982264783000495,
        23.5105024118557,
        0.0,
        9.044383389186908,
        28.207160442449055,
    ]) {
        assert!((node.discount_factor.expect("discount") - 0.9834714538216175).abs() < 1e-14);
        assert!((node.continuation.expect("continuation") - hold).abs() < 1e-12);
    }
    for node in &tree.nodes[6..] {
        assert_eq!(node.continuation, None);
        assert_eq!(node.discount_factor, None);
    }
    for (node, (spot, intrinsic)) in tree.nodes[1..3].iter().zip([
        (86.90349579851183, 16.90349579851183),
        (105.95782131934777, 35.95782131934778),
    ]) {
        assert!((node.cum_spot.expect("cum spot") - spot).abs() < 1e-12);
        assert!((node.cum_exercise_value.expect("cum exercise") - intrinsic).abs() < 1e-12);
    }
    let down = 0.224473349951147;
    let up = 0.775526650048853;
    for (edge, (step, parent, child, probability)) in tree.edges.iter().zip([
        (0, 0, 0, down),
        (0, 0, 1, up),
        (1, 0, 0, down),
        (1, 0, 1, up),
        (1, 1, 1, down),
        (1, 1, 2, up),
        (2, 0, 0, down),
        (2, 0, 1, up),
        (2, 1, 1, down),
        (2, 1, 2, up),
        (2, 2, 2, down),
        (2, 2, 3, up),
    ]) {
        assert_eq!((edge.step, edge.parent, edge.child), (step, parent, child));
        assert!((edge.probability - probability).abs() < 1e-14);
    }
    Ok(())
}

#[test]
fn capture_later_window_covers_log_and_deterministic_prices() -> Result<()> {
    let lattice = BinomialTree::new(101, 10_000_000).expect("valid lattice count");
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow {
            start_step: 7,
            levels: 2,
            ..TreeWindow::default()
        }),
    };
    for (volatility, expected, model, nodes, edges) in [
        (0.0, 27.95544664514918, "leisen_reimer_deterministic", 2, 1),
        (1e-8, 27.95544664514918, "leisen_reimer", 17, 16),
        (0.2, 29.030007865082744, "leisen_reimer", 17, 16),
    ] {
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
        assert!((price - expected).abs() < 1e-10);
        assert_eq!(tree.model, model);
        assert_eq!(
            (tree.total_steps, tree.start_step, tree.end_step),
            (101, 7, 8)
        );
        assert_eq!(tree.nodes.len(), nodes);
        assert!(
            tree.nodes
                .iter()
                .all(|n| n.exercise_value.is_none() && n.value == n.continuation)
        );
        assert!(tree.edges.iter().all(|e| e.step == 7));
        assert_eq!(tree.edges.len(), edges);
    }
    Ok(())
}

#[test]
fn capture_log_weights_recover_rare_branch_price() -> Result<()> {
    let lattice = BinomialTree::new(1, 10_000_000).expect("valid lattice count");
    let request = CaptureRequest {
        tree: Some(TreeWindow::default()),
        paths: None,
    };
    for (spot, option_type, rare_child, terminal, expected_payoff, expected_price) in [
        (
            1.0,
            OptionType::Call,
            1,
            2,
            7.330963188984049e158,
            8.192138006996324e-167,
        ),
        (
            1.0142320547350045e304,
            OptionType::Put,
            0,
            1,
            1.9424263952412558e130,
            2.1706049652738723e-195,
        ),
    ] {
        let market = OptionMarketParams {
            spot,
            strike: 1.9424263952412558e130,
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
        let payoff = data.nodes[terminal].value.expect("terminal payoff");
        assert!((log_weight - (-748.2290872192996)).abs() < 1e-12);
        assert!((payoff / expected_payoff - 1.0).abs() < 1e-12);
        assert!((price / expected_price - 1.0).abs() < 1e-12);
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
            BinomialTree::new(steps, 10_000_000).and_then(|tree| european(&tree, &market)),
            Err(Error::Validation(_))
        ));
    }
}

#[test]
fn extreme_lattice_prices_both_wings_when_nodes_exceed_float_range() {
    let tree = BinomialTree::new(4001, 10_000_000).expect("valid lattice count");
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
    // Independent 4,001-step binomial distribution over terminal payoffs.
    // Per-leg bounds keep the parity error below 1e-8 across 4,001 rollbacks.
    assert!((call - 99.99999996106243).abs() < 5e-9, "call={call}");
    market.option_type = OptionType::Put;
    let put = european(&tree, &market).unwrap();
    assert!((put - 89.99999996106243).abs() < 5e-9, "put={put}");
    let american = tree.price_american(&market, &[]).unwrap();
    assert!((american - 89.99999996106243).abs() < 5e-9);
    assert!(american >= put);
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
    let actual = european(
        &BinomialTree::new(1, 10_000_000).expect("valid lattice count"),
        &market,
    )
    .expect("small put");
    // Both positive-ordinate PP roots round to one in binary64.
    let expected = 1.086158765570067e-24;
    assert!(
        (actual / expected - 1.0).abs() < 1e-12,
        "{actual} vs {expected}"
    );
}

#[test]
fn rare_branch_survives_underflow_before_spot_scaling() {
    // Explicit spot and strike pairs on the exp(0), exp(300), exp(400)
    // and exp(700) scales. Complementary PP weights computed before rounding.
    for (spot, strike, option_type, expected) in [
        (
            5.221469689764144e173,
            1.0142320547350045e304,
            OptionType::Call,
            42_775_000.297_896_15,
        ),
        (
            1.0,
            1.9424263952412558e130,
            OptionType::Call,
            8.192138006996324e-167,
        ),
        (
            1.0142320547350045e304,
            1.9424263952412558e130,
            OptionType::Put,
            2.1706049652738723e-195,
        ),
    ] {
        let market = OptionMarketParams {
            spot,
            strike,
            time_to_expiry: 1.0,
            volatility: 10.0,
            rate: 0.0,
            dividend_yield: 0.0,
            option_type,
        };
        let price = european(
            &BinomialTree::new(1, 10_000_000).expect("valid lattice count"),
            &market,
        )
        .expect("scaled premium");
        assert!(
            (price / expected - 1.0).abs() < 2e-12,
            "{price} vs {expected}"
        );
    }
}

#[test]
fn deterministic_exercise_discounts_before_restoring_spot_scale() {
    let tree = BinomialTree::new(3, 10_000_000).expect("valid lattice count");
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
    let expected = 72.85487745892121;
    assert!((actual - expected).abs() < 1e-12);
}

#[test]
fn positive_volatility_cannot_silently_collapse_both_branches() {
    let market = OptionMarketParams {
        spot: 1e20,
        strike: 1e20,
        time_to_expiry: 1.0,
        volatility: 3.469446951953614e-18,
        rate: 0.0,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    };
    // Decision 001. At zero carry and ATM the one-step PP2 premium is
    // S times the inversion root. Decimal, 100 digits, σ = 2^-58.
    let price = european(&BinomialTree::new(1, 3).unwrap(), &market).unwrap();
    assert!((price - 135.44931362947523).abs() < 1e-11);
    // CRR with σ = 2^-60. Independent one-step S tanh(σ/2).
    let crr = BinomialTree::crr(1, 3).unwrap();
    let tiny = OptionMarketParams {
        spot: 100.,
        strike: 100.,
        volatility: 8.673617379884035e-19,
        ..market
    };
    let actual = european(&crr, &tiny).unwrap();
    assert!((actual - 4.336808689942018e-17).abs() < 1e-29);
    let boundary = OptionMarketParams {
        volatility: 0.25,
        rate: 0.25,
        ..tiny
    };
    assert!(european(&crr, &boundary).is_err());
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
    let tree = BinomialTree::new(1, 10_000_000).expect("valid lattice count");
    let ordinary = OptionMarketParams {
        rate: 0.0,
        dividend_yield: 0.0,
        ..market
    };
    let ordinary_price = european(&tree, &ordinary).expect("unscaled price");
    assert!((ordinary_price / 7.796235529186453e298 - 1.0).abs() < 2e-12);
    let expected = 3.957337110176518e-136;
    let actual = european(&tree, &market).expect("discounted price");
    assert!((actual / expected - 1.0).abs() < 2e-12);
    let deterministic = OptionMarketParams {
        strike: 5e299,
        volatility: 0.0,
        ..market
    };
    let expected = 2.5379794487747283e-135;
    let actual = european(&tree, &deterministic).expect("discounted intrinsic");
    assert!((actual / expected - 1.0).abs() < 2e-12);
}

#[test]
fn one_step_call_and_put_preserve_spot_and_flat_rate() {
    let tree = BinomialTree::new(1, 10_000_000).expect("valid lattice count");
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
    // Both independent prices include the 1% carry and 3% discount.
    // Each bound is half the permitted 1e-12 put-call parity error.
    assert!((european(&tree, &call).unwrap() - 8.185549961911285).abs() < 5e-13);
    assert!((european(&tree, &put).unwrap() - 7.195565475393805).abs() < 5e-13);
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
    let tree = BinomialTree::new(51, 10_000_000).expect("valid lattice count");
    let call_price = european(&tree, &call).expect("European call");
    let put_price = tree
        .price_at_nodes(&put, LatticeExercise::Bermudan(&[13, 26, 38]), &[])
        .expect("Bermudan put");
    // Independent Decimal 51-step values, with a 9-month European call
    // and annual put exercisable at nodes 13, 26 and 38.
    assert!((call_price - 12.76223984972242).abs() < 1e-11);
    assert!((put_price - 11.724160021720072).abs() < 1e-11);
    // Existing pre-refactor binary64 regression pins additionally detect
    // arithmetic-order changes in the original vanilla implementation.
    let bits = [call_price.to_bits(), put_price.to_bits()];
    assert_eq!(
        bits,
        [4_623_374_120_383_711_458_u64, 4_622_789_733_392_889_670]
    );
}

#[test]
fn vanilla_tree_entry_points_reject_invalid_prices() {
    {
        let tree = BinomialTree::new(21, 10_000_000).expect("valid lattice count");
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
                assert!(
                    tree.price_american(&params, &[(0.47619047619047616, 2.0)])
                        .is_err()
                );
                assert!(
                    tree.price_at_nodes(&params, LatticeExercise::Bermudan(&[10]), &[])
                        .is_err()
                );
            }
        }
    }
}

#[test]
fn cash_dividend_tree_preserves_continuous_carry_in_deterministic_limit() {
    {
        let tree = BinomialTree::new(101, 10_000_000).expect("valid lattice count");
        // Deterministic cash transfer on step 50, discounted to inception.
        for (yield_rate, option_type, expected) in [
            (-0.02, OptionType::Call, 4.926284804236745),
            (-0.02, OptionType::Put, 0.0),
            (0.0, OptionType::Call, 2.925954839422102),
            (0.0, OptionType::Put, 0.0),
            (0.03, OptionType::Call, 0.0),
            (0.03, OptionType::Put, 0.0001582382786070104),
            (0.08, OptionType::Call, 0.0),
            (0.08, OptionType::Put, 4.685164421959875),
        ] {
            let params = OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.0,
                time_to_expiry: 1.0,
                dividend_yield: yield_rate,
                option_type,
            };
            let actual = tree
                .price_at_nodes(&params, LatticeExercise::Bermudan(&[]), &[(50, 2.0)])
                .expect("deterministic cash dividend and continuous carry");
            assert!(
                (actual - expected).abs() < 1e-10,
                "yield={yield_rate}, side={option_type}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn vanishing_cash_dividend_converges_to_continuous_yield_price() {
    let params = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        volatility: 0.2,
        time_to_expiry: 1.0,
        dividend_yield: 0.05,
        option_type: OptionType::Call,
    };
    {
        let tree = BinomialTree::new(101, 10_000_000).expect("valid lattice count");
        let without_cash = tree.price_american(&params, &[]).expect("continuous yield");
        let with_cash = tree
            .price_american(&params, &[(0.49504950495049505, 1e-8)])
            .expect("vanishing cash dividend");
        assert!((without_cash - 7.662914094316397).abs() < 1e-11);
        assert!((with_cash - 7.662914089439049).abs() < 1e-11);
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

    let lr = BinomialTree::new(401, 10_000_000).expect("valid lattice count");
    let lr_price = european(&lr, &market_params).expect("should succeed");

    assert!((lr_price - 10.45058137463141).abs() < 1e-10);
    let bs_value = 10.450583572185568;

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

    let lr = BinomialTree::new(201, 10_000_000).expect("valid lattice count");
    let lr_put = european(&lr, &market_params).expect("should succeed");

    assert!((lr_put - 5.5735173102753235).abs() < 1e-10);
    let bs_put = 5.573526022256971;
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

    for (sigma, log_up, log_down, p_up, p_down) in [
        (
            0.01,
            4.406551609441709e-05,
            -4.406167555731017e-05,
            0.5021921427171994,
            0.4978078572828007,
        ),
        (
            0.10,
            0.00044063576286182496,
            -0.00044063192232471804,
            0.5001101584535189,
            0.4998898415464811,
        ),
        (
            0.50,
            0.002203171244453366,
            -0.0022031674039162587,
            0.4994932712377787,
            0.5005067287622214,
        ),
    ] {
        let tree = BinomialTree::new(51, 10_000_000).expect("valid lattice count");
        let factors = tree
            .calculate_parameters(spot, strike, r, sigma, t_small, q)
            .expect("LR params should compute");
        assert!((factors.log_up - log_up).abs() < 1e-14);
        assert!((factors.log_down - log_down).abs() < 1e-14);
        assert!((factors.p_up - p_up).abs() < 1e-14);
        assert!((factors.p_down - p_down).abs() < 1e-14);
        assert!(factors.log_up > 0.0 && factors.log_down < 0.0);
        assert!((0.0..=1.0).contains(&factors.p_up));
    }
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

    let tree = BinomialTree::new(101, 10_000_000).expect("valid lattice count");

    // Exercise allowed roughly quarterly, on exact lattice nodes.
    let exercise_nodes = [25, 50, 76, 101];

    let american = tree
        .price_american(&market_params, &[])
        .expect("should succeed");
    let bermudan = tree
        .price_at_nodes(
            &market_params,
            LatticeExercise::Bermudan(&exercise_nodes),
            &[],
        )
        .expect("should succeed");
    let european = european(&tree, &market_params).expect("should succeed");

    // Bermudan should be between European and American
    assert!(bermudan >= european);
    assert!(bermudan <= american);
    assert!((american - 11.962151864259782).abs() < 1e-10);
    assert!((bermudan - 11.726806295983966).abs() < 1e-10);
    assert!((european - 10.67528818045292).abs() < 1e-10);
}

#[test]
fn raw_bermudan_events_must_be_exact_nodes() {
    let tree = BinomialTree::new(201, 10_000_000).expect("valid lattice count");
    assert!(tree.exact_node(0.4958904109589041, 1.0).is_err());
    assert!(tree.exact_node(0.4986301369863014, 1.0).is_err());
    for (steps, time, node) in [
        (201, 0.4925373134328358, 99),
        (51, 0.2549019607843137, 13),
        (51, 0.5098039215686274, 26),
        (51, 0.7450980392156863, 38),
        (21, 0.47619047619047616, 10),
        (101, 0.24752475247524752, 25),
        (101, 0.49504950495049505, 50),
        (101, 0.7524752475247525, 76),
        (101, 1.0, 101),
    ] {
        assert_eq!(
            BinomialTree::new(steps, 10_000_000)
                .expect("valid lattice count")
                .exact_node(time, 1.0)
                .expect("node"),
            node
        );
    }
}

/// LR odd-step tree achieves better convergence
#[test]
fn test_lr_odd_converges_faster() {
    let market_params = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: crate::types::OptionType::Call,
    };
    let bs_analytical = 10.450583572185568;

    // Check the independent discrete value and convergence to the analytic limit.
    let lr_tree = BinomialTree::new(101, 10_000_000).expect("valid lattice count");
    assert_eq!(lr_tree.steps(), 101, "literal odd size");

    let lr_price = european(&lr_tree, &market_params).expect("should succeed");

    assert!((lr_price - 10.450549336567718).abs() < 1e-10);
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
fn expiry_is_intrinsic_after_count_and_market_validation() {
    let mut market = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        volatility: 0.20,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    };
    assert!(BinomialTree::new(0, 10_000_000).is_err());
    let tree = BinomialTree::new(101, 10_000_000).expect("valid lattice count");
    market.time_to_expiry = 0.0;
    for volatility in [0.0, 0.20] {
        market.volatility = volatility;
        assert_eq!(european(&tree, &market).unwrap(), 0.0);
    }
    market.time_to_expiry = 1.0;
    market.volatility = -0.1;
    let err = european(&tree, &market).expect_err("negative volatility should fail");
    assert!(err.to_string().contains("volatility"), "{err}");
}

/// An even grid inverts the binomial tail exactly, so a European price equals
/// Black-Scholes at any size. References: 50-digit Black-Scholes values.
#[test]
fn even_step_european_prices_equal_black_scholes() {
    for (spot, strike, rate, yield_, vol, expiry, call, put) in [
        (
            100.0,
            100.0,
            0.05,
            0.02,
            0.2,
            1.0,
            9.227_005_508_154_048,
            6.330_080_627_549_918,
        ),
        (
            80.0,
            100.0,
            0.03,
            0.0,
            0.35,
            0.5,
            2.444_109_669_677_734,
            20.955_303_629_984,
        ),
        (
            130.0,
            100.0,
            0.01,
            0.04,
            0.15,
            2.0,
            24.068_843_445_126_466,
            2.083_585_745_539_344_6,
        ),
    ] {
        for steps in [2, 4, 50, 202, 1000] {
            for (option_type, expected) in [(OptionType::Call, call), (OptionType::Put, put)] {
                let market = OptionMarketParams {
                    spot,
                    strike,
                    rate,
                    dividend_yield: yield_,
                    volatility: vol,
                    time_to_expiry: expiry,
                    option_type,
                };
                let actual = european(
                    &BinomialTree::new(steps, 10_000_000).expect("valid lattice count"),
                    &market,
                )
                .expect("even grid");
                assert!(
                    (actual / expected - 1.0).abs() < 1e-11,
                    "{market:?} steps={steps}: {actual} vs {expected}"
                );
            }
        }
    }
}

/// Far wings, where the tail probability is of order 1e-42 and 1e-180.
#[test]
fn even_step_european_prices_resolve_deep_wings() {
    for (spot, strike, rate, vol, expiry, expected) in [
        (60.0, 100.0, 0.02, 0.12, 0.1, 5.820_697_172_740_986e-42),
        (100.0, 115.0, -0.01, 0.01, 0.25, 4.284_482_474_963_11e-180),
    ] {
        let market = OptionMarketParams {
            spot,
            strike,
            rate,
            dividend_yield: 0.0,
            volatility: vol,
            time_to_expiry: expiry,
            option_type: OptionType::Call,
        };
        for steps in [2, 202] {
            let actual = european(
                &BinomialTree::new(steps, 10_000_000).expect("valid lattice count"),
                &market,
            )
            .expect("deep wing");
            assert!(
                (actual / expected - 1.0).abs() < 1e-9,
                "steps={steps}: {actual:e} vs {expected:e}"
            );
        }
    }
}

/// Volatility so small that the option is its intrinsic value, one basis point
/// from the strike. The two log weights then agree to all but their last digits.
#[test]
fn even_steps_resolve_branches_at_negligible_volatility() {
    for steps in [201, 202] {
        for volatility in [1e-11, 1e-10, 1e-9, 1e-8, 1e-7, 1e-6] {
            let market = OptionMarketParams {
                spot: 99.99,
                strike: 100.0,
                rate: 0.0,
                dividend_yield: 0.0,
                volatility,
                time_to_expiry: 4.0 / 365.0,
                option_type: OptionType::Put,
            };
            let price = european(
                &BinomialTree::new(steps, 10_000_000).expect("valid lattice count"),
                &market,
            )
            .expect("intrinsic limit");
            assert!(
                (price - 0.01).abs() < 1e-10,
                "{steps}/{volatility}: {price}"
            );
        }
    }
}

/// QuantLib 1.44.1 `FdBlackScholesVanillaEngine` (3200 time by 6400 space
/// steps): exercise after 91, 182 and 273 of 364 days, then at expiry.
#[test]
fn even_step_bermudan_put_matches_finite_differences() {
    let market = OptionMarketParams {
        spot: 95.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.02,
        volatility: 0.3,
        time_to_expiry: 364.0 / 365.0,
        option_type: OptionType::Put,
    };
    let price = BinomialTree::new(204, 10_000_000)
        .expect("valid lattice count")
        .price_at_nodes(&market, LatticeExercise::Bermudan(&[51, 102, 153]), &[])
        .expect("Bermudan put");
    assert!((price - 12.582_696).abs() < 0.002, "{price}");
}

#[test]
fn leisen_reimer_distinguishes_zero_intrinsic_from_tail_underflow() {
    for steps in [201, 202] {
        check_tail_underflow(&BinomialTree::new(steps, 10_000_000).expect("valid lattice count"));
    }
}

fn check_tail_underflow(tree: &BinomialTree) {
    let market = |spot, volatility| OptionMarketParams {
        spot,
        strike: 100.0,
        rate: 0.05,
        volatility,
        time_to_expiry: 1.0,
        dividend_yield: 0.02,
        option_type: OptionType::Call,
    };
    // The tiny positive volatilities are deep in the deterministic limit.
    for (spot, volatility, expected) in [
        (50.0, 0.0, 0.0),
        (100.0, 0.0, 2.8969248806041294),
        (100.0, 1e-8, 2.8969248806041294),
        (100.0, 1e-4, 2.8969248806041294),
        (200.0, 0.0, 100.91679221127966),
        (200.0, 1e-8, 100.91679221127966),
        (200.0, 1e-4, 100.91679221127966),
    ] {
        let actual = european(tree, &market(spot, volatility)).expect("finite price");
        assert!(
            (actual - expected).abs() < 1e-8,
            "{spot}/{volatility}: {actual} vs {expected}"
        );
    }
    // The all-up node pays but its premium is below the smallest subnormal.
    for volatility in [1e-8, 1e-4] {
        let err = european(tree, &market(50.0, volatility)).expect_err("out-of-range tail");
        assert!(err.to_string().contains("outside the representable range"));
    }
}

#[test]
fn cash_dividend_at_maturity_is_ex_dividend_at_expiry() {
    let tree = BinomialTree::new(101, 10_000_000).expect("valid lattice count");
    let params = OptionMarketParams {
        spot: 100.0,
        strike: 90.0,
        rate: 0.05,
        volatility: 0.0,
        time_to_expiry: 1.0,
        dividend_yield: 0.0,
        option_type: OptionType::Call,
    };
    let actual = tree
        .price_at_nodes(&params, LatticeExercise::Bermudan(&[]), &[(101, 5.0)])
        .expect("terminal cash dividend");
    let expected = 9.63320467243217;
    assert!(
        (actual - expected).abs() < 1e-10,
        "terminal dividend must not be added back at expiry: got {actual}, expected {expected}"
    );
}

#[test]
fn crr_even_steps_match_black_scholes_and_lr_american_and_reject_invalid() -> Result<()> {
    let params = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.02,
        volatility: 0.20,
        time_to_expiry: 1.0,
        option_type: OptionType::Put,
    };
    let crr = BinomialTree::crr(400, 10_000_000).expect("valid lattice count");
    assert_eq!(crr.method(), BinomialMethod::Crr);
    let bs = bs_price(&params)?;
    let crr_euro = crr.price_at_nodes(&params, LatticeExercise::Bermudan(&[]), &[])?;
    assert!((crr_euro - bs).abs() < 0.02, "crr={crr_euro} bs={bs}");

    let crr_amer = crr.price_at_nodes(&params, LatticeExercise::American, &[])?;
    let lr_amer = BinomialTree::new(401, 10_000_000)
        .expect("valid lattice count")
        .price_at_nodes(&params, LatticeExercise::American, &[])?;
    assert!(
        (crr_amer - lr_amer).abs() < 0.02,
        "crr_amer={crr_amer} lr_amer={lr_amer}"
    );

    let crr_berm = crr.price_at_nodes(&params, LatticeExercise::Bermudan(&[100, 200, 300]), &[])?;
    assert!(crr_berm + 1e-12 >= crr_euro && crr_berm <= crr_amer + 1e-12);

    assert!(BinomialTree::crr(0, 10_000_000).is_err());
    let bad_drift = OptionMarketParams {
        rate: 1.5,
        dividend_yield: 0.0,
        volatility: 0.01,
        time_to_expiry: 1.0,
        ..params
    };
    assert!(
        BinomialTree::crr(2, 10_000_000)
            .expect("valid lattice count")
            .price_at_nodes(&bad_drift, LatticeExercise::American, &[])
            .is_err()
    );
    Ok(())
}

#[test]
fn expiry_reserve_and_exercise_phase_are_independent() -> Result<()> {
    // Decision 002. One ten-unit claim with zero carry and deterministic spot.
    let params = OptionMarketParams {
        spot: 100.0,
        strike: 95.0,
        rate: 0.0,
        dividend_yield: 0.0,
        time_to_expiry: 1.0,
        volatility: 0.0,
        option_type: OptionType::Call,
    };
    let tree = BinomialTree::new(2, 3)?;
    let ex = DividendReserve {
        origin: DividendPhase::Ex,
        jumps: &[(2, 10.0)],
        terminal: DividendPhase::Ex,
        after_expiry: 0.0,
    };
    let cum = DividendReserve {
        terminal: DividendPhase::Cum,
        ..ex
    };
    let later = DividendReserve {
        jumps: &[],
        after_expiry: 10.0,
        ..ex
    };
    for (reserve, expected) in [(ex, 0.0), (cum, 5.0), (later, 5.0)] {
        let value = tree.price_with_reserve(&params, LatticeExercise::Bermudan(&[]), reserve)?;
        assert!((value - expected).abs() < 1e-12);
    }
    let root = DividendReserve {
        origin: DividendPhase::Cum,
        jumps: &[(0, 10.0)],
        ..ex
    };
    let before = LatticeExercise::Phased(&[(0, DividendPhase::Cum)]);
    let after = LatticeExercise::Phased(&[(0, DividendPhase::Ex)]);
    assert_eq!(tree.price_with_reserve(&params, before, root)?, 5.0);
    assert_eq!(tree.price_with_reserve(&params, after, root)?, 0.0);
    let right = LatticeExercise::Phased(&[(2, DividendPhase::Cum)]);
    assert!((tree.price_with_reserve(&params, right, ex)? - 5.0).abs() < 1e-12);
    let stochastic = OptionMarketParams {
        volatility: 0.20,
        ..params
    };
    assert!(
        tree.price_with_reserve(&stochastic, LatticeExercise::American, ex)
            .is_err()
    );
    let depleted = DividendReserve {
        after_expiry: 95.0,
        ..later
    };
    assert!(
        BinomialTree::new(2, 6)?
            .price_with_reserve(&stochastic, LatticeExercise::American, depleted)
            .is_err()
    );
    Ok(())
}

#[test]
fn delayed_cash_uses_dated_ex_to_pay_factor() -> Result<()> {
    use finstack_quant_core::{
        currency::Currency,
        dates::{Date, DayCount},
        market_data::{dividends::DividendEvent, term_structures::DiscountCurve},
        money::Money,
    };
    // Decision 002. Two distinct claims from the same .98 ex factor,
    // paying at the .95 and .91 curve knots.
    let date = |day| Date::from_ordinal_date(2025, day).unwrap();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date(1))
        .day_count(DayCount::Act360)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .knots([(0., 1.), (0.25, 0.98), (0.5, 0.95), (0.75, 0.91)])
        .build()?;
    let event = DividendEvent::new("A", date(91), date(181), Money::new(3., Currency::USD)?)?;
    let next = DividendEvent::new("B", date(91), date(271), Money::new(2., Currency::USD)?)?;
    assert!((ex_claim(&event, &curve)? - 2.9081632653061225).abs() < 1e-13);
    assert!((ex_claim(&next, &curve)? - 1.8571428571428572).abs() < 1e-13);
    let schedule = finstack_quant_core::market_data::dividends::DividendSchedule::new(
        "ACME-CASH",
        "ACME",
        "common",
        Currency::USD,
        vec![event, next],
    )?;
    let source = DatedDividends {
        schedule: &schedule,
        funding: &curve,
        as_of: date(1),
        expiry: date(181),
        horizon: date(271),
        origin: DividendPhase::Ex,
        terminal: DividendPhase::Ex,
    };
    let params = OptionMarketParams {
        spot: 100.,
        strike: 90.,
        rate: 0.,
        dividend_yield: 0.,
        volatility: 0.,
        time_to_expiry: 0.4931506849315068,
        option_type: OptionType::Call,
    };
    // Cash paid after exercise contributes its ex-date claim. The two
    // claims reduce the zero-carry terminal spot to 95.23469387755102.
    let actual = BinomialTree::new(2, 10)?.price_with_schedule(
        &params,
        LatticeExercise::Bermudan(&[]),
        &source,
    )?;
    assert!((actual - 5.23469387755102).abs() < 1e-12);
    assert!(
        BinomialTree::new(3, 10)?
            .price_with_schedule(&params, LatticeExercise::Bermudan(&[]), &source)
            .is_err()
    );
    let expired = DatedDividends {
        as_of: date(91),
        expiry: date(91),
        origin: DividendPhase::Cum,
        terminal: DividendPhase::Cum,
        ..source
    };
    let terminal = OptionMarketParams {
        time_to_expiry: 0.,
        ..params
    };
    assert_eq!(
        BinomialTree::new(2, 10)?.price_with_schedule(
            &terminal,
            LatticeExercise::Bermudan(&[]),
            &expired
        )?,
        10.
    );
    let early = DividendEvent::new("C", date(91), date(1), Money::new(2., Currency::USD)?)?;
    assert!(ex_claim(&early, &curve).is_err());
    Ok(())
}

#[test]
fn common_reserve_horizon_across_expiries() -> Result<()> {
    // Decision 002 independent arithmetic checks, semiannual CRR steps,
    // common H = 2y and a single 99.99 claim at 1.5y. Published to 12 decimals.
    let one_year = OptionMarketParams {
        spot: 100.,
        strike: 100.,
        rate: 0.,
        dividend_yield: 0.,
        volatility: 0.2,
        time_to_expiry: 1.,
        option_type: OptionType::Call,
    };
    let two_years = OptionMarketParams {
        time_to_expiry: 2.,
        ..one_year
    };
    let later = DividendReserve {
        origin: DividendPhase::Ex,
        terminal: DividendPhase::Ex,
        jumps: &[],
        after_expiry: 99.99,
    };
    let short =
        BinomialTree::crr(2, 6)?.price_with_reserve(&one_year, LatticeExercise::American, later)?;
    let long = BinomialTree::crr(4, 15)?.price_with_reserve(
        &two_years,
        LatticeExercise::American,
        DividendReserve {
            jumps: &[(3, 99.99)],
            after_expiry: 0.,
            ..later
        },
    )?;
    assert!((short - 0.000705930622).abs() < 1e-12);
    assert!((long - 0.001057136973).abs() < 1e-12);
    Ok(())
}

#[test]
fn two_step_crr_respects_cum_and_ex_bermudan_rights() -> Result<()> {
    // Decision 002 finite enumeration in spot currency. The published
    // premiums have 10–11 digits after the decimal point.
    let tree = BinomialTree::crr(2, 6)?;
    let cum = [(1, DividendPhase::Cum)];
    let ex = [(1, DividendPhase::Ex)];
    for (option_type, expected) in [
        (
            OptionType::Call,
            [5.67366622620, 7.12941962904, 5.67366622620],
        ),
        (
            OptionType::Put,
            [10.50158467566, 10.50158467566, 11.28826329909],
        ),
    ] {
        let params = OptionMarketParams {
            spot: 100.,
            strike: 100.,
            rate: 0.05,
            dividend_yield: 0.02,
            time_to_expiry: 1.,
            volatility: 0.2,
            option_type,
        };
        for (rights, price) in [
            LatticeExercise::Bermudan(&[]),
            LatticeExercise::Phased(&cum),
            LatticeExercise::Phased(&ex),
        ]
        .into_iter()
        .zip(expected)
        {
            let actual = tree.price_at_nodes(&params, rights, &[(1, 8.)])?;
            assert!((actual - price).abs() < 1e-10);
        }
    }
    Ok(())
}
