//! Agency TBA (To-Be-Announced) forward instrument module.
//!
//! This module provides [`AgencyTba`] for modeling agency MBS TBA forward
//! contracts under Rec 15:
//! - Explicit collateral election via representative pool (`assumed_pool`),
//!   authored [`GenericPoolAssumptions`], or complete SIFMA Chapter 8
//!   [`TbaDeliveryLot`] allocation (retiring embedded `tba_assumptions.v1.json`).
//! - SIFMA Chapter 8 UMBS good-delivery and ±0.01% per-lot current-face
//!   variance validation.
//! - Explicit DVP / fail / partial delivery lifecycle ([`TbaDeliveryState`])
//!   and typed physical exchange reporting ([`TbaPhysicalExchange`]).
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_valuations_fixed_income::tba::AgencyTba;
//!
//! let tba = AgencyTba::example().expect("Valid TBA");
//! assert!(tba.effective_settlement_date().is_ok());
//! ```

pub(crate) mod metrics;
pub(crate) mod pricer;
mod types;

pub(crate) use types::sifma_settlement;
pub use types::{
    AgencyTba, AgencyTbaBuilder, DeliveredPoolLeg, GenericPoolAssumptions, PhysicalExchangeSide,
    PhysicalExchangeStatus, TbaAllocatedPool, TbaDeliveryLot, TbaDeliveryState,
    TbaPhysicalExchange, TbaTerm,
};
