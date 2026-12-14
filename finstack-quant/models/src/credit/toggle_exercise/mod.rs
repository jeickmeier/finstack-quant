//! Checked, single-coupon PIK elections on an observed feature or two actual actions.

mod equity;
mod rules;
#[cfg(test)]
mod tests;

pub use equity::{EquityComparison, EquityComparisonParams, EquityDecision};
pub use rules::{
    CreditState, CreditStateInput, CreditStateVariable, StochasticToggle, ThresholdDirection,
    ThresholdToggle, ToggleExerciseModel,
};
