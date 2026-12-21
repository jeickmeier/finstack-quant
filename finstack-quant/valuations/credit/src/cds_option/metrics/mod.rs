//! CDS Option metrics module.
//!
//! Provides metric calculators specific to `CdsOption`, split into focused
//! files. The calculators compose with the shared metrics framework and are
//! registered via `register_cds_option_metrics`.
//!
//! Exposed metrics:
//! - Delta, Gamma, Vega, Theta
//! - CS01 (equivalent running par spread sensitivity)
//! - DV01 (swap-curve quote sensitivity; canonical IR sensitivity)
//! - ParSpread (delivered forward in bp, including front-end loss in CDX market mode)
//! - Implied Volatility
//! - Recovery01, jump to default

pub(crate) mod delta;
mod dv01;
pub(crate) mod gamma;
mod jump_to_default;
mod recovery01;
pub(crate) mod register;

pub(crate) use register::register_cds_option_metrics;
