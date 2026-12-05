//! Date-level cashflow emission for the build pipeline.
//!
//! Submodules: `coupons`, `amortization`, `fees`, and `balances`. Each
//! `emit_*_on` function pushes the flows for one date into the build state;
//! the pipeline posts coupon capitalization before scheduled principal movements.

mod amortization;
mod balances;
mod coupons;
mod fees;

pub(crate) use coupons::{ResolvedFloatMarket, emit_fixed_coupons_on, emit_float_coupons_on};

pub(super) use amortization::emit_amortization_on;

pub(super) use fees::emit_fees_on;

use balances::accrual_context_state;
pub(super) use balances::post_modelled_principal;
