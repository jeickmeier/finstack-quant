//! Initial margin calculators.
//!
//! This module provides different IM calculation methodologies:
//!
//! - [`HaircutImCalculator`]: For repos and securities financing
//! - [`SimmCalculator`]: ISDA SIMM for OTC derivatives
//! - [`ScheduleImCalculator`](crate::calculators::im::schedule::ScheduleImCalculator): BCBS-IOSCO regulatory schedule fallback
//! - [`ClearingHouseImCalculator`]: CCP-specific methodologies

mod clearing;
mod exposure;
mod haircut;
/// BCBS-IOSCO schedule-based IM fallback calculator.
pub mod schedule;
pub(crate) mod simm;

pub use clearing::{CcpMethodology, ClearingHouseImCalculator};
pub use haircut::{HAIRCUT_MPOR_DAYS, HaircutImCalculator};
pub use simm::calculator::SimmCalculator;

pub(crate) use exposure::{conservative_im, require_im_exposure_base};

#[cfg(test)]
mod inputs;
