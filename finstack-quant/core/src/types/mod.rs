//! Core type definitions for the FinStack ecosystem.
//!
//! This module collects phantom-typed identifiers (`CurveId`, `InstrumentId`, …),
//! rate helpers (`Rate`, `Bps`), credit ratings, and convenient aliases used
//! throughout the platform.
//!
//! # Components
//!
//! - `id`: strongly typed identifiers used to avoid mixing unrelated IDs.
//! - `rates`: wrappers for decimal rates and basis points.
//! - `tranche`: checked original-pool strikes and tranche intervals.
//! - `ratings`: neutral credit-rating enums, parsing, and labels.
//! - `attributes`: lightweight attribute bags used by matching and metadata flows.
//!
//! # Conventions
//!
//! - [`crate::types::Rate`] stores decimal rates, so 5% is represented as `0.05`.
//! - [`crate::types::Bps`] stores basis points, so 25 bp is represented as `25`.
//! - Typed IDs preserve semantic meaning without changing the runtime string
//!   representation used in serialization or logs.
//!
//! # Examples
//! ```rust
//! use finstack_quant_core::types::{CurveId, Rate};
//!
//! let curve_id = CurveId::from("USD-OIS");
//! let rate = Rate::from_percent(5.0).expect("valid rate fixture");
//! assert_eq!(curve_id.as_str(), "USD-OIS");
//! assert_eq!(rate.as_decimal(), 0.05);
//! assert_eq!(rate.as_percent().expect("finite percent view"), 5.0);
//! ```

mod attributes;
mod barrier;
mod id;
mod rates;
mod ratings;
mod tranche;

pub use attributes::Attributes;
pub use barrier::{BarrierDirection, BarrierType, PayoutTiming};
pub use id::{
    CalendarId, CurveId, DealId, Id, IndexId, InstrumentId, IssuerId, PoolId, PriceId, UnderlyingId,
};
pub use rates::{Bps, Rate};
pub use ratings::CreditRating;
pub use tranche::{TrancheInterval, TrancheStrike};
