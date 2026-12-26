//! Date-level cashflow emission for the build pipeline.
//!
//! Submodules: `coupons`, `amortization`, `fees`, and `balances`. Each emitter
//! pushes the flows for one date into the build state; the pipeline posts coupon
//! capitalization before scheduled principal movements.

mod amortization;
mod balances;
mod coupons;
mod fees;

pub(super) use coupons::{Coupon, IndexSource, emit_coupon, project_coupons};
pub(crate) use coupons::{ProjectedCoupons, ProjectedPeriodRate};

pub(super) use amortization::{AmortizationContext, emit_amortization_on};
pub(crate) use amortization::{GENERATED_PRINCIPAL_SCALE, generated_principal};

pub(crate) use fees::ProjectedFeeSegment;
pub(super) use fees::emit_fees_on;

pub(crate) use balances::post_modelled_principal;
