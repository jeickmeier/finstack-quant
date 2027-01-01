//! Hierarchy dimension specification, issuer tags, policies, and beta rows.

use finstack_quant_core::types::IssuerId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[cfg(doc)]
use crate::credit::calibration::BucketWeighting;

/// Canonical lowercase key used to read a [`HierarchyDimension`] from a tag map.
///
/// - `Rating` → `"rating"`
/// - `Region` → `"region"`
/// - `Sector` → `"sector"`
/// - `Custom(name)` → `name` (the caller-chosen string, used verbatim).
///
/// # Arguments
///
/// * `dim` - Hierarchy dimension whose canonical tag-map key is required;
///   custom dimensions preserve their configured name exactly. The returned
///   borrow is valid for as long as `dim` is.
#[must_use]
pub fn dimension_key(dim: &HierarchyDimension) -> &str {
    match dim {
        HierarchyDimension::Rating => "rating",
        HierarchyDimension::Region => "region",
        HierarchyDimension::Sector => "sector",
        HierarchyDimension::Custom(name) => name.as_str(),
    }
}

/// Per-issuer regression behavior override supplied by the user before calibration.
///
/// This is the *input* override; the *resolved* outcome is [`IssuerBetaMode`].
///
/// - `Auto` — let the calibration decide based on `min_history`.
/// - `ForceIssuerBeta` — always run per-issuer regression regardless of history.
/// - `ForceBucketOnly` — never run per-issuer regression for this issuer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum IssuerBetaOverride {
    /// Let calibration decide based on available history.
    Auto,
    /// Force per-issuer OLS regression even with limited history.
    ForceIssuerBeta,
    /// Suppress per-issuer regression; use bucket average only.
    ForceBucketOnly,
}

/// Resolved regression mode stored in the calibrated artifact.
///
/// A `BucketOnly` issuer uses unit loadings on active factors and has no fit statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum IssuerBetaMode {
    /// Attempt per-issuer OLS. An unavailable fit needs an authorized unit proxy.
    IssuerBeta,
    /// Issuer uses the bucket-average beta (all β = 1.0).
    BucketOnly,
}

/// Calibration policy governing which issuers receive a per-issuer regression.
///
/// - `Dynamic` — apply a minimum-history threshold and honour per-issuer overrides.
/// - `GloballyOff` — every issuer is treated as `BucketOnly`; no per-issuer
///   regression is run.  Useful for simpler factor models or data-sparse periods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum IssuerBetaPolicy {
    /// Regression is gated on a minimum history threshold with per-issuer overrides.
    Dynamic {
        /// Minimum observations in the elected panel space for automatic issuer fitting.
        /// Counts levels or consecutive changes at the chosen frequency. Each fitted
        /// coefficient also requires at least three identifiable paired observations.
        min_history: usize,
        /// Per-issuer overrides that can force or suppress per-issuer regression.
        ///
        /// Keys must identify observed panel issuers. Other observed issuers
        /// use [`IssuerBetaOverride::Auto`].
        overrides: BTreeMap<IssuerId, IssuerBetaOverride>,
    },
    /// Every issuer treated as `BucketOnly`; no per-issuer regression is run.
    GloballyOff,
}

impl IssuerBetaPolicy {
    /// Variant label of this policy: `"dynamic"` or `"globally_off"`.
    ///
    /// The same string tags the policy in its JSON form, so hosts can report
    /// the policy without reading the per-issuer overrides it may carry.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Dynamic { .. } => "dynamic",
            Self::GloballyOff => "globally_off",
        }
    }
}

/// A single level in the credit factor hierarchy.
///
/// Built-in variants (`Rating`, `Region`, `Sector`) have canonical tag keys.
/// `Custom(key)` reads `issuer_tags[key]` for arbitrary user-defined dimensions
/// such as `"Currency"` or `"AssetType"`.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum HierarchyDimension {
    /// Credit rating bucket (e.g. `"IG"`, `"HY"`, `"NR"`).
    Rating,
    /// Geographic region (e.g. `"EU"`, `"NA"`, `"APAC"`).
    Region,
    /// Industry sector (e.g. `"FIN"`, `"ENERGY"`, `"TECH"`).
    Sector,
    /// User-defined dimension reading `issuer_tags[key]`.
    Custom(String),
}

