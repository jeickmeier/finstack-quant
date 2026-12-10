//! VIX-style volatility-index futures (audit 2026-12-06, Q11).
//!
//! The future prices off a vol-index price curve. It used to declare that
//! curve as a forward curve, so Taylor routed it into the forward key-rate
//! path, failed the forward-curve type check and left the move in residual.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, TaylorAttributionConfig, attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::equity::vol_index_future::VolatilityIndexFuture;
use std::sync::Arc;
use time::macros::date;

fn market(base: Date, level_shift: f64) -> MarketContext {
    let vix = PriceCurve::builder("VIX")
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(base)
        .knots([
            (0.0, 18.0 + level_shift),
            (0.25, 20.0 + level_shift),
            (0.5, 21.0 + level_shift),
            (1.0, 22.0 + level_shift),
        ])
        .build()
        .expect("vix curve");
    MarketContext::new().insert(vix).expect("market")
}

#[test]
fn vol_index_future_attributes_the_index_curve_move() {
    let as_of_t0 = date!(2025 - 01 - 02);
    let as_of_t1 = date!(2025 - 01 - 03);
    let instrument: Arc<dyn Instrument> = Arc::new(VolatilityIndexFuture::example().unwrap());
    let market_t0 = market(as_of_t0, 0.0);
    let market_t1 = market(as_of_t1, 1.5);
    // Hand: the vol-index move alone: T1 against the T1 market with the T0
    // curve restored (its own T0 base date, as every method restores it).
    let held = MarketContext::new()
        .insert(
            market_t0
                .get_vol_index_curve("VIX")
                .unwrap()
                .as_ref()
                .clone(),
        )
        .unwrap();
    let hand = instrument.value(&market_t1, as_of_t1).unwrap().amount()
        - instrument.value(&held, as_of_t1).unwrap().amount();
    assert!(hand.abs() > 1_000.0, "fixture must move the future: {hand}");

    let config = FinstackConfig::default();
    let request = AttributionRequest::new(
        &instrument,
        &market_t0,
        &market_t1,
        as_of_t0,
        as_of_t1,
        &config,
    );
    for method in [
        AttributionMethod::Parallel,
        AttributionMethod::Taylor(TaylorAttributionConfig::default()),
    ] {
        let pnl = attribute_pnl(&method, &request).unwrap();
        assert!(!pnl.result_invalid, "{method:?}: {:?}", pnl.meta.notes);
        assert!(
            (pnl.vol_pnl.amount() - hand).abs() <= 1e-6 * hand.abs(),
            "{method:?}: vol {} vs hand {hand}; rates {}; notes {:?}",
            pnl.vol_pnl.amount(),
            pnl.rates_curves_pnl.amount(),
            pnl.meta.notes
        );
    }
}
