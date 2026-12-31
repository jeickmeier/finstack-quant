//! Stochastic prepayment models for structured credit.
//!
//! This module provides factor-driven prepayment models that capture:
//! - Interest rate sensitivity (refinancing incentive)
//! - Burnout effects (pool exhaustion)
//! - Correlation with systematic factors
//!
//! # Models
//!
//! - **FactorCorrelatedPrepay**: Base CPR shocked by systematic factor
//! - **RefinancingBurnout**: Full RMBS prepayment model with refi incentive
//! - **RegimeSwitchingPrepay**: Two-state prepayment model
//!
//! # References
//!
//! - Richard, S.F., & Roll, R. (1989). "Prepayments on Fixed-Rate Mortgage-Backed Securities." `docs/REFERENCES.md#richard-roll-1989`
//! - Schwartz, E.S., & Torous, W.N. (1989). "Prepayment and the Valuation of Mortgage-Backed Securities." `docs/REFERENCES.md#schwartz-torous-1989`

mod factor_correlated;
mod refinancing;
mod regime_switching;
pub(crate) mod spec;
pub(crate) mod traits;

pub(crate) use factor_correlated::FactorCorrelatedPrepay;
pub(crate) use refinancing::RefinancingBurnout;
pub(crate) use regime_switching::RegimeSwitchingPrepay;
pub(crate) use traits::StochasticPrepayment;

use super::smm::shocked_smm;
