//! Credit and Funding Valuation Adjustments (CVA, DVA, FVA).
//!
//! Implements unilateral CVA, DVA (debit valuation adjustment), FVA (funding
//! valuation adjustment), and bilateral XVA for OTC derivative portfolios.
//!
//! # Mathematical Framework
//!
//! **Unilateral CVA** — expected loss from counterparty default:
//!
//! ```text
//! CVA = (1 - R) × Σᵢ EPE_mid(tᵢ) × [S(tᵢ₋₁) - S(tᵢ)] × DF_mid(tᵢ)
//! ```
//!
//! **DVA** — expected gain from own default (mirror of CVA using ENE):
//!
//! ```text
//! DVA = (1 - R_own) × Σᵢ ENE_mid(tᵢ) × [S_own(tᵢ₋₁) - S_own(tᵢ)] × DF_mid(tᵢ)
//! ```
//!
//! [`crate::xva::cva::compute_bilateral_xva`] and the unilateral
//! [`crate::xva::cva::compute_dva`] integrate the supplied ENE as is. Posted
//! initial margin is not deducted; a collateral-aware exposure profile must
//! already reflect it.
//!
//! **FVA** — funding cost/benefit on uncollateralized exposure:
//!
//! ```text
//! FVA = Σᵢ [EPE_mid(tᵢ) × s_f⁺ - ENE_mid(tᵢ) × s_f⁻] × DF_mid(tᵢ) × Δtᵢ
//! ```
//!
//! **MVA** — funding cost of posted initial margin (see [`crate::xva::mva`]):
//!
//! ```text
//! MVA = ∫ s_im(t) × E[IM(t)] × DF(t) × S_own(t) × S_cp(t) dt
//! ```
//!
//! integrated over the merged dated IM and funding-spread knot grid by
//! sampling each curve on its own clock and applying exact 3-point
//! Gauss-Legendre quadrature to the degree-5 product of linearly interpolated
//! factors on each interval (`S_cp ≡ 1` in standalone `compute_mva`).
//!
//! **Total XVA** = CVA − DVA + FVA + MVA
//!
//! For CVA, DVA, and FVA, `EPE_mid`, `ENE_mid`, and `DF_mid` are averaged
//! over consecutive time points for O(Δt²) convergence.
//!
//! Notation:
//! - `R`, `R_own` = recovery rates (counterparty, own)
//! - `EPE(t)` = expected positive exposure at time `t`
//! - `ENE(t)` = expected negative exposure at time `t`
//! - `S(t)`, `S_own(t)` = survival probabilities (counterparty, own)
//! - `DF(t)` = risk-free discount factor at time `t`
//! - `s_f⁺`, `s_f⁻` = funding spread (cost) and funding benefit spread
//!
//! # References
//!
//! - Gregory XVA Challenge: `docs/REFERENCES.md#gregory-xva-challenge`
//! - Green XVA: `docs/REFERENCES.md#green-xva`

mod calculator;
#[cfg(test)]
mod tests;

pub use calculator::{compute_bilateral_xva, compute_cva, compute_dva, compute_fva};
