//! Autocallable discounting with a fixed ACT/365F observation clock.
//!
//! Deterministic USD regression pins via Philox4x32-10 replay for
//! AUTO_DC_TEST and the named scenarios (100,000 antithetic pairs).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::helpers::*;
use finstack_quant_core::dates::DayCount;
use finstack_quant_valuations_core::instruments::Instrument;
use time::macros::date;

#[test]
fn only_surface_volatility_requires_a_current_quote_clock() {
    use finstack_quant_valuations_test_support::volatility::{act365f_clock, flat_vol_surface};

    let as_of = date!(2025 - 01 - 01);
    let mut note = create_quarterly_autocallable(
        vec![date!(2025 - 04 - 01)],
        DayCount::Act360,
        Some("quote_clock"),
    );
    let market = build_market_with_day_count(as_of, 100., 0.2, 0., 0., DayCount::Act365F);
    for clock in [None, Some(act365f_clock(date!(2024 - 12 - 31)))] {
        let surface = flat_vol_surface(VOL_ID, &[0.1, 0.5], &[80., 120.], 0.2, clock);
        let invalid = market.clone().insert_surface(surface);
        let error = note
            .value(&invalid, as_of)
            .expect_err("missing or stale clock");
        assert!(
            error
                .to_string()
                .contains("surface clock anchored at valuation")
        );
    }

    // A zero-vol scalar with flat zero carry fixes spot at exactly 100.
    // The inclusive call pays USD 100,000 plus a USD 2,000 coupon.
    note.vol_surface_id = "UNQUOTED".into();
    note.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.);
    assert_eq!(note.value(&market, as_of).unwrap().amount(), 102_000.);
}

/// Mixed ACT/365F model and ACT/360 payment clocks.
#[test]
fn test_autocallable_mismatched_day_count_bases() {
    let as_of = date!(2024 - 01 - 01);

    // Quarterly observation dates over 1 year
    let observation_dates = vec![
        date!(2024 - 03 - 29), // Q1
        date!(2024 - 06 - 28), // Q2
        date!(2024 - 09 - 30), // Q3
        date!(2024 - 12 - 31), // Q4
    ];

    // Parameters
    let spot = 100.0;
    let vol = 0.20; // 20% flat vol
    let rate = 0.05; // 5% risk-free rate
    let div_yield = 0.02; // 2% div yield

    // Create autocallable with ACT/365F day count (standard vol surface basis)
    let autocall =
        create_quarterly_autocallable(observation_dates, DayCount::Act365F, Some("test_day_count"));

    // Create market with ACT/360 discount curve (money market convention)
    // This tests the mismatched basis scenario that was previously buggy
    let market = build_market_with_day_count(as_of, spot, vol, rate, div_yield, DayCount::Act360);

    // Price using MC (event-only exact checkpoint grid)
    let pv = autocall.value(&market, as_of).unwrap();

    // Independent 800k-path (400k antithetic pairs) pure-Python GBM reference
    // for quarterly ACT/365F vol clock vs ACT/360 discount curve: 101,451.58 USD
    // (100k-path antithetic SE ≈ 1.99 USD, ref SE = 0.70 USD; 8.5 USD ≈ 4 combined SE).
    assert!(
        pv.amount().is_finite() && (pv.amount() - 101_451.577_663).abs() < 8.5,
        "mixed clocks {pv}"
    );
}

/// Test that deterministic seeding produces identical results.
///
/// The autocallable MC pricer should produce the same PV when given the same
/// seed scenario, enabling reproducible scenario analysis.
#[test]
fn test_autocallable_deterministic_seeding() {
    let as_of = date!(2024 - 01 - 01);

    let observation_dates = vec![
        date!(2024 - 03 - 29),
        date!(2024 - 06 - 28),
        date!(2024 - 09 - 30),
        date!(2024 - 12 - 31),
    ];

    let spot = 100.0;
    let vol = 0.20;
    let rate = 0.05;
    let div_yield = 0.02;

    // Create two autocallables with same seed scenario
    let autocall1 =
        create_quarterly_autocallable(observation_dates.clone(), DayCount::Act365F, Some("seed_a"));
    let autocall2 =
        create_quarterly_autocallable(observation_dates.clone(), DayCount::Act365F, Some("seed_a"));

    let market = build_market_with_day_count(as_of, spot, vol, rate, div_yield, DayCount::Act360);

    let pv1 = autocall1.value(&market, as_of).unwrap();
    let pv2 = autocall2.value(&market, as_of).unwrap();

    assert_eq!(pv1, pv2);
    // Independent 800k-path pure-Python GBM reference: 101,451.58 USD (8.5 USD ≈ 4 combined SE).
    assert!(
        pv1.amount().is_finite() && (pv1.amount() - 101_451.577_663).abs() < 8.5,
        "seed A {pv1}"
    );

    // Different seed should produce different result
    let autocall3 =
        create_quarterly_autocallable(observation_dates, DayCount::Act365F, Some("seed_b"));
    let pv3 = autocall3.value(&market, as_of).unwrap();

    assert_ne!(pv1, pv3);
    assert!(
        pv3.amount().is_finite() && (pv3.amount() - 101_451.577_663).abs() < 8.5,
        "seed B {pv3}"
    );
}

