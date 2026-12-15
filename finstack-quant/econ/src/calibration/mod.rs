//! Forecast comparison on one common sample and rolling predictive calibration.
//! The verified depth, release and supersession rules belong to forecast evaluation.

mod comparison;
mod interval;
mod range;

use comparison::prediction;

pub(crate) use comparison::encompassing_example;
pub(crate) use interval::recalibrate_example;
pub(crate) use range::model_confidence_set_example;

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
