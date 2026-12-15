//! Agency TBA (To-Be-Announced) forward instrument module.
//!
//! This module provides the [`AgencyTba`] instrument for modeling TBA
//! forward contracts on agency MBS.
//!
//! # Overview
//!
//! TBA trades are forward contracts where the buyer agrees to purchase
//! agency MBS at a specified price for future settlement. The specific
//! pools to be delivered are not known at trade time - they must only
//! meet good delivery standards.
//!
//! # Key Features
//!
//! - **Forward pricing**: Value based on assumed pool characteristics
//! - **Settlement conventions**: SIFMA standard notification and settlement dates
//! - **Pre-settlement risk**: theta and carry measure the change in the
//!   forward mark over the held-market horizon. A horizon reaching settlement
//!   requires separate representation of the delivered pool. After settlement
//!   the original forward has no remaining mark.
//! - **Breakeven**: linear yield breakeven uses the forward DV01. The
//!   iterative solver requires a standalone payment schedule, which a TBA
//!   does not supply.
//! - **Delivered pool**: an explicit `assumed_pool` must carry the TBA coupon and a
//!   deliverable agency (FNMA/FHLMC UMBS interchangeable); otherwise a generic pool
//!   is built from embedded assumptions
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_valuations_fixed_income::tba::{AgencyTba, TbaTerm};
//! use finstack_quant_valuations_fixed_income::mbs_passthrough::AgencyProgram;
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::money::Money;
//! use finstack_quant_core::types::{CurveId, InstrumentId};
//!
//! let tba = AgencyTba::builder()
//!     .id(InstrumentId::new("FN30-4.0-202403"))
//!     .agency(AgencyProgram::Fnma)
//!     .coupon(0.04)
//!     .term(TbaTerm::ThirtyYear)
//!     .settlement_class(finstack_quant_core::dates::SifmaSettlementClass::A)
//!     .settlement_year(2024)
//!     .settlement_month(3)
//!     .notional(Money::from((10_000_000_i64, Currency::USD)))
//!     .trade_price(98.5)
//!     .discount_curve_id(CurveId::new("USD-OIS"))
//!     .build()
//!     .expect("Valid TBA");
//! ```

pub(crate) mod metrics;
pub(crate) mod pricer;
mod types;

pub(crate) use types::sifma_settlement;
pub use types::{AgencyTba, AgencyTbaBuilder, TbaTerm};
