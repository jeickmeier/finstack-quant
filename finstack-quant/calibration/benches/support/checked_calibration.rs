//! Successful-fit gate shared by calibration benchmark targets.
use finstack_quant_calibration::api::{
    engine,
    schema::{CalibrationEnvelope, CalibrationResultEnvelope},
};

pub(super) fn checked_calibrate(envelope: &CalibrationEnvelope) -> CalibrationResultEnvelope {
    let output = engine::calibrate(envelope).expect("calibration must execute");
    assert!(
        output.result.report.success,
        "calibration must fit: {:?}",
        output.result.report
    );
    assert_eq!(output.result.step_reports.len(), envelope.plan.steps.len());
    assert!(
        output
            .result
            .step_reports
            .values()
            .all(|report| report.success)
    );
    output
}

/// Rebuild the delivered market for independent, untimed workload checks.
pub(super) fn checked_market(
    envelope: &CalibrationEnvelope,
) -> finstack_quant_core::market_data::context::MarketContext {
    checked_calibrate(envelope)
        .result
        .final_market
        .try_into()
        .expect("rebuild calibrated market")
}
