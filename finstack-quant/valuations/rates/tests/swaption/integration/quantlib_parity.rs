//! European swaption references computed offline with QuantLib 1.43.
//!
//! `BlackSwaptionEngine`, evaluation 2024-01-01, European exercise at swap
//! start, USD 1m physical settlement unless specified. Discount and projection
//! are separate 5% continuous ACT/360 flat curves. Unadjusted accrual schedules
//! use semiannual 30/360 Bond Basis fixed and quarterly ACT/360 floating with
//! zero fixing lag, no spread, and at-par coupons on a NullCalendar index.
//! Payments roll Modified Following on a weekends-only calendar. Black
//! expiry uses ACT/365F.
//!
//! The 5% strike is near the money. The 1Y into 5Y par rate is 5.13647%.
//! PV and Greek comparisons retain the 0.1% integration tolerance for
//! cross-engine schedule and rounding differences. Implied vol tests invert
//! independently priced USD premiums with their original solver tolerances.

use crate::swaption::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions, SettlementType};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::swaption::Swaption;
use time::macros::date;

const PARITY_TOL: f64 = 1e-3;
const PAYER_1Y5Y_5PCT_USD: f64 = 19_734.409_500_576;
const DELTA: f64 = 2_456_722.239_249_602;
const GAMMA: f64 = 156_373_845.785_664_35;
const VEGA: f64 = 827.392_942_990;

#[track_caller]
fn assert_quantlib_pv(swaption: &Swaption, volatility: f64, expected_usd: f64) {
    let as_of = date!(2024 - 01 - 01);
    let market = create_flat_market(as_of, 0.05, volatility);
    let pv = swaption.value(&market, as_of).unwrap();
    assert_eq!(pv.currency(), Currency::USD);
    let actual_usd = pv.amount();
    assert!(
        ((actual_usd - expected_usd) / expected_usd).abs() < PARITY_TOL,
        "Swaption PV in USD was {actual_usd}, QuantLib expected {expected_usd}"
    );
}

#[test]
fn test_quantlib_parity_1y_into_5y_5pct_payer() {
    let (_, expiry, start, end) = standard_dates();
    let payer = create_standard_payer_swaption(expiry, start, end, 0.05);
    assert_quantlib_pv(&payer, 0.20, PAYER_1Y5Y_5PCT_USD);
}

#[test]
fn test_quantlib_parity_1y_into_5y_itm_payer() {
    let (_, expiry, start, end) = standard_dates();
    let payer = create_standard_payer_swaption(expiry, start, end, 0.03);
    assert_quantlib_pv(&payer, 0.20, 88_586.435_938_315);
}

#[test]
fn test_quantlib_parity_1y_into_5y_otm_payer() {
    let (_, expiry, start, end) = standard_dates();
    let payer = create_standard_payer_swaption(expiry, start, end, 0.07);
    assert_quantlib_pv(&payer, 0.20, 1_308.812_903_941);
}

#[test]
fn test_quantlib_parity_1y_into_5y_5pct_receiver() {
    let (_, expiry, start, end) = standard_dates();
    let receiver = create_standard_receiver_swaption(expiry, start, end, 0.05);
    assert_quantlib_pv(&receiver, 0.20, 14_078.141_702_721);
}

#[test]
fn test_quantlib_parity_3m_into_10y_5pct_payer() {
    let expiry = date!(2024 - 04 - 01);
    let payer = create_standard_payer_swaption(expiry, expiry, date!(2034 - 04 - 01), 0.05);
    assert_quantlib_pv(&payer, 0.25, 24_982.591_025_573);
}

#[test]
fn test_quantlib_parity_2y_into_2y_5pct_payer() {
    let expiry = date!(2026 - 01 - 01);
    let payer = create_standard_payer_swaption(expiry, expiry, date!(2028 - 01 - 01), 0.05);
    assert_quantlib_pv(&payer, 0.18, 9_895.397_902_942);
}

// Volatility Impact Tests

