//! Greek calculations for FX options with analytical and finite difference validation.
//!
//! Tests delta, gamma, vega, theta, and rho calculations against both
//! analytical formulas and finite difference approximations.

use super::helpers::*;
use time::macros::date;

#[test]
fn test_delta_otm_call_approaches_zero() {
    // Arrange: Deep OTM call delta should approach 0
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let strike = 1.50; // Deep OTM (spot = 1.20)
    let call = build_call_option(as_of, expiry, strike, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: Delta should be low
    assert!(
        greeks.delta < 200_000.0,
        "Deep OTM call delta should be low"
    );
    assert!(greeks.delta > 0.0, "Call delta should be positive");
}

#[test]
fn test_delta_gamma_and_vega_match_finite_differences() {
    // Verify delta and gamma on the same spot bumps, and vega on a volatility bump.
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    let greeks = compute_greeks(&call, &market, as_of);
    let (fd_delta, fd_gamma) = finite_diff_delta_gamma(&call, &market, as_of, 0.001).unwrap();
    let fd_vega = finite_diff_vega(&call, &market, as_of, 0.01).unwrap();

    assert_approx_eq(
        greeks.delta,
        fd_delta,
        1e-2,
        100.0,
        "Delta vs finite difference",
    );
    assert_approx_eq(
        greeks.gamma,
        fd_gamma,
        1e-1,
        100.0,
        "Gamma vs finite difference",
    );
    assert_approx_eq(
        greeks.vega,
        fd_vega,
        5e-2,
        500.0,
        "Vega vs finite difference",
    );
}

#[test]
fn test_gamma_maximized_atm() {
    // Arrange: Gamma is highest ATM
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let atm_call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let itm_call = build_call_option(as_of, expiry, 1.00, 1_000_000.0);
    let otm_call = build_call_option(as_of, expiry, 1.40, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let atm_greeks = compute_greeks(&atm_call, &market, as_of);
    let itm_greeks = compute_greeks(&itm_call, &market, as_of);
    let otm_greeks = compute_greeks(&otm_call, &market, as_of);

    assert!(
        itm_greeks.delta > 800_000.0,
        "Deep ITM call delta should exceed 800,000, got {}",
        itm_greeks.delta
    );
    assert!(atm_greeks.gamma > itm_greeks.gamma, "ATM gamma > ITM gamma");
    assert!(atm_greeks.gamma > otm_greeks.gamma, "ATM gamma > OTM gamma");
}

#[test]
fn test_atm_call_and_put_greeks() {
    // Check all six Greeks on the same at-the-money call and put.
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let call = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let put = build_put_option(as_of, expiry, 1.20, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let call_greeks = compute_greeks(&call, &market, as_of);
    let put_greeks = compute_greeks(&put, &market, as_of);

    assert!(
        call_greeks.delta.is_finite(),
        "ATM call delta must be finite"
    );
    in_range(call_greeks.delta, 300_000.0, 700_000.0, "ATM call delta");
    in_range(put_greeks.delta, -700_000.0, -300_000.0, "ATM put delta");
    assert!(call_greeks.gamma > 0.0, "Call gamma should be positive");
    assert!(
        call_greeks.theta.abs() > 0.0,
        "Call theta should be non-zero"
    );
    assert!(put_greeks.theta.abs() > 0.0, "Put theta should be non-zero");
    assert!(
        call_greeks.rho > 0.0,
        "Call domestic rho should be positive"
    );
    assert!(
        call_greeks.foreign_rho < 0.0,
        "Call foreign rho should be negative"
    );
    assert!(call_greeks.vega > 0.0, "Call vega should be positive");
    assert!(put_greeks.vega > 0.0, "Put vega should be positive");

    // Call and put vega should be equal for same strike/expiry
    assert_approx_eq(
        call_greeks.vega,
        put_greeks.vega,
        1e-6,
        1e-6,
        "Call and put vega equal",
    );
}

#[test]
fn test_vega_higher_with_longer_expiry() {
    // Arrange: Longer dated options have higher vega
    let as_of = date!(2024 - 01 - 01);
    let expiry_3m = date!(2024 - 04 - 01);
    let expiry_1y = date!(2025 - 01 - 01);
    let call_3m = build_call_option(as_of, expiry_3m, 1.20, 1_000_000.0);
    let call_1y = build_call_option(as_of, expiry_1y, 1.20, 1_000_000.0);
    let market = build_market_context(as_of, MarketParams::atm());

    // Act
    let greeks_3m = compute_greeks(&call_3m, &market, as_of);
    let greeks_1y = compute_greeks(&call_1y, &market, as_of);

    // Assert: 1Y vega should be higher
    assert!(
        greeks_1y.vega > greeks_3m.vega,
        "Longer dated vega should be higher"
    );
}

#[test]
fn test_theta_day_basis_scales_analytic_theta() {
    // The analytic theta is annual theta / days-per-year, so switching
    // `metric_pricing_overrides.theta_day_basis` from calendar_365 (default) to
    // trading_252 scales it by exactly 365/252 (1e-12 relative: two divisions
    // of the same annual theta).
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);
    let calendar = build_call_option(as_of, expiry, 1.20, 1_000_000.0);
    let mut trading = calendar.clone();
    trading.metric_pricing_overrides.theta_day_basis = Some(
        finstack_quant_valuations_core::instruments::pricing_overrides::ThetaDayBasis::Trading252,
    );
    let market = build_market_context(as_of, MarketParams::atm());

    let calendar_theta = compute_greeks(&calendar, &market, as_of).theta;
    let trading_theta = compute_greeks(&trading, &market, as_of).theta;

    assert!(calendar_theta != 0.0);
    assert!((trading_theta / calendar_theta - 365.0 / 252.0).abs() < 1e-12);
}

#[test]
fn test_expired_call_greeks_static() {
    // Arrange: Expired ITM call
    let expiry = date!(2024 - 01 - 01);
    let as_of = expiry;
    let strike = 1.10;
    let spot = 1.20;
    let call = build_call_option(expiry, expiry, strike, 1_000_000.0);
    let market = build_market_context(
        as_of,
        MarketParams {
            spot,
            ..Default::default()
        },
    );

    // Act
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: Gamma, vega, theta should be zero; delta should be 1
    assert_approx_eq(
        greeks.delta,
        1_000_000.0,
        1e-6,
        1e-6,
        "Expired ITM call delta = notional",
    );
    assert_eq!(greeks.gamma, 0.0, "Expired gamma = 0");
    assert_eq!(greeks.vega, 0.0, "Expired vega = 0");
    assert_eq!(greeks.theta, 0.0, "Expired theta = 0");
}

#[test]
fn test_expired_put_greeks_static() {
    // Arrange: Expired ITM put
    let expiry = date!(2024 - 01 - 01);
    let as_of = expiry;
    let strike = 1.30;
    let spot = 1.20;
    let put = build_put_option(expiry, expiry, strike, 1_000_000.0);
    let market = build_market_context(
        as_of,
        MarketParams {
            spot,
            ..Default::default()
        },
    );

    // Act
    let greeks = compute_greeks(&put, &market, as_of);

    // Assert: Gamma, vega, theta should be zero; delta should be -1
    assert_approx_eq(
        greeks.delta,
        -1_000_000.0,
        1e-6,
        1e-6,
        "Expired ITM put delta = -notional",
    );
    assert_eq!(greeks.gamma, 0.0, "Expired gamma = 0");
    assert_eq!(greeks.vega, 0.0, "Expired vega = 0");
    assert_eq!(greeks.theta, 0.0, "Expired theta = 0");
}

#[test]
fn test_expired_otm_call_greeks_zero() {
    // Arrange: Expired OTM call
    let expiry = date!(2024 - 01 - 01);
    let as_of = expiry;
    let strike = 1.30;
    let spot = 1.20;
    let call = build_call_option(expiry, expiry, strike, 1_000_000.0);
    let market = build_market_context(
        as_of,
        MarketParams {
            spot,
            ..Default::default()
        },
    );

    // Act
    let greeks = compute_greeks(&call, &market, as_of);

    // Assert: All greeks should be zero for expired OTM
    assert_eq!(greeks.delta, 0.0, "Expired OTM delta = 0");
    assert_eq!(greeks.gamma, 0.0, "Expired gamma = 0");
    assert_eq!(greeks.vega, 0.0, "Expired vega = 0");
    assert_eq!(greeks.theta, 0.0, "Expired theta = 0");
}

#[test]
fn exercised_exchange_retains_signed_delivery_risk_without_volatility() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_fx::FxSpotBasis;
    use finstack_quant_valuations_fx::fx_option::{FxOptionDelivery, FxOptionPosition};

    let expiry = date!(2026 - 12 - 07);
    let delivery = date!(2026 - 12 - 09);
    let spot = 1.20;
    let strike = 1.10;
    for as_of in [expiry, date!(2026 - 12 - 08), delivery] {
        // No surface is supplied. Exercise leaves only the signed currency exchange.
        let market = |s, rd, rf| {
            MarketContext::new()
                .insert(build_flat_discount_curve(rd, as_of, DOMESTIC_ID))
                .unwrap()
                .insert(build_flat_discount_curve(rf, as_of, FOREIGN_ID))
                .unwrap()
                .insert_fx(create_fx_matrix(s))
        };
        let rd = 0.04;
        let rf = 0.02;
        let curves = market(spot, rd, rf);
        let t = (delivery - as_of).whole_days() as f64 / 365.0;
        for (mut option, option_sign) in [
            (build_call_option(as_of, expiry, strike, 1_000_000.0), 1.0),
            (build_put_option(as_of, expiry, strike, 1_000_000.0), -1.0),
        ] {
            for (position, side) in [
                (FxOptionPosition::Long, 1.0),
                (FxOptionPosition::Short, -1.0),
            ] {
                option.delivery = FxOptionDelivery::Physical {
                    date: delivery,
                    position,
                    exercised: Some(true),
                };
                let size = 1_000_000.0 * side * option_sign;
                for basis in [FxSpotBasis::Cash, FxSpotBasis::ValueDate { date: delivery }] {
                    option.spot_basis = basis;
                    let pv = |s, domestic, foreign| {
                        option
                            .value(&market(s, domestic, foreign), as_of)
                            .unwrap()
                            .amount()
                    };
                    let g = compute_greeks(&option, &curves, as_of);
                    let pip = 1e-4;
                    let delta = (pv(spot + pip, rd, rf) - pv(spot - pip, rd, rf)) / (2.0 * pip);
                    assert_approx_eq(g.delta, delta, 1e-10, 1e-5, "active quote delta");
                    assert_approx_eq(
                        g.rho,
                        (pv(spot, rd + pip, rf) - pv(spot, rd - pip, rf)) / 2.0,
                        1e-7,
                        1e-7,
                        "domestic rho",
                    );
                    assert_approx_eq(
                        g.foreign_rho,
                        (pv(spot, rd, rf + pip) - pv(spot, rd, rf - pip)) / 2.0,
                        1e-7,
                        1e-7,
                        "foreign rho",
                    );
                    assert_eq!((g.gamma, g.vega), (0.0, 0.0));
                    let next = (as_of + time::Duration::DAY).min(delivery);
                    let rolled = option.value(&curves, next).unwrap().amount();
                    assert_approx_eq(
                        g.theta,
                        rolled - pv(spot, rd, rf),
                        1e-7,
                        1e-7,
                        "theta to delivery",
                    );
                    let df_quote = (-rd * t).exp();
                    let df_base = (-rf * t).exp();
                    let forward = if basis == FxSpotBasis::Cash {
                        spot * df_base / df_quote
                    } else {
                        spot
                    };
                    for premium in [BASE, QUOTE] {
                        option.delta_convention.premium_currency = premium;
                        let result = option
                            .price_with_metrics(
                                &curves,
                                as_of,
                                &[
                                    MetricId::DeltaForward,
                                    MetricId::DeltaPremiumAdjustedSpot,
                                    MetricId::DeltaPremiumAdjustedForward,
                                ],
                                Default::default(),
                            )
                            .unwrap();
                        let adjusted = if premium == BASE {
                            size * strike / forward
                        } else {
                            size
                        };
                        let spot_hedge = if basis == FxSpotBasis::Cash {
                            adjusted * df_base
                        } else {
                            adjusted
                        };
                        assert_eq!(result.metric(MetricId::DeltaForward), Some(size));
                        assert_approx_eq(
                            result
                                .metric(MetricId::DeltaPremiumAdjustedForward)
                                .unwrap(),
                            adjusted,
                            1e-10,
                            1e-6,
                            "forward hedge",
                        );
                        assert_approx_eq(
                            result.metric(MetricId::DeltaPremiumAdjustedSpot).unwrap(),
                            spot_hedge,
                            1e-10,
                            1e-6,
                            "spot hedge",
                        );
                    }
                }
            }
        }
    }
}
