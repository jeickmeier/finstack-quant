//! Recovery01 tests for CDS options.

use super::common::*;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

fn recovery01(
    market: &finstack_quant_core::market_data::context::MarketContext,
) -> Result<f64, String> {
    let as_of = date!(2025 - 01 - 01);
    CdsOptionBuilder::new()
        .build(as_of)
        .price_with_metrics(
            market,
            as_of,
            &[MetricId::Recovery01],
            crate::instruments::test_support::credit::pricing_options(),
        )
        .map(|result| result.get_measures()[&MetricId::Recovery01])
        .map_err(|error| error.to_string())
}

#[test]
fn test_recovery01_holds_par_quotes_and_recalibrates() {
    let value = recovery01(&replayable_market(date!(2025 - 01 - 01), 500.0))
        .expect("recovery01 on a quoted curve");
    assert!(value.is_finite() && value.abs() > 0.0, "{value}");
}

#[test]
fn test_recovery01_on_a_hand_built_curve_is_an_error() {
    let error = recovery01(&standard_market(date!(2025 - 01 - 01)))
        .expect_err("a hand-built curve has no quotes to hold");
    assert!(error.contains("calibration recipe"), "{error}");
}
