//! Overnight discount curve step.
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::schema::{DiscountCurveParams, StepParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::OvernightProjection;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

/// USD curve that also projects the overnight index `index_id` of its swaps.
pub(super) fn discount_step(
    curve_id: &str,
    index_id: &str,
    base_date: Date,
    method: CalibrationMethod,
    interpolation: InterpStyle,
) -> StepParams {
    StepParams::Discount(DiscountCurveParams {
        curve_id: curve_id.into(),
        currency: Currency::USD,
        base_date,
        method,
        interpolation,
        extrapolation: ExtrapolationPolicy::Extend,
        overnight_projection: Some(OvernightProjection {
            index_id: index_id.into(),
            projection_curve_id: curve_id.into(),
        }),
        pricing_forward_id: None,
        conventions: Default::default(),
    })
}
