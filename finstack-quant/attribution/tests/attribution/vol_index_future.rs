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

fn market(base: Date, levels: [f64; 4]) -> MarketContext {
    let vix = PriceCurve::builder("VIX")
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(base)
        .knots([
            (0.0, levels[0]),
            (0.25, levels[1]),
            (0.5, levels[2]),
            (1.0, levels[3]),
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
    let market_t0 = market(as_of_t0, [18.0, 20.0, 21.0, 22.0]);
    let market_t1 = market(as_of_t1, [19.5, 21.5, 22.5, 23.5]);
    // The March 19 expiry lies on the first segment of both quotes.
    // Jan 2 and Jan 3 marks 19.665753424658 and 21.143835616438
    // on a 4.651162790697675 contract long, USD 1,000 per point.
    let hand: f64 = 6_874.800892004;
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
