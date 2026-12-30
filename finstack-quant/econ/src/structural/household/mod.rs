//! Heterogeneous household policies, population dynamics and market clearing.
//!
//! Use [`crate::household()`] for liquid saving and sequence responses. Use
//! [`crate::household_choices()`] for a discrete stock menu and optional participation
//! margin.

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
