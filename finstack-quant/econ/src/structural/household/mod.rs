//! Heterogeneous household policies, population dynamics and market clearing.
mod choices;
pub(crate) mod economy;
pub(crate) mod grid;
mod histogram;
mod matching;
mod sequence;
mod types;

pub use choices::{
    HouseholdChoiceFit, HouseholdChoiceSpec, HouseholdOption, Participation, household_choices,
};
pub use economy::household;
pub use types::*;