/// Test that same-basis pricing produces consistent results.
///
/// When both vol surface assumption and discount curve use the same day count basis,
/// the pricing should be stable and the time calculations should be internally consistent.
#[test]
fn test_autocallable_same_day_count_basis() {
    let as_of = date!(2024 - 01 - 01);

    let observation_dates = vec![
        date!(2024 - 03 - 29),
        date!(2024 - 06 - 28),
        date!(2024 - 09 - 30),
        date!(2024 - 12 - 31),
    ];

    let spot = 100.0;
    let vol = 0.20;
    let rate = 0.05;
    let div_yield = 0.02;

    // Create autocallable with ACT/365F day count
    let autocall = create_quarterly_autocallable(
        observation_dates.clone(),
        DayCount::Act365F,
        Some("same_day_count"),
    );

    // Create market with ACT/365F discount curve (same basis)
    let market_365 =
        build_market_with_day_count(as_of, spot, vol, rate, div_yield, DayCount::Act365F);

    // Price with same basis
    let pv_365 = autocall.value(&market_365, as_of).unwrap();

    // Now compare with ACT/360 market
    let market_360 =
        build_market_with_day_count(as_of, spot, vol, rate, div_yield, DayCount::Act360);
    let autocall_360 =
        create_quarterly_autocallable(observation_dates, DayCount::Act365F, Some("same_day_count"));
    let pv_360 = autocall_360.value(&market_360, as_of).unwrap();

    assert!(
        pv_365.amount() > pv_360.amount(),
        "ACT/365F {pv_365} vs ACT/360 {pv_360}"
    );
    // Independent 800k-path pure-Python GBM references (8.5 USD ≈ 4 combined SE,
    // well below the 37.8 USD ACT/365F vs ACT/360 basis spread).
    assert!(
        (pv_365.amount() - 101_489.403_759).abs() < 8.5,
        "ACT/365F {pv_365}"
    );
    assert!(
        (pv_360.amount() - 101_451.577_663).abs() < 8.5,
        "ACT/360 {pv_360}"
    );
}

/// The model clock follows the trade day count. The curve's dated
/// discount factors enter both the forwards and discounted payments.
#[test]
fn test_vol_clock_independent_of_curve_day_count() {
    let as_of = date!(2024 - 01 - 01);

    let observation_dates = vec![
        date!(2024 - 03 - 29),
        date!(2024 - 06 - 28),
        date!(2024 - 09 - 30),
        date!(2024 - 12 - 31),
    ];

    let spot = 100.0;
    let vol = 0.20;
    let rate = 0.05;
    let div_yield = 0.02;

    // Same instrument, same seed; only the curve day count differs. The flat
    // vol surface makes vol lookups time-insensitive, so remaining PV
    // differences must come only from genuinely different date-based discount
    // factors (Act/360 discounts slightly more for the same calendar span),
    // not from a re-based simulation clock.
    let autocall_365 = create_quarterly_autocallable(
        observation_dates.clone(),
        DayCount::Act365F,
        Some("clock_regression"),
    );
    let autocall_360 = create_quarterly_autocallable(
        observation_dates,
        DayCount::Act365F,
        Some("clock_regression"),
    );

    let market_365 =
        build_market_with_day_count(as_of, spot, vol, rate, div_yield, DayCount::Act365F);
    let market_360 =
        build_market_with_day_count(as_of, spot, vol, rate, div_yield, DayCount::Act360);

    let pv_365 = autocall_365.value(&market_365, as_of).unwrap();
    let pv_360 = autocall_360.value(&market_360, as_of).unwrap();

    assert!(
        pv_365.amount() > pv_360.amount(),
        "ACT/365F {pv_365} vs ACT/360 {pv_360}"
    );
    // Independent 800k-path pure-Python GBM references (8.5 USD ≈ 4 combined SE,
    // well below the 37.8 USD ACT/365F vs ACT/360 basis spread).
    assert!(
        (pv_365.amount() - 101_489.403_759).abs() < 8.5,
        "ACT/365F {pv_365}"
    );
    assert!(
        (pv_360.amount() - 101_451.577_663).abs() < 8.5,
        "ACT/360 {pv_360}"
    );
}

/// Test that observation time calculations are consistent with discount factor lookups.
///
/// Observation times are on the instrument/model clock; discount-factor ratios
/// come from exact curve dates. The bridge keeps them mutually consistent.
#[test]
fn test_observation_times_consistent_with_df_ratios() {
    let as_of = date!(2024 - 01 - 01);

    // Use dates that would show maximum difference between ACT/365 and ACT/360
    // At 6 months: ACT/365 = 182/365 = 0.4986, ACT/360 = 182/360 = 0.5056
    let observation_dates = vec![
        date!(2024 - 07 - 01), // ~6 months
    ];

    let spot = 100.0;
    let vol = 0.20;
    let rate = 0.05;
    let div_yield = 0.0; // No dividends to simplify analysis

    // Create autocallable with ACT/365F day count (instrument setting)
    // but use ACT/360 discount curve (market convention)
    let autocall =
        create_quarterly_autocallable(observation_dates, DayCount::Act365F, Some("obs_df"));

    let market = build_market_with_day_count(as_of, spot, vol, rate, div_yield, DayCount::Act360);

    let pv = autocall.value(&market, as_of).unwrap();

    // Closed-form exact PV: notional * exp(-0.05*182/360) * (1 + 0.02 * N(d2(70)))
    // = 99,445.75092051 USD (plain 100k-path SE = 0.3998 USD; 1.60 USD = 4 SE).
    assert!(
        (pv.amount() - 99_445.750_920_51).abs() < 1.60,
        "single fixing {pv}"
    );
}
