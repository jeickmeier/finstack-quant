//! Independent equity-lattice regression evidence for production remediation.

use finstack_quant_models::trees::binomial_tree::{BinomialTree, LatticeExercise};
use finstack_quant_models::types::{OptionMarketParams, OptionType};

#[test]
fn b6_lr_matches_quantlib_for_all_exercise_styles() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/production_lr_quantlib.json"))
            .expect("independent QuantLib fixture");
    let exercise_times: Vec<f64> = fixture["exercise_days"]
        .as_array()
        .expect("dates")
        .iter()
        .map(|day| day.as_f64().expect("day") / 365.0)
        .collect();
    for case in fixture["cases"].as_array().expect("cases") {
        let params = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: case["volatility"].as_f64().expect("sigma"),
            time_to_expiry: 1.0,
            dividend_yield: 0.02,
            option_type: if case["side"] == "call" {
                OptionType::Call
            } else {
                OptionType::Put
            },
        };
        let steps = case["steps"].as_u64().expect("steps") as usize;
        let tree = BinomialTree::new(steps);
        let bermudan_nodes: Vec<usize> = exercise_times
            .iter()
            .map(|time| (time * steps as f64).round() as usize)
            .collect();
        let price = match case["style"].as_str().expect("style") {
            "european" => tree.price_at_nodes(&params, LatticeExercise::Bermudan(&[]), &[]),
            "american" => tree.price_american(&params, &[]),
            "bermudan" => {
                tree.price_at_nodes(&params, LatticeExercise::Bermudan(&bermudan_nodes), &[])
            }
            style => panic!("unknown fixture style {style}"),
        }
        .expect("LR price");
        let expected = case["pv"].as_f64().expect("reference PV");
        assert!(
            (price - expected).abs() < 1e-9,
            "case={case}; actual={price}, independent={expected}"
        );
    }
}

#[test]
fn b6_raw_lr_preserves_the_literal_requested_step_count() {
    assert_eq!(BinomialTree::new(200).steps, 200);
}

#[test]
fn m12_grid_knot_dividend_is_applied_exactly_once() {
    use finstack_quant_models::monte_carlo::discretization::exact_gbm_dividends::ExactGbmWithDividends;
    use finstack_quant_models::monte_carlo::process::gbm_dividends::{Dividend, GbmWithDividends};
    use finstack_quant_models::monte_carlo::traits::Discretization;
    let knot = 9.0 / 365.0;
    let process = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.0, 0.0, 0.0)
        .and_then(|params| GbmWithDividends::new(params, vec![(knot, Dividend::Cash(2.0))]))
        .expect("process");
    let scheme = ExactGbmWithDividends::new();
    let mut spot = [100.0];
    let grid = [0.0, 2.0 / 365.0, knot, 15.0 / 365.0];
    for interval in grid.windows(2) {
        scheme
            .step(
                &process,
                interval[0],
                interval[1] - interval[0],
                &mut spot,
                &[0.0, 0.0],
                &mut [],
            )
            .expect("valid simulation step");
    }
    assert!(
        (spot[0] - 98.0).abs() < 1e-12,
        "dividend was omitted or repeated: {spot:?}"
    );
}
