//! MC-harness check of a Gaussian short-rate call on a fitted flat curve.

#![allow(clippy::expect_used)]
#![allow(clippy::unwrap_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::special_functions::norm_cdf;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff, StateKey};
use finstack_quant_models::rates::hull_white::HullWhiteParams;
use finstack_quant_models::rates::hw1f::FittedHullWhite;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_models::rates::hw1f::Hw1fMcPricer;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;

/// Standard-normal PDF φ(x) = exp(−x²/2) / √(2π).
fn normal_pdf(x: f64) -> f64 {
    (-0.5 * x * x).exp() / (2.0 * std::f64::consts::PI).sqrt()
}

#[derive(Debug, Clone, Default)]
struct ShortRateCallPayoff {
    strike: f64,
    notional: f64,
    rate_at_expiry: Option<f64>,
}

impl Payoff for ShortRateCallPayoff {
    fn on_event(&mut self, s: &mut PathState) -> finstack_quant_core::Result<()> {
        self.rate_at_expiry = s.get_key(StateKey::ShortRate);
        Ok(())
    }
    fn value(&self, ccy: Currency) -> finstack_quant_core::Result<Money> {
        let r = self.rate_at_expiry.unwrap_or(0.0);
        Money::new(self.notional * (r - self.strike).max(0.0), ccy)
    }
    fn reset(&mut self) {
        self.rate_at_expiry = None;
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

    // The flat-curve shift adds Cov(x_T, integral x) to its instantaneous forward.
    let mu = r0 + 0.5 * (sigma * (-(-kappa * t).exp_m1()) / kappa).powi(2);
    let var_r = sigma * sigma * (1.0 - (-2.0 * kappa * t).exp()) / (2.0 * kappa);
    let sig_r = var_r.sqrt();
    let d = (mu - strike) / sig_r;
    let expected = notional
        * ((mu - strike) * norm_cdf(d).expect("valid normal variate") + sig_r * normal_pdf(d));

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
        },
        currency: Currency::USD,
    };
    let est = pricer
        .price(
            || ShortRateCallPayoff {
                strike,
                notional,
                rate_at_expiry: None,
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
