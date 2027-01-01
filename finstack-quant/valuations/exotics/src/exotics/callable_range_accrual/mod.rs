//! Callable Range Accrual - range accrual with Bermudan call provision.
//!
//! Extends the range accrual structure with an issuer call right,
//! creating a more complex pricing problem that requires backward
//! induction (LSMC or trinomial tree with HW1F).
//!
//! # See Also
//!
//! - [`CallableRangeAccrual`] for instrument definition
//! - [`IssuerCallState`] for recorded elapsed issuer call outcomes
//! - [`crate::exotics::range_accrual::RangeAccrual`] for the underlying range accrual leg
//! - [`crate::exotics::BermudanCallProvision`]

pub(crate) mod metrics;
pub(crate) mod pricer;
pub(crate) mod types;

pub use pricer::CallableRangeAccrualPricer;
pub use types::{CallableRangeAccrual, CallableRangeAccrualBuilder, IssuerCallState};
