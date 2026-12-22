//! Date-level cashflow emission for the build pipeline.
//!
//! Submodules: `coupons`, `amortization`, `fees`, and `balances`. Each
//! `emit_*_on` function pushes the flows for one date into the build state;
//! the pipeline posts coupon capitalization before scheduled principal movements.

mod amortization;
mod balances;
mod coupons;
mod fees;

pub(super) use coupons::project_coupon_period_rates;
pub(crate) use coupons::{
    PeriodCouponSummary, ProjectedPeriodRate, ResolvedFloatMarket, emit_fixed_coupons_on,
    emit_float_coupons_on,
};

pub(super) use amortization::{AmortizationContext, emit_amortization_on};
pub(crate) use amortization::{GENERATED_PRINCIPAL_SCALE, generated_principal};

pub(crate) use fees::ProjectedFeeSegment;
pub(super) use fees::emit_fees_on;

use balances::accrual_context_state;
pub(crate) use balances::post_modelled_principal;
