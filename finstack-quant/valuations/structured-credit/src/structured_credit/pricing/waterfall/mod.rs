//! Waterfall execution functions for structured credit instruments.
//!
//! This module contains pure functions for executing waterfall distributions.
//! All type definitions are in `types::waterfall`.

mod allocation;
pub(crate) mod execute;
mod payments;
#[cfg(test)]
mod tests;

pub(crate) use execute::{
    WaterfallContext, WaterfallCoverageParams, build_tranche_index, evaluate_waterfall_coverage,
    execute_waterfall, special_serviced_balance,
};
pub(crate) use payments::{SeniorFeeInputs, interest_claim_caps, senior_fee_accrual};
