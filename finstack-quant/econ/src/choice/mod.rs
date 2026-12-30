//! Full-information pooled categorical likelihoods with continuous effects.
//!
//! Estimation assembles categorical layouts and converts estimates to
//! original units. Likelihood calculations and optional specification
//! tests share standardized predictor coordinates.

mod diagnostics;
mod estimation;
mod likelihood;

pub use estimation::{ChoiceDiagnostic, ChoiceEffects, ChoiceFit, ChoiceModel, ChoiceSpec, choice};
