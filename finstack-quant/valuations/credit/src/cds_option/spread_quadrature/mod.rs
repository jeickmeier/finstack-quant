//! Spread quadrature with a dated clean CDS anchor and fixed exercise cash.
//!
//! Survival, coupon accrual, settlement and default cash flows enter the
//! forward target and the contractual spread strike. The dated model
//! also reprices those legs at each simulated spread. See CREDIT-15 and CREDIT-16.

mod engine;
pub(super) mod forward;
#[cfg(test)]
mod tests;

pub(super) use engine::{Exercise, forward_par_at_expiry_bp, npv_raw, theta};
pub use engine::{ForwardCdsContext, calibrate_lognormal_mean, price_with_calibrated_mean};
pub(crate) use forward::prepare;
