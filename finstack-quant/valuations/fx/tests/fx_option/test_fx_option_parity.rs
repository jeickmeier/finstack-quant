//! QuantLib parity tests for FX option pricing (Garman-Kohlhagen).
//!
//! Tests a EURUSD call:
//! - S=1.10, K=1.10, r_d=5%, r_f=3%, σ=10%, T=181 ACT/365F days
//!
//! Validates:
//! 1. GK price matches known reference
//! 2. Put-call parity: C - P = S×e^{-r_f×T} - K×e^{-r_d×T}
//! 3. Delta conventions: spot delta vs forward delta

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fx::fx_option::FxDeltaConvention;
use finstack_quant_valuations_fx::fx_option::FxOption;
use std::sync::Arc;
use time::Month;

const SPOT: f64 = 1.10;
const STRIKE: f64 = 1.10;
const R_D: f64 = 0.05; // USD domestic rate
const R_F: f64 = 0.03; // EUR foreign rate
const VOL: f64 = 0.10;

const BASE: Currency = Currency::EUR;
const QUOTE: Currency = Currency::USD;

// QuantLib 1.43 BlackCalculator, USD per EUR and spot delta per EUR.
// Analytic references allow only floating-point evaluation differences.
fn create_market(as_of: Date) -> MarketContext {
    let domestic_disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (
                1.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(R_D, 1.0)
                    .expect("continuous zero rate"),
            ),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("domestic curve should build");

    let foreign_disc = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (
                1.0,
                finstack_quant_core::math::Compounding::Continuous
                    .df_from_rate(R_F, 1.0)
                    .expect("continuous zero rate"),
            ),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("foreign curve should build");

    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [0.9, 1.0, 1.1, 1.2, 1.3];

    let vol_surface = VolSurface::builder("EURUSD-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes)
        .row(&[VOL, VOL, VOL, VOL, VOL])
        .row(&[VOL, VOL, VOL, VOL, VOL])
        .row(&[VOL, VOL, VOL, VOL, VOL])
        .row(&[VOL, VOL, VOL, VOL, VOL])
        .build()
        .expect("vol surface should build");

    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(BASE, QUOTE, SPOT)])
        .expect("EUR/USD quote");
    let fx = FxMatrix::new(Arc::new(provider), None);

    MarketContext::new()
        .insert(domestic_disc)
        .expect("insert market curve")
        .insert(foreign_disc)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_fx(fx)
}

fn create_fx_option(expiry: Date, option_type: OptionType) -> FxOption {
    FxOption::builder()
        .spot_basis(finstack_quant_valuations_fx::FxSpotBasis::Cash)
        .delivery(finstack_quant_valuations_fx::fx_option::FxOptionDelivery::cash_at_expiry())
        .id(InstrumentId::new("EURUSD-QLPARITY"))
        .base_currency(BASE)
        .quote_currency(QUOTE)
        .strike(STRIKE)
        .option_type(option_type)
        .delta_convention(FxDeltaConvention::new(Currency::USD))
        .expiry(expiry)
        .day_count(DayCount::Act365F)
        .notional(Money::new(1.0, BASE).expect("valid money fixture")) // Per-unit notional
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .attributes(Attributes::new())
        .build()
        .expect("FX option should build")
}

/// Test: FX put-call parity: C - P = S×e^{-r_f×T} - K×e^{-r_d×T}
///
/// This is the Garman-Kohlhagen put-call parity, which differs from the
/// standard BS version because foreign rate replaces dividend yield.
#[test]
fn test_fx_put_call_parity() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");

    let market = create_market(as_of);
    let call = create_fx_option(expiry, OptionType::Call);
    let put = create_fx_option(expiry, OptionType::Put);

    let call_pv = call
        .value(&market, as_of)
        .expect("call pricing should succeed")
        .amount();
    let put_pv = put
        .value(&market, as_of)
        .expect("put pricing should succeed")
        .amount();

    assert!((call_pv - 0.035_937_291_275_664_605).abs() < 1e-10);
    assert!((put_pv - 0.025_241_924_746_166_634).abs() < 1e-10);
    assert!((call_pv - put_pv - 0.010_695_366_529_497_97).abs() < 1e-10);
}

/// Test: Call and put prices are non-negative.
#[test]
fn test_fx_option_prices_non_negative() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");

    let market = create_market(as_of);

    for option_type in [OptionType::Call, OptionType::Put] {
        let opt = create_fx_option(expiry, option_type);
        let pv = opt.value(&market, as_of).expect("pricing").amount();
        assert!(
            pv >= 0.0,
            "FX {:?} price should be non-negative, got {:.6}",
            option_type,
            pv
        );
    }
}

/// Test: Delta signs and magnitudes.
///
/// FX spot delta:
/// - Call delta > 0 (buying base currency)
/// - Put delta < 0 (selling base currency)
/// - |call_delta| + |put_delta| ≈ e^{-r_f×T} (delta parity)
#[test]
fn test_fx_delta_conventions() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let expiry = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");

    let market = create_market(as_of);
    let call = create_fx_option(expiry, OptionType::Call);
    let put = create_fx_option(expiry, OptionType::Put);

    let metrics = vec![MetricId::Delta];

    let call_result = call
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("call metrics");
    let put_result = put
        .price_with_metrics(
            &market,
            as_of,
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("put metrics");

    let call_delta = call_result.metric(MetricId::Delta).expect("call delta");
    let put_delta = put_result.metric(MetricId::Delta).expect("put delta");
    assert!((call_delta - 0.561_457_090_446_907_4).abs() < 1e-10);
    assert!((put_delta + 0.423_776_308_800_176_97).abs() < 1e-10);
    assert!((call_delta - put_delta - 0.985_233_399_247_084_4).abs() < 1e-10);
}
