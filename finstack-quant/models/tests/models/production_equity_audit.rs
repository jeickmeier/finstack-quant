//! Independent equity-lattice regression evidence for production remediation.

use finstack_quant_models::trees::binomial_tree::{BinomialTree, LatticeExercise};
use finstack_quant_models::types::{OptionMarketParams, OptionType};

#[test]
fn b6_lr_matches_quantlib_for_all_exercise_styles() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/production_lr_quantlib.json"))
            .expect("independent QuantLib fixture");
    assert_eq!(fixture["cases"].as_array().unwrap().len(), 36);
    for case in fixture["cases"].as_array().expect("cases") {
        let params = OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: case["volatility"].as_f64().expect("sigma"),
            time_to_expiry: 1.0,
            dividend_yield: 0.02,
            option_type: match case["side"].as_str().expect("side") {
                "call" => OptionType::Call,
                "put" => OptionType::Put,
                side => panic!("unknown fixture side {side}"),
            },
        };
        let steps = case["steps"].as_u64().expect("steps") as usize;
        let tree = BinomialTree::new(steps);
        let price = match case["style"].as_str().expect("style") {
            "european" => tree.price_at_nodes(&params, LatticeExercise::Bermudan(&[]), &[]),
            "american" => tree.price_american(&params, &[]),
            "bermudan" => {
                // The QuantLib exercise dates are 91, 182, 273 and 365 days
                // after valuation. These grids contain every date exactly.
                let nodes: &[usize] = match steps {
                    365 => &[91, 182, 273, 365],
                    1095 => &[273, 546, 819, 1095],
                    1825 => &[455, 910, 1365, 1825],
                    _ => panic!("missing exercise nodes for {steps}"),
                };
                tree.price_at_nodes(&params, LatticeExercise::Bermudan(nodes), &[])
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
    let knot = 0.024657534246575342;
    let process = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.0, 0.0, 0.0)
        .and_then(|params| GbmWithDividends::new(params, vec![(knot, Dividend::Cash(2.0))]))
        .expect("process");
    let scheme = ExactGbmWithDividends::new();
    let mut spot = [100.0];
    let grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(vec![
        0.0,
        0.005479452054794521,
        knot,
        0.0410958904109589,
    ])
    .unwrap();
    for i in 0..grid.num_steps() {
        scheme
            .step(
                &process,
                grid.time(i),
                grid.dt(i),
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
