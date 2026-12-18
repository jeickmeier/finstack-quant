//! Greeks calculation tests for convertible bonds.
//!
//! Tests sensitivities and risk measures:
//! - Delta (equity sensitivity)
//! - Gamma (convexity)
//! - Vega (volatility sensitivity)
//! - Rho (interest rate sensitivity)
//! - Theta (time decay)
//! - Greeks behavior across moneyness

use super::fixtures::*;
use finstack_quant_valuations_core::instruments::GreekBumps;
use finstack_quant_valuations_fixed_income::convertible::calculate_convertible_greeks;

// Independently tabulated with NumPy CRR on 200 steps, ACT/365F coupons,
// linear USD-OIS discount factors and a smoothed exercise boundary. The
// quoted Greeks use 1% spot bumps, one vol point, one bp and one calendar
// day. Absolute tolerances allow for cancellation in the differences.
#[test]
fn test_standard_convertible_price_and_greeks() {
    let greeks = calculate_convertible_greeks(
        &create_standard_convertible(),
        &create_market_context(),
        GreekBumps::default(),
        dates::base_date(),
    )
    .expect("standard convertible");

    for (name, value, expected) in [
        ("price", greeks.price, 1_664.721_514_319_727),
        ("delta", greeks.delta, 7.859_537_022_734),
        ("gamma", greeks.gamma, 0.030_256_662_871),
        ("vega", greeks.vega, 7.186_819_764_032),
        ("rho", greeks.rho, -0.189_709_671_886),
        ("theta", greeks.theta, 0.041_437_824_344),
    ] {
        assert!((value - expected).abs() < 1e-8, "{name}: {value}");
    }
}

#[test]
fn test_delta_gamma_and_vega_across_moneyness_at_standard_resolution() {
    let bond = create_standard_convertible();
    for (spot, delta, gamma, vega) in [
        (
            50.0,
            1.687_099_560_751,
            0.093_642_204_682,
            2.713_632_264_550,
        ),
        (
            100.0,
            5.771_241_520_162,
            0.044_984_961_923,
            7.680_165_931_423,
        ),
        (
            250.0,
            9.278_786_894_406,
            0.009_453_979_907,
            3.702_257_100_643,
        ),
    ] {
        let market = create_market_context_with_params(
            spot,
            market_params::VOL_STANDARD,
            market_params::DIV_YIELD,
        );
        let g =
            calculate_convertible_greeks(&bond, &market, GreekBumps::default(), dates::base_date())
                .expect("convertible Greeks");
        assert!(
            (g.delta - delta).abs() < 1e-8,
            "spot={spot}, delta={}",
            g.delta
        );
        assert!(
            (g.gamma - gamma).abs() < 1e-8,
            "spot={spot}, gamma={}",
            g.gamma
        );
        assert!((g.vega - vega).abs() < 1e-8, "spot={spot}, vega={}", g.vega);
    }
}

/// At-the-money gamma from a 1% spot bump converges from below as the lattice
/// refines, so the comparison with the low-spot gamma is made at 400 steps
/// rather than at the unconverged default grid pinned above.
#[test]
fn test_gamma_near_atm_at_converged_step_count() {
    let bond = with_tree_steps(&create_standard_convertible(), 400);
    let gamma_at = |spot| {
        let market = create_market_context_with_params(
            spot,
            market_params::VOL_STANDARD,
            market_params::DIV_YIELD,
        );
        calculate_convertible_greeks(&bond, &market, GreekBumps::default(), dates::base_date())
            .expect("convertible Greeks")
            .gamma
    };
    let gamma_otm = gamma_at(market_params::SPOT_LOW);
    let gamma_atm = gamma_at(bond_params::CONVERSION_PRICE);
    let gamma_itm = gamma_at(market_params::SPOT_HIGH);

    assert!(gamma_atm > 0.0, "ATM gamma should be positive: {gamma_atm}");
    assert!(
        gamma_atm.abs() >= gamma_otm.abs() * 0.5,
        "ATM |gamma| {gamma_atm} should be at least half the OTM |gamma| {gamma_otm}"
    );
    assert!(
        gamma_atm > gamma_itm,
        "gamma should fall away deep in the money: ATM {gamma_atm} vs ITM {gamma_itm}"
    );
}

#[test]
fn test_greeks_with_different_bump_sizes() {
    let bond = create_standard_convertible();
    let market = create_market_context();
    for (bump, delta, gamma) in [
        (0.001, 7.860_340_266_958, 0.029_343_744_437),
        (0.01, 7.859_537_022_734, 0.030_256_662_871),
        (0.05, 7.864_204_937_198, 0.026_653_424_412),
    ] {
        let g = calculate_convertible_greeks(
            &bond,
            &market,
            GreekBumps {
                spot_bump_decimal: bump,
                ..GreekBumps::default()
            },
            dates::base_date(),
        )
        .expect("convertible Greeks");
        assert!(
            (g.delta - delta).abs() < 1e-8,
            "bump={bump}, delta={}",
            g.delta
        );
        assert!(
            (g.gamma - gamma).abs() < 1e-8,
            "bump={bump}, gamma={}",
            g.gamma
        );
        assert!(
            (g.vega - 7.186_819_764_032).abs() < 1e-8,
            "bump={bump}, vega={}",
            g.vega
        );
    }
}

#[test]
fn test_zero_coupon_greeks() {
    let g = calculate_convertible_greeks(
        &create_zero_coupon_convertible(),
        &create_market_context(),
        GreekBumps::default(),
        dates::base_date(),
    )
    .expect("zero-coupon convertible");
    assert!(
        (g.delta - 9.415_337_045_974).abs() < 1e-8,
        "delta={}",
        g.delta
    );
    assert!(
        (g.gamma - 0.047_403_494_638).abs() < 1e-8,
        "gamma={}",
        g.gamma
    );
    assert!((g.vega - 2.827_006_185_732).abs() < 1e-8, "vega={}", g.vega);
}
