//! Black model pricing with offline QuantLib 1.43 BlackSwaptionEngine references.
//!
//! The setup matches `integration/quantlib_parity.rs`. Physical USD swaptions
//! valued 2024-01-01 use flat 5% continuous ACT/360 curves, ACT/365F option
//! time, unadjusted semiannual 30/360 fixed and quarterly ACT/360 float,
//! zero lags, and weekends-only Modified Following payments. Use the existing
//! 1 ppm relative PV tolerance for numerical differences across engines.

use crate::swaption::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;

const PAYER_30_VOL_USD: f64 = 28_009.071_771_003;

#[test]
fn test_black_price_matches_quantlib() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.05;
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    let market = create_flat_market(as_of, 0.05, 0.50);

    let pv = swaption.value(&market, as_of).unwrap();
    assert_eq!(pv.currency(), Currency::USD);
    let pv_inst = pv.amount();
    assert_reasonable(pv_inst, 1_000.0, 100_000.0, "5% payer swaption PV");

    assert_approx_eq(pv_inst, 44_411.668_738_539, 1e-6, "50% vol payer PV in USD");
}

#[test]
fn test_itm_payer_has_higher_value() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Near the money
    let atm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let pv_atm = atm.value(&market, as_of).unwrap().amount();

    // ITM (strike below forward)
    let itm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.03);
    let pv_itm = itm.value(&market, as_of).unwrap().amount();

    // OTM (strike above forward)
    let otm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.07);
    let pv_otm = otm.value(&market, as_of).unwrap().amount();

    assert_approx_eq(pv_atm, PAYER_30_VOL_USD, 1e-6, "5% payer PV in USD");
    assert_approx_eq(pv_itm, 89_259.587_759_527, 1e-6, "3% payer PV in USD");
    assert_approx_eq(pv_otm, 5_826.229_467_124, 1e-6, "7% payer PV in USD");
    assert!(pv_itm > pv_atm, "ITM should be more valuable than ATM");
    assert!(pv_atm > pv_otm, "ATM should be more valuable than OTM");
}

#[test]
fn test_otm_payer_has_positive_value() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Deep OTM (strike well above forward)
    let otm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.10);
    let pv_otm = otm.value(&market, as_of).unwrap().amount();

    assert_approx_eq(pv_otm, 410.872_585_766, 1e-6, "10% payer PV in USD");
    assert!(pv_otm > 0.0, "OTM swaption should have positive time value");
}

#[test]
fn test_payer_receiver_prices_match_quantlib() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.05;
    let market = create_flat_market(as_of, 0.05, 0.30);

    let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    let receiver = create_standard_receiver_swaption(expiry, swap_start, swap_end, strike);

    let pv_payer = payer.value(&market, as_of).unwrap().amount();
    let pv_receiver = receiver.value(&market, as_of).unwrap().amount();

    // Check each side independently so a shared pricing offset cannot cancel.
    assert_approx_eq(pv_payer, PAYER_30_VOL_USD, 1e-6, "Payer PV in USD");
    assert_approx_eq(pv_receiver, 22_352.803_973_148, 1e-6, "Receiver PV in USD");
}

#[test]
fn test_payer_receiver_parity_diagnostics() {
    // Diagnostic test to capture intermediate calculations for parity verification
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.05;
    let market = create_flat_market(as_of, 0.05, 0.30);

    let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    let disc = market.get_discount("USD_OIS").unwrap();

    let forward = payer.forward_swap_rate(&market, as_of).unwrap();
    let annuity = payer.swap_annuity(disc.as_ref(), as_of).unwrap();

    // QuantLib VanillaSwap.fairRate() and discounted annuity per USD notional.
    assert_approx_eq(forward, 0.051_364_698_036_981, 1e-8, "Forward swap rate");
    assert_approx_eq(annuity, 4.144_702_816_725, 1e-8, "Discounted annuity");

    let expected_forward = equivalent_vanilla_irs_par_rate(&payer, &market, as_of);

    assert_approx_eq(
        forward,
        expected_forward,
        1e-8,
        "Forward rate should match the underlying IRS par rate",
    );

    // Annuity should be positive and in expected range for 5Y semi-annual swap
    assert!(
        annuity > 3.0 && annuity < 6.0,
        "Annuity {:.4} should be in reasonable range [3, 6]",
        annuity
    );
}