/// Ordered list of hierarchy dimensions, broadest → narrowest.
///
/// The ordering is significant: factor IDs and beta vectors are indexed
/// positionally from level 0 (broadest) to `levels.len()-1` (narrowest).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditHierarchySpec {
    /// Ordered hierarchy levels, broadest first.
    pub levels: Vec<HierarchyDimension>,
}

/// Check whether a single hierarchy key or bucket label is unambiguous.
///
/// # Arguments
///
/// * `s` - Exact case-sensitive tag key or tag value. It must have a nonblank
///   character and must not contain reserved path separators or edge colons.
pub fn valid_segment(s: &str) -> bool {
    !s.trim().is_empty()
        && !s.contains('.')
        && !s.contains("::")
        && !s.starts_with(':')
        && !s.ends_with(':')
}

impl CreditHierarchySpec {
    /// Write the dotted bucket path for an issuer at hierarchy level `k` into
    /// `out`, reusing that buffer across calls.
    ///
    /// Reads the tag value for each dimension in `self.levels[0..=k]` from
    /// `tags` and joins them with `"."`. `out` is cleared on entry and also
    /// cleared when the write fails.
    ///
    /// Returns `false` if `k >= self.levels.len()` or if any tag for
    /// dimensions `0..=k` is missing from `tags`.
    ///
    /// # Arguments
    ///
    /// * `tags` - Issuer taxonomy whose values become the dotted path
    ///   segments, looked up by each level's [`dimension_key`].
    /// * `k` - Zero-based hierarchy level; the path includes dimensions
    ///   `0..=k`.
    /// * `out` - Destination buffer. Cleared before writing; leftover
    ///   contents are discarded on both success and failure.
    #[must_use]
    pub(crate) fn write_bucket_path(&self, tags: &IssuerTags, k: usize, out: &mut String) -> bool {
        out.clear();
        if k >= self.levels.len() {
            return false;
        }
        for (i, dim) in self.levels.iter().take(k + 1).enumerate() {
            let key = dimension_key(dim);
            let Some(value) = tags
                .0
                .get(key)
                .filter(|v| valid_segment(key) && valid_segment(v))
            else {
                out.clear();
                return false;
            };
            if i > 0 {
                out.push('.');
            }
            out.push_str(value);
        }
        true
    }

    /// Build the dotted bucket path for an issuer at hierarchy level `k`.
    ///
    /// Returns `None` if `k >= self.levels.len()` or if any tag for
    /// dimensions `0..=k` is missing from `tags`.
    ///
    /// # Arguments
    ///
    /// * `tags` - Issuer taxonomy whose values become the dotted path
    ///   segments, looked up by each level's [`dimension_key`].
    /// * `k` - Zero-based hierarchy level; the path includes dimensions
    ///   `0..=k`.
    #[must_use]
    pub fn bucket_path(&self, tags: &IssuerTags, k: usize) -> Option<String> {
        let mut out = String::new();
        self.write_bucket_path(tags, k, &mut out).then_some(out)
    }

    /// Build the dotted bucket path for an issuer at every hierarchy level.
    ///
    /// `paths[k]` is the dotted prefix across dimensions `0..=k`.
    ///
    /// # Arguments
    ///
    /// * `tags` - Issuer taxonomy whose values become the dotted path
    ///   segments, looked up by each level's [`dimension_key`].
    ///
    /// # Errors
    ///
    /// Returns the [`dimension_key`] of the first level whose tag is missing
    /// from `tags`.
    pub(crate) fn bucket_paths(&self, tags: &IssuerTags) -> Result<Vec<String>, String> {
        let mut paths = Vec::with_capacity(self.levels.len());
        let mut path_buf = String::new();
        for (k, dim) in self.levels.iter().enumerate() {
            let key = dimension_key(dim);
            let Some(value) = tags
                .0
                .get(key)
                .filter(|v| valid_segment(key) && valid_segment(v))
            else {
                return Err(key.to_owned());
            };
            if k > 0 {
                path_buf.push('.');
            }
            path_buf.push_str(value);
            paths.push(path_buf.clone());
        }
        Ok(paths)
    }
}

/// Flat key-value taxonomy tags for an issuer.
///
/// Uses `BTreeMap` so that serialization is deterministic and two artifacts
/// built from identical inputs produce byte-identical JSON.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct IssuerTags(pub BTreeMap<String, String>);

