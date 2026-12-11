//! Pricer registry, trait, and dispatch infrastructure.
//!
//! Defines the [`Pricer`] trait, [`PricerRegistry`], and the [`expect_inst`]
//! downcast helper used by all pricer implementations.
//!
//! [`Pricer`]: crate::pricer::Pricer
//! [`PricerRegistry`]: crate::pricer::PricerRegistry
//! [`expect_inst`]: crate::pricer::expect_inst

pub(crate) mod dispatch;
#[cfg(test)]
mod tests;

pub(super) use dispatch::attach_metric_measures;
#[cfg(test)]
pub(super) use dispatch::{Pricer, PricerRegistry, PricingDispatch};
