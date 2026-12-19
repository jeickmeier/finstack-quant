//! Canonical calibrated credit factor model artifact, diagnostics, and validation.

use super::correlation::FactorCorrelationMatrix;
use super::spec::{
    CreditHierarchySpec, HierarchyDimension, IssuerBetaMode, IssuerBetaPolicy, IssuerBetaRow,
    dimension_key,
};
use crate::credit::calibration::{BucketWeighting, PanelFrequency, PanelSpace, VolModelChoice};
use crate::{FactorId, FactorModelConfig};
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::IssuerId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Sole supported credit-factor-model contract marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum CreditFactorModelSchema {
    /// Canonical v1 credit factor model.
    #[serde(rename = "finstack_quant.credit_factor_model/1")]
    CreditFactorModel,
}

impl CreditFactorModelSchema {
    /// The exact marker required by every persisted credit factor model.
    pub const CURRENT: Self = Self::CreditFactorModel;

    /// Return the exact namespaced persistence marker.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        "finstack_quant.credit_factor_model/1"
    }
}

// Date range (no DateRange exists yet in finstack-quant-core)

/// A closed calendar-date interval `[start, end]`.
///
/// Used to record the history window consumed by calibration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DateRange {
    /// First date of the window (inclusive).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start: Date,
    /// Last date of the window (inclusive).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end: Date,
}

/// Factor level values for a single hierarchy level at the calibration anchor date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LevelAnchor {
    /// Zero-based index of this level in [`CreditHierarchySpec::levels`].
    pub level_index: usize,
    /// Dimension identifier for this level.
    pub dimension: HierarchyDimension,
    /// Factor level values keyed by dotted bucket path (e.g. `"IG.EU.FIN"`).
    ///
    /// `BTreeMap` for deterministic serialization order.
    pub values: BTreeMap<String, f64>,
}

/// Snapshot of all factor levels at the calibration anchor date.
///
/// Used as the carry term in attribution: `L(t) = L_anchor + ΔL(t)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LevelsAtAnchor {
    /// Value of the generic PC factor at `as_of`.
    pub pc: f64,
    /// Per-level anchor values in hierarchy spec order.
    pub by_level: Vec<LevelAnchor>,
}

/// Volatility model for a systematic factor or an issuer's idiosyncratic adder.
///
/// The `Sample` variant stores a single variance estimate; `Ewma` additionally
/// persists the smoothing parameter used at calibration time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum VolModel {
    /// Simple sample-variance estimate.
    Sample {
        /// Annualized variance estimate.
        variance: f64,
    },
    /// RiskMetrics exponentially weighted moving-average estimate.
    ///
    /// Persists the calibrated annualized variance; the smoothing parameter λ
    /// is recorded once, in the calibration config
    /// (`VolModelChoice::Ewma { lambda }`).
    ///
    /// # References
    ///
    /// - Longerstaey, J., & Spencer, M. (1996). *RiskMetrics — Technical
    ///   Document* (4th ed.). J.P. Morgan/Reuters. §5.2. `docs/REFERENCES.md#jpmorgan1996RiskMetrics`
    Ewma {
        /// Annualized one-step-ahead variance forecast.
        variance: f64,
    },
}

/// Complete vol state for all factors and all issuers at the calibration date.
///
/// Records unregularized per-factor variance estimates and drives per-issuer
/// idiosyncratic volatility forecasts. Systematic covariance forecasts scale
/// the calibrated covariance, preserving the selected covariance estimator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VolState {
    /// EWMA or sample vol model for each systematic factor.
    ///
    /// Keys are factor IDs from [`crate::FactorModelConfig`].
    /// `BTreeMap` for deterministic serialization order.
    pub factors: BTreeMap<FactorId, VolModel>,
    /// Idiosyncratic vol model for each issuer.
    ///
    /// `BTreeMap` for deterministic serialization order.
    pub idiosyncratic: BTreeMap<IssuerId, VolModel>,
}

