//! How and when a claim ends. Expected values come from a standard-library
//! 54-digit Python Decimal calculation that fits exact OU innovation spacing,
//! solves each hazard floor by active sets and propagates mass forward from
//! the root, where the library rolls the figures backward.

use finstack_quant_core::Result;
use finstack_quant_models::trees::tree_framework::{
    CallCap, CallExercise, CallRate, LatticeSpread, NodeClaim, NodeState, TreeValuator,
};
use finstack_quant_models::trees::two_factor_rates_credit::{
    RatesCreditCalibrationTargets, RatesCreditConfig, RatesCreditTree,
};

/// A redemption, a coupon at every step after the first, a call from one step on
/// and a put on some steps. Nothing is recovered in default.
#[derive(Default)]
struct Claim {
    terminal_cash: f64,
    coupon: f64,
    call: Option<(usize, CallCap)>,
    put: Option<(&'static [usize], f64)>,
}

impl TreeValuator for Claim {
    fn claim_at_maturity(&self, _state: &NodeState) -> Result<NodeClaim> {
        Ok(NodeClaim::settled(self.terminal_cash))
    }

    fn claim_at_node(&self, state: &NodeState, continuation: f64, dt: f64) -> Result<NodeClaim> {
        Ok(NodeClaim {
            floor: self
                .put
                .filter(|(steps, _)| steps.contains(&state.step))
                .map(|(_, price)| price),
            cap: self
                .call
                .filter(|(first, _)| state.step >= *first)
                .map(|(_, cap)| cap),
            cashflow: if state.step > 0 { self.coupon } else { 0.0 },
            ..NodeClaim::settled(state.survival_weighted(continuation, dt)?)
        })
    }
}

fn optimal(price: f64) -> CallCap {
    CallCap {
        price,
        exercise: CallExercise::Threshold { friction: 0.0 },
    }
}

fn call_rate(price: f64) -> CallCap {
    CallCap {
        price,
        exercise: CallExercise::Rate(CallRate {
            base: 0.25,
            premium_scale: 0.005,
            discount_halving: 0.02,
            exposure: 0.25,
        }),
    }
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-10
}

/// Worked by hand. Rates move by 2% either way after a year, so the claim is
/// called in the lower state only. A tenth defaults in the first year and a
/// ninth of the rest in the second.
#[test]
fn two_steps_match_a_hand_calculation() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 2,
        rate_vol: 0.02,
        ..Default::default()
    });
    tree.calibrate(&RatesCreditCalibrationTargets {
        times: vec![0.0, 1.0, 2.0],
        discount_factors: vec![1.0, 0.95, 0.9025],
        integrated_hazards: vec![0.105_360_515_657_826_3, 0.117_783_035_656_383_46],
        recovery_rate: 0.0,
    })
    .expect("calibrate");
    let claim = Claim {
        terminal_cash: 1.18,
        call: Some((1, optimal(1.0))),
        ..Claim::default()
    };
    let (_, outcomes) = tree
        .price_with_outcomes(LatticeSpread::continuous(0.0), &claim, &[])
        .expect("outcomes");
    assert!(close(outcomes.call, 0.45), "{outcomes:?}");
    assert!(close(outcomes.default, 0.15), "{outcomes:?}");
    assert!(close(outcomes.maturity, 0.40), "{outcomes:?}");
    assert_eq!(outcomes.put, 0.0);
    assert!(close(outcomes.call_time().expect("called"), 1.0));
    assert!(close(outcomes.life, 1.373_631_508_888), "{outcomes:?}");
}

/// Survival is `exp(-0.7)` and the life is `(1 - exp(-0.7)) / 0.1`.
#[test]
fn a_flat_hazard_without_options_matches_the_closed_form() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 7,
        ..Default::default()
    });
    tree.calibrate(&RatesCreditCalibrationTargets {
        times: vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0],
        discount_factors: vec![1.0; 8],
        integrated_hazards: vec![0.1; 7],
        recovery_rate: 0.0,
    })
    .expect("calibrate");
    let claim = Claim {
        terminal_cash: 1.0,
        ..Claim::default()
    };
    let (_, outcomes) = tree
        .price_with_outcomes(LatticeSpread::continuous(0.0), &claim, &[])
        .expect("outcomes");
    assert!(close(outcomes.default, 0.503_414_696_209), "{outcomes:?}");
    assert!(close(outcomes.maturity, 0.496_585_303_791), "{outcomes:?}");
    assert!(close(outcomes.life, 5.034_146_962_086), "{outcomes:?}");
    assert_eq!(outcomes.call_time(), None);
}

