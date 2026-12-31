//! A plan of one discount curve, for any solve method.
use super::discount::discount_step;
use super::ois_quotes::{BASE_DATE, discount_quotes};
use super::plan::plan;
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::schema::{CalibrationEnvelope, StepParams};
use finstack_quant_core::math::interp::InterpStyle;

/// One solve of the whole curve with a numerical Jacobian.
pub(super) const NUMERICAL: CalibrationMethod = CalibrationMethod::GlobalSolve {
    use_analytical_jacobian: false,
};

pub(super) fn ois_step(method: CalibrationMethod) -> StepParams {
    discount_step("USD-OIS", "USD-OIS", BASE_DATE, method, InterpStyle::Linear)
}

pub(super) fn discount_plan(quotes: usize, method: CalibrationMethod) -> CalibrationEnvelope {
    plan(
        "global_discount",
        [("discount", discount_quotes(quotes), ois_step(method))],
    )
}
