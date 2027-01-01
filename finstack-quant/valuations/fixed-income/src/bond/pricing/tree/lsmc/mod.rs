//! Least-squares Monte Carlo for option-bearing credit-risky bonds.
//!
//! Training and pricing use disjoint Philox seed domains. The regression
//! policy is fitted on standardized rate, hazard, balance, locked-coupon,
//! accrued-interest, and cumulative-distribution state, then frozen before
//! the pricing paths are sampled.
//!
//! Captured pricing paths end at exercise or redemption. Each `put_alternative`
//! event records the holder's floor and each `call_threshold` event reports the
//! issuer's post-put comparison, friction-inclusive threshold (`value`) and
//! proceeds excluding friction (`exercise`). The following decision reports
//! the selected right, or the sole rejected right if the bond stays outstanding.
//!
//! The credit factor is either the default intensity or, at an OAS, the bond's own
//! spread ([`crate::rates_credit::CreditFactor`]). With a default intensity a path
//! integrates default continuously, and promised cash uses survival-weighted
//! discount factors including any constant spread. At an OAS there is no default
//! or recovery. Each `expected_recovery`
//! row pairs recoverable principal with the interval's discounted default weight,
//! so summing amount times factor across all rows recovers path PV. Recovery
//! rows have no single payment instant. Their PV subtotal is `recovery_pv`.
//!
//! Floating PIK changes principal at the economic accrual boundary while cash
//! settles independently on the adjusted payment date. Stochastic floating PIK
//! combined with amortization is rejected: the replay template does not carry
//! canonical runtime amortization targets, so projected repayment amounts would
//! violate remaining-balance targets on sampled paths.

pub(super) mod build;
pub(super) mod engine;
mod observations;
pub(super) mod policy;
mod replay;
pub(super) mod state;
#[cfg(test)]
mod tests;

pub(crate) use engine::{
    BondLsmcConfig, BondLsmcResult, capture_estimators, paired_difference, price_bond_lsmc,
    price_bond_lsmc_held_today,
};
