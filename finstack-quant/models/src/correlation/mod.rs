//! Shared correlation infrastructure for credit modeling.
//!
//! This module provides reusable correlation models used across credit instruments:
//! - CDS tranche pricing
//! - Structured credit (ABS/CLO/CMBS/RMBS)
//! - Portfolio credit risk
//!
//! # Components
//!
//! - [`Copula`] / [`CopulaSpec`]: Copula models for default correlation (Gaussian, Student-t, RFL, Multi-factor)
//! - [`RecoveryModel`] / [`RecoverySpec`]: Recovery rate models (constant, market-correlated)
//! - [`LatentFactorSpec`]: Factor models for correlated behavior
//! - [`simulate_portfolio_loss`]: Monte Carlo portfolio loss distribution
//!
//! Joint probability utilities (`CorrelatedBernoulli`, `correlation_bounds`)
//! live in [`finstack_quant_core::math::probability`];
//! matrix helpers (`validate_correlation_matrix`, `nearest_correlation`,
//! `cholesky_correlation`) live in [`finstack_quant_core::math::linalg`].
//! [`Error`] / [`Result`] are models-owned: they wrap core matrix failures and
//! add credit-domain variants (volatilities, recovery, Student-t df).
//!
//! # Conventions
//!
//! - Probabilities, correlations, and recovery rates are quoted in decimals.
//! - Flattened correlation matrices use row-major ordering.
//! - Latent-factor inputs are standard-normal or Student-t realizations, depending
//!   on the concrete model.
//!
//! # References
//!
//! - Gaussian copula background: `docs/REFERENCES.md#li-2000-gaussian-copula`
//!
//! - Student-t copula background: `docs/REFERENCES.md#demarta-mcneil-2005-t-copula` `docs/REFERENCES.md#mcneil-frey-embrechts-qrm`
//!
//! - Factor-model and portfolio-risk context: `docs/REFERENCES.md#meucci-risk-and-asset-allocation`
//!

mod copula;
mod error;
mod latent_factor;
mod portfolio_loss;
mod recovery;

pub use copula::gaussian::GaussianCopula;
pub use copula::random_factor_loading::RandomFactorLoadingCopula;
pub use copula::spec::{
    ConditionalDefault, Copula, CopulaSpec, FactorPairIntegrand, PreparedCopula, PreparedMarginal,
};
pub use copula::student_t::StudentTCopula;
pub use copula::two_factor_gaussian::TwoFactorGaussianCopula;
pub use error::{Error, Result};
pub use latent_factor::{
    LatentFactorKind, LatentFactorSpec, LatentMultiFactor, LatentSingleFactor, LatentTwoFactor,
};
pub use portfolio_loss::{
    CreditExposure, MAX_PORTFOLIO_LOSS_PATHS, PortfolioLossConfig, PortfolioLossResult,
    TrancheLossStatistics, simulate_portfolio_loss,
};
pub use recovery::constant::ConstantRecovery;
pub use recovery::correlated::CorrelatedRecovery;
pub use recovery::spec::{RecoveryModel, RecoverySpec};
