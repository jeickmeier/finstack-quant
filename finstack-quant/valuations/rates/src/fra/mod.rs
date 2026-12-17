//! Forward Rate Agreement (FRA) instruments for forward interest rate contracts.
//!
//! FRAs are OTC contracts that lock in an interest rate for a future period.
//! They are fundamental instruments for hedging interest rate risk and
//! calibrating forward curves in the multi-curve framework.
//!
//! # FRA Structure
//!
//! - **Trade date**: When contract is entered
//! - **Fixing date**: When reference rate is observed
//! - **Start date**: Beginning of interest period
//! - **End date**: End of interest period
//! - **Fixed rate**: Agreed FRA rate
//! - **Notional**: Contract size
//!
//! # Pricing
//!
//! A receive-fixed FRA pays one net cashflow at the adjusted start date S.
//! The pay-fixed side has the opposite sign.
//!
//! ```text
//! Cash = N × τ × (K - F) / (1 + F × τ)
//! PV   = Cash × DF(S) / DF(valuation)
//! ```
//!
//! N is the notional, τ the contractual accrual fraction and K the fixed
//! decimal rate. F is the simple projected rate until the reset is published,
//! then the observed rate. The denominator settles interest in advance.
//! Discount factors use the discount curve's own clock.
//!
//! # Market Conventions
//!
//! FRA naming: "3x6" means a 3-month rate fixing in 3 months — it covers the
//! period from month 3 to month 6 (starts 3 months forward, 3-month tenor)
//!
//! Standard conventions by currency:
//! - **USD**: ACT/360, SOFR-based, T+2 settlement
//! - **EUR**: ACT/360, EURIBOR-based, T+2 settlement
//! - **GBP**: ACT/365, SONIA-based, T+0 settlement
//!
//! # Calibration Role
//!
//! FRAs are used to calibrate forward curves:
//! - Short forward rates (3M-2Y typically)
//! - Bridge between deposits and swaps
//! - Essential for multi-curve construction
//!
//! # See Also
//!
//! - [`ForwardRateAgreement`] for instrument struct
//! - Plan-driven calibration in `calibration::api` (Forward step) for curve construction

pub(crate) mod metrics;
mod types;

pub use types::{ForwardRateAgreement, ForwardRateAgreementBuilder};
