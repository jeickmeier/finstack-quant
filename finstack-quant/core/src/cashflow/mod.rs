//! Cashflow primitives and present value calculations.
//!
//! This module provides foundational types and functions for cashflow analysis,
//! including present value (NPV), internal rate of return (IRR/XIRR), and
//! discounting operations commonly used in fixed income and derivatives pricing.
//!
//! # When to use which API
//!
//! - Use [`crate::cashflow::npv`] when discounting dated cashflows from a
//!   market curve. This is the pricing-oriented path used by most instruments.
//!   **Note:** these exclude flows dated on or before the valuation date
//!   (market-standard pricing semantics).
//! - Use [`crate::cashflow::irr`] for periodic cashflows and
//!   [`xirr`](fn@crate::cashflow::xirr) for dated cashflows when the
//!   unknown quantity is the rate that makes NPV equal to zero.
//!
//! # Components
//!
//! - **Primitives** (`primitives`): Core types (`CashFlow`, `CashFlowAccrual`, `CFKind`)
//! - **Discounting** (`discounting`): Present value calculation with discount curves
//! - **XIRR** (`xirr`): IRR/XIRR metrics for investment analysis
//!
//! # Financial Concepts
//!
//! ## Net Present Value (NPV)
//!
//! The present value of a stream of future cashflows, using discount factors
//! supplied by a market curve. A generic scalar-rate form is:
//! ```text
//! NPV = Σ CF_i / (1 + r)^t_i
//! ```
//!
//! ## Internal Rate of Return (IRR)
//!
//! The discount rate that makes NPV = 0, representing the effective yield
//! of an investment:
//! ```text
//! 0 = Σ CF_i / (1 + IRR)^t_i
//! ```
//!
//! # Examples
//!
//! ## NPV Calculation
//!
//! For NPV with Money-denominated cashflows, use `npv()` with a discount curve:
//!
//! ```rust
//! use finstack_quant_core::cashflow::npv;
//! use finstack_quant_core::money::Money;
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::dates::DayCount;
//! use finstack_quant_core::market_data::term_structures::DiscountCurve;
//! use time::macros::date;
//!
//! let base = date!(2025 - 01 - 01);
//! let cf1 = (date!(2025 - 07 - 01), Money::from((1000_i64, Currency::USD)));
//! let cf2 = (date!(2026 - 01 - 01), Money::from((1000_i64, Currency::USD)));
//!
//! use finstack_quant_core::math::Compounding;
//! use finstack_quant_core::math::interp::{InterpStyle, ExtrapolationPolicy};
//! let curve = DiscountCurve::from_zero_rates(
//!     "EXAMPLE", base, &[(1.0, 0.05)],
//!     Compounding::Periodic(std::num::NonZeroU32::MIN), DayCount::Act365F,
//!     InterpStyle::LogLinear, ExtrapolationPolicy::Extend,
//! )?;
//!
//! let present_value = npv(&curve, base, &[cf1, cf2], false)?;
//! // Annual 5% discounting over 181 and 365 actual days, allowing binary rounding.
//! assert_eq!(present_value.currency(), Currency::USD);
//! assert!((present_value.amount() - 1928.476720255265).abs() < 1e-10);
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```
//!
//! ## IRR Calculation
//!
//! ```rust
//! use finstack_quant_core::cashflow::irr;
//!
//! // Initial investment followed by 4 quarterly returns (20% total return)
//! let cash_flows = vec![-10000.0, 3000.0, 3000.0, 3000.0, 3000.0];
//! let rate = irr(&cash_flows)?;
//! // Positive quarterly IRR from the cashflow polynomial, to solver tolerance.
//! assert!((rate - 0.0771384729520821).abs() < 1e-10);
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```
//!
//! # References
//!
//! - Present value and discounting: `docs/REFERENCES.md#hull-options-futures`
//! - Fixed-income risk and rate interpretation: `docs/REFERENCES.md#tuckman-serrat-fixed-income`
//!

mod discounting;
mod primitives;
#[cfg(test)]
mod tests;
mod xirr;

pub use discounting::{flat_discount_factor, npv, npv_amounts};
pub use primitives::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams, SettlementSource};
pub use xirr::{irr, xirr};
