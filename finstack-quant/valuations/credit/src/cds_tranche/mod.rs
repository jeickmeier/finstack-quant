//! CDS tranche instruments with base correlation and multiple copula models.
//!
//! CDS tranches (synthetic CDO tranches) provide leveraged credit exposure
//! to specific slices of the default distribution. Pricing supports multiple
//! copula models including Gaussian, Student-t, Random Factor Loading, and
//! Multi-factor, selected through
//! [`CdsTranchePricer::with_copula`](crate::cds_tranche::CdsTranchePricer::with_copula).
//!
//! # Tranche Structure
//!
//! A tranche covers losses between attachment and detachment points:
//! - **Attachment**: Lower loss threshold (e.g., 3%)
//! - **Detachment**: Upper loss threshold (e.g., 7%)
//! - **Tranche notional**: Detachment - Attachment
//!
//! Example tranches on CDX.IG:
//! - **Equity**: 0-3% (first loss)
//! - **Mezzanine**: 3-7%, 7-10%, 10-15%
//! - **Senior**: 15-30%
//! - **Super senior**: 30-100%
//!
//! # Copula Models
//!
//! ## One-Factor Gaussian
//!
//! Default correlation modeled via single systematic factor:
//!
//! ```text
//! Asset value = √ρ · Z + √(1-ρ) · εᵢ
//! ```
//!
//! where ρ is base correlation, Z is common factor, εᵢ is idiosyncratic.
//!
//! ## Student-t Copula
//!
//! Captures tail dependence - joint extreme defaults more likely than
//! Gaussian predicts. Use for stress testing or when market implies
//! high correlation during stress.
//!
//! ## Random Factor Loading (RFL)
//!
//! Stochastic correlation - correlation itself is random, typically
//! higher in stressed markets. Important for senior tranches.
//!
//! ## Shared Two-Factor Gaussian
//!
//! Both common factors apply to the whole pool. Rotating them into the
//! shared loading direction preserves the one-pool expectation.
//!
//! # Base correlation
//!
//! Strike-specific correlations are used literally at the contractual
//! maturity. Each daily loss and recovery projection must respect the
//! original tranche width and the remaining outstanding principal.
//!
//! # References
//!
//! - Li, D. X. (2000). "On Default Correlation: A Copula Function Approach."
//!   *Journal of Fixed Income*, 9(4), 43-54. `docs/REFERENCES.md#li-2000-gaussian-copula`
//!
//! - Andersen, L., & Sidenius, J. (2005). "Extensions to the Gaussian Copula:
//!   Random Recovery and Random Factor Loadings." *Journal of Credit Risk*. `docs/REFERENCES.md#li-2000-gaussian-copula` `docs/REFERENCES.md#andersen-sidenius-2005-rfl`
//!
//! - Laurent, J.-P., & Gregory, J. (2005). "Basket Default Swaps, CDOs and
//!   Factor Copulas." *Journal of Risk*, 7(4), 103-122. `docs/REFERENCES.md#laurent-gregory-2005-factor-copulas`
//!
//! - O'Kane, D. (2008). *Modelling Single-name and Multi-name Credit Derivatives*.
//!   Wiley Finance. Chapter 9: Synthetic CDO Valuation. `docs/REFERENCES.md#o-kane-2008`
//!
//! # See Also
//!
//! - [`CdsTranche`] for instrument struct
//! - [`finstack_quant_valuations_core::instruments::PayReceive`] for buyer (`Pay`) vs seller (`Receive`)
//! - [`finstack_quant_models::correlation`] for copula model implementations
//! - Base correlation calibration via plan-driven `calibration::api`

mod basis;
mod claims;
mod settlement;
pub use basis::{TrancheCopula, TrancheCreditEvent};
pub use claims::*;
pub use settlement::*;
pub(crate) mod metrics;
pub(crate) mod parameters;
pub(crate) mod pricing;
mod schedule;
pub use schedule::{TrancheSchedule, TrancheSlice, TrancheTerms};
mod types;

pub use parameters::CdsTrancheParams;
pub use types::{CdsTranche, CdsTrancheBuilder};

pub use pricing::pool_loss::{
    PoolLossDistribution, PoolLossParams, expected_pool_loss, pool_loss_distribution,
};
pub use pricing::prepared::{PreparedTranche, TrancheClose, TrancheProjection};
pub use pricing::pricer::{CdsTranchePricer, ProjectedDiscountedRow};
pub use pricing::sensitivities::TrancheQuote;
pub use pricing::work::TrancheWork;