#[test]
fn test_black_pricing_rejects_for_non_positive_forward() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, as_of, "USD_OIS"))
        .expect("insert market curve")
        .insert(build_flat_forward_curve(-0.005, as_of, "USD_LIBOR_3M"))
        .expect("insert market curve")
        .insert_surface(build_flat_vol_surface(0.30, as_of, "USD_SWAPTION_VOL"));

    let error = swaption
        .value(&market, as_of)
        .expect_err("invalid Black coordinates");
    assert!(
        error
            .to_string()
            .contains("must be finite and strictly positive"),
        "{error}"
    );
}

#[test]
fn test_black_pricing_rejects_for_non_positive_strike() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.0);
    // Tenor quotes let the invalid strike reach Black's coordinate
    // validation without an earlier out-of-grid strike lookup.
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    let surface = VolSurface::builder("USD_SWAPTION_VOL")
        .secondary_axis(VolSurfaceAxis::Tenor)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.5, 2.0])
        .secondary_values(&[1.0, 10.0])
        .row(&[0.30, 0.30])
        .row(&[0.30, 0.30])
        .build()
        .expect("valid Black tenor surface");
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, as_of, "USD_OIS"))
        .expect("insert discount curve")
        .insert(build_flat_forward_curve(0.03, as_of, "USD_LIBOR_3M"))
        .expect("insert forward curve")
        .insert_surface(surface);

    let error = swaption
        .value(&market, as_of)
        .expect_err("invalid Black coordinates");
    assert!(
        error
            .to_string()
            .contains("must be finite and strictly positive"),
        "{error}"
    );
}

#[test]
fn test_zero_volatility_intrinsic_value() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.0);

    // ITM payer (strike below forward)
    let itm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.03);
    let pv_itm = itm.value(&market, as_of).unwrap().amount();

    assert_approx_eq(
        pv_itm,
        88_550.324_132_348,
        1e-6,
        "Zero-volatility payer PV in USD",
    );
    assert!(pv_itm >= 0.0, "Zero vol pricing should be non-negative");
}

#[test]
fn test_short_expiry_swaption() {
    let as_of = time::macros::date!(2024 - 01 - 01);
    let expiry = time::macros::date!(2024 - 02 - 01); // 1 month
    let swap_start = expiry;
    let swap_end = time::macros::date!(2029 - 02 - 01);

    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.30);

    let pv = swaption.value(&market, as_of).unwrap().amount();

    assert!(pv > 0.0, "Short expiry swaption should have positive value");
    assert_approx_eq(pv, 11_080.302_887_452, 1e-6, "Short expiry PV in USD");
    assert_reasonable(pv, 100.0, 40_000.0, "Short expiry swaption PV");
}

#[test]
fn test_long_tenor_swap() {
    let (as_of, expiry, swap_start, _) = standard_dates();
    let swap_end = time::macros::date!(2045 - 01 - 01); // 20Y swap

    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.30);

    let pv = swaption.value(&market, as_of).unwrap().amount();

    assert_approx_eq(pv, 79_736.466_165_233, 1e-6, "Long tenor PV in USD");
    // With 30% vol on 20Y underlying, value can be relatively modest due to discounting
    assert!(pv > 0.0, "Long tenor swaption should have positive value");
    assert_reasonable(pv, 100.0, 200_000.0, "Long tenor swaption PV");
}

#[test]
fn test_notional_scaling() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.05;
    let market = create_flat_market(as_of, 0.05, 0.30);

    // 1M notional
    let mut swaption1 = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    swaption1.notional = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");
    let pv1 = swaption1.value(&market, as_of).unwrap().amount();

    // 10M notional
    let mut swaption10 = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    swaption10.notional = Money::new(10_000_000.0, Currency::USD).expect("valid money fixture");
    let pv10 = swaption10.value(&market, as_of).unwrap().amount();

    assert_approx_eq(pv1, PAYER_30_VOL_USD, 1e-6, "USD 1m payer PV");
    assert_approx_eq(pv10, 280_090.717_710_030, 1e-6, "USD 10m payer PV");
}
