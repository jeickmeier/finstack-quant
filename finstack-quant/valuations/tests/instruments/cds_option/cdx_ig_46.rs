//! Market and instrument inputs shared by the CDX option tests.

use finstack_quant_calibration::api::{engine, schema::CalibrationEnvelope};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption;

pub(super) fn fixture_json() -> serde_json::Value {
    serde_json::from_str(include_str!("../../fixtures/cdx_ig_46_inputs.json"))
        .expect("parse CDX option inputs")
}

/// Calibrate the benchmark and its dependent index curve from the archived quotes.
pub(super) fn calibrated_market(fixture: &serde_json::Value) -> MarketContext {
    let envelope: CalibrationEnvelope =
        serde_json::from_value(fixture["envelope"].clone()).expect("parse envelope");
    let calibrated = engine::calibrate(&envelope).expect("calibrate CDSO market");
    assert!(calibrated.result.report.success, "CDSO calibration failed");
    MarketContext::try_from(calibrated.result.final_market).expect("rehydrate market")
}

pub(super) fn cdx_ig_46_fixture() -> (CdsOption, MarketContext) {
    let fixture = fixture_json();
    let market = calibrated_market(&fixture);
    let option = serde_json::from_value(fixture["instrument"]["instrument"]["spec"].clone())
        .expect("parse CDSO option");
    (option, market)
}
