//! Bond quote engine for mapping between price, yields, and spreads.
//!
//! This module provides a small, opinionated API that takes **one**
//! quote input (price, yield, or spread) and produces a consistent
//! set of derived bond quotes using the existing pricing and metric
//! infrastructure.
//!
//! All spread-style quantities exposed here use **decimal units**:
//! `0.01` corresponds to **100 basis points**.

mod annuity;
mod breakeven_ladder;
mod compute;
mod spread_price;
mod types;
mod workout_ladder;
mod yield_price;

pub use annuity::{
    AswSwapLegSpec, asset_swap_forward_components, fixed_leg_annuity,
    par_rate_and_annuity_from_discount,
};
pub use breakeven_ladder::{BondBreakevenLadder, BondBreakevenRow, bond_breakeven_ladder};
pub use compute::compute_quotes;
pub use spread_price::{price_from_asw_par, price_from_dm, price_from_oas, price_from_z_spread};
pub(crate) use types::ExitCandidate;
pub use types::{BondQuoteSet, YieldCompounding};
pub use workout_ladder::{BondWorkoutLadder, BondWorkoutRow, WorkoutExitKind, bond_workout_ladder};
pub use yield_price::discounting::{df_from_yield, price_from_moosmuller_ytm, price_from_ytm};
pub use yield_price::workout::{price_from_i_spread_on_path, price_from_ytw};

pub(crate) use annuity::{
    AssetSwapTerms, build_asset_swap_terms, build_asset_swap_terms_with_spec, government_par_rate,
    i_spread_horizon, require_asw_principal, swap_par_rate,
};
pub(crate) use compute::{clear_price_driving_overrides, settlement_dirty_from_quote_overrides};
#[cfg(test)]
pub(crate) use spread_price::quoted_workout_path;
pub(crate) use spread_price::{
    BondZSpreadPricingKernel, WorkoutPath, quoted_workout_path_with_dirty, solve_kernel_spread,
};
pub(crate) use workout_ladder::workout_dirty_target;
#[cfg(test)]
pub(crate) use yield_price::price_from_ytm_timed;
pub(crate) use yield_price::{
    IcmaClock, RedemptionBasis, act365l_flow_times, bond_flow_times,
    clean_price_from_japanese_simple_yield, enumerate_exit_paths, exercise_redemption_amount,
    flow_times, is_moosmuller_applicable, japanese_simple_yield, moosmuller_anchor_and_k,
    moosmuller_df, moosmuller_flow_times, price_from_ytm_timed_with_anchor, solve_ytw_from_flows,
    workout_cashflow_paths,
};

#[cfg(test)]
mod tests;
pub(crate) use yield_price::street_flow_times;
