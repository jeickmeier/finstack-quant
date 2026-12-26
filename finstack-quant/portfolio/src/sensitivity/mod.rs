//! Factor sensitivity engines and the portfolio-keyed sensitivity entry points.
//!
//! Hosts the engines that consume `&dyn Instrument` and bump-and-reprice
//! against a `MarketContext`:
//!
//! - `DeltaBasedEngine`: linear sensitivity via finite-difference bumps.
//! - `FullRepricingEngine`: P&L profile across a symmetric scenario grid.
//!
//! The engines return [`finstack_quant_factor::SensitivityMatrix`]; its one
//! wire form is [`SensitivityMatrixJson`],
//! shared by both hosts in both directions.
//!
//! [`compute_factor_sensitivities`] and [`compute_pnl_profiles`] run those
//! engines over a [`crate::Portfolio`] (rows in position order, weighted by
//! `Position::scale_factor`, reported in `portfolio.base_currency`).

mod compute;
mod credit;
mod delta_engine;
mod json;
mod repricing_engine;
mod routing;

pub(crate) use compute::portfolio_rows;
pub use compute::{compute_factor_sensitivities, compute_pnl_profiles};
pub(crate) use credit::{bump_credit_spreads, shift_credit_curves};
pub(crate) use delta_engine::DeltaBasedEngine;
pub(crate) use delta_engine::bump_factor_market;
pub(crate) use json::DEFAULT_PNL_SCENARIO_POINTS;
pub use json::SensitivityMatrixJson;
pub use repricing_engine::FactorPnlProfile;
pub(crate) use repricing_engine::FullRepricingEngine;
pub(crate) use routing::{exact_factor_market_keys, factor_bump};
