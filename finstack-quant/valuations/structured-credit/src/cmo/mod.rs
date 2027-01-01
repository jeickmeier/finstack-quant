//! Agency CMO (Collateralized Mortgage Obligation) module.
//!
//! This module provides the [`AgencyCmo`] instrument for modeling CMO deals
//! backed by agency MBS collateral with multiple tranches.
//!
//! # Overview
//!
//! CMOs are structured products that redistribute MBS cashflows into
//! tranches with different risk/return profiles. This module supports:
//!
//! - **Sequential tranches**: Principal paid in priority order
//! - **PAC/Support**: Protected amortization class with support absorption
//! - **IO/PO strips**: Interest-only and principal-only components
//! - **Accrual (Z) bonds**: Interest capitalized while current-pay tranches
//!   are outstanding; the accrual is redirected as accretion-directed
//!   principal to the current-pay tranches (Fabozzi, *The Handbook of
//!   Mortgage-Backed Securities*, 7th ed., Ch. 21)
//!
//! Validation requires every fixed-coupon principal tranche — including an
//! accrual (Z) tranche, whose accrual is funded from interest collections —
//! to have a coupon at or below the collateral's net pass-through coupon.
//!
//! # Waterfall Engine
//!
//! The waterfall engine distributes collateral cashflows to tranches
//! according to the deal structure. Key features:
//!
//! - Interest allocation based on tranche coupon and balance
//! - Principal allocation by priority (sequential) or rules (PAC/support)
//! - Support for pro-rata allocation within same priority
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_valuations_structured_credit::cmo::AgencyCmo;
//!
//! // Create a sequential CMO structure backed by an explicit agency pass-through
//! // collateral pool. Every fixed-coupon tranche must stay at or below the
//! // collateral's net pass-through coupon.
//! let cmo = AgencyCmo::example().expect("Valid CMO");
//! assert_eq!(cmo.reference_tranche_id, "A");
//! ```

pub(crate) mod metrics;
mod pac_support;
pub(crate) mod pricer;
mod types;
pub mod waterfall;

pub use types::{AgencyCmo, AgencyCmoBuilder, CmoTranche, CmoTrancheType, CmoWaterfall, PacCollar};

// Dated contract data shared by JSON hosts and Rust constructors.
pub use pac_support::{PacPayment, PacSchedule};
