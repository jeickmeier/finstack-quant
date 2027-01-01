//! Deterministic calibrator that produces a
//! [`CreditFactorModel`][crate::credit::hierarchy::CreditFactorModel] artifact from
//! complete, aligned issuer-spread histories.
//!
//! # Algorithm overview
//!
//! The calibration is a sequential "peel-the-onion" identical in structure to
//! [`crate::credit::decomposition::decompose_levels`] but operating
//! on a *time series* of issuer spreads rather than a single snapshot:
//!
//! 1. Classify each issuer as `IssuerBeta` or `BucketOnly` based on the
//!    [`IssuerBetaPolicy`][crate::credit::hierarchy::IssuerBetaPolicy] and
//!    per-issuer [`IssuerBetaOverride`][crate::credit::hierarchy::IssuerBetaOverride].
//! 2. Optionally convert the spread panel to a return panel.
//! 3. Inventory hierarchy buckets and fold up under-populated buckets.
//! 4. Apply the generic factor loading. Record the fit, elected unit beta or
//!    explicitly authorized proxy and the reason for its use.
//! 5. Peel hierarchy levels one at a time: cross-sectional bucket means become
//!    bucket factor returns, and `IssuerBeta` issuers fit a per-level β.
//! 6. Estimate remaining issuer risk from an override or qualified residual
//!    changes. Singleton self-peels cannot establish zero risk. When eligible,
//!    use an authorized bucket or global peer mean with its source and count.
//! 7. Anchor every factor's level value at `as_of` using the same peeling logic
//!    on a single observation in level space.
//! 8. Estimate annual marginal variances on aligned bp changes with demeaned
//!    sample variance or normalized finite-window EWMA around zero.
//! 9. Assemble correlation and covariance per
//!    [`CovarianceStrategy`]: `Diagonal` → identity ρ, Σ = diag(σ²); `Ridge` → sample ρ (PSD-repaired
//!    if needed), Σ = D·ρ·D + α·I; `FullSampleRepaired` → sample ρ repaired
//!    to PSD, Σ = D·ρ_repaired·D; `LedoitWolf` → Σ and ρ from the Ledoit-Wolf
//!    identity-target shrinkage estimator on the same complete panel.
//!    Record both active correlation blocks and their Frobenius distance when
//!    projection runs. Publish correlations and marginals from final covariance,
//!    with undefined correlations on zero-variance axes.
//! 10. Assemble [`crate::FactorModelConfig`] with `MatchingConfig::CreditHierarchical`.
//! 11. Build [`CreditCalibrationDiagnostics`][crate::credit::hierarchy::CreditCalibrationDiagnostics]
//!     from the bookkeeping above.
//! 12. Check the assembled artifact's structure. On restoration,
//!     [validation][crate::credit::hierarchy::CreditFactorModel::validate]
//!     replays the calibration from its original inputs and effective choices.
//!
//! # Determinism
//!
//! Every keyed map is a [`std::collections::BTreeMap`] and every iteration order is stable. Two
//! calibrations with the same inputs serialize to byte-identical JSON.
//!
//! # Anchoring
//!
//! The anchoring step (step 7) implements the same math as
//! [`decompose_levels`][crate::credit::decomposition::decompose_levels]
//! using the bucket paths already validated in step 3 because we don't yet have
//! a complete [`CreditFactorModel`][crate::credit::hierarchy::CreditFactorModel]
//! at that point in the pipeline.
//!
//! # Determinism note on OLS
//!
//! The OLS slope `β = Cov(y, x) / Var(x)` is delegated to
//! `finstack_quant_core::math::stats::SimpleLinearFit`, which implements scaled
//! centered estimation with exact rational cancellation recovery and is
//! deterministic for the same input slice.

mod assemble;
mod calibrator;
mod config;
mod inputs;
mod inventory;
mod panel;
mod peel_fit;
mod statistics;
mod validation;

pub use calibrator::CreditCalibrator;
pub use config::{
    BetaShrinkage, BucketSizeThresholds, BucketWeighting, CorrelationRepairConfig,
    CovarianceStrategy, CreditCalibrationConfig, PanelFrequency, PanelSpace, VolModelChoice,
};
pub use inputs::{CreditCalibrationInputs, GenericFactorSeries, HistoryPanel, IssuerTagPanel};

#[cfg(test)]
pub(crate) use tests::monthly_config;

#[cfg(test)]
mod tests;