#[test]
fn test_quantlib_parity_vol_smile() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    // Create smile surface (higher vol at wings)
    let smile_surface = build_smile_vol_surface(as_of, "USD_SWAPTION_VOL");
    let disc_curve = build_flat_discount_curve(0.05, as_of, "USD_OIS");
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");

    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
        .insert_surface(smile_surface);

    // Independent Black prices using the smile's linearly interpolated
    // ACT/365F expiry vols (24.00136986%, 20.00136986%, 24.00273973%).
    for (strike, expected_usd) in [
        (0.03, 88_721.008_759_530),
        (0.05, 19_735.542_915_879),
        (0.07, 2_776.740_045_350),
    ] {
        let option = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
        let pv = option.value(&market, as_of).unwrap().amount();
        assert!(pv.is_finite() && pv > 0.0);
        assert_approx_eq(pv, expected_usd, PARITY_TOL, "Smile PV in USD");
    }
}

// Greeks / Sensitivities Tests

#[test]
fn test_quantlib_parity_vega() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.20);

    let result = swaption
        .price_with_metrics(&market, as_of, &[MetricId::Vega], PricingOptions::default())
        .unwrap();

    let vega = *result.get_measures().get("vega").unwrap();

    assert!(vega > 0.0, "Vega should be positive");

    assert_reasonable(vega, 100.0, 1_000.0, "Vega magnitude");
    // QuantLib Swaption.vega() converted offline to USD per vol point.
    assert_approx_eq(vega, VEGA, PARITY_TOL, "Vega in USD per vol point");

    // Independent QuantLib premiums at the two adjacent flat market quotes.
    for (vol, expected_usd) in [(0.19, 18_907.206_203_210), (0.21, 20_561.947_732_817)] {
        let market = create_flat_market(as_of, 0.05, vol);
        let pv = swaption.value(&market, as_of).unwrap().amount();
        assert_approx_eq(pv, expected_usd, PARITY_TOL, "Flat market PV in USD");
    }
}

#[test]
fn test_quantlib_parity_delta() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.20);

    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();

    assert!(delta > 0.0, "Payer delta should be positive");

    // QuantLib Swaption.delta() in USD per unit forward rate.
    assert_approx_eq(delta, DELTA, PARITY_TOL, "Forward delta");
    assert_reasonable(delta, 500_000.0, 3_000_000.0, "Delta magnitude");
}

#[test]
fn test_quantlib_parity_gamma() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.20);

    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Gamma],
            PricingOptions::default(),
        )
        .unwrap();

    let gamma = *result.get_measures().get("gamma").unwrap();

    assert!(gamma >= 0.0, "Long option gamma should be non-negative");
    assert!(gamma.is_finite(), "Gamma should be finite");

    // QuantLib BlackCalculator.gammaForward() at the swap's par rate,
    // with the discounted notional annuity held fixed (USD per rate squared).
    assert_approx_eq(gamma, GAMMA, PARITY_TOL, "Forward gamma");
    let itm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.03);
    let gamma_itm = itm
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Gamma],
            PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("gamma")
        .copied()
        .unwrap();

    assert_approx_eq(
        gamma_itm,
        3_323_484.392_313_19,
        PARITY_TOL,
        "ITM forward gamma",
    );
    assert!(gamma > gamma_itm);
}

#[test]
fn test_quantlib_parity_discount_pv01() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.20);

    let result = swaption
        .price_with_metrics(&market, as_of, &[MetricId::Pv01], PricingOptions::default())
        .unwrap();

    let disc_pv01 = result.get_measures()["pv01::USD_OIS"];

    // QuantLib PV half-difference prepared offline with 5.01% and 4.99%
    // discount rates. The projection curve remains at 5%.
    assert_approx_eq(
        disc_pv01,
        -5.720_427_782,
        PARITY_TOL,
        "Discount PV01 in USD per bp",
    );
    assert!(disc_pv01.is_finite(), "Discount PV01 should be finite");
    assert_reasonable(disc_pv01.abs(), 0.1, 10_000.0, "Discount PV01 magnitude");
}

// Implied Volatility Tests (standalone method per Rec 07 cl. 10)

