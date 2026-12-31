//! Core CDS pricing engine and helpers.
//!
//! Provides deterministic valuation for Credit Default Swaps (CDS) with
//! support for ISDA-style premium schedules, accrual-on-default, and
//! ISDA Standard Model integration for the protection leg.
//!
//! The engine exposes present value calculations for the protection and
//! premium legs, par spread, risky annuity, and PV01/CS01. Heavy numerics are
//! kept here to isolate pricing policy from instrument data shapes.
//!
//! # Par Spread Calculation
//!
//! Displayed par is protection PV divided by the selected running annuity.
//! All four conventions include accrual on default. Only `BloombergCdswClean`
//! subtracts the accrued rebate. `BloombergCdswCleanFullPremium` quotes
//! the full annuity while keeping clean valuation, so its displayed par
//! can differ from the zero-upfront coupon. Both dirty conventions use the
//! full annuity. The scheduled-only risky annuity is a separate diagnostic.
//!
//! # Day Count Convention Handling
//!
//! The CDS pricer uses **multiple day count conventions** for different purposes,
//! following market standard practice:
//!
//! | Calculation | Day Count Source | Rationale |
//! |-------------|------------------|-----------|
//! | **Accrual fraction** | Instrument premium leg (`premium.day_count`) | ACT/360 for NA, ACT/365F for Asia |
//! | **Survival time axis** | Hazard curve (`surv.day_count()`) | Consistent with curve construction |
//! | **Discount time axis** | Discount curve (`disc.day_count()`) | Consistent with yield curve |
//!
//! ## Accrual-on-Default (AoD) Day Count
//!
//! The accrual-on-default calculation uses the **instrument's premium leg day count**
//! for the accrual fraction (the portion of coupon accrued before default), while
//! the default timing within the period uses the **hazard curve's day count** for
//! survival probability interpolation.
//!
//! For most NA CDS (ACT/360 premium on ACT/360 hazard curves), this is identical.
//! For Asian CDS (ACT/365F premium on ACT/360 hazard curves), there can be a small
//! (~1%) difference in AoD contribution. This is the expected behavior as:
//! - The premium accrual represents the contractual payment calculation
//! - The survival probability represents the market's view of default timing
//!
//! ## References
//!
//! - ISDA CDS Standard Model (Markit, 2009) `docs/REFERENCES.md#isda-cds-standard-model`
//! - O'Kane, D. "Modelling Single-name and Multi-name Credit Derivatives" (2008), Chapter 5 `docs/REFERENCES.md#o-kane-2008`
//! - Hull, J.C. & White, A. "Valuing Credit Default Swaps I: No Counterparty Default Risk" `docs/REFERENCES.md#hull-white-2000-cds`

mod conventions;
mod engine;
mod grid_cache;
mod metrics;

#[cfg(test)]
mod tests;

pub(crate) use conventions::settlement_date;
pub(crate) use conventions::validate_hazard_terms;
pub use engine::PreparedCds;
pub(super) use engine::{aod_accrual_bias, aod_tau_remaining};
pub(crate) use engine::{calendar_for, pv_premium_leg, pv_protection_leg, spread_decimal};
pub(crate) use engine::{pv_premium_leg_raw, pv_protection_leg_raw};
pub(crate) use metrics::coupon_accrual;
#[cfg(test)]
pub(crate) use metrics::premium_leg_annuity;
pub(super) use metrics::step_in_accrual;
pub(crate) use metrics::{
    clean_quote_accrual_fraction, coupon_periods, covered_loss, default_payout, jump_to_default,
    npv_full, par_legs, par_spread, premium_cashflow_accruals, risky_annuity, risky_pv01,
    scheduled_pv01, zero_upfront_spread,
};
