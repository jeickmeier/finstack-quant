//! Cross-factor stencils over a built-in option.
use super::fd_greeks::call_context;
use finstack_quant_valuations::metrics::MetricCalculator;
use finstack_quant_valuations::metrics::sensitivities::cross_factor::{
    CrossFactorCalculator, make_spot_bumper, make_vol_bumper,
};

#[test]
fn zero_and_near_zero_cross_derivatives_follow_the_boundary_stencil() {
    // Offline Black-Scholes values (Python math.erfc), one ATM USD 100 call,
    // one year, no carry. Spot changes by 1%, volatility by full unshrunk one
    // point. When min_vol < 0.01 (0.0 and 0.005), use the forward 0, +1, +2
    // point stencil without shrinking the step.
    let mixed = CrossFactorCalculator::new(make_spot_bumper, make_vol_bumper);
    for (vol, expected) in [
        (0.0, 0.0006593709958107041),
        (0.005, 0.002287560716421111),
        (0.02, 0.00222535672989288),
    ] {
        let mut context = call_context(vol);
        let result = mixed.calculate(&mut context).expect("spot-vol cross");
        assert!(
            (result - expected).abs() < 1e-12,
            "vol={vol} got {result}, expected {expected}"
        );
    }
}
