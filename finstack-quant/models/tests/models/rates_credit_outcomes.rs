//! How and when a claim ends. Expected values come from a standard-library
//! Python program that fits its own tree and pushes probability forward from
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
    redemption: f64,
    coupon: f64,
    call: Option<(usize, CallCap)>,
    put: Option<(&'static [usize], f64)>,
}

impl TreeValuator for Claim {
    fn value_at_maturity(&self, _state: &NodeState) -> Result<f64> {
        Ok(self.redemption + self.coupon)
    }

    fn value_at_node(&self, state: &NodeState, continuation: f64, dt: f64) -> Result<f64> {
        Ok(self.claim_at_node(state, continuation, dt)?.value())
    }

    fn claim_at_node(&self, state: &NodeState, continuation: f64, dt: f64) -> Result<NodeClaim> {
        let hazard = state.hazard_rate.expect("departing hazard");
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
            ..NodeClaim::settled((-hazard * dt).exp() * continuation)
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
        survival_probabilities: vec![1.0, 0.9, 0.8],
        recovery_rate: 0.0,
    })
    .expect("calibrate");
    let claim = Claim {
        redemption: 1.18,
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
    let survival_probabilities: Vec<f64> = vec![
        1.0,
        0.904_837_418_035_959_6,
        0.818_730_753_077_981_8,
        0.740_818_220_681_717_9,
        0.670_320_046_035_639_3,
        0.606_530_659_712_633_4,
        0.548_811_636_094_026_4,
        0.496_585_303_791_409_5,
    ];
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 7,
        ..Default::default()
    });
    tree.calibrate(&RatesCreditCalibrationTargets {
        times: vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0],
        discount_factors: vec![1.0; 8],
        survival_probabilities,
        recovery_rate: 0.0,
    })
    .expect("calibrate");
    let claim = Claim {
        redemption: 1.0,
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
        correlation: 0.5,
        rate_mean_reversion: 0.05,
        hazard_mean_reversion: 0.03,
    });
    // Sloped five-year discount and survival curves on 20 steps, recovery 40%.
    type Inputs = (Vec<f64>, Vec<f64>, Vec<f64>, f64);
    let mut markets: std::collections::HashMap<String, Inputs> = serde_json::from_str(
        include_str!("../../src/trees/two_factor_rates_credit/calibration_inputs.json"),
    )
    .expect("reference markets");
    let (times, discount_factors, survival_probabilities, recovery_rate) =
        markets.remove("sloped_5y_20").expect("specified market");
    tree.calibrate(&RatesCreditCalibrationTargets {
        times,
        discount_factors,
        survival_probabilities,
        recovery_rate,
    })
    .expect("calibrate");
    let puts: Option<(&'static [usize], f64)> = Some((&[8, 12], 0.98));
    // Coupon, call, put, then price, call, put, default, maturity, call time, life.
    for (coupon, call, put, expected) in [
        (
            0.0225,
            (4, optimal(1.0)),
            None,
            [
                0.999_564_143_952,
                0.724_270_917_027,
                0.0,
                0.080_654_696_091,
                0.195_074_386_881,
                1.825_794_163_674,
                2.465_268_678_773,
            ],
        ),
        (
            0.0225,
            (4, call_rate(1.0)),
            None,
            [
                1.005_104_284_748,
                0.728_322_544_642,
                0.0,
                0.081_809_520_819,
                0.189_867_934_539,
                1.995_138_742_900,
                2.569_636_926_881,
            ],
        ),
        (
            0.0175,
            (4, optimal(1.01)),
            puts,
            [
                0.982_886_774_587,
                0.327_984_075_038,
                0.589_067_613_734,
                0.053_431_308_030,
                0.029_517_003_198,
                1.854_874_641_958,
                2.047_017_022_618,
            ],
        ),
        (
            0.0175,
            (4, call_rate(1.01)),
            puts,
            [
                0.986_808_933_809,
                0.391_999_603_241,
                0.512_198_013_713,
                0.054_894_213_892,
                0.040_908_169_155,
                1.989_080_498_251,
                2.132_777_183_980,
            ],
        ),
        // An optimal call that pays today ends the claim today. Under a call
        // rate some of it stays outstanding.
        (
            0.04,
            (0, optimal(1.0)),
            None,
            [1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        ),
        (
            0.04,
            (0, call_rate(1.0)),
            None,
            [
                1.006_651_876_735,
                0.998_171_260_780,
                0.0,
                0.001_826_289_992,
                0.000_002_449_228,
                0.072_337_525_151,
                0.072_590_532_828,
            ],
        ),
    ] {
        let claim = Claim {
            redemption: 1.0,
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