/// Embedded time-series of factor **moves in bp**.
///
/// These are the official series for rebuilding vol/correlation and for
/// historical-simulation factor P&L. Every date is a real observation
/// (no `None → 0.0` holes). Under [`PanelSpace::Returns`]
/// the stored values are already period moves; under
/// [`PanelSpace::Levels`]
/// they are peeled levels and must be first-differenced before vol or P&L.
///
/// `BTreeMap<FactorId, Vec<f64>>` for deterministic serialization. All value
/// vectors must have the same length as `dates`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorHistories {
    /// Ordered sequence of observation dates (aligned with value vectors).
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub dates: Vec<Date>,
    /// Factor return series keyed by factor ID.
    ///
    /// Each vector must have `dates.len()` entries.
    pub values: BTreeMap<FactorId, Vec<f64>>,
}

/// Record of a single fold-up event during calibration.
///
/// Fold-up means **omit the sparse child factor** and set `β_k = 0` at that
/// level. The issuer already sits in the parent bucket, so its residual
/// continues to contribute to the parent mean. This is not a re-tagging of
/// the issuer into a different leaf.
///
/// # Where the folded risk lands
///
/// No factor is re-assigned: the variation the sparse bucket's factor would
/// have carried stays in each member's residual and flows into the
/// per-issuer **adder** (idiosyncratic) vol. Members of the same folded
/// bucket therefore share a common component that Σ represents as
/// *uncorrelated* idiosyncratic risk — holding several names from one folded
/// bucket overstates diversification for that component. Lower the level's
/// [`BucketSizeThresholds`][crate::credit::calibration::BucketSizeThresholds]
/// entry if that correlation materially matters for a thin bucket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FoldUpRecord {
    /// Issuer that was folded up.
    pub issuer_id: IssuerId,
    /// Hierarchy level at which the fold-up occurred.
    pub level_index: usize,
    /// Bucket path before the fold-up (e.g. `"IG.EU.FIN"`).
    pub original_bucket: String,
    /// Deepest surviving ancestor bucket path (e.g. `"IG.EU"`), recorded for
    /// diagnostics only. The member's risk is **not** re-assigned to this
    /// bucket's factor — the parent level was already peeled at `k − 1`; the
    /// sparse bucket's own variation moves into the issuer adder instead.
    pub folded_to: String,
    /// Human-readable reason for the fold-up (e.g. `"fewer than 5 issuers"`).
    pub reason: String,
}

/// Provenance, PSD repair metrics, and pre-regularization diagnostics for covariance estimation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovarianceCalibrationDiagnostics {
    /// Elected covariance strategy (`"diagonal"`, `"full_sample_repaired"`, `"ridge"`, or `"ledoit_wolf"`).
    pub strategy: String,
    /// Number of aligned bp-change observations used to estimate covariance and variances.
    pub observation_count: usize,
    /// Date span `(first_move_date, last_move_date)` of the aligned bp-change panel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation_span: Option<DateRange>,
    /// Annualization multiplier applied once (`252.0`, `12.0`, or `4.0`).
    pub annualization_factor: f64,
    /// Marginal variance estimator selected on the panel.
    pub vol_model: VolModelChoice,
    /// Whether nearest-correlation PSD projection ran on the sample correlation matrix.
    pub repair_applied: bool,
    /// Actual Frobenius projection distance `||rho_repaired - rho_raw||_F` when projection ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repair_distance: Option<f64>,
    /// Configured maximum allowed Frobenius projection distance for repair strategies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_repair_distance: Option<f64>,
    /// Estimated Ledoit–Wolf shrinkage intensity `delta*` in `[0, 1]`, when `strategy == "ledoit_wolf"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shrinkage_intensity: Option<f64>,
    /// Sample (or repaired) Pearson correlation before diagonal ridge addition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_ridge_correlation: Option<FactorCorrelationMatrix>,
    /// Standalone annualized marginal factor variances (`Sample` or `Ewma`) for diagnostics.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub standalone_factor_variances: BTreeMap<FactorId, f64>,
}

