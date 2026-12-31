//! Leisen–Reimer equity lattice against QuantLib's `BinomialVanillaEngine`.

use finstack_quant_models::trees::binomial_tree::{BinomialTree, LatticeExercise};
use finstack_quant_models::types::{OptionMarketParams, OptionType};

#[test]
fn leisen_reimer_matches_quantlib_for_all_exercise_styles() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../data/models/production_lr_quantlib.json"
    ))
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
        let tree = BinomialTree::new(steps, 10_000_000).expect("admitted literal count");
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
