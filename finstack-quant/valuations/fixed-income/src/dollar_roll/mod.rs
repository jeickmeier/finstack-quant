//! Dollar roll instrument module (Rec 15).
//!
//! This module provides [`DollarRoll`] for modeling simultaneous sale of a
//! front-month agency TBA and purchase of a back-month agency TBA:
//! - Matched surviving-face implied financing (`(B* + W - F) / (F * tau)`) and
//!   repo specialness on explicit carry/repo curves.
//! - Independent front/back leg collateral, delivery lifecycle, and rate-risk
//!   rebuild.
//! - Typed physical exchange contract ([`DollarRollPhysicalExchange`]).

pub mod carry;
pub(crate) mod metrics;
pub(crate) mod pricer;
mod types;

pub use carry::{
    CarryResult, financing_rate_from_surviving_face, surviving_face_financing_rate,
    surviving_face_roll_specialness,
};
pub use types::{DollarRoll, DollarRollBuilder, DollarRollPhysicalExchange};