/// Factor beta loadings for a single issuer.
///
/// `pc` is the loading on the generic (PC) factor.
/// `levels[i]` is the loading on the bucket factor at hierarchy level `i`.
///
/// Consult the ordered loading decisions for provenance. A fitted zero
/// and a skipped hierarchy level both have zero systematic exposure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IssuerBetas {
    /// Beta on the generic credit PC factor.
    pub pc: f64,
    /// Betas on each hierarchy-level factor, in spec order.
    pub levels: Vec<f64>,
}

/// How a published loading was selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BetaSource {
    /// Aligned centered regression, before optional shrinkage.
    Fitted,
    /// Explicit BucketOnly election.
    Elected,
    /// Inactive level skipped during the peel.
    Folded,
    /// Explicitly authorized replacement for an unidentified regression.
    UnitProxy,
    /// Externally authored model with no calibration claim.
    Supplied,
}

/// One loading selection in generic-then-hierarchy order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoadingDecision {
    /// Origin of the applied coefficient.
    pub source: BetaSource,
    /// Available fit pairs, zero for decisions without a regression sample.
    pub aligned_count: usize,
    /// Centered OLS slope before shrinkage, present only for a fit.
    pub raw_slope: Option<f64>,
    /// Final dimensionless factor coefficient.
    pub applied: f64,
    /// Identification failure for an authorized unit proxy.
    pub reason: Option<String>,
}

impl LoadingDecision {
    pub(crate) fn fixed(source: BetaSource, applied: f64) -> Self {
        Self {
            source,
            aligned_count: 0,
            raw_slope: None,
            applied,
            reason: None,
        }
    }
}

impl IssuerBetas {
    /// Record externally authored loadings in generic-then-level order.
    #[must_use]
    pub fn supplied_loadings(&self) -> Vec<LoadingDecision> {
        std::iter::once(self.pc)
            .chain(self.levels.iter().copied())
            .map(|v| LoadingDecision::fixed(BetaSource::Supplied, v))
            .collect()
    }
}

/// Explicit authorization to include a previously uncalibrated issuer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IssuerProxy {
    /// Complete hierarchy assignment for the proxy.
    pub tags: IssuerTags,
    /// Finite applied loadings on the declared factor basis.
    pub betas: IssuerBetas,
    /// Nonblank provenance of the authorization.
    pub source: String,
    /// Sourced positive spread duration in years, required for DTS snapshots.
    pub spread_duration: Option<f64>,
}

impl IssuerProxy {
    /// A proxy has no fitted zeros. Each zero bucket loading elects a fold
    /// in both the snapshot peel and assignment evidence.
    pub(crate) fn folds(&self) -> impl Iterator<Item = bool> + '_ {
        self.betas.levels.iter().map(|&beta| beta == 0.0)
    }

    pub(crate) fn valid_for(&self, hierarchy: &CreditHierarchySpec) -> bool {
        !self.source.trim().is_empty()
            && self
                .spread_duration
                .is_none_or(|d| d.is_finite() && d > 0.0)
            && self.betas.levels.len() == hierarchy.levels.len()
            && self.betas.pc.is_finite()
            && self.betas.levels.iter().all(|x| x.is_finite())
            && hierarchy.bucket_paths(&self.tags).is_ok()
    }
}

/// Reason the issuer cannot supply an independent residual volatility estimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ResidualUnavailable {
    /// The issuer's own active singleton factor mechanically removed its residual.
    Singleton,
    /// The aligned residual series contains fewer than two usable changes.
    InsufficientHistory,
}

/// Source provenance of an issuer's idiosyncratic vol estimate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum AdderVolSource {
    /// Estimated from the issuer's own residual history.
    FromHistory,
    /// Proxied from the peer-bucket distribution.
    BucketPeerProxy {
        /// Dotted bucket path used as proxy (e.g. `"IG.EU.FIN"`).
        peer_bucket: String,
        /// Number of issuers with measured, non-overridden history in the bucket.
        #[schemars(range(min = 2))]
        eligible_count: usize,
        /// Why the issuer did not qualify for a history estimate.
        reason: ResidualUnavailable,
    },
    /// Caller-authorized global proxy after exhausting eligible buckets.
    GlobalPeerProxy {
        /// Number of issuers with measured, non-overridden history in the pool.
        #[schemars(range(min = 2))]
        eligible_count: usize,
        /// Why the issuer did not qualify for a history estimate.
        reason: ResidualUnavailable,
    },
    /// Supplied directly by the caller at calibration time.
    CallerSupplied,
}

