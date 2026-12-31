//! Coverage tests for vanna/volga metric calculators that were previously uncovered.
//!
//! These tests are intentionally small and deterministic:
//! - Exercise the calculators through the standard registry (public API).
//! - Validate results against offline European option references in the reported units.

use crate::metrics::option_support::{equity_option_european_call, fx_option_european_call};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::equity::equity_option::{
    EquityOption, EquityOptionExercise,
};
use finstack_quant_valuations::metrics::{MetricContext, MetricId};
use finstack_quant_valuations::pricer::STANDARD;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::{act365f_clock, flat_vol_surface};
use std::sync::Arc;

fn approx_eq(actual: f64, expected: f64, tol: f64) {
    let diff = (actual - expected).abs();
    assert!(
        diff <= tol,
        "expected {expected}, got {actual} (diff {diff} > {tol})"
    );
}

fn equity_market(as_of: Date, spot: f64, vol: f64, rate: f64, div_yield: f64) -> MarketContext {
    // IDs chosen to align with EquityOption::european defaults.
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];

    MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, rate, 5.0))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            "EQUITY-VOL",
            &expiries,
            &strikes,
            vol,
            Some(act365f_clock(as_of)),
        ))
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::unitless(spot).expect("valid scalar"),
        )
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(div_yield).expect("valid scalar"),
        )
}

fn equity_option(as_of: Date, expiry: Date, strike: f64) -> EquityOption {
    let _ = as_of;
    equity_option_european_call("EQ-VANNA-VOLGA", "SPX", strike, expiry, 100.0)
        .expect("equity option should build for vanna/volga tests")
}

#[test]
fn equity_vanna_and_volga_match_offline_references() -> finstack_quant_core::Result<()> {
    let as_of = date(2025, 1, 2);
    let expiry = date(2025, 7, 2);
    let spot = 100.0;
    let strike = 100.0;
    let vol = 0.20;
    let rate = 0.03;
    let div_yield = 0.01;

    let opt = equity_option(as_of, expiry, strike);
    let market = equity_market(as_of, spot, vol, rate, div_yield);

    let pv = opt.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(opt),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let registry = STANDARD.metrics();

    let res = registry.compute(&[MetricId::Vanna, MetricId::Volga], &mut ctx)?;
    let vanna = *res.get(&MetricId::Vanna).expect("vanna present");
    let volga = *res.get(&MetricId::Volga).expect("volga present");

    // Offline Black–Scholes, 181 ACT/365F days, 100 shares, 1% spot
    // and one vol point. Tolerances cover cancellation near zero vanna.
    approx_eq(vanna, 0.000_352_907_617_894_970_8, 5e-8);
    // The volga reference is the same three-price stencil, so only binary64
    // cancellation separates the two: premiums of a few hundred USD carry
    // about 1e-13 each, far inside 1e-9. That is the budget the generic
    // stencil tests in `core/fd_greeks.rs` use, and it resolves this
    // 1.7e-5 value to four significant digits.
    approx_eq(volga, 0.000_017_199_573_449_033_778, 1e-9);
    Ok(())
}

#[test]
fn equity_vanna_and_volga_are_zero_when_expired() -> finstack_quant_core::Result<()> {
    let as_of = date(2025, 7, 2);
    let expiry = date(2025, 7, 2); // expired at as_of
    let mut opt = equity_option(as_of, expiry, 100.0);
    opt.exercise = Some(EquityOptionExercise::new(expiry, 100.0, expiry, false));
    let market = equity_market(as_of, 100.0, 0.20, 0.03, 0.0);

    let pv = opt.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(opt),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let registry = STANDARD.metrics();

    let res = registry.compute(&[MetricId::Vanna, MetricId::Volga], &mut ctx)?;
    assert_eq!(*res.get(&MetricId::Vanna).unwrap(), 0.0);
    assert_eq!(*res.get(&MetricId::Volga).unwrap(), 0.0);
    Ok(())
}

// -------------------- FX option vanna/volga --------------------

fn fx_market(as_of: Date, spot: f64, vol: f64, r_d: f64, r_f: f64) -> MarketContext {
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [0.9, 1.0, 1.1, 1.2, 1.3];

    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, spot)])
        .expect("EUR/USD");
    let fx = FxMatrix::new(provider, None);
    MarketContext::new()
        .insert_fx(fx)
        .insert(flat_discount_with_tenor("USD-OIS", as_of, r_d, 5.0))
        .expect("insert market curve")
        .insert(flat_discount_with_tenor("EUR-OIS", as_of, r_f, 5.0))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            "EURUSD-VOL",
            &expiries,
            &strikes,
            vol,
            None,
        ))
}

#[test]
fn fx_vanna_and_volga_match_offline_references() -> finstack_quant_core::Result<()> {
    let as_of = date(2025, 1, 2);
    let expiry = date(2025, 7, 2);

    let spot = 1.10;
    let strike = 1.10;
    let vol = 0.12;
    let r_d = 0.04;
    let r_f = 0.02;

    let opt = fx_option_european_call(
        "FX-VANNA-VOLGA",
        Currency::EUR,
        Currency::USD,
        strike,
        expiry,
        Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
        "EURUSD-VOL",
    )
    .unwrap();

    let market = fx_market(as_of, spot, vol, r_d, r_f);
    let pv = opt.value(&market, as_of)?;

    let mut ctx = MetricContext::new(
        Arc::new(opt),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let registry = STANDARD.metrics();

    let res = registry.compute(&[MetricId::Vanna, MetricId::Volga], &mut ctx)?;
    let vanna = *res.get(&MetricId::Vanna).expect("vanna present");
    let volga = *res.get(&MetricId::Volga).expect("volga present");

    // Offline Garman–Kohlhagen Greeks at 11% and 13% over 181 ACT/365F
    // days. Vanna is EUR delta per vol point, volga USD per point squared.
    // Subtracting large deltas loses precision, so the vanna reference
    // uses a 60-digit normal CDF series before conversion to binary64.
    approx_eq(vanna, -2_467.575_643_107_725, 1e-10);
    approx_eq(volga, 3.066_606_953_591_417_6, 1e-10);
    Ok(())
}

#[test]
fn fx_volga_returns_zero_when_surface_vol_is_zero() -> finstack_quant_core::Result<()> {
    let as_of = date(2025, 1, 2);
    let expiry = date(2025, 7, 2);

    let opt = fx_option_european_call(
        "FX-ZERO-VOLGA",
        Currency::EUR,
        Currency::USD,
        1.10,
        expiry,
        Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
        "EURUSD-VOL",
    )
    .unwrap();

    let market = fx_market(as_of, 1.10, 0.0, 0.02, 0.01);
    let pv = opt.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(opt),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let registry = STANDARD.metrics();

    let err = registry
        .compute(&[MetricId::Volga], &mut ctx)
        .expect_err("live FX option volatility Greeks are unavailable at zero volatility");
    assert!(
        err.to_string()
            .contains("live FX option volatility Greeks are unavailable at zero volatility"),
        "{err}"
    );
    Ok(())
}
