//! Forecasting, nowcasting, conditional macro paths, combinations, simulation and attribution.
//!
//! Freeze the release archive at a decision day before estimating pending
//! quarters. Their joint uncertainty seeds the macro path used by the borrower
//! equation. Keep realized outcomes for later scoring or attribution.

pub(crate) mod ardl;
pub(crate) mod attribution;
pub(crate) mod combination;
pub(crate) mod nowcast;
pub(crate) mod scenarios;
pub(crate) mod simulation;
