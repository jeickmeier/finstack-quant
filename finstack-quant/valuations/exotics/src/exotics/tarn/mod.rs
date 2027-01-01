//! Target Redemption Note (TARN) - path-dependent rate exotic.
//!
//! TARNs pay periodic coupons linked to a floating rate until the
//! cumulative coupon reaches a target level, at which point the note
//! redeems at par. The path-dependency from the cumulative coupon
//! knockout precludes closed-form pricing; Monte Carlo simulation
//! under Hull-White 1F is the standard approach.
//!
//! # Structure
//!
//! - **Coupon**: `max(fixed_rate - floating_rate, floor) * accrual_fraction` in exact `Decimal`
//! - **Knockout**: When cumulative coupon reaches target (`>=`), truncate and redeem at par
//! - **Zero target**: Deterministic par redemption at first payment date with zero MC work
//!
//! # See Also
//!
//! - [`Tarn`] for instrument definition
//! - [`TarnState`] for seasoned fixing prefixes and snapshots
//! - [`RateNotePeriod`] for explicit fixing/index/accrual/payment schedules

pub(crate) mod metrics;
pub(crate) mod pricer;
pub(crate) mod types;

pub use crate::exotics::hw1f_note::{ObservedCouponFixing, PendingNoteCoupon, RateNotePeriod};
pub use pricer::TarnPricer;
pub use types::{Tarn, TarnBuilder, TarnState};
