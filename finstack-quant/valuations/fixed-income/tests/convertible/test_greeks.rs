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

// Independently tabulated with daily NumPy CRR for ACT/365F coupons,
// linear USD-OIS discount factors and a smoothed exercise boundary. The
// quoted Greeks use 1% spot bumps, one vol point, one bp and one calendar
// day. Absolute tolerances allow for cancellation in the differences.
#[test]
fn test_standard_convertible_price_and_greeks() {
    let mut bond = create_standard_convertible();
    // Without explicit `theta_period`, direct Greeks do not run an implicit 1-day roll (Rec 03 §7).
    let no_theta = calculate_convertible_greeks(
        &bond,
        &create_market_context(),
        GreekBumps::default(),
        dates::base_date(),
    )
    .expect("standard convertible without theta_period");
    assert_eq!(no_theta.theta, 0.0);

    bond.metric_pricing_overrides.theta_period = Some(finstack_quant_core::dates::Tenor::daily());
    let greeks = calculate_convertible_greeks(
        &bond,
        &create_market_context(),
        GreekBumps::default(),
        dates::base_date(),
    )
    .expect("standard convertible");

    for (name, value, expected) in [
        ("price", greeks.price, 1_664.728_740_678_750_2),
        ("delta", greeks.delta, 7.869_150_327_222),
        ("gamma", greeks.gamma, 0.026_850_906_509),
        ("vega", greeks.vega, 7.172_828_380_483),
        ("rho", greeks.rho, -0.189_693_595_839),
        ("theta", greeks.theta, 0.048_687_040_318),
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
            1.688_542_299_213,
            0.088_089_615_150,
            2.714_868_985_910,
        ),
        (
            100.0,
            5.778_776_851_152,
            0.060_406_466_841,
            7.678_342_361_802,
        ),
        (
            250.0,
            9.277_283_679_171,
            0.007_941_357_716,
            3.706_552_387_034,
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

/// Qualify the relative gamma magnitudes on the daily dated grid, not
/// convergence of finite-difference gamma in the step count.
#[test]
fn test_gamma_near_atm_on_the_dated_grid() {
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
        (0.001, 7.869_816_339_177, 0.027_346_660_702),
        (0.01, 7.869_150_327_222, 0.026_850_906_509),
        (0.05, 7.864_920_865_612, 0.026_502_591_301),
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
            (g.vega - 7.172_828_380_483).abs() < 1e-8,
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
        (g.delta - 9.415_306_333_002).abs() < 1e-8,
        "delta={}",
        g.delta
    );
    assert!(
        (g.gamma - 0.047_460_224_138).abs() < 1e-8,
        "gamma={}",
        g.gamma
    );
    assert!((g.vega - 2.827_011_847_978).abs() < 1e-8, "vega={}", g.vega);
}
