//! Integration tests for implied volatility solver.

use super::common::*;
use finstack_quant_core::{currency::Currency, money::Money};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption;
use time::macros::date;

#[test]
fn test_implied_vol_round_trip() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);

    for vol in [0.15, 0.25, 0.35, 0.45] {
        let option = CdsOptionBuilder::new().implied_vol(vol).build(as_of);

        // Price with known vol
        let pv = option.value(&market, as_of).unwrap();

        // Solve for implied vol
        let mut option_for_solve = option;
        option_for_solve
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = None;

        let solved_vol = option_for_solve
            .implied_vol(&market, as_of, pv, usd_cent(), None)
            .unwrap();

        relative_eq(
            solved_vol,
            vol,
            1e-6,
            &format!("IV round-trip for vol={}", vol),
        );
    }
}

#[test]
fn test_implied_vol_requires_matching_currency_and_positive_tolerance() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let option = CdsOptionBuilder::new().build(as_of);
    let target = Money::new(100_000.0, Currency::USD).unwrap();
    let foreign = Money::new(0.01, Currency::EUR).unwrap();
    let zero = Money::new(0.0, Currency::USD).unwrap();
    assert!(
        option
            .implied_vol(&market, as_of, foreign, usd_cent(), None)
            .is_err()
    );
    assert!(
        option
            .implied_vol(&market, as_of, target, foreign, None)
            .is_err()
    );
    assert!(
        option
            .implied_vol(&market, as_of, target, zero, None)
            .is_err()
    );
}

#[test]
fn test_implied_vol_without_surface_or_override() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let mut option = CdsOptionBuilder::new().implied_vol(0.28).build(as_of);
    let price = option.value(&market, as_of).unwrap();
    option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    option.vol_surface_id = "MISSING".into();
    let iv = option
        .implied_vol(&market, as_of, price, usd_cent(), None)
        .unwrap();
    relative_eq(iv, 0.28, 1e-6, "standalone implied volatility");
}

#[test]
fn test_implied_vol_call_vs_put() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let vol = 0.30;

    let call = CdsOptionBuilder::new().call().implied_vol(vol).build(as_of);
    let put = CdsOptionBuilder::new().put().implied_vol(vol).build(as_of);

    let call_pv = call.value(&market, as_of).unwrap();
    let put_pv = put.value(&market, as_of).unwrap();

    // Solve for IV
    let mut call_solve = call;
    call_solve
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    let call_iv = call_solve
        .implied_vol(&market, as_of, call_pv, usd_cent(), None)
        .unwrap();

    let mut put_solve = put;
    put_solve
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    let put_iv = put_solve
        .implied_vol(&market, as_of, put_pv, usd_cent(), None)
        .unwrap();

    relative_eq(call_iv, vol, 1e-6, "Call IV");
    relative_eq(put_iv, vol, 1e-6, "Put IV");
}

#[test]
fn test_implied_vol_moneyness_independence() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let vol = 0.25;

    for strike in [100.0, 150.0, 200.0, 220.0, 250.0] {
        let option = CdsOptionBuilder::new()
            .strike(strike)
            .implied_vol(vol)
            .build(as_of);

        let pv = option.value(&market, as_of).unwrap();

        let mut option_solve = option;
        option_solve
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = None;
        let solved_iv = option_solve
            .implied_vol(&market, as_of, pv, usd_cent(), None)
            .unwrap();

        // For far OTM/ITM strikes, tolerance is slightly relaxed to account for
        // small numerical differences introduced by the ISDA Standard Model.
        let tolerance = if !(150.0..=220.0).contains(&strike) {
            1.5e-5
        } else {
            3e-6
        };
        relative_eq(
            solved_iv,
            vol,
            tolerance,
            &format!("IV for strike {}", strike),
        );
    }
}

#[test]
fn test_implied_vol_with_initial_guess() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let true_vol = 0.40;

    let option = CdsOptionBuilder::new().implied_vol(true_vol).build(as_of);
    let pv = option.value(&market, as_of).unwrap();

    let mut option_solve = option;
    option_solve
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;

    // Try with different initial guesses
    for guess in [0.02, 0.10, 0.25, 0.50, 0.75, 4.0] {
        let iv = option_solve
            .implied_vol(&market, as_of, pv, usd_cent(), Some(guess))
            .unwrap();

        relative_eq(iv, true_vol, 1e-6, &format!("IV with guess {}", guess));
    }
}

#[test]
fn test_implied_vol_distressed_credit() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let true_vol = 1.50;
    let option = CdsOptionBuilder::new().implied_vol(true_vol).build(as_of);
    let pv = option.value(&market, as_of).unwrap();
    let mut option_solve = option;
    option_solve
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;

    let iv = option_solve
        .implied_vol(&market, as_of, pv, usd_cent(), Some(0.30))
        .unwrap();

    relative_eq(iv, true_vol, 1e-6, "distressed-credit IV");
}

#[test]
fn test_max_implied_vol_hard_error() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);

    let mut over_max = CdsOption::example().unwrap();
    over_max
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(5.5);
    let err = over_max.validate_invariants().unwrap_err();
    assert!(err.to_string().contains("exceeds maximum"));

    let mut invalid_option = CdsOptionBuilder::new().build(as_of);
    invalid_option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(5.5);
    let pricing_err = invalid_option.value(&market, as_of).unwrap_err();
    assert!(pricing_err.to_string().contains("exceeds maximum"));
}

#[test]
fn test_implied_vol_convergence_atm() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let vol = 0.30;

    // ATM option (strike near forward ~200bp)
    let option = CdsOptionBuilder::new()
        .strike(200.0)
        .implied_vol(vol)
        .build(as_of);

    let pv = option.value(&market, as_of).unwrap();

    let mut option_solve = option;
    option_solve
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    let iv = option_solve
        .implied_vol(&market, as_of, pv, usd_cent(), None)
        .unwrap();

    relative_eq(iv, vol, 1e-6, "ATM IV convergence");
}

#[test]
fn test_implied_vol_convergence_itm() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let vol = 0.30;

    // ITM call (low strike)
    let option = CdsOptionBuilder::new()
        .call()
        .strike(100.0)
        .implied_vol(vol)
        .build(as_of);

    let pv = option.value(&market, as_of).unwrap();

    let mut option_solve = option;
    option_solve
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    let iv = option_solve
        .implied_vol(&market, as_of, pv, usd_cent(), None)
        .unwrap();

    relative_eq(iv, vol, 1e-6, "ITM IV convergence");
}

#[test]
fn test_implied_vol_convergence_otm() {
    let as_of = date!(2025 - 01 - 01);
    let market = standard_market(as_of);
    let vol = 0.30;

    // OTM call (high strike)
    let option = CdsOptionBuilder::new()
        .call()
        .strike(400.0)
        .implied_vol(vol)
        .build(as_of);

    let pv = option.value(&market, as_of).unwrap();

    let mut option_solve = option;
    option_solve
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = None;
    let iv = option_solve
        .implied_vol(&market, as_of, pv, usd_cent(), None)
        .unwrap();

    relative_eq(
        iv,
        vol,
        2.5e-4,
        "OTM IV convergence (relaxed tolerance for deep OTM)",
    );
}
