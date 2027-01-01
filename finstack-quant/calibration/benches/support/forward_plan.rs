//! A discount curve and a forward curve in one plan.
use super::discount::discount_step;
use super::fra_quotes::{forward_step, fra_strip};
use super::ois_quotes::{BASE_DATE, discount_quotes};
use super::plan::plan;
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::schema::{CalibrationEnvelope, StepParams};
use finstack_quant_core::math::interp::InterpStyle;

fn ois_step() -> StepParams {
    discount_step(
        "USD-OIS",
        "USD-OIS",
        BASE_DATE,
        CalibrationMethod::Bootstrap,
        InterpStyle::Linear,
    )
}

/// Bootstrap of `swaps` discount quotes, then of `fras` forward rate agreements.
pub(super) fn discount_then_forward_plan(swaps: usize, fras: u32) -> CalibrationEnvelope {
    let forward = forward_step(BASE_DATE, InterpStyle::Linear);
    plan(
        "discount_then_forward",
        [
            ("discount", discount_quotes(swaps), ois_step()),
            ("forward", fra_strip(fras), forward),
        ],
    )
}
