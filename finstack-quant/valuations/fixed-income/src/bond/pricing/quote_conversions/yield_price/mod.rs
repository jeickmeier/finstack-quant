//! Yield-to-price, day-count timing conventions, and workout-path inversion.

mod conventions;
pub(crate) mod discounting;
#[cfg(test)]
mod tests;
pub(crate) mod workout;

#[cfg(test)]
pub(super) use discounting::df_from_yield;
pub(crate) use discounting::price_from_ytm;
pub(crate) use workout::price_from_ytw;

pub(crate) use conventions::{
    IcmaClock, act365l_flow_times, bond_flow_times, clean_price_from_japanese_simple_yield,
    flow_times, is_moosmuller_applicable, japanese_simple_yield, moosmuller_flow_times,
    street_flow_times,
};
#[cfg(test)]
pub(crate) use discounting::price_from_ytm_timed;
pub(crate) use discounting::{
    moosmuller_anchor_and_k, moosmuller_df, price_from_ytm_timed_with_anchor,
};
pub(crate) use workout::{
    RedemptionBasis, co_minimizing_worst_indices, enumerate_exit_paths, exercise_redemption_amount,
    price_from_i_spread, solve_workout_exits, solve_ytw_from_flows, workout_cashflow_paths,
};