#[test]
fn test_quantlib_parity_implied_vol_recovery() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    let input_vol = 0.25;
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, input_vol);
    let controls =
        finstack_quant_models::closed_form::IvControls::new(5.0, 1e-12, 200, 1e-6, 1e-10)
            .expect("controls");
    let implied_vol = swaption
        .implied_vol(
            &market,
            as_of,
            finstack_quant_core::money::Money::new(
                23_873.236_234_706,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("premium"),
            &controls,
        )
        .unwrap();

    assert_approx_eq(
        implied_vol,
        input_vol,
        1e-4,
        "Implied vol should recover input vol",
    );
}

#[test]
fn test_quantlib_parity_implied_vol_stability() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    let input_vol = 0.20;
    let market = create_flat_market(as_of, 0.05, input_vol);
    let controls =
        finstack_quant_models::closed_form::IvControls::new(5.0, 1e-12, 200, 1e-6, 1e-10)
            .expect("controls");

    for (strike, premium_usd) in [
        (0.03, 88_586.435_938_315),
        (0.04, 49_005.499_179_703),
        (0.05, PAYER_1Y5Y_5PCT_USD),
        (0.06, 5_761.550_253_381),
        (0.07, 1_308.812_903_941),
    ] {
        let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, strike);
        let implied_vol = swaption
            .implied_vol(
                &market,
                as_of,
                finstack_quant_core::money::Money::new(
                    premium_usd,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("premium"),
                &controls,
            )
            .unwrap();

        assert_approx_eq(
            implied_vol,
            input_vol,
            0.02,
            &format!("Implied vol at strike {}", strike),
        );
    }
}

// Settlement Type Tests

#[test]
fn test_quantlib_parity_physical_vs_cash_settlement() {
    // The default cash method uses the collateral-discounted swap annuity.
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    let mut physical = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    physical.settlement = SettlementType::Physical;

    let mut cash = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    cash.settlement = SettlementType::Cash;

    let market = create_flat_market(as_of, 0.05, 0.20);

    let pv_physical = physical.value(&market, as_of).unwrap().amount();
    let pv_cash = cash.value(&market, as_of).unwrap().amount();

    assert_approx_eq(
        pv_physical,
        PAYER_1Y5Y_5PCT_USD,
        PARITY_TOL,
        "Physical PV in USD",
    );
    assert_approx_eq(
        pv_cash,
        PAYER_1Y5Y_5PCT_USD,
        PARITY_TOL,
        "Collateralized cash PV in USD",
    );
    assert_approx_eq(
        pv_physical,
        pv_cash,
        1e-6,
        "Physical and cash settlement should have same PV",
    );
}

// Extreme Cases / Edge Conditions

#[test]
fn test_quantlib_parity_deep_itm() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    // Deep ITM at a 1% strike.
    let deep_itm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.01);
    let market = create_flat_market(as_of, 0.05, 0.20);

    let pv = deep_itm.value(&market, as_of).unwrap().amount();

    assert!(pv > 100_000.0, "Deep ITM should have large value");
    assert!(pv.is_finite(), "Deep ITM pricing should be stable");

    assert_approx_eq(pv, 171_444.380_466_842, PARITY_TOL, "Deep ITM PV in USD");
    let result = deep_itm
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            PricingOptions::default(),
        )
        .unwrap();
    let delta = *result.get_measures().get("delta").unwrap();

    assert_approx_eq(delta, 4_144_702.816_724_663, PARITY_TOL, "Deep ITM delta");
}

#[test]
fn test_quantlib_parity_deep_otm() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    // Deep OTM at a 15% strike.
    let deep_otm = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.15);
    let market = create_flat_market(as_of, 0.05, 0.20);

    let pv = deep_otm.value(&market, as_of).unwrap().amount();

    assert!(pv >= 0.0, "Deep OTM should be non-negative");
    assert!(
        pv < 10_000.0,
        "Deep OTM should have small value, got {}",
        pv
    );
    assert!(pv.is_finite(), "Deep OTM pricing should be stable");
    // Sub-cent value. Use an absolute microdollar tolerance.
    assert_approx_eq(pv, 0.000_556_806_486, 1e-6, "Deep OTM PV in USD");
}

