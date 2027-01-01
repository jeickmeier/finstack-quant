//! Metrics-based FX attribution for instruments whose FX exposure is declared
//! only through `MarketDependencies::fx_pairs` (audit 2026-12-06, Q3).
//!
//! Only the EUR/USD rate moves in each fixture; curves and vols are held. The
//! hand FX P&L is `V(T1 market) − V(T1 market with the T0 FX matrix)` at T1.

use finstack_quant_attribution::{AttributionMethod, AttributionRequest, attribute_pnl};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fx::FxSpotBasis;
use finstack_quant_valuations::instruments::fx::fx_option::{
    FxDeltaConvention, FxOption, FxOptionDelivery,
};
use finstack_quant_valuations::instruments::rates::xccy_swap::XccySwap;
use std::sync::Arc;
use time::macros::date;

fn discount(id: &str, base: Date, rate: f64) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (
                1.0,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 1.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                5.0,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 5.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                10.0,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 10.0)
                    .expect("valid continuous zero quote"),
            ),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount")
}

fn forward(id: &str, base: Date, rate: f64) -> ForwardCurve {
    ForwardCurve::builder(id)
        .base_date(base)
        .knots(vec![
            (0.0, 1.0),
            (
                1.0,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 1.0)
                    .expect("valid continuous zero quote"),
            ),
            (
                10.0,
                finstack_quant_core::cashflow::flat_discount_factor(rate, 10.0)
                    .expect("valid continuous zero quote"),
            ),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act360)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("forward")
}

fn fx(eurusd: f64) -> FxMatrix {
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, eurusd)])
        .expect("quote");
    FxMatrix::new(Arc::new(provider), None)
}

fn fx_option_market(base: Date, eurusd: f64) -> MarketContext {
    let surface = VolSurface::builder("EURUSD-VOL")
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[0.9, 1.0, 1.1, 1.2, 1.3])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.10; 5])
        .row(&[0.10; 5])
        .row(&[0.10; 5])
        .row(&[0.10; 5])
        .build()
        .expect("surface");
    MarketContext::new()
        .insert(discount("USD-OIS", base, 0.03))
        .unwrap()
        .insert(discount("EUR-OIS", base, 0.01))
        .unwrap()
        .insert_surface(surface)
        .insert_fx(fx(eurusd))
}

/// An FX option registers `Delta` (dPV/dS on the EUR/USD rate) but declares
/// no market scalar and no `fx_exposure()`. Before the fix metrics-based found
/// no spot move, flagged the result invalid and left the FX move in residual.
#[test]
fn metrics_based_fx_option_attributes_fx_spot_move() {
    let as_of_t0 = date!(2025 - 01 - 02);
    let as_of_t1 = date!(2025 - 01 - 03);
    let option = FxOption::builder()
        .spot_basis(FxSpotBasis::Cash)
        .delivery(FxOptionDelivery::cash_at_expiry())
        .id(InstrumentId::new("FXO-ATTR"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .strike(1.20)
        .option_type(OptionType::Call)
        .delta_convention(FxDeltaConvention::new(Currency::USD))
        .expiry(date!(2025 - 07 - 02))
        .day_count(DayCount::Act365F)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .attributes(Attributes::new())
        .build()
        .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(option);
    let opening = fx_option_market(as_of_t0, 1.20);
    let closing = fx_option_market(as_of_t1, 1.21);
    // Garman-Kohlhagen cash calls at EUR/USD 1.20 and 1.21. ACT/365F,
    // 180 days to expiry, 10% volatility, 3% and 1% continuous rates.
    let hand: f64 = 5_898.22345083;
    let config = FinstackConfig::default();
    let request =
        AttributionRequest::new(&instrument, &opening, &closing, as_of_t0, as_of_t1, &config);
    let pnl = attribute_pnl(&AttributionMethod::MetricsBased, &request).unwrap();
    assert!(!pnl.result_invalid, "{:?}", pnl.meta.notes);
    // Delta × ΔS + ½ Γ ΔS² against the full reprice of a 0.8% spot move.
    assert!(
        (pnl.fx_pnl.amount() - hand).abs() <= 0.02 * hand.abs(),
        "fx {} vs hand {hand}; notes {:?}",
        pnl.fx_pnl.amount(),
        pnl.meta.notes
    );
}

/// A cross-currency swap registers `Fx01` (per 1% move) but has no
/// `fx_exposure()`. Before the fix its FX P&L was zero with only a note.
#[test]
fn metrics_based_xccy_swap_attributes_fx01_move() {
    // Forward-starting window (the swap starts 2024-01-03): no fixings.
    let as_of_t0 = date!(2023 - 12 - 27);
    let as_of_t1 = date!(2023 - 12 - 28);
    let swap = XccySwap::example().unwrap();
    let market = |base: Date, eurusd: f64| {
        MarketContext::new()
            .insert(discount("USD-OIS", base, 0.04))
            .unwrap()
            .insert(discount("EUR-OIS", base, 0.03))
            .unwrap()
            .insert(forward("USD-SOFR-3M", base, 0.04))
            .unwrap()
            .insert(forward("EUR-EURIBOR-3M", base, 0.03))
            .unwrap()
            .insert_fx(fx(eurusd))
    };
    let instrument: Arc<dyn Instrument> = Arc::new(swap);
    let opening = market(as_of_t0, 1.08);
    let closing = market(as_of_t1, 1.10);
    // EUR 9.2m paid quarterly at 3% ACT/360 plus 10bp, including
    // opening and final exchanges, 3% ACT/365 discounting. Independent
    // discounted EUR ledger for a two cent change in EUR/USD.
    let hand: f64 = -1_220.904314;
    let config = FinstackConfig::default();
    let request =
        AttributionRequest::new(&instrument, &opening, &closing, as_of_t0, as_of_t1, &config);
    let pnl = attribute_pnl(&AttributionMethod::MetricsBased, &request).unwrap();
    assert!(
        (pnl.fx_pnl.amount() - hand).abs() <= 0.02 * hand.abs(),
        "fx {} vs hand {hand}; notes {:?}",
        pnl.fx_pnl.amount(),
        pnl.meta.notes
    );
}
