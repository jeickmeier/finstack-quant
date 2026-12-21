//! Position-level liquidity and execution estimates.
//!
//! Roll estimates relative spread from transaction returns. Amihud uses
//! cash turnover, while the Kyle proxy uses quantities and an explicit price.
//! An exogenous full-spread stress adjusts an existing loss-negative VaR.
//! Execution models report uniform impact costs and score bucketed inventory.
//! Liquidation horizons use caller-supplied capacity and tier policy.
//!
//! ```
//! use finstack_quant_models::liquidity::{lvar_bangia, roll_effective_spread};
//! # fn main() -> finstack_quant_core::Result<()> {
//! let returns = [0.01, -0.01, 0.01, -0.01];
//! let spread = roll_effective_spread(&returns)?.expect("bid-ask bounce");
//! let result = lvar_bangia(-1000.0, 100_000.0, spread)?;
//! assert_eq!(result.lvar_ratio(), Some(2.0));
//! # Ok(())
//! # }
//! ```

mod almgren_chriss;
mod estimators;
mod history;
mod impact;
mod kyle;
mod lvar;
mod types;

use crate::invalid_input;

pub use types::{
    LiquidationHorizon, LiquidityProfile, LiquidityTier, SpreadVolatility, days_to_liquidate,
    liquidation_table, liquidity_tier,
};

pub use estimators::{amihud_illiquidity, roll_effective_spread};

pub use history::{TradingLiquidity, trading_liquidity};

pub use lvar::{LvarBangiaScalar, lvar_bangia, lvar_bangia_from_return_var, lvar_bangia_table};

pub use almgren_chriss::AlmgrenChrissModel;
pub use impact::{ExecutionTrajectory, ImpactEstimate, TradeParams};
pub use kyle::{KyleLambdaModel, kyle_volume_proxy};

#[cfg(test)]
mod tests;
