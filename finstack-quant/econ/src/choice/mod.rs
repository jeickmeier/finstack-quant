//! Full-information pooled categorical likelihoods with continuous effects.

mod diagnostics;
mod estimation;
mod likelihood;

pub use estimation::{ChoiceDiagnostic, ChoiceEffects, ChoiceFit, ChoiceModel, ChoiceSpec, choice};
