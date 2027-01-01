//! Convertible pricing on a binomial equity lattice, with two credit models.
//!
//! Both models:
//! 1. Use `CashFlowBuilder` for coupons, principal and PIK balances.
//! 2. Handle call/put provisions and various conversion policies.
//! 3. Retain earned coupons once on conversion, discounted to actual payment.
//!
//! They differ in how issuer credit enters:
//! - `tree` (the default): the stock jumps to zero on default,
//!   surviving claims are discounted and recovery of live principal is paid.
//! - `tsiveriotis_fernandes`: no default event; the cash-only part
//!   of the bond is discounted at the risk-free rate plus the credit spread.
//!
//! The OAS metric prices on the second lattice with one constant spread in place
//! of the hazard curve.
//!
//! Public API:
//! - `price_convertible_bond`: Present value on the default `tree`
//! - `calculate_convertible_greeks`: Default-tree Greeks and price (central differences)
//! - `calculate_parity`: Equity parity ratio
//! - `calculate_accrued_interest`: Accrued coupon interest at settlement
//! - `convertible_spot_ladder`: Price, delta, parity, premium and regime across share prices

mod credit_tree;
pub(crate) mod engine;
mod exercise_level;
mod soft_call;
pub(crate) mod spot_ladder;
mod tree_pricer;
mod valuator;

#[cfg(test)]
pub(crate) use engine::DEFAULT_CONVERTIBLE_TREE_STEPS;
#[cfg(test)]
pub(crate) use engine::calculate_accrued_interest_with_ex_dates;
#[cfg(test)]
pub(crate) use engine::compute_conversion_value;
pub(crate) use engine::{
    ConvertibleModel, build_convertible_schedule, calculate_accrued_interest,
    calculate_convertible_greeks, calculate_convertible_greeks_with_model, calculate_parity,
    compute_conversion_value_as_of, crr_domain_lower_bound, crr_max_hazard_shift, price_bond_floor,
    price_convertible_bond, price_convertible_bond_held, price_convertible_bond_with_model,
    price_convertible_bond_with_model_raw, recoverable_principal, settlement_date,
    settlement_dirty_price,
};
pub(crate) use tree_pricer::{ConvertibleTreePricer, ConvertibleTsiveriotisFernandesPricer};

#[cfg(test)]
use engine::prepare_for_pricing;
#[cfg(test)]
use valuator::ConvertibleBondValuator;

#[cfg(test)]
mod tests;
