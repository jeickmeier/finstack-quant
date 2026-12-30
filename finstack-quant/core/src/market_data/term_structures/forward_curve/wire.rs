//! Validated serialization adapters for [`ForwardCurve`].

use super::super::common::define_factor_transform_wire;
use super::super::common::factor::validate_canonical_raw_origin;
use super::*;
use crate::dates::{Date, DayCount, Tenor};
use crate::math::interp::{ExtrapolationPolicy, InterpStyle};
use std::sync::Arc;

define_factor_transform_wire!(ForwardCurveTransformWire, "ForwardCurveTransform");

/// Raw canonical serializable state of [`ForwardCurve`].
#[derive(Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RawForwardCurve {
    /// Curve identifier.
    pub id: String,
    /// Base date.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub base: Date,
    /// Day-count convention for projection factor time basis.
    pub day_count: DayCount,
    /// Registered holiday calendar id of the business-day time axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<String>,
    /// Optional index accrual tenor metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_tenor: Option<Tenor>,
    /// Time/factor pairs stored on the curve (must already contain origin `(0.0, 1.0)`).
    pub knot_points: Vec<(f64, f64)>,
    /// Interpolation style.
    pub interp_style: InterpStyle,
    /// Extrapolation policy.
    pub extrapolation: ExtrapolationPolicy,
    /// Exact typed calibration replay recipe.
    pub rate_calibration: Option<crate::market_data::term_structures::RateCalibrationRecipe>,
    /// Dated short-end quotes, mutually exclusive with `rate_calibration`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_rate_quotes: Option<Arc<super::super::ShortRateQuotes>>,
    /// Opaque FX policy stamp; see [`ForwardCurve::fx_policy`].
    pub fx_policy: Option<String>,
    /// Canonical source interpolation and accumulated continuous transformations.
    #[serde(skip_serializing_if = "Option::is_none")]
    transform: Option<ForwardCurveTransformWire>,
}

impl From<ForwardCurve> for RawForwardCurve {
    fn from(curve: ForwardCurve) -> Self {
        let knot_points = curve.core.knot_points();
        let transform = curve.core.transform.as_ref().map(|tr| {
            ForwardCurveTransformWire::from_parts(
                tr.source_base_date,
                curve.core.source_knot_points(),
                tr.adjustment.clone(),
            )
        });
        RawForwardCurve {
            id: curve.id.to_string(),
            base: curve.core.base,
            day_count: curve.core.day_count,
            calendar_id: curve
                .core
                .calendar
                .as_ref()
                .map(|calendar| calendar.id.clone()),
            index_tenor: curve.index_tenor,
            knot_points,
            interp_style: curve.core.interp.style(),
            extrapolation: curve.core.interp.extrapolation(),
            rate_calibration: curve.rate_calibration,
            short_rate_quotes: curve.short_rate_quotes,
            fx_policy: curve.fx_policy,
            transform,
        }
    }
}

impl TryFrom<RawForwardCurve> for ForwardCurve {
    type Error = crate::Error;

    fn try_from(state: RawForwardCurve) -> crate::Result<Self> {
        validate_canonical_raw_origin(
            "ForwardCurve",
            &state.knot_points,
            state
                .transform
                .as_ref()
                .map(|tr| tr.source_points.as_slice()),
        )?;

        let mut builder = ForwardCurve::builder(state.id)
            .base_date(state.base)
            .day_count(state.day_count)
            .calendar_id_opt(state.calendar_id)
            .index_tenor_opt(state.index_tenor)
            .knots(state.knot_points)
            .interp(state.interp_style)
            .extrapolation(state.extrapolation)
            .rate_calibration_opt(state.rate_calibration)
            .fx_policy_opt(state.fx_policy);
        builder.short_rate_quotes = state.short_rate_quotes;
        builder.transform = state.transform.map(Into::into);
        builder.build()
    }
}
