//! Market sensitivity tests for convertible bonds.
//!
//! Tests sensitivities to market parameters:
//! - Equity price sensitivity
//! - Volatility sensitivity
//! - Interest rate sensitivity
//! - Dividend yield sensitivity
//! - Monotonicity and convexity properties

use super::fixtures::*;
use finstack_quant_valuations_fixed_income::convertible::price_convertible_bond;

// Independent daily NumPy CRR valuations in USD. The input tuple
// records spot, absolute volatility, dividend yield and price. Use the
// production default grid for the entire surface, including low volatilities.
#[test]
fn market_scenarios_match_independent_price_surface() {
    let bond = create_standard_convertible();
    for (spot, vol, dividend, expected) in [
        (10.0, 0.25, 0.02, 1102.7321432439537),
        (50.0, 0.05, 0.02, 1102.7312845068398),
        (50.0, 0.25, 0.02, 1123.1064772158402),
        (50.0, 0.50, 0.02, 1215.0582152252232),
        (75.0, 0.25, 0.02, 1193.5286072983638),
        (100.0, 0.05, 0.02, 1161.837459440154),
        (100.0, 0.25, 0.02, 1316.196600332615),
        (100.0, 0.50, 0.02, 1501.4539293108899),
        (125.0, 0.25, 0.02, 1477.5801690083076),
        (150.0, 0.02, 0.02, 1589.4840022779474),
        (150.0, 0.05, 0.02, 1589.4849787770613),
        (150.0, 0.10, 0.02, 1591.6496377612496),
        (150.0, 0.15, 0.02, 1605.5407976740992),
        (150.0, 0.20, 0.02, 1631.3881176187704),
        (150.0, 0.25, 0.02, 1664.7287406787502),
        (150.0, 0.30, 0.02, 1702.306776512601),
        (150.0, 0.40, 0.02, 1782.9629346193972),
        (150.0, 0.50, 0.02, 1864.90565286312),
        (150.0, 0.80, 0.02, 2090.1341928490688),
        (150.0, 0.25, 0.00, 1786.9445604193409),
        (150.0, 0.25, 0.01, 1722.14109351978),
        (150.0, 0.25, 0.03, 1620.143730746233),
        (150.0, 0.25, 0.05, 1560.2747671926288),
        (200.0, 0.25, 0.02, 2083.9603639728366),
        (250.0, 0.05, 0.02, 2502.772352855516),
        (250.0, 0.25, 0.02, 2536.5378570827365),
        (250.0, 0.50, 0.02, 2697.360719619538),
        (500.0, 0.25, 0.02, 5000.0),
    ] {
        let market = create_market_context_with_params(spot, vol, dividend);
        let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
        assert!(
            (price.amount() - expected).abs() < 1e-8,
            "spot={spot}, vol={vol}, dividend={dividend}, price={price:?}"
        );
    }
}

#[test]
fn parallel_zero_rates_match_independent_prices() {
    let bond = create_standard_convertible();
    // Linear discount factors between 1y and 10y under continuous zeros.
    for (rate, expected) in [
        (0.01, 1702.309894571949),
        (0.02, 1681.4016194464932),
        (0.03, 1663.4286725272393),
        (0.04, 1647.9434786710926),
        (0.05, 1634.5632324188764),
    ] {
        let market = create_market_context_with_rate(rate);
        let price = price_convertible_bond(&bond, &market, dates::base_date()).unwrap();
        assert!(
            (price.amount() - expected).abs() < 1e-8,
            "rate={rate}: {price:?}"
        );
    }
}

