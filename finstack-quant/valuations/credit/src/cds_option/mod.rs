//! European payer and receiver options on a CDS or credit index.
//!
//! The dated clean forward uses the protection and premium legs of the
//! delivered CDS, including default accrual and the expiry rebate. Each
//! exercise spread in the dated model reprices those legs at its own
//! fitted flat intensity. Non-knockout indices default to the CDX market
//! convention with a continuous annuity at each simulated spread.
//! The cash target includes expected index front-end protection once.
//! Strike cash is fixed contractually before any market shock.
//!
//! Dated delta hedges the clean delivered forward using matching par-quote
//! shocks. CDX market delta measures exposure to the loss-adjusted forward.
//! Vega measures a one percentage point move in annual model
//! volatility. Daily theta shortens the diffusion clock while
//! retaining all legal dates and recalibrating to the same cash target.

mod estimate;
pub(crate) mod metrics;
#[doc(hidden)]
pub mod pricer;
#[doc(hidden)]
pub mod spread_quadrature;

mod outcome;
mod strike;
mod types;

pub use outcome::CdsOptionOutcome;
pub use strike::CdsOptionStrike;
pub use types::{CdsOption, CdsOptionBuilder, CdsOptionSpreadModel, ProtectionStartConvention};