/// Regression quality statistics for a single issuer.
///
/// Only present for `IssuerBeta` mode; `None` for `BucketOnly`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FitQuality {
    /// Application R², one minus the ratio of residual squared errors to centered
    /// response sum of squares. It can be negative. A constant response reports zero.
    pub r_squared: f64,
    /// Root mean square of the applied through-origin peel residual
    /// `y − β x` in basis points in the selected peel space. At a bucket,
    /// `x` is its inclusive factor, even though fitting excludes this issuer.
    pub residual_std: f64,
    /// Number of aligned observations used in the regression.
    pub n_obs: usize,
}

/// Per-issuer beta row in the calibrated artifact.
///
/// Rows are stored sorted by `issuer_id` for wire stability: two calibrations
/// on identical inputs serialize to byte-identical JSON regardless of
/// iteration order inside the calibration loop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IssuerBetaRow {
    /// Unique issuer identifier (e.g. LEI or internal code).
    pub issuer_id: IssuerId,
    /// Taxonomy tags used to assign the issuer to hierarchy buckets.
    pub tags: IssuerTags,
    /// Resolved regression mode for this issuer.
    pub mode: IssuerBetaMode,
    /// Applied loadings after optional shrinkage. Folded levels have zero
    /// loading, and active `BucketOnly` factors have unit loading. Fitted
    /// level slopes use centered OLS against the **leave-one-out** bucket
    /// mean. The peel subtracts the applied loading times the **inclusive**
    /// factor, retaining any intercept in the residual.
    pub betas: IssuerBetas,
    /// Applied loading decisions, generic first and then one per hierarchy level.
    pub loadings: Vec<LoadingDecision>,
    /// Value of the issuer's idiosyncratic adder at `as_of` (carry component).
    pub adder_at_anchor: f64,
    /// Annualized idiosyncratic spread volatility in bp per square root year.
    pub adder_vol_annualized: f64,
    /// Provenance of `adder_vol_annualized`.
    pub adder_vol_source: AdderVolSource,
    /// PC-regression fit statistics; `None` when `mode == BucketOnly`.
    pub fit_quality: Option<FitQuality>,
    /// Per-level regression fit statistics, aligned with `betas.levels`.
    ///
    /// `Some` where a per-level OLS fit ran (`IssuerBeta` mode, level not
    /// folded, regressor not degenerate); `None` otherwise. Empty for
    /// `BucketOnly` rows.
    pub level_fit_quality: Vec<Option<FitQuality>>,
    /// Option-adjusted spread duration in **years** used for DTS weights.
    ///
    /// Calibration persists the caller-supplied duration. Decompose rebuilds
    /// `DTS = spread_duration × current_spread_bp` when the artifact was
    /// calibrated with [`BucketWeighting::Dts`].
    /// DTS requires a positive duration. Equal weights preserve a supplied
    /// duration and report `None` when no duration was observed.
    pub spread_duration: Option<f64>,
}