/// Structured diagnostics attached to every calibrated artifact.
///
/// Consumers can programmatically check coverage (e.g. "≥ 95 % of buckets
/// had ≥ 5 issuers") without parsing free-form log messages.
///
/// This struct omits `#[serde(deny_unknown_fields)]` to allow additive
/// diagnostic fields in future calibration versions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CreditCalibrationDiagnostics {
    /// Count of resolved [`IssuerBetaMode`] values.
    ///
    /// Keys are `"issuer_beta"` and `"bucket_only"`.
    pub mode_counts: BTreeMap<String, usize>,
    /// One entry per hierarchy level: `BTreeMap<bucket_path, member_count>`.
    /// Counts every issuer assigned to the bucket regardless of
    /// [`IssuerBetaMode`]; the same full-membership count gates fold-up.
    pub bucket_sizes_per_level: Vec<BTreeMap<String, usize>>,
    /// Log of all fold-up events triggered by insufficient bucket coverage.
    ///
    /// **Load-bearing, not purely diagnostic:**
    /// [`decompose_levels`][crate::credit::decomposition::decompose_levels]
    /// reads these records to reconstruct which `(issuer, level)` pairs were
    /// folded during calibration. Stripping or editing them changes
    /// decomposition results.
    pub fold_ups: Vec<FoldUpRecord>,
    /// Optional histogram of per-issuer R² values (bucketed as string ranges).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r_squared_histogram: Option<BTreeMap<String, usize>>,
    /// Canonical tag taxonomy observed during calibration.
    ///
    /// Keys are dimension names (e.g. `"rating"`, `"region"`, `"sector"`);
    /// values are the set of distinct observed tag values.
    pub tag_taxonomy: BTreeMap<String, BTreeSet<String>>,
    /// Covariance assembly diagnostics, repair distance, and estimator metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covariance: Option<CovarianceCalibrationDiagnostics>,
}

/// Reference to the generic (PC) time series used as the first factor.
///
/// Values are not stored here; they live in
/// [`FactorHistories`] under the key `"credit::generic"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenericFactorSpec {
    /// Human-readable name for the generic factor (e.g. `"CDX IG 5Y"`).
    pub name: String,
    /// Caller's time-series identifier, used to look up the input data.
    pub series_id: String,
}

/// Fully self-contained credit factor model artifact.
///
/// Produced by offline monthly calibration and loaded at startup by attribution,
/// risk, and vol-forecast consumers. JSON serialization is deterministic:
/// `serde_json::to_string` followed by `serde_json::from_str` must produce a
/// byte-identical round-trip.
///
/// # Schema version
///
/// [`schema`][Self::schema] is deserialized as an exact v1 marker.
///
/// # Determinism
///
/// Two `CreditFactorModel` values constructed from identical inputs serialize
/// to byte-identical JSON. This relies on:
/// - [`issuer_betas`][Self::issuer_betas] sorted by `issuer_id`.
/// - All maps using `BTreeMap`.
/// - [`crate::FactorModelConfig`] respecting its own factor ordering.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditFactorModel {
    /// Exact namespaced v1 schema marker.
    pub schema: CreditFactorModelSchema,
    /// Calibration anchor date (`as_of`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// History window consumed by calibration.
    pub calibration_window: DateRange,
    /// Beta regression policy used during calibration.
    pub policy: IssuerBetaPolicy,
    /// Reference to the generic PC factor series.
    pub generic_factor: GenericFactorSpec,
    /// Ordered hierarchy specification (broadest → narrowest).
    pub hierarchy: CreditHierarchySpec,
    /// Regular observation frequency used to annualize variance (`252`/`12`/`4`).
    pub panel_frequency: PanelFrequency,
    /// Whether calibration peeled a return panel or a raw level panel.
    pub use_returns_or_levels: PanelSpace,
    /// Bucket-mean weighting used at calibration and required at decompose.
    ///
    /// [`BucketWeighting::Equal`] artifacts must not be DTS-weighted at
    /// decompose; [`BucketWeighting::Dts`] artifacts rebuild weights from
    /// persisted [`IssuerBetaRow::spread_duration`] × current spread (bp).
    pub bucket_weighting: BucketWeighting,
    /// Existing factor-model config (factors, covariance, matching).
    pub config: FactorModelConfig,
    /// Per-issuer beta rows, sorted by `issuer_id` for wire stability.
    pub issuer_betas: Vec<IssuerBetaRow>,
    /// Factor level values at the calibration anchor date.
    pub anchor_state: LevelsAtAnchor,
    /// Correlation estimate derived from the authoritative covariance matrix.
    ///
    /// Both `static_correlation` and `vol_state.factors` reflect the final
    /// `config.covariance` (including after ridge or Ledoit-Wolf shrinkage).
    /// Zero-variance axes map to `None`. Diagnostic `pre_ridge_correlation`
    /// and `standalone_factor_variances` are preserved separately in
    /// `diagnostics.covariance`.
    pub static_correlation: FactorCorrelationMatrix,
    /// Factor variances derived from `config.covariance` and issuer residual
    /// variances at the anchor date.
    ///
    /// `vol_state.factors` mirrors the diagonal of `config.covariance`;
    /// standalone pre-regularization Sample/EWMA factor variances are recorded
    /// in `diagnostics.covariance.standalone_factor_variances`.
    pub vol_state: VolState,
    /// Embedded factor histories (recommended for self-contained artifacts).
    ///
    /// `None` indicates an externally-referenced history store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor_histories: Option<FactorHistories>,
    /// Structured calibration diagnostics for programmatic coverage checks.
    pub diagnostics: CreditCalibrationDiagnostics,
}

