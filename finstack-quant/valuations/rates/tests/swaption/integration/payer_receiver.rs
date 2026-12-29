//! Payer vs Receiver swaption tests

use crate::swaption::common::*;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolSurface, VolSurfaceAxis,
};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::VolatilityModel;
use time::macros::date;

#[test]
fn test_forward_swap_rate_includes_first_multicurve_float_period() {
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2024 - 12 - 31);
    let swap_start = date!(2025 - 01 - 02);
    let swap_end = date!(2027 - 01 - 02);
    let market = create_flat_market(as_of, 0.02, 0.30)
        .insert(build_flat_forward_curve(0.06, as_of, "USD_LIBOR_3M"))
        .expect("insert market curve");

    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.04);
    let actual = swaption.forward_swap_rate(&market, as_of).unwrap();

    // QuantLib 1.43 VanillaSwap::fairRate, 2026-12-16. 2% discount
    // and 6% projection, semiannual 30/360 vs quarterly ACT/360.
    let expected = 0.061_452_315_590_674_64;
    assert_approx_eq(
        equivalent_vanilla_irs_par_rate(&swaption, &market, as_of),
        expected,
        1e-10,
        "IRS par rate",
    );

    assert_approx_eq(
        actual,
        expected,
        1e-10,
        "swaption forward should match equivalent IRS par rate",
    );
}

#[test]
fn test_normal_vol_surface_uses_underlying_tenor_axis() {
    let (as_of, expiry, swap_start, swap_end_5y) = standard_dates();
    let tenor_surface = VolSurface::from_grid(
        "USD_SWAPTION_VOL",
        &[1.0],
        &[5.0, 10.0],
        &[0.01, 0.02],
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Tenor,
            interpolation_mode: VolInterpolationMode::Vol,
            quote_type: finstack_quant_core::market_data::surfaces::VolQuoteType::Normal,
        },
        None,
    )
    .unwrap();
    let market = create_flat_market(as_of, 0.05, 0.30).insert_surface(tenor_surface);

    let mut five_year = create_standard_payer_swaption(expiry, swap_start, swap_end_5y, 0.05);
    five_year.vol_model = VolatilityModel::Normal;
    let five_year_sigma = five_year.resolve_volatility(&market, 0.05, 1.0).unwrap();

    let mut ten_year =
        create_standard_payer_swaption(expiry, swap_start, date!(2035 - 01 - 01), 0.05);
    ten_year.vol_model = VolatilityModel::Normal;
    let ten_year_sigma = ten_year.resolve_volatility(&market, 0.05, 1.0).unwrap();

    assert_approx_eq(five_year_sigma, 0.01, 1e-12, "5Y tenor normal vol");
    assert_approx_eq(ten_year_sigma, 0.02, 1e-12, "10Y tenor normal vol");
}

#[test]
fn test_payer_benefits_from_rate_increase() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.05;

    // Low rate environment
    let market_low = create_flat_market(as_of, 0.03, 0.30);
    // High rate environment
    let market_high = create_flat_market(as_of, 0.07, 0.30);

    let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);

    let pv_low = payer.value(&market_low, as_of).unwrap().amount();
    let pv_high = payer.value(&market_high, as_of).unwrap().amount();

    // Payer swaption is more valuable when rates are higher
    assert!(pv_high > pv_low, "Payer should benefit from rate increase");
}

#[test]
fn test_receiver_benefits_from_rate_decrease() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.05;

    // Low rate environment
    let market_low = create_flat_market(as_of, 0.03, 0.30);
    // High rate environment
    let market_high = create_flat_market(as_of, 0.07, 0.30);

    let receiver = create_standard_receiver_swaption(expiry, swap_start, swap_end, strike);

    let pv_low = receiver.value(&market_low, as_of).unwrap().amount();
    let pv_high = receiver.value(&market_high, as_of).unwrap().amount();

    // Receiver swaption is more valuable when rates are lower
    assert!(
        pv_low > pv_high,
        "Receiver should benefit from rate decrease"
    );
}

#[test]
fn test_delta_signs_opposite() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.05;
    let market = create_flat_market(as_of, 0.05, 0.30);

    let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    let receiver = create_standard_receiver_swaption(expiry, swap_start, swap_end, strike);

    let delta_payer = payer
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("delta")
        .copied()
        .unwrap();

    let delta_receiver = receiver
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("delta")
        .copied()
        .unwrap();

    assert!(delta_payer.is_finite(), "ATM payer delta should be finite");
    assert!(delta_payer > 0.0, "Payer delta should be positive");
    assert!(delta_receiver < 0.0, "Receiver delta should be negative");
}

#[test]
fn test_vega_same_sign() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.05;
    let market = create_flat_market(as_of, 0.05, 0.30);

    let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    let receiver = create_standard_receiver_swaption(expiry, swap_start, swap_end, strike);

    let vega_payer = payer
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .copied()
        .unwrap();

    let vega_receiver = receiver
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Vega],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("vega")
        .copied()
        .unwrap();

    // Both long options → both have positive vega
    assert!(vega_payer > 0.0, "Payer vega should be positive");
    assert!(vega_receiver > 0.0, "Receiver vega should be positive");

    // ATM vegas should be similar
    assert_approx_eq(
        vega_payer,
        vega_receiver,
        0.10,
        "ATM vegas should be similar",
    );
}

#[test]
fn test_gamma_same_sign() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let strike = 0.05;
    let market = create_flat_market(as_of, 0.05, 0.30);

    let payer = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
    let receiver = create_standard_receiver_swaption(expiry, swap_start, swap_end, strike);

    let gamma_payer = payer
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Gamma],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("gamma")
        .copied()
        .unwrap();

    let gamma_receiver = receiver
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Gamma],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("gamma")
        .copied()
        .unwrap();

    // Both long options → both have positive gamma
    assert!(gamma_payer >= 0.0, "Payer gamma should be non-negative");
    assert!(
        gamma_receiver >= 0.0,
        "Receiver gamma should be non-negative"
    );
}
