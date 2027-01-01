//! Snowball / Inverse Floater structured notes.
//!
//! Snowball notes have path-dependent coupons where each period's coupon
//! depends on the previous period's coupon level. Inverse floaters are
//! a simpler variant where the coupon is a direct function of the floating
//! rate without path dependency.
//!
//! # Variants
//!
//! - **Snowball**: `c_i = clamp(c_{i-1} + fixed_rate - floating_rate, floor, cap)` (unit gearing)
//! - **Inverse Floater**: `c_i = clamp(fixed_rate - gearing * floating_rate, floor, cap)`
//!
//! # See Also
//!
//! - [`Snowball`] for instrument definition
//! - [`SnowballVariant`] for variant selection and variant-specific parameters
//! - [`SnowballState`] for seasoned fixing prefixes and snapshots
//! - [`RateNotePeriod`] for explicit fixing/index/accrual/payment schedules

pub(crate) mod metrics;
pub(crate) mod pricer;
pub(crate) mod types;

pub use crate::exotics::hw1f_note::{ObservedCouponFixing, PendingNoteCoupon, RateNotePeriod};
pub use pricer::{SnowballDiscountingPricer, SnowballHw1fMcPricer};
pub use types::{Snowball, SnowballBuilder, SnowballState, SnowballVariant};