// Nested attribution payloads must pass the same checks as standalone artifacts.
#[derive(Deserialize)]
#[serde(remote = "CreditFactorModel", deny_unknown_fields)]
struct CreditFactorModelWire {
    schema: CreditFactorModelSchema,
    as_of: Date,
    calibration_window: DateRange,
    policy: IssuerBetaPolicy,
    generic_factor: GenericFactorSpec,
    hierarchy: CreditHierarchySpec,
    panel_frequency: PanelFrequency,
    use_returns_or_levels: PanelSpace,
    bucket_weighting: BucketWeighting,
    config: FactorModelConfig,
    issuer_betas: Vec<IssuerBetaRow>,
    anchor_state: LevelsAtAnchor,
    static_correlation: FactorCorrelationMatrix,
    vol_state: VolState,
    #[serde(default)]
    factor_histories: Option<FactorHistories>,
    diagnostics: CreditCalibrationDiagnostics,
}

impl<'de> Deserialize<'de> for CreditFactorModel {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let model = CreditFactorModelWire::deserialize(deserializer)?;
        model.validate().map_err(serde::de::Error::custom)?;
        Ok(model)
    }
}

impl CreditFactorModel {
    /// Names of the hierarchy levels, broadest first.
    ///
    /// Each name is the level's [`dimension_key`] (`"rating"`, `"region"`,
    /// `"sector"` or a custom dimension's own key), so it matches the serde
    /// form of [`HierarchyDimension`], the issuer-tag keys and the level
    /// dimensions in every serialized artifact.
    #[must_use]
    pub fn level_names(&self) -> Vec<String> {
        self.hierarchy
            .levels
            .iter()
            .map(|level| dimension_key(level).to_owned())
            .collect()
    }

    /// Identifiers of the calibrated issuers, in issuer-beta row order.
    #[must_use]
    pub fn issuer_ids(&self) -> Vec<String> {
        self.issuer_betas
            .iter()
            .map(|row| row.issuer_id.as_str().to_owned())
            .collect()
    }

    /// Identifiers of the factors, in covariance order.
    #[must_use]
    pub fn factor_ids(&self) -> Vec<String> {
        self.config
            .factors
            .iter()
            .map(|factor| factor.id.to_string())
            .collect()
    }

    /// Deserialize and validate a credit-factor-model artifact from JSON.
    ///
    /// Runs the serde shape checks (including the exact `schema` marker and
    /// `deny_unknown_fields`) and then [`Self::validate`].
    ///
    /// # Arguments
    ///
    /// * `json` - Complete JSON encoding of a credit factor model, as produced
    ///   by [`Self::to_json`] or the calibrator.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the JSON is
    /// malformed, does not match the artifact shape, or fails
    /// [`Self::validate`].
    pub fn from_json(json: &str) -> finstack_quant_core::Result<Self> {
        serde_json::from_str(json).map_err(|error| {
            finstack_quant_core::Error::Validation(format!(
                "invalid CreditFactorModel JSON: {error}"
            ))
        })
    }

    /// Serialize the artifact to compact canonical JSON.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if serialization
    /// fails.
    pub fn to_json(&self) -> finstack_quant_core::Result<String> {
        serde_json::to_string(self).map_err(|error| {
            finstack_quant_core::Error::Validation(format!(
                "cannot serialize CreditFactorModel: {error}"
            ))
        })
    }

    pub(crate) fn annual_issuer_variance(
        &self,
        issuer: &IssuerId,
    ) -> finstack_quant_core::Result<f64> {
        match self.vol_state.idiosyncratic.get(issuer) {
            Some(VolModel::Sample { variance } | VolModel::Ewma { variance }) => Ok(*variance),
            None => Err(finstack_quant_core::Error::Validation(format!(
                "no idiosyncratic vol model for issuer {issuer}"
            ))),
        }
    }

