//! Tests for swaption pricers.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use finstack_quant_models::types::OptionType;

use crate::swaption::common::*;
use finstack_quant_core::money::Money;
use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
use finstack_quant_models::volatility::sabr::SabrParameters;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::Pricer;
use finstack_quant_valuations_rates::deposit::Deposit;
use finstack_quant_valuations_rates::swaption::{BermudanSchedule, BermudanSwaption};
use finstack_quant_valuations_rates::swaption::{
    BermudanSwaptionPricer, BermudanSwaptionPricerConfig, PreparedHullWhiteModel,
    SimpleSwaptionBlackPricer, SimpleSwaptionNormalPricer,
};
use time::macros::date;

#[test]
fn test_simple_swaption_normal_pricer_uses_bachelier_formula() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    swaption.vol_model = finstack_quant_valuations_rates::VolatilityModel::Normal;
    let market = create_normal_market(as_of, 0.03, 0.25);
    let normal = swaption.price_normal(&market, 0.25, as_of).unwrap();
    let pricer = SimpleSwaptionNormalPricer;
    let result = pricer.price_dyn(&swaption, &market, as_of).unwrap().value;

    // QuantLib 1.43 Bachelier, USD 1m, 3% ACT/360 curves, 366/365 years,
    // flat 0.25 normal vol, 5% strike, 30/360 semiannual vs ACT/360 quarterly.
    let expected_usd = 404_077.268_514_708_85;
    assert_approx_eq(normal.amount(), expected_usd, 1e-10, "normal PV");
    assert_approx_eq(result.amount(), expected_usd, 1e-10, "normal pricer");
}

#[test]
fn test_simple_swaption_pricers_reject_volatility_model_mismatch() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    swaption.vol_model = finstack_quant_valuations_rates::VolatilityModel::Normal;
    let market = create_flat_market(as_of, 0.03, 0.2);
    let black_error = SimpleSwaptionBlackPricer
        .price_dyn(&swaption, &market, as_of)
        .expect_err("Black-76 route must reject a normal-volatility instrument");
    assert!(black_error.to_string().contains("incompatible"));

    swaption.vol_model = finstack_quant_valuations_rates::VolatilityModel::Black;
    let normal_error = SimpleSwaptionNormalPricer
        .price_dyn(&swaption, &market, as_of)
        .expect_err("normal route must reject a Black-volatility instrument");
    assert!(normal_error.to_string().contains("incompatible"));
}

#[test]
fn test_simple_swaption_black_pricer_uses_sabr_dispatch_when_present() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let sabr_params = SabrParameters {
        alpha: 0.20,
        beta: 0.5,
        rho: -0.3,
        nu: 0.4,
        shift: None,
    };
    let mut swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    swaption.sabr_params = Some(sabr_params);
    let market = create_flat_market(as_of, 0.05, 0.30);

    let direct = swaption.base_value(&market, as_of).unwrap();
    let pricer = SimpleSwaptionBlackPricer;
    let result = pricer.price_dyn(&swaption, &market, as_of).unwrap().value;

    // Independent 80-digit exact CEV quote (0.8957914955812591) and Black
    // premium for 5% continuous ACT/360 curves and 366/365 years to expiry.
    let expected_usd = 75_585.611_823_227_33;
    assert_approx_eq(direct.amount(), expected_usd, 1e-10, "SABR PV");
    assert_approx_eq(result.amount(), expected_usd, 1e-10, "SABR pricer");
}

#[test]
fn test_simple_swaption_black_pricer_rejects_out_of_grid_strike() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.15);
    let market = create_flat_market(as_of, 0.03, 0.20)
        .insert_surface(build_smile_vol_surface(as_of, "USD_SWAPTION_VOL"));
    let pricer = SimpleSwaptionBlackPricer;
    let error = pricer
        .price_dyn(&swaption, &market, as_of)
        .expect_err("15% is outside the smile surface");
    assert!(
        error.to_string().to_lowercase().contains("strike") || error.to_string().contains("0.15"),
        "{error}"
    );
}

#[test]
fn test_simple_swaption_black_pricer_type_mismatch() {
    let (as_of, _, _, _) = standard_dates();
    let market = create_flat_market(as_of, 0.03, 0.20);
    let deposit = Deposit::example().unwrap();

    let pricer = SimpleSwaptionBlackPricer;
    let err = pricer
        .price_dyn(&deposit, &market, as_of)
        .expect_err("wrong instrument should fail");

    assert!(!err.to_string().is_empty());
}

