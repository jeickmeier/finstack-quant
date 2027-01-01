//! FX Spot pricing tests (booked two-leg deliverable exchange).

use super::common::*;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::{
    currency::Currency, market_data::context::MarketContext, money::Money, types::InstrumentId,
};
use finstack_quant_valuations_core::instruments::{Instrument, Position};
use finstack_quant_valuations_fx::fx_spot::FxSpot;

#[test]
fn test_npv_long_and_short_booked_exchange() {
    let long = eurusd_with_notional(1_000_000.0, 1.18); // booked 1.10, market 1.18 -> +80,000 USD
    let short = FxSpot {
        position: Position::Short,
        ..long.clone()
    };
    let market = MarketContext::new();
    let pv_long = long.value(&market, test_date()).unwrap();
    let pv_short = short.value(&market, test_date()).unwrap();

    assert_eq!(pv_long.currency(), Currency::USD);
    approx_eq(pv_long.amount(), 80_000.0, EPSILON, "Long two-leg PV");
    approx_eq(pv_short.amount(), -80_000.0, EPSILON, "Short two-leg PV");
}

#[test]
fn test_npv_from_fx_matrix() {
    let fx = FxSpot {
        notional: Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"),
        contract_rate: 1.15,
        ..sample_eurusd()
    };
    let market = market_with_fx_matrix(); // EUR/USD = 1.20
    let pv = fx.value(&market, test_date()).unwrap();

    assert_eq!(pv.currency(), Currency::USD);
    approx_eq(pv.amount(), 50_000.0, LARGE_EPSILON, "NPV from FX matrix");
}

#[test]
fn test_npv_explicit_rate_overrides_matrix() {
    let fx = eurusd_with_notional(1_000_000.0, 1.25); // booked 1.10, quoted 1.25 -> +150,000
    let market = market_with_fx_matrix(); // Has EUR/USD = 1.20
    let pv = fx.value(&market, test_date()).unwrap();

    assert_eq!(pv.currency(), Currency::USD);
    approx_eq(
        pv.amount(),
        150_000.0,
        EPSILON,
        "Explicit rate overrides matrix",
    );
}

#[test]
fn test_gbpusd_and_usdjpy_pricing() {
    let market = market_with_fx_matrix(); // GBP/USD = 1.40, USD/JPY = 110.0

    let gbp = FxSpot {
        notional: Money::new(500_000.0, Currency::GBP).expect("valid money fixture"),
        contract_rate: 1.35,
        ..sample_gbpusd()
    };
    let pv_gbp = gbp.value(&market, test_date()).unwrap();
    assert_eq!(pv_gbp.currency(), Currency::USD);
    approx_eq(pv_gbp.amount(), 25_000.0, LARGE_EPSILON, "GBP/USD PV");

    let jpy = FxSpot {
        notional: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        contract_rate: 108.0,
        ..sample_usdjpy()
    };
    let pv_jpy = jpy.value(&market, test_date()).unwrap();
    assert_eq!(pv_jpy.currency(), Currency::JPY);
    approx_eq(pv_jpy.amount(), 200_000.0, LARGE_EPSILON, "USD/JPY PV");
}

#[test]
fn test_triangulated_and_inverse_pairs() {
    let market = market_with_fx_matrix(); // EUR/USD=1.20, GBP/USD=1.40 => EUR/GBP=6/7

    let eurgbp = FxSpot::builder()
        .id(InstrumentId::new("EURGBP"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::GBP)
        .settlement_date(default_settlement_date())
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .contract_rate(0.80)
        .build()
        .expect("valid FX spot");
    let pv_cross = eurgbp.value(&market, test_date()).unwrap();
    assert_eq!(pv_cross.currency(), Currency::GBP);
    approx_eq(
        pv_cross.amount(),
        57_142.857_142_857_14,
        LARGE_EPSILON,
        "Triangulated EUR/GBP PV",
    );

    let usdeur = FxSpot::builder()
        .id(InstrumentId::new("USDEUR"))
        .base_currency(Currency::USD)
        .quote_currency(Currency::EUR)
        .settlement_date(default_settlement_date())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .contract_rate(0.80)
        .build()
        .expect("valid FX spot");
    let pv_inv = usdeur.value(&market, test_date()).unwrap();
    assert_eq!(pv_inv.currency(), Currency::EUR);
    approx_eq(
        pv_inv.amount(),
        33_333.333_333_333_336,
        LARGE_EPSILON,
        "Inverse USD/EUR PV",
    );
}

#[test]
fn test_fx_spot_returns_zero_when_settled() {
    let settle_date = d(2025, 1, 10);
    let spot = eurusd_builder()
        .settlement_date(settle_date)
        .quoted_spot_opt(Some(1.20))
        .build()
        .expect("valid FX spot");

    let pv = spot
        .value(&MarketContext::new(), test_date())
        .expect("should price");
    assert_eq!(pv.amount(), 0.0, "Should return zero when settled");
}

#[test]
fn settlement_legs_are_discounted_on_their_matched_curves() {
    let as_of = test_date();
    let settle = d(2026, 1, 15);
    let usd = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("usd");
    let eur = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.97)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("eur");
    let market = MarketContext::new()
        .insert(usd)
        .expect("insert usd")
        .insert(eur)
        .expect("insert eur");

    let spot = FxSpot::builder()
        .id(InstrumentId::new("EURUSD-DISC"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .settlement_date(settle)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .contract_rate(1.10)
        .quoted_spot_opt(Some(1.20))
        .domestic_discount_curve_id_opt(Some("USD-OIS".into()))
        .foreign_discount_curve_id_opt(Some("EUR-OIS".into()))
        .build()
        .expect("spot");

    let pv = spot.value(&market, as_of).expect("pv").amount();
    // 1_000_000 * (1.20 * 0.97 - 1.10 * 0.95) = 1_164_000 - 1_045_000 = 119_000 USD.
    approx_eq(pv, 119_000.0, 1e-6, "Two-leg matched-curve discounted PV");
}