    /// Annual issuer variances in bp² must agree in calibration and portfolio risk.
    pub(crate) fn validate_annual_basis(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::Error;
        for credit in self.config.matching.credit_configs() {
            if credit.horizon_years.to_bits() != 1.0_f64.to_bits() {
                return Err(Error::Validation(
                    "credit forecast requires annual calibration".into(),
                ));
            }
            if credit.issuer_betas != self.issuer_betas || credit.hierarchy != self.hierarchy {
                return Err(Error::Validation(
                    "credit forecast matching rows disagree with calibration".into(),
                ));
            }
        }
        let residuals = &self.vol_state.idiosyncratic;
        if residuals.len() != self.issuer_betas.len() {
            return Err(Error::Validation(
                "credit issuer variance keys disagree with calibration".into(),
            ));
        }
        for row in &self.issuer_betas {
            let issuer = &row.issuer_id;
            let annual = self.annual_issuer_variance(issuer)?;
            if !annual.is_finite()
                || row.adder_vol_annualized < 0.0
                || annual.to_bits() != row.adder_vol_annualized.powi(2).to_bits()
            {
                return Err(Error::Validation(format!(
                    "issuer {issuer} annual residual variance disagrees with calibrated volatility"
                )));
            }
        }
        Ok(())
    }

    /// Validate the credit model artifact before use.
    ///
    /// # Errors
    ///
    /// Returns `Err` when:
    /// - A credit matching horizon is not one year, or issuer rows and annual variances disagree.
    /// - `issuer_betas` contains duplicate `issuer_id` values.
    /// - `hierarchy.levels` contains duplicate dimension names.
    /// - any issuer tag value used by a hierarchy dimension contains `'.'`
    ///   (reserved as the bucket-path separator; a dotted value corrupts
    ///   factor identity).
    /// - `factor_histories` has vectors of inconsistent length.
    /// - `static_correlation` fails structural checks (shape, diagonal, symmetry, duplicate IDs).
    /// - the matching config can emit a factor ID not declared in
    ///   `config.factors` (see [`crate::FactorModelConfig::validate`]) — such
    ///   a factor would silently contribute zero risk at lookup time.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        // Duplicate hierarchy dimension keys. Dedup on `dimension_key` — the
        // exact key used to read tags at runtime — so `Rating` and
        // `Custom("rating")` collide here just as they do at lookup time
        // (both read `tags["rating"]`, i.e. the same information twice).
        let mut seen_dims: BTreeSet<&str> = BTreeSet::new();
        for dim in &self.hierarchy.levels {
            let key = dimension_key(dim);
            if !seen_dims.insert(key) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CreditFactorModel: duplicate hierarchy dimension key {key:?}"
                )));
            }
        }

        // Single pass over `issuer_betas` checking:
        // 1. Unique `issuer_id` entries.
        // 2. Tag values used by hierarchy dimensions omit `'.'` (reserved as
        //    the bucket-path separator).
        // 3. `BucketOnly` rows keep conventional loadings (`1.0`, or `0.0` for
        //    folded levels).
        let mut seen_issuers: BTreeSet<&IssuerId> = BTreeSet::new();
        for row in &self.issuer_betas {
            if !seen_issuers.insert(&row.issuer_id) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CreditFactorModel: duplicate issuer_id {:?}",
                    row.issuer_id.as_str()
                )));
            }
            for dim in &self.hierarchy.levels {
                let key = dimension_key(dim);
                if let Some(v) = row.tags.0.get(key)
                    && v.contains('.')
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CreditFactorModel: issuer {:?} tag {key:?} = {v:?} contains '.', \
                             which is reserved as the bucket-path separator",
                        row.issuer_id.as_str()
                    )));
                }
            }
            if row.mode == IssuerBetaMode::BucketOnly {
                let pc_ok = (row.betas.pc - 1.0).abs() < 1e-12;
                let levels_ok = row
                    .betas
                    .levels
                    .iter()
                    .all(|b| b.abs() < 1e-12 || (b - 1.0).abs() < 1e-12);
                if !pc_ok || !levels_ok {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CreditFactorModel: BucketOnly issuer {:?} has non-conventional \
                         betas (pc = {}, levels = {:?}); BucketOnly betas must be 1.0 \
                         (or 0.0 for folded levels)",
                        row.issuer_id.as_str(),
                        row.betas.pc,
                        row.betas.levels
                    )));
                }
            }
        }

        // Static correlation structural re-check and parity against authoritative covariance
        self.static_correlation.check_structure()?;

        // Every factor ID the matcher can emit must exist in config.factors;
        // an undeclared factor would silently contribute zero risk at
        // covariance-lookup time.
        self.config.validate()?;
        self.validate_annual_basis()?;

        let expected_corr = FactorCorrelationMatrix::from_covariance(&self.config.covariance)?;
        if expected_corr.factor_ids != self.static_correlation.factor_ids {
            return Err(finstack_quant_core::Error::Validation(
                "CreditFactorModel: static_correlation factor_ids disagree with config.covariance"
                    .to_string(),
            ));
        }
        for (i, (exp_row, got_row)) in expected_corr
            .data
            .iter()
            .zip(&self.static_correlation.data)
            .enumerate()
        {
            for (j, (&exp, &got)) in exp_row.iter().zip(got_row).enumerate() {
                match (exp, got) {
                    (Some(e), Some(g)) if (e - g).abs() <= 1e-9 => {}
                    (None, None) => {}
                    _ => {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "CreditFactorModel: static_correlation[{i}][{j}] = {got:?} disagrees with config.covariance ({exp:?})"
                        )));
                    }
                }
            }
        }

        if let Some(cov_diag) = &self.diagnostics.covariance {
            if !cov_diag.annualization_factor.is_finite() || cov_diag.annualization_factor <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "CreditFactorModel: diagnostics.covariance annualization_factor must be positive finite"
                        .to_string(),
                ));
            }
            if let Some(dist) = cov_diag.repair_distance {
                if !dist.is_finite() || dist < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "CreditFactorModel: diagnostics.covariance repair_distance must be finite non-negative"
                            .to_string(),
                    ));
                }
                if let Some(cap) = cov_diag.max_repair_distance
                    && dist > cap
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CreditFactorModel: diagnostics.covariance repair_distance {dist} exceeds max_repair_distance {cap}"
                    )));
                }
            }
            if let Some(pre_ridge) = &cov_diag.pre_ridge_correlation {
                pre_ridge.check_structure()?;
            }
        }

        // The static correlation and vol-state factor universes must agree
        // with `config.factors`; otherwise unknown IDs silently zero risk.
        let declared: BTreeSet<&FactorId> = self.config.factors.iter().map(|f| &f.id).collect();
        let check_ids = |label: &str, ids: BTreeSet<&FactorId>| {
            if ids != declared {
                let missing: Vec<&str> =
                    declared.difference(&ids).map(|fid| fid.as_str()).collect();
                let extra: Vec<&str> = ids.difference(&declared).map(|fid| fid.as_str()).collect();
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CreditFactorModel: {label} factor ids do not match config.factors \
                     (missing: {missing:?}, undeclared: {extra:?})"
                )));
            }
            Ok(())
        };
        check_ids(
            "static_correlation",
            self.static_correlation.factor_ids.iter().collect(),
        )?;
        check_ids("vol_state.factors", self.vol_state.factors.keys().collect())?;
        for (i, fid) in self.config.covariance.factor_ids().iter().enumerate() {
            let cov_var = self.config.covariance.variance_at(i);
            let stored_var = match self.vol_state.factors.get(fid) {
                Some(VolModel::Sample { variance } | VolModel::Ewma { variance }) => *variance,
                None => {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CreditFactorModel: vol_state.factors missing factor {fid}"
                    )));
                }
            };
            if !stored_var.is_finite()
                || (stored_var - cov_var).abs() > 1e-9 * (1.0 + cov_var.abs())
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CreditFactorModel: vol_state.factors[{fid}] = {stored_var} disagrees with config.covariance diagonal ({cov_var})"
                )));
            }
        }

        // Factor histories length consistency
        if let Some(hist) = &self.factor_histories {
            let expected = hist.dates.len();
            for (fid, vals) in &hist.values {
                if vals.len() != expected {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CreditFactorModel: factor_histories[{fid}] has {} entries, expected {expected}",
                        vals.len()
                    )));
                }
            }
        }

        Ok(())
    }
}
