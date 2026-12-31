//! Equity-lattice step counts and discrete dividends.

use finstack_quant_models::trees::binomial_tree::BinomialTree;

#[test]
fn b6_raw_lr_preserves_the_literal_requested_step_count() {
    assert_eq!(
        BinomialTree::new(200, 10_000_000)
            .expect("valid lattice count")
            .steps(),
        200
    );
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
    for i in 0..grid.get_num_steps() {
        scheme
            .step(
                &process,
                grid.get_time(i).unwrap(),
                grid.get_dt(i).unwrap(),
                &mut spot,
                &[0.0],
                &mut [],
            )
            .expect("valid simulation step");
    }
    assert!(
        (spot[0] - 98.0).abs() < 1e-12,
        "dividend was omitted or repeated: {spot:?}"
    );
}
