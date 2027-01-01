//! Barrier option instruments with Reiner-Rubinstein formulas.
//!
//! Barrier options activate (knock-in) or deactivate (knock-out) when the
//! underlying price crosses a predetermined barrier level. Popular for
//! structured products and hedging with reduced premium cost.
//!
//! # Barrier Types
//!
//! - **Up-and-Out**: Deactivated when S > Barrier
//! - **Up-and-In**: Activated when S > Barrier
//! - **Down-and-Out**: Deactivated when S < Barrier
//! - **Down-and-In**: Activated when S < Barrier
//!
//! # Pricing Methods
//!
//! - **Continuous monitoring**: Analytical formulas (Reiner & Rubinstein 1991)
//! - **Discrete monitoring**: Monte Carlo or PDE on explicit observation dates
//! - See [`models::closed_form::barrier_price`](finstack_quant_models::closed_form::barrier_price) for formulas
//!
//! # Monitoring and rebates
//!
//! [`finstack_quant_valuations_core::instruments::Monitoring`] distinguishes continuous monitoring from
//! exact discrete observation dates. GBM continuous monitoring uses a log-Brownian
//! bridge. The Heston QE-M log bridge uses each step's integrated variance,
//! trapezoidal for positive volatility of variance and exact for deterministic
//! variance. Crossing and hit times remain approximations because the bridge
//! omits within-step leverage and variance fluctuations, and deterministic
//! carry can vary nonlinearly with the variance clock. Discrete paths observe
//! only scheduled spots. Rebate Money is the total trade payment.
//!
//! # References
//!
//! - Reiner & Rubinstein (1991) - "Breaking Down the Barriers" `docs/REFERENCES.md#reiner-rubinstein-1991`
//! - Broadie, Glasserman & Kou (1997) - Discrete barrier correction `docs/REFERENCES.md#glasserman-2004-monte-carlo` `docs/REFERENCES.md#broadie-glasserman-kou-1997`
//!
//! # See Also
//!
//! - [`BarrierOption`] for instrument struct
//! - [`finstack_quant_core::types::BarrierType`] for up/down and in/out classification
//! - [`models::closed_form::barrier_price`](finstack_quant_models::closed_form::barrier_price) for pricing

pub(crate) mod metrics;
pub(crate) mod pde_pricer;
pub(crate) mod pricer;
pub(crate) mod types;

pub(crate) mod heston_mc_pricer;

pub use pde_pricer::BarrierOptionPdePricer;
pub use types::{BarrierOption, BarrierOptionBuilder, BarrierPdeConfig, FlatCarryPolicy};
