//! Forecast comparison on one common sample and rolling predictive calibration.
//!
//! Encompassing tests and model confidence sets consume the same matched
//! model rows as [`crate::evaluate_forecasts()`]. Recalibration instead
//! freezes a single current forecast and looks back only at releases
//! observable before that decision. All three share the fiscal calendar
//! and rules for reporting depth and superseded forecasts.

mod comparison;
mod interval;
mod range;

use comparison::prediction;

pub use comparison::{
    ComparisonSample, EncompassingFit, EncompassingGroup, EncompassingSpec, EncompassingTest,
    encompassing,
};
pub use interval::{
    CalibrationFeed, CalibrationVintage, RecalibrateFit, RecalibrateSpec, recalibrate,
};
pub use range::{
    ConfidenceGroup, ModelConfidenceSetFit, ModelConfidenceSetSpec, RangeTest, model_confidence_set,
};

#[cfg(test)]
mod tests;
