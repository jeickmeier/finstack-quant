//! FX barrier option Greeks bump the same inputs pricing reads.
//!
//! Pricing takes volatility from the `implied_volatility` override when set
//! (else the surface) and spot from `fx_spot_id` when set (else the FX
//! matrix). The finite-difference Greeks must bump those same sources.

use std::sync::Arc;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::BarrierType;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::{
    Instrument, Monitoring, Position, PricingOptions,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fx::FxSpotBasis;
use finstack_quant_valuations_fx::fx_barrier_option::FxBarrierOption;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;

const SPOT: f64 = 1.10;
// Offline QuantLib 1.43 AnalyticBarrierEngine, continuous up-and-out call.
// USD risk with central +/-1% spot and +/-1 vol point. The relative tolerance
// allows for cancellation in second differences and normal CDF roundoff.
const VEGA: f64 = 1_211.767_729_804_021_7;
const VOLGA: f64 = -725.631_537_015_287_9;
const VANNA: f64 = -38_310.236_277_172_84;

fn as_of() -> finstack_quant_core::dates::Date {
    date(2024, 1, 1)
}

fn fx_matrix(spot: f64) -> FxMatrix {
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, spot)])
        .expect("fx quote");
    FxMatrix::new(provider, None)
}

/// Curves plus an FX matrix; the vol surface is optional.
fn matrix_market(spot: f64, surface_vol: Option<f64>) -> MarketContext {
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of(), 0.03, 5.0))
        .expect("insert market curve")
        .insert(flat_discount_with_tenor("EUR-OIS", as_of(), 0.01, 5.0))
        .expect("insert market curve")
        .insert_fx(fx_matrix(spot));
    match surface_vol {
        Some(vol) => market.insert_surface(flat_vol_surface(
            "EURUSD-VOL",
            &[0.25, 0.5, 1.0, 2.0, 5.0],
            &[0.9, 1.0, 1.1, 1.2, 1.3],
            vol,
            None,
        )),
        None => market,
    }
}

/// Up-and-out call far from the barrier, priced off the FX matrix.
fn option(implied_volatility: Option<f64>) -> FxBarrierOption {
    let mut option = FxBarrierOption::builder()
        .id(InstrumentId::new("FXBAR-GREEK-SOURCES"))
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .strike(1.10)
        .barrier(1.60)
        .option_type(OptionType::Call)
        .barrier_type(BarrierType::UpAndOut)
        .expiry(date(2025, 1, 1))
        .payment_date(date(2025, 1, 1))
        .monitoring_start_date_opt(Some(as_of()))
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("notional"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .monitoring(Monitoring::Continuous)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .attributes(Attributes::new())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("FX barrier option should build");
    option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = implied_volatility;
    option
}

fn metric(option: &FxBarrierOption, market: &MarketContext, id: MetricId) -> f64 {
    let result = option
        .price_with_metrics(
            market,
            as_of(),
            std::slice::from_ref(&id),
            PricingOptions::default(),
        )
        .expect("metric pricing");
    result.metric(id).expect("metric present")
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0),
        "{what}: expected {expected}, got {actual}"
    );
}

#[test]
fn vol_greeks_bump_the_implied_volatility_override() {
    // Surface at 0.25 is present but unused: the 0.15 override drives pricing.
    let market = matrix_market(SPOT, Some(0.25));
    let base = option(Some(0.15));
    let vega = metric(&base, &market, MetricId::Vega);
    assert!(vega.abs() > 1.0, "vega must not be zero, got {vega}");
    assert_close(vega, VEGA, "override vega");
    assert_close(
        metric(&base, &market, MetricId::Volga),
        VOLGA,
        "override volga",
    );
    assert_close(
        metric(&base, &market, MetricId::Vanna),
        VANNA,
        "override vanna",
    );

    // Without a surface in the market the override alone prices and risks.
    let no_surface = matrix_market(SPOT, None);
    assert_close(
        metric(&base, &no_surface, MetricId::Vega),
        VEGA,
        "override vega without surface",
    );
}

#[test]
fn spot_greeks_bump_the_fx_matrix_without_spot_id() {
    let market = matrix_market(SPOT, Some(0.15));
    let inst = option(None);
    assert!(inst.fx_spot_id.is_none());

    assert_close(
        metric(&inst, &market, MetricId::Delta),
        456_548.329_395_441_4,
        "matrix delta",
    );
    assert_close(
        metric(&inst, &market, MetricId::Gamma),
        678_069.528_616_391_7,
        "matrix gamma",
    );
    assert_close(
        metric(&inst, &market, MetricId::Vanna),
        VANNA,
        "matrix vanna",
    );
}
