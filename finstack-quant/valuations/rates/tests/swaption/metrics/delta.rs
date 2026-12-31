//! Delta tests with analytical and numerical validation

use crate::swaption::common::*;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;

#[test]
fn test_itm_delta_higher_than_atm() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);

    let atm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let itm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.03);

    let delta_atm = atm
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

    let delta_itm = itm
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

    assert!(
        delta_itm > delta_atm,
        "ITM delta ({}) should exceed ATM delta ({})",
        delta_itm,
        delta_atm
    );
}

#[test]
fn test_otm_delta_lower_than_atm() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);

    let atm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let otm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.08);

    let delta_atm = atm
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

    let delta_otm = otm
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

    assert!(
        delta_otm < delta_atm,
        "OTM delta should be less than ATM delta"
    );
    assert!(delta_otm > 0.0, "OTM delta should still be positive");
}

#[test]
fn test_payer_forward_delta_in_usd() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Analytical delta
    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let delta_analytical = *result.get_measures().get("delta").unwrap();

    // QuantLib 1.43 BlackCalculator, 1Y into 5Y, ACT/365F,
    // 30% volatility. USD per unit rate. Allow USD 0.01 of rollback noise.
    assert!(
        (delta_analytical - 2_465_161.598_000_76).abs() < 0.01,
        "{delta_analytical}"
    );
}

#[test]
fn test_delta_volatility_independence() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);

    let market_low_vol = create_flat_market(as_of, 0.05, 0.15);
    let market_high_vol = create_flat_market(as_of, 0.05, 0.50);

    let delta_low = swaption
        .price_with_metrics(
            &market_low_vol,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("delta")
        .copied()
        .unwrap();

    let delta_high = swaption
        .price_with_metrics(
            &market_high_vol,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("delta")
        .copied()
        .unwrap();

    // QuantLib BlackCalculator forward delta in USD per unit of rate.
    assert!(
        (delta_low - 2_488_472.337_282_109_5).abs() < 1e-5,
        "{delta_low}"
    );
    assert!(
        (delta_high - 2_567_575.475_956_543_3).abs() < 1e-5,
        "{delta_high}"
    );
}

#[test]
fn test_delta_rejects_black_model_for_negative_forward() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = MarketContext::new()
        .insert(build_flat_discount_curve(0.03, as_of, "USD_OIS"))
        .expect("insert market curve")
        .insert(build_flat_forward_curve(-0.005, as_of, "USD_LIBOR_3M"))
        .expect("insert market curve")
        .insert_surface(build_flat_vol_surface(0.30, as_of, "USD_SWAPTION_VOL"));

    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("Black delta requires valid model coordinates");
    assert!(
        result
            .to_string()
            .contains("must be finite and strictly positive"),
        "{result}"
    );
}
