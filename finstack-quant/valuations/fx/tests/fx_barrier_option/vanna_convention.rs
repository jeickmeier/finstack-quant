//! Pins the FX barrier option vanna unit convention.
//!
//! Vanna is reported per **vol point** (0.01 absolute vol) on the σ axis,
//! consistent with Vega. Offline QuantLib 1.43 AnalyticBarrierEngine
//! references use ±1 vol point and ±1% spot. Allow for CDF roundoff.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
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

#[test]
fn vanna_is_reported_per_vol_point() -> finstack_quant_core::Result<()> {
    let as_of = date(2024, 1, 1);
    let expiry = date(2025, 1, 1);
    let spot = 1.10;

    let expiries = [0.25, 0.5, 1.0, 2.0, 5.0];
    let strikes = [0.9, 1.0, 1.1, 1.2, 1.3];
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 5.0))
        .expect("insert market curve")
        .insert(flat_discount_with_tenor("EUR-OIS", as_of, 0.01, 5.0))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            "EURUSD-VOL",
            &expiries,
            &strikes,
            0.15,
            None,
        ))
        .insert_price(
            "EURUSD-SPOT",
            MarketScalar::unitless(spot).expect("valid scalar"),
        );

    // Barrier far from spot so the price surface is smooth around the bumps.
    let option = FxBarrierOption::builder()
        .id(InstrumentId::new("FXBAR-VANNA-CONVENTION"))
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .strike(1.10)
        .barrier(1.60)
        .option_type(OptionType::Call)
        .barrier_type(BarrierType::UpAndOut)
        .expiry(expiry)
        .payment_date(expiry)
        .monitoring_start_date_opt(Some(as_of))
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .monitoring(Monitoring::Continuous)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .fx_spot_id("EURUSD-SPOT".into())
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .attributes(Attributes::new())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("FX barrier option should build");

    let result = option.price_with_metrics(
        &market,
        as_of,
        &[MetricId::Vanna, MetricId::Vega, MetricId::Volga],
        PricingOptions::default(),
    )?;
    let vanna = result
        .get_measures()
        .get(&MetricId::Vanna)
        .copied()
        .expect("Vanna in measures");
    let vega = result
        .get_measures()
        .get(&MetricId::Vega)
        .copied()
        .expect("Vega in measures");
    let volga = result
        .get_measures()
        .get(&MetricId::Volga)
        .copied()
        .expect("Volga in measures");

    let vega_ref: f64 = 1_211.767_729_804_021_7;
    let volga_ref: f64 = -725.631_537_015_287_9;
    let vanna_ref: f64 = -38_310.236_277_172_84;
    assert!(
        (vanna - vanna_ref).abs() <= 1e-9 * vanna_ref.abs().max(1.0),
        "FX barrier vanna must be per vol point: expected {vanna_ref}, got {vanna}"
    );
    assert!(
        (vega - vega_ref).abs() <= 1e-9 * vega_ref.abs().max(1.0),
        "FX barrier vega must be cash PV per vol point: expected {vega_ref}, got {vega}"
    );
    assert!(
        (volga - volga_ref).abs() <= 1e-9 * volga_ref.abs().max(1.0),
        "FX barrier volga must be cash PV per vol point squared: expected {volga_ref}, got {volga}"
    );
    Ok(())
}
