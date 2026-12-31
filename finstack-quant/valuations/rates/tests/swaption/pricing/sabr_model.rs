//! SABR model pricing tests

use crate::swaption::common::*;
use finstack_quant_models::volatility::sabr::SabrParameters;
use finstack_quant_valuations_core::instruments::Instrument;

#[test]
fn test_sabr_pricing_runs() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.05;

    let sabr_params =
        SabrParameters::new(0.20, 0.5, 0.4, -0.3, None).expect("valid SABR parameters");

    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    swaption.sabr_params = Some(sabr_params);

    let market = create_flat_market(as_of, 0.05, 0.30); // Vol surface still needed for fallback
    let pv = swaption.value(&market, as_of).unwrap();

    assert!(
        pv.amount() > 0.0,
        "SABR pricing should produce positive value"
    );
    assert!(pv.amount().is_finite(), "SABR pricing should be finite");
}

#[test]
fn test_sabr_smile_effect() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    // SABR with negative rho creates volatility smile
    let sabr_params =
        SabrParameters::new(0.25, 0.5, 0.5, -0.4, None).expect("valid SABR parameters");

    let market = create_flat_market(as_of, 0.05, 0.25);

    // OTM put (low strike)
    let mut otm_put = create_standard_receiver_swaption(expiry, swap_start, swap_end, 0.03);
    otm_put.sabr_params = Some(sabr_params.clone());

    // ATM
    let mut atm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    atm.sabr_params = Some(sabr_params.clone());

    // OTM call (high strike)
    let mut otm_call = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.07);
    otm_call.sabr_params = Some(sabr_params);

    let pv_otm_put = otm_put.value(&market, as_of).unwrap().amount();
    let pv_atm = atm.value(&market, as_of).unwrap().amount();
    let pv_otm_call = otm_call.value(&market, as_of).unwrap().amount();

    // All should have positive value
    assert!(
        pv_otm_put > 0.0 && pv_atm > 0.0 && pv_otm_call > 0.0,
        "SABR pricing should handle smile"
    );
}

#[test]
fn test_sabr_beta_effect() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.07; // OTM for testing beta effect
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Beta = 0.5 (CEV model) - more stable than pure normal
    let sabr_normal =
        SabrParameters::new(0.15, 0.5, 0.2, 0.0, None).expect("valid SABR parameters");

    // Beta = 1 (lognormal model)
    let sabr_lognormal =
        SabrParameters::new(0.25, 1.0, 0.3, 0.0, None).expect("valid SABR parameters");

    let mut swaption_normal = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    swaption_normal.sabr_params = Some(sabr_normal);
    let mut swaption_lognormal =
        create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    swaption_lognormal.sabr_params = Some(sabr_lognormal);

    let pv_normal = swaption_normal.value(&market, as_of).unwrap().amount();
    let pv_lognormal = swaption_lognormal.value(&market, as_of).unwrap().amount();

    // Both should produce valid prices (exact values depend on parameterization)
    assert!(
        pv_normal > 0.0 && pv_normal.is_finite(),
        "SABR CEV model (beta=0.5) should work"
    );
    assert!(
        pv_lognormal > 0.0 && pv_lognormal.is_finite(),
        "SABR lognormal model (beta=1.0) should work"
    );
}
