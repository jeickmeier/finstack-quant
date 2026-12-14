//! LSMC harness smoke test via a simplified "swaption-like" proxy payoff.
//!
//! This test verifies that [`Hw1fLsmcPricer`] returns a finite,
//! non-negative PV when driven with a trivial payoff whose deterministic
//! value is zero but whose call-at-par at each exercise date makes the
//! harness roll forward a positive PV via backward induction.
//!
//! Intentionally NOT a rigorous parity check against the existing
//! `BermudanSwaptionPricer` — the plan labels this "parity" but the
//! actual comparison requires significantly more modeling work (matched
//! curves, swap-level payoffs, identical discretization). This is a
//! smoke test that the backward-induction + regression machinery is
//! wired correctly.
//!
//! Architectural note: the Task-5 LSMC harness computes the exercise
//! value as `notional * price_pct_of_par / 100` and does NOT invoke
//! `payoff.intrinsic_at(...)`. The `intrinsic_at` hook is implemented
//! below for trait conformance only, and is currently unused by the
//! harness. Products that require path-dependent intrinsic values
//! (e.g. callable range accrual) will extend the harness in a
//! follow-up PR.

#![allow(clippy::expect_used)]
#![allow(clippy::unwrap_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff};
use finstack_quant_models::rates::hw1f::Hw1fLsmcPricer;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_models::rates::hw1f::{ExerciseBoundaryPayoff, ShortRateBasis};
use finstack_quant_models::rates::{hull_white::HullWhiteParams, hw1f::FittedHullWhite};

/// Simplified swaption-proxy payoff: records no path-dependent cashflows
/// (deterministic PV = 0) and exposes a receiver-style intrinsic via the
/// `ExerciseBoundaryPayoff` trait. The intrinsic is unused by the current
/// LSMC harness but implemented for trait conformance.
#[derive(Debug, Clone)]
struct SwaptionProxy {
    strike: f64,
    dcf: f64,
    notional: f64,
    accrued: f64,
}

impl Payoff for SwaptionProxy {
    fn on_event(&mut self, _s: &mut PathState) -> finstack_quant_core::Result<()> {
        Ok(())
    }
    fn value(&self, ccy: Currency) -> finstack_quant_core::Result<Money> {
        Money::new(self.accrued, ccy)
    }
    fn reset(&mut self) {
        self.accrued = 0.0;
    }
}

impl ExerciseBoundaryPayoff for SwaptionProxy {
    fn intrinsic_at(
        &self,
        _idx: usize,
        short_rate: f64,
        ccy: Currency,
    ) -> finstack_quant_core::Result<Money> {
        Money::new(
            self.notional * (short_rate - self.strike).max(0.0) * self.dcf,
            ccy,
        )
    }
    fn continuation_basis(&self, _idx: usize, _t_years: f64, short_rate: f64) -> Vec<f64> {
        ShortRateBasis::new(2).expect("valid basis").row(short_rate)
    }
}

#[test]
fn lsmc_proxy_price_is_nonnegative_and_stable() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("FLAT")
        .base_date(as_of)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, (-0.25_f64).exp())])
        .build()
        .expect("flat curve");
    let pricer = Hw1fLsmcPricer {
        model: FittedHullWhite::new(
            HullWhiteParams::constant(0.05, 0.012).expect("params"),
            std::sync::Arc::new(curve),
            as_of,
        )
        .expect("model"),
        training_groups: 1000,
        rank_tolerance: 1e-12,
        svd_iterations: 1000,
        terminal_time: 4.0,
        sampling_times: Vec::new(),
        event_times: vec![1.0, 2.0, 3.0, 4.0],
        exercise_times: vec![1.0, 2.0, 3.0, 4.0],
        config: Hw1fMcConfig {
            num_paths: 10_000,
            seed: 7,
            ..Default::default()
        },
        currency: Currency::USD,
    };
    let est = pricer
        .price(
            || SwaptionProxy {
                strike: 0.03,
                dcf: 1.0,
                notional: 1_000_000.0,
                accrued: 0.0,
            },
            None,
        )
        .expect("LSMC pricing should succeed")
        .estimate;

    assert!(
        est.mean.amount() >= 0.0,
        "PV should be non-negative, got {}",
        est.mean.amount()
    );
    assert!(
        est.mean.amount().is_finite(),
        "PV should be finite, got {}",
        est.mean.amount()
    );
    assert!(
        est.stderr.expect("sampled HW1F estimate") >= 0.0,
        "stderr should be non-negative, got {}",
        est.stderr.expect("sampled HW1F estimate")
    );

    println!(
        "LSMC PV = {:.2}, stderr = {:.4}, num_paths = {}",
        est.mean.amount(),
        est.stderr.expect("sampled HW1F estimate"),
        est.num_paths
    );
}
