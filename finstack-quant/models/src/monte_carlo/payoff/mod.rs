//! Payoff definitions for Monte Carlo pricing.
//!
//! Start with [`vanilla`] for European call / put, digital, and forward-style
//! payoffs. This module also includes path-dependent payoffs such as Asian,
//! barrier, and lookback contracts.
//!
//! All payoffs return [`finstack_quant_core::money::Money`] for currency safety and
//! are evaluated on a mutable [`crate::monte_carlo::traits::PathState`], which lets them
//! inspect named state variables and record path-level cashflows.
//!
//! # Reading a captured path
//!
//! The event kind determines the units of [`crate::capture::PricingEvent::value`].
//! Exercise, expiry, digital and forward events carry the fixing in price units.
//! Asian and range observations carry the level after each dated multiplier.
//! Equal-time fixings keep their original order. Lookbacks report the running
//! spot extremum, including any bridge sample. Cliquet resets report the
//! locally capped and floored decimal return. Autocallable knock-ins carry
//! the first breached fixing or the historical minimum. Other autocallable
//! events carry money, including the memory balance on missed coupons.
//!
//! A barrier event carries the barrier level. Its step identifies the receiving
//! knot. A timed rebate uses the engine's first-passage time, while a bridge
//! that only determines whether a hit occurred reports the receiving time.
//! Cashflows retain actual signed amounts before any accrual to expiry. A
//! payment date is present when the owner supplied its calendar schedule.

#[macro_use]
pub(super) mod observations;

mod accumulator;
pub mod asian;
pub mod autocallable;
pub mod barrier;
pub mod cliquet;
pub mod lookback;
pub mod range_accrual;
mod state_check;
pub mod vanilla;

use state_check::event_due;
pub(crate) use state_check::{model_value_amount, require_finite_state};

use observations::{record_event, record_settlement};

use state_check::check_currency;

#[cfg(test)]
mod tests;
