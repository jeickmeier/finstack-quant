//! MC-harness check of a Gaussian short-rate call on a fitted flat curve.

#![allow(clippy::expect_used)]
#![allow(clippy::unwrap_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::payoff::vanilla::European;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, StateKey};
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::rates::hw1f::FittedHullWhite;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_models::rates::hw1f::Hw1fMcPricer;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;

/// Feed the Hull-White terminal observation to the production vanilla
/// payoff. The one-event grid contains only the start and expiry.
#[derive(Debug, Clone)]
struct ShortRateCall(European);
impl Payoff for ShortRateCall {
    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        let rate = state.get(StateKey::ShortRate).expect("terminal short rate");
        let mut terminal = PathState::new(state.step, state.time);
        terminal.set(StateKey::Spot, rate);
        self.0.on_event(&mut terminal)
    }
    fn value(&self, ccy: Currency) -> finstack_quant_core::Result<Money> {
        self.0.value(ccy)
    }
    fn reset(&mut self) {
        self.0.reset();
    }
}

#[test]
fn short_rate_european_call_matches_analytical() {
    let kappa: f64 = 0.05;
    let sigma: f64 = 0.01;
    let r0: f64 = 0.03;
    let t: f64 = 2.0;
    let strike: f64 = 0.035;
    let notional: f64 = 1_000_000.0;

    // Offline Bachelier expectation on the fitted Hull-White marginal
    // at two years. The simple payoff interface returns undiscounted USD.
    let expected = 3_302.184_125_522_086;

    let as_of = finstack_quant_valuations_test_support::date::date(2025, 1, 1);
    let curve = flat_discount_with_tenor("FLAT", as_of, r0, 10.0);
    let pricer = Hw1fMcPricer {
        model: FittedHullWhite::new(
            HullWhiteParams::constant(kappa, sigma).unwrap(),
            std::sync::Arc::new(curve),
            as_of,
        )
        .unwrap(),
        terminal_time: t,
        sampling_times: Vec::new(),
        event_times: vec![t],
        config: Hw1fMcConfig {
            num_paths: 100_000,
            seed: 1,
            ..Default::default()
        }
        .sampling(),
        currency: Currency::USD,
    };
    let est = pricer
        .price(
            || {
                ShortRateCall(
                    European::new(OptionType::Call, strike, notional, 1).expect("valid payoff"),
                )
            },
            None,
        )
        .expect("MC pricing should succeed")
        .estimate;

    let tol = 5.0 * est.stderr.expect("standard error");
    assert!(
        (est.mean.amount() - expected).abs() < tol,
        "MC = {:.4}, analytical = {:.4}, stderr = {:.4}, tol = {:.4}, diff = {:.4}",
        est.mean.amount(),
        expected,
        est.stderr.expect("standard error"),
        tol,
        (est.mean.amount() - expected).abs()
    );

    println!(
        "MC = {:.6}, analytical = {:.6}, stderr = {:.6}, tol = {:.6}, diff = {:.6}",
        est.mean.amount(),
        expected,
        est.stderr.expect("standard error"),
        tol,
        (est.mean.amount() - expected).abs()
    );
}
