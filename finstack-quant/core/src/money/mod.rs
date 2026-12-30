//! Money primitives and FX conversion utilities.
//!
//! This module provides:
//! - `Money` – a currency-tagged monetary amount with safe arithmetic
//! - `fx` – foreign-exchange interfaces and helpers used by conversions
//!
//! Arithmetic refuses to mix currencies unless converted explicitly using an
//! `FxProvider` (`fx::FxProvider`). Rounding follows per-currency scale with configurable
//! policies via [`crate::config`].
//!
//! # Examples
//! ```rust
//! use finstack_quant_core::money::Money;
//! use finstack_quant_core::currency::Currency;
//! # fn main() -> finstack_quant_core::Result<()> {
//!
//! let gross = Money::new(125.25, Currency::USD).expect("valid money fixture");
//! let tax = Money::new(10.00, Currency::USD).expect("valid money fixture");
//! let total = gross.checked_add(tax)?;
//! assert_eq!(format!("{}", total), "USD 135.25");
//! # Ok(())
//! # }
//! ```
//!
//! [`Money::new`][crate::money::Money::new] preserves the raw finite amount
//! without rounding — internal pricing math relies on retained precision. Use
//! [`Money::new_with_config`][crate::money::Money::new_with_config] for
//! ingest-scale rounding (only where `cfg.get_ingest_scale(currency)` has an override,
//! with the explicitly selected mode), or [`Money::round`][crate::money::Money::round]
//! for financial rounding to an explicit scale and mode.
/// Submodule for FX interfaces.
pub mod fx;

pub(crate) mod rounding;
mod types;

pub use types::{FormatOpts, Money};

#[cfg(test)]
mod tests;