/// Random rates and hazard with correlation and mean reversion in both.
#[test]
fn correlated_factors_match_an_independent_forward_sweep() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 20,
        rate_vol: 0.015,
        hazard_vol: 0.01,
        correlation: Some(0.5),
        rate_mean_reversion: 0.05,
        hazard_mean_reversion: 0.03,
        ..RatesCreditConfig::default()
    });
    // Sloped five-year discount and survival curves on 20 steps, recovery 40%.
    type Inputs = (Vec<f64>, Vec<f64>, Vec<f64>, f64);
    let mut markets: std::collections::HashMap<String, Inputs> = serde_json::from_str(
        include_str!("../../src/trees/two_factor_rates_credit/calibration_inputs.json"),
    )
    .expect("reference markets");
    let (times, discount_factors, integrated_hazards, recovery_rate) =
        markets.remove("sloped_5y_20").expect("specified market");
    tree.calibrate(&RatesCreditCalibrationTargets {
        times,
        discount_factors,
        integrated_hazards,
        recovery_rate,
    })
    .expect("calibrate");
    let puts: Option<(&'static [usize], f64)> = Some((&[8, 12], 0.98));
    // Coupon, call, put, then price, call, put, default, maturity, call time, life.
    for (coupon, terminal_cash, call, put, expected) in [
        (
            0.0225,
            1.0225,
            (4, optimal(1.0)),
            None,
            [
                0.999_686_155_012,
                0.726_890_333_017,
                0.0,
                0.080_822_423_366,
                0.192_287_243_617,
                1.849_159_755_810,
                2.473_387_925_708,
            ],
        ),
        (
            0.0225,
            1.0225,
            (4, call_rate(1.0)),
            None,
            [
                1.005_232_481_030,
                0.728_672_862_955,
                0.0,
                0.081_723_165_129,
                0.189_603_971_916,
                1.994_069_759_277,
                2.567_976_067_070,
            ],
        ),
        (
            0.0175,
            1.0175,
            (4, optimal(1.01)),
            puts,
            [
                0.982_864_911_670,
                0.321_782_519_141,
                0.598_357_724_872,
                0.053_117_708_233,
                0.026_742_047_754,
                1.850_860_965_509,
                2.039_878_727_707,
            ],
        ),
        (
            0.0175,
            1.0175,
            (4, call_rate(1.01)),
            puts,
            [
                0.986_802_189_257,
                0.390_927_910_034,
                0.507_846_146_648,
                0.055_112_966_783,
                0.046_112_976_535,
                1.995_860_721_470,
                2.140_036_003_190,
            ],
        ),
        // An optimal call that pays today ends the claim today. Under a call
        // rate some of it stays outstanding.
        (
            0.04,
            1.04,
            (0, optimal(1.0)),
            None,
            [1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        ),
        (
            0.04,
            1.04,
            (0, call_rate(1.0)),
            None,
            [
                1.006_651_877_448,
                0.998_171_694_080,
                0.0,
                0.001_826_002_275,
                0.000_002_303_645,
                0.072_333_182_890,
                0.072_585_118_708,
            ],
        ),
    ] {
        let claim = Claim {
            terminal_cash,
            coupon,
            call: Some(call),
            put,
        };
        let (price, outcomes) = tree
            .price_with_outcomes(LatticeSpread::continuous(0.0), &claim, &[])
            .expect("outcomes");
        let actual = [
            price,
            outcomes.call,
            outcomes.put,
            outcomes.default,
            outcomes.maturity,
            outcomes.call_time().expect("callable"),
            outcomes.life,
        ];
        for (actual, expected) in actual.iter().zip(expected) {
            assert!(close(*actual, expected), "{outcomes:?} vs {expected}");
        }
        let total = outcomes.call + outcomes.put + outcomes.default + outcomes.maturity;
        assert!((total - 1.0).abs() < 1e-12, "{total}");
        let priced = tree
            .price_with_node_coupons(LatticeSpread::continuous(0.0), &claim, &[])
            .expect("price");
        assert_eq!(price.to_bits(), priced.to_bits());
    }
}