/// No-arbitrage boundaries: the holder can always keep the straight bond or
/// convert, so the price is never below the production bond floor or the
/// production conversion value (parity times notional).
///
/// The USD 1e-8 slack is the same rounding budget as the price surface above.
#[test]
fn price_respects_bond_floor_and_conversion_value_boundaries() {
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;

    let bond = create_standard_convertible();
    for (spot, vol) in [
        (10.0, market_params::VOL_STANDARD),
        (market_params::SPOT_LOW, market_params::VOL_STANDARD),
        (bond_params::CONVERSION_PRICE, market_params::VOL_STANDARD),
        (market_params::SPOT_PRICE, 0.02),
        (market_params::SPOT_PRICE, market_params::VOL_STANDARD),
        (market_params::SPOT_PRICE, 0.80),
        (market_params::SPOT_HIGH, market_params::VOL_STANDARD),
        (500.0, market_params::VOL_STANDARD),
    ] {
        let market = create_market_context_with_params(spot, vol, market_params::DIV_YIELD);
        let result = bond
            .price_with_metrics(
                &market,
                dates::base_date(),
                &[MetricId::BondFloor, MetricId::Parity],
                PricingOptions::default(),
            )
            .expect("boundary metrics");
        let price = result.value.amount();
        let bond_floor = result.get_measures()["bond_floor"];
        let conversion_value = result.get_measures()["parity"] * bond.notional.amount();
        assert!(
            price >= bond_floor - 1e-8,
            "spot={spot}, vol={vol}: price {price} below bond floor {bond_floor}"
        );
        assert!(
            price >= conversion_value - 1e-8,
            "spot={spot}, vol={vol}: price {price} below conversion value {conversion_value}"
        );
    }
}

/// Fixed boundary levels. Ten shares per bond: conversion is worth USD 5,000
/// at a USD 500 share and USD 1,500 at the standard USD 150 share.
#[test]
fn extreme_spot_and_volatility_prices_sit_on_the_expected_side_of_conversion() {
    let bond = create_standard_convertible();
    let price_at = |spot, vol| {
        let market = create_market_context_with_params(spot, vol, market_params::DIV_YIELD);
        price_convertible_bond(&bond, &market, dates::base_date())
            .expect("scenario price")
            .amount()
    };

    // Deep in the money the bond tracks conversion value from above.
    let deep_itm = price_at(500.0, market_params::VOL_STANDARD);
    assert!(deep_itm >= 5_000.0 - 1e-8, "{deep_itm}");
    // Low volatility leaves the price at or above intrinsic conversion value.
    let low_vol = price_at(market_params::SPOT_PRICE, 0.02);
    assert!(low_vol >= 1_500.0, "{low_vol}");
    // High volatility adds option value strictly above conversion, and more
    // of it than low volatility does.
    let high_vol = price_at(market_params::SPOT_PRICE, 0.80);
    assert!(high_vol > 1_500.0, "{high_vol}");
    assert!(high_vol > low_vol, "{high_vol} vs {low_vol}");
}

#[test]
fn test_convexity_in_spot() {
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;

    let bond = create_standard_convertible();
    let as_of = dates::base_date();

    // Independent daily CRR reference, 25% volatility, 2% dividend yield,
    // linear discount factors, ACT/365F coupons. USD per bond. The tolerance
    // allows for rounding across successive lattice levels.
    for (spot, expected) in [
        (140.0, 1_587.439_309_255_099_5),
        (150.0, 1_664.728_740_678_750_2),
        (160.0, 1_744.673_274_819_671_4),
    ] {
        let market = create_market_context_with_params(
            spot,
            market_params::VOL_STANDARD,
            market_params::DIV_YIELD,
        );
        let price = price_convertible_bond(&bond, &market, as_of).expect("spot scenario");
        assert!(
            (price.amount() - expected).abs() < 1e-8,
            "{spot}: {price:?}"
        );
    }

    // The same reference at 148.50, 150 and 151.50 gives gamma in
    // USD per unit spot squared under the standard 1% move.
    let valuation = bond
        .price_with_metrics(
            &create_market_context(),
            as_of,
            &[MetricId::Gamma],
            PricingOptions::default(),
        )
        .expect("spot convexity");
    let gamma = valuation.get_measures()["gamma"];
    assert!((gamma - 0.026_850_906_509).abs() < 1e-8, "{gamma}");
}

#[test]
fn test_short_floating_and_long_fixed_convertibles_have_positive_prices() {
    // Compare short-dated vs long-dated convertibles
    let bond_short = create_floating_convertible(); // 1 year
    let bond_long = create_standard_convertible(); // 5 years

    let market = create_floating_market_context();

    let price_short = price_convertible_bond(&bond_short, &market, dates::base_date()).unwrap();

    let price_long = price_convertible_bond(&bond_long, &market, dates::base_date()).unwrap();

    assert!(
        price_short.amount() > 0.0 && price_short.amount().is_finite(),
        "expected a positive finite one-year floating price, got {price_short:?}"
    );
    assert!(
        price_long.amount() > 0.0,
        "expected a positive five-year price, got {price_long:?}"
    );
}