impl IssuerBetaRow {
    /// Return issuer residual spread variance in bp² over the selected horizon.
    ///
    /// The annual variance uses the same binary64 precision as the stored
    /// issuer state, including subnormals. A standalone loading row can
    /// also represent an annual square outside binary64 when its final
    /// horizon variance is representable. A credit model always requires
    /// representable annual state.
    ///
    /// # Arguments
    ///
    /// * `years` - Finite, nonnegative year fraction on the same basis as
    ///   systematic covariance. Zero gives zero residual variance.
    ///
    /// # Errors
    ///
    /// Rejects negative or nonfinite inputs and a nonzero result outside
    /// the finite binary64 range.
    pub fn residual_variance(&self, years: f64) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::{
            math::scaled::ScaledFloat, validation::validate_f64_non_negative,
        };
        validate_f64_non_negative(self.adder_vol_annualized, "annual issuer volatility")?;
        validate_f64_non_negative(years, "credit horizon_years")?;
        // Materialize the annual square before scaling. Keeping the extra
        // significant bits of a subnormal square would create a different
        // risk basis from the annual state published by the model.
        let square = self.adder_vol_annualized * self.adder_vol_annualized;
        let annual = if square.is_finite() && (square != 0.0 || self.adder_vol_annualized == 0.0) {
            ScaledFloat::new(square)
        } else {
            let vol = ScaledFloat::new(self.adder_vol_annualized);
            vol.mul_scaled(vol)
        };
        annual.mul_scaled(ScaledFloat::new(years)).checked_value()
    }

    /// Check the information carried by matching rows even when no
    /// calibration recipe is available to replay.
    pub(crate) fn matching_loadings_valid(&self) -> bool {
        let depth = self.betas.levels.len();
        self.loadings.len() == depth + 1
            && (self.level_fit_quality.is_empty() || self.level_fit_quality.len() == depth)
            && std::iter::once(&self.betas.pc)
                .chain(&self.betas.levels)
                .zip(&self.loadings)
                .enumerate()
                .all(|(i, (&beta, decision))| {
                    if !beta.is_finite() || beta.to_bits() != decision.applied.to_bits() {
                        return false;
                    }
                    // A supplied row still has to honor its declared mode.
                    // Only a recorded fold permits zero in BucketOnly mode.
                    if self.mode == IssuerBetaMode::BucketOnly {
                        let expected = if decision.source == BetaSource::Folded {
                            0.0_f64
                        } else {
                            1.0_f64
                        };
                        if beta.to_bits() != expected.to_bits() {
                            return false;
                        }
                    }
                    let quality = if i == 0 {
                        self.fit_quality.as_ref()
                    } else {
                        self.level_fit_quality.get(i - 1).and_then(Option::as_ref)
                    };
                    if decision.source != BetaSource::Fitted && quality.is_some() {
                        return false;
                    }
                    match decision.source {
                        BetaSource::Supplied => {
                            decision == &LoadingDecision::fixed(BetaSource::Supplied, beta)
                        }
                        BetaSource::Folded => {
                            i > 0 && decision == &LoadingDecision::fixed(BetaSource::Folded, 0.0)
                        }
                        BetaSource::Elected => {
                            self.mode == IssuerBetaMode::BucketOnly
                                && decision == &LoadingDecision::fixed(BetaSource::Elected, 1.0)
                        }
                        BetaSource::Fitted => {
                            self.mode == IssuerBetaMode::IssuerBeta
                                && decision.reason.is_none()
                                && decision.raw_slope.is_some_and(f64::is_finite)
                                && decision.aligned_count >= 3
                                && quality.is_some_and(|q| {
                                    q.n_obs == decision.aligned_count
                                        && q.r_squared.is_finite()
                                        && q.r_squared <= 1.0
                                        && q.residual_std.is_finite()
                                        && q.residual_std >= 0.0
                                })
                        }
                        BetaSource::UnitProxy => {
                            self.mode == IssuerBetaMode::IssuerBeta
                                && beta.to_bits() == 1.0_f64.to_bits()
                                && decision.raw_slope.is_none()
                                && decision
                                    .reason
                                    .as_ref()
                                    .is_some_and(|s| !s.trim().is_empty())
                        }
                    }
                })
    }

    pub(crate) fn validate_loadings(
        &self,
        settings: Option<&crate::credit::calibration::CreditCalibrationConfig>,
        folded: &[bool],
    ) -> finstack_quant_core::Result<()> {
        let invalid = || {
            finstack_quant_core::Error::Validation(format!(
                "inconsistent loading decisions for {}",
                self.issuer_id
            ))
        };
        if !self.matching_loadings_valid() || folded.len() != self.betas.levels.len() {
            return Err(invalid());
        }
        for (i, decision) in self.loadings.iter().enumerate() {
            let skipped = i > 0 && folded[i - 1];
            let Some(config) = settings else {
                let expected = if skipped {
                    BetaSource::Folded
                } else {
                    BetaSource::Supplied
                };
                if decision.source != expected {
                    return Err(invalid());
                }
                continue;
            };
            if skipped != (decision.source == BetaSource::Folded)
                || decision.source == BetaSource::Supplied
                || (decision.source == BetaSource::UnitProxy && !config.allow_unit_beta_proxy)
                || decision.raw_slope.is_some_and(|raw| {
                    config.beta_shrinkage.apply(raw).to_bits() != decision.applied.to_bits()
                })
            {
                return Err(invalid());
            }
        }
        Ok(())
    }
}