#[test]
fn test_quantlib_parity_very_low_vol() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.01); // 1% vol

    let pv = swaption.value(&market, as_of).unwrap().amount();

    assert!(pv >= 0.0, "Low vol pricing should be non-negative");
    assert!(pv.is_finite(), "Low vol pricing should be stable");

    assert_approx_eq(
        pv,
        5_658.578_077_718,
        PARITY_TOL,
        "Low-volatility PV in USD",
    );
}

// Multiple Expiry/Tenor Combinations

#[test]
fn test_quantlib_parity_expiry_tenor_grid() {
    let as_of = date!(2024 - 01 - 01);

    // Keep the original grid's exact dates, including the December rolls.
    for (expiry, swap_end, expected_usd) in [
        (
            date!(2024 - 04 - 01),
            date!(2029 - 04 - 01),
            11_958.324_073_107,
        ),
        (
            date!(2024 - 07 - 01),
            date!(2029 - 07 - 01),
            15_275.426_034_910,
        ),
        (
            date!(2024 - 12 - 31),
            date!(2026 - 12 - 31),
            8_461.436_685_389,
        ),
        (
            date!(2024 - 12 - 31),
            date!(2029 - 12 - 31),
            19_716.448_719_319,
        ),
        (
            date!(2024 - 12 - 31),
            date!(2034 - 12 - 31),
            35_017.187_081_729,
        ),
        (
            date!(2025 - 12 - 31),
            date!(2030 - 12 - 31),
            25_255.257_134_250,
        ),
        (
            date!(2028 - 12 - 31),
            date!(2033 - 12 - 31),
            32_721.618_429_700,
        ),
    ] {
        let swaption = create_standard_payer_swaption(expiry, expiry, swap_end, 0.05);
        let market = create_flat_market(as_of, 0.05, 0.20);

        let pv = swaption.value(&market, as_of).unwrap().amount();

        assert!(pv > 0.0 && pv.is_finite());
        assert_approx_eq(
            pv,
            expected_usd,
            PARITY_TOL,
            &format!("{expiry} to {swap_end} PV in USD"),
        );
    }
}

// Summary Test: Full Greeks Suite

#[test]
fn test_quantlib_parity_full_greeks_suite() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();

    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let market = create_flat_market(as_of, 0.05, 0.20);

    let all_metrics = vec![
        MetricId::Delta,
        MetricId::Gamma,
        MetricId::Vega,
        MetricId::Theta,
        MetricId::Pv01,
        MetricId::Dv01,
    ];

    let result = swaption
        .price_with_metrics(&market, as_of, &all_metrics, PricingOptions::default())
        .unwrap();

    assert!(result.get_measures().contains_key("pv01::USD_OIS"));
    assert!(result.get_measures().contains_key("theta_period_days"));

    for (name, value) in result.get_measures() {
        assert!(value.is_finite(), "{} should be finite", name);
    }

    let delta = *result.get_measures().get("delta").unwrap();
    let gamma = *result.get_measures().get("gamma").unwrap();
    let vega = *result.get_measures().get("vega").unwrap();
    let controls =
        finstack_quant_models::closed_form::IvControls::new(5.0, 1e-12, 200, 1e-6, 1e-10)
            .expect("controls");
    let implied_vol = swaption
        .implied_vol(
            &market,
            as_of,
            finstack_quant_core::money::Money::new(
                PAYER_1Y5Y_5PCT_USD,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("premium"),
            &controls,
        )
        .unwrap();

    assert!(delta > 0.0, "Payer delta should be positive");
    assert!(gamma >= 0.0, "Long option gamma should be non-negative");
    assert!(vega > 0.0, "Long option vega should be positive");
    assert_approx_eq(delta, DELTA, PARITY_TOL, "Forward delta");
    assert_approx_eq(gamma, GAMMA, PARITY_TOL, "Forward gamma");
    assert_approx_eq(vega, VEGA, PARITY_TOL, "Vega in USD per vol point");
    assert!(
        (implied_vol - 0.20).abs() < 1e-3,
        "Implied vol should match input"
    );
}