#[test]
fn test_bermudan_pricer_cached_model_sets_measure() {
    let as_of = date!(2025 - 01 - 01);
    let swap_start = as_of;
    let swap_end = date!(2030 - 01 - 01);
    let first_exercise = date!(2026 - 01 - 01);
    let swaption = BermudanSwaption::new(
        finstack_quant_valuations_rates::swaption::BermudanSwaptionParams {
            id: "BERM-CACHED".into(),
            option_type: OptionType::Call,
            notional: Money::new(1_000_000.0, finstack_quant_core::currency::Currency::USD)
                .expect("valid money fixture"),
            strike: 0.03,
            underlying_start_date: swap_start,
            underlying_maturity: swap_end,
            exercise_schedule: BermudanSchedule::co_terminal(
                first_exercise,
                swap_end,
                finstack_quant_core::dates::Tenor::semi_annual(),
            )
            .expect("valid Bermudan schedule"),
            discount_curve_id: "USD_OIS".into(),
            forward_curve_id: "USD_OIS".into(),
            vol_surface_id: "USD-SWPNVOL".into(),
        },
    )
    .expect("valid literal strike");

    let market = create_flat_market(as_of, 0.03, 0.2);
    let disc = market.get_discount("USD_OIS").unwrap();
    let ttm = swaption.time_to_maturity(as_of).unwrap();
    let model = PreparedHullWhiteModel::prepare(
        HullWhiteCalibrationParams::default(),
        BermudanSwaptionPricerConfig::DEFAULT_TREE_STEPS,
        disc.as_ref(),
        as_of,
        ttm,
        &swaption.exercise_times(as_of).expect("exercise times"),
    )
    .unwrap();

    let pricer = BermudanSwaptionPricer::tree_with_config(BermudanSwaptionPricerConfig {
        prepared_model: Some(model),
        ..Default::default()
    });
    let result = pricer.price_dyn(&swaption, &market, as_of).unwrap();

    let used_cached = result
        .get_measures()
        .get("used_cached_model")
        .copied()
        .unwrap();
    assert_eq!(used_cached, 1.0);
    assert!(result.value.amount() >= 0.0);
}

#[test]
fn test_bermudan_pricer_expired_returns_zero() {
    let as_of = date!(2035 - 01 - 01);
    let swap_start = date!(2025 - 01 - 01);
    let swap_end = date!(2030 - 01 - 01);
    let first_exercise = date!(2026 - 01 - 01);
    let swaption = BermudanSwaption::new(
        finstack_quant_valuations_rates::swaption::BermudanSwaptionParams {
            id: "BERM-EXPIRED".into(),
            option_type: OptionType::Put,
            notional: Money::new(2_000_000.0, finstack_quant_core::currency::Currency::USD)
                .expect("valid money fixture"),
            strike: 0.04,
            underlying_start_date: swap_start,
            underlying_maturity: swap_end,
            exercise_schedule: BermudanSchedule::co_terminal(
                first_exercise,
                swap_end,
                finstack_quant_core::dates::Tenor::semi_annual(),
            )
            .expect("valid Bermudan schedule"),
            discount_curve_id: "USD_OIS".into(),
            forward_curve_id: "USD_OIS".into(),
            vol_surface_id: "USD-SWPNVOL".into(),
        },
    )
    .expect("valid literal strike");

    let market = create_flat_market(as_of, 0.03, 0.2);
    let pricer = BermudanSwaptionPricer::tree();
    let result = pricer.price_dyn(&swaption, &market, as_of).unwrap();

    assert_approx_eq(result.value.amount(), 0.0, 1e-12, "expired bermudan pv");
}

#[test]
fn test_bermudan_tree_pricer_rejects_mixed_curves() {
    let as_of = date!(2025 - 01 - 01);
    let swap_start = as_of;
    let swap_end = date!(2030 - 01 - 01);
    let first_exercise = date!(2026 - 01 - 01);
    let swaption = BermudanSwaption::new(
        finstack_quant_valuations_rates::swaption::BermudanSwaptionParams {
            id: "BERM-MIXED".into(),
            option_type: OptionType::Call,
            notional: Money::new(1_000_000.0, finstack_quant_core::currency::Currency::USD)
                .expect("valid money fixture"),
            strike: 0.03,
            underlying_start_date: swap_start,
            underlying_maturity: swap_end,
            exercise_schedule: BermudanSchedule::co_terminal(
                first_exercise,
                swap_end,
                finstack_quant_core::dates::Tenor::semi_annual(),
            )
            .expect("valid Bermudan schedule"),
            discount_curve_id: "USD_OIS".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            vol_surface_id: "USD-SWPNVOL".into(),
        },
    )
    .expect("valid literal strike");

    let market = create_flat_market(as_of, 0.03, 0.2);
    let pricer = BermudanSwaptionPricer::tree();
    let err = pricer
        .price_dyn(&swaption, &market, as_of)
        .expect_err("mixed-curve Bermudan tree pricer should reject pricing");
    let msg = err.to_string();
    assert!(
        msg.contains("single-curve"),
        "expected single-curve rejection error, got: {msg}"
    );
}
