//! Commodity derivatives: forwards, swaps, and options.
//!
//! This module provides commodity derivative instruments for energy, metals,
//! and agricultural products. Pricing uses forward curves with cost-of-carry
//! adjustments for physical settlement considerations.
//!
//! # Features
//!
//! - **Forwards/Futures**: Physical and cash-settled commodity forwards
//! - **Swaps**: Fixed-for-floating commodity price swaps
//! - **Options**: European options on commodity forwards
//!
//! # Commodity Markets
//!
//! Supports major commodity classes:
//! - **Energy**: Crude oil (WTI, Brent), natural gas, refined products
//! - **Metals**: Gold, silver, copper, aluminum
//! - **Agriculture**: Corn, wheat, soybeans
//!
//! # Pricing Framework
//!
//! Commodity instruments are priced using:
//! - **Forward curves**: Term structure of forward prices
//! - **Convenience yield**: Storage cost and availability premium
//! - **Black (1976)**: Standard model for commodity options
//!
//! # Quick Example
//!
//! ```rust
//! use finstack_quant_valuations_exotics::commodity::commodity_forward::CommodityForward;
//! use finstack_quant_valuations_exotics::commodity::CommodityUnderlyingParams;
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::types::{CurveId, InstrumentId};
//! use time::macros::date;
//!
//! let forward = CommodityForward::builder()
//!     .id(InstrumentId::new("WTI-DEC25"))
//!     .underlying(CommodityUnderlyingParams::new("Energy", "CL", "BBL", Currency::USD))
//!     .quantity(1000.0)
//!     .multiplier(1.0)
//!     .maturity(date!(2025-12-15))
//!     .contract_price(75.0)
//!     .forward_curve_id(CurveId::new("CL-FORWARD"))
//!     .discount_curve_id(CurveId::new("USD-OIS"))
//!     // Illustrative contract settlement calendar; real contracts state theirs.
//!     .settlement_calendar_id_opt(Some("usny".into()))
//!     .settlement_days_opt(Some(2))
//!     .settlement_business_day_convention_opt(Some(finstack_quant_core::dates::BusinessDayConvention::Following))
//!     .build()
//!     .expect("Valid forward");
//! ```
//!
//! # References
//!
//! - Black, F. (1976). "The Pricing of Commodity Contracts." `docs/REFERENCES.md#black-1976`
//! - Schwartz, E. S. (1997). "The Stochastic Behavior of Commodity Prices."
//!
//! # See Also
//!
//! - [`CommodityForward`](crate::commodity::commodity_forward::CommodityForward) for forwards and futures
//! - [`CommoditySwap`](crate::commodity::commodity_swap::CommoditySwap) for fixed-float swaps
//! - [`CommoditySpotOption`](crate::commodity::commodity_spot_option::CommoditySpotOption) for commodity options

/// Shared business-day averaging helpers for floating legs.
pub(crate) mod averaging;
pub(crate) mod black76_greeks;
mod bumps;
/// Commodity Asian option module.
pub mod commodity_asian_option;
pub mod commodity_forward;
/// Exchange-listed commodity and price-index futures.
pub mod commodity_future;
/// Exchange-listed options on commodity futures.
pub mod commodity_future_option;
/// Commodity option module.
pub mod commodity_spot_option;
/// Commodity spread option module.
pub mod commodity_spread_option;
pub mod commodity_swap;
pub mod commodity_swaption;
/// Market conventions for commodities.
pub(crate) mod conventions;
/// Underlying parameter specs for commodities.
pub(crate) mod underlying;

pub use conventions::CommodityConvention;
pub use underlying::CommodityUnderlyingParams;

pub(crate) use bumps::bump_price_curve_fraction;
