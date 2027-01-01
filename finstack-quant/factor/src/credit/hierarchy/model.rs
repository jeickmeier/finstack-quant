//! Canonical calibrated credit factor model artifact, diagnostics, and validation.

use super::correlation::FactorCorrelationMatrix;
#[cfg(doc)]
use super::spec::IssuerBetaMode;
use super::spec::{
    AdderVolSource, CreditHierarchySpec, HierarchyDimension, IssuerBetaPolicy, IssuerBetaRow,
    dimension_key, valid_segment,
};
use crate::credit::calibration::{BucketWeighting, PanelFrequency, PanelSpace, VolModelChoice};
use crate::credit::calibration::{
    CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator,
};
use crate::{FactorId, FactorModelConfig};
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::IssuerId;
use finstack_quant_core::{Error, canonical::content_hash};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, DerefMut};
use std::sync::OnceLock;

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
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    pub start: Date,
    /// Last date of the window (inclusive).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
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
/// Both variants hold annual variance in bp². The source settings record
/// the smoothing parameter of a calibrated EWMA estimate.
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
/// Records the annual variance on the final systematic covariance diagonal
/// and the annual issuer residual variance. Standalone marginal estimates
/// before regularization belong to [`CovarianceCalibrationDiagnostics`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VolState {
    /// Final annual variance in bp² for each systematic factor. The tag records
    /// the elected marginal estimator, even when Ridge or Ledoit-Wolf changes the variance.
    ///
    /// Keys are factor IDs from [`crate::FactorModelConfig`].
    /// `BTreeMap` for deterministic serialization order.
    pub factors: BTreeMap<FactorId, VolModel>,
    /// Idiosyncratic vol model for each issuer.
    ///
    /// `BTreeMap` for deterministic serialization order.
    pub idiosyncratic: BTreeMap<IssuerId, VolModel>,
}

/// Embedded time series of factor levels or moves in bp, in the elected peel space.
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
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_dates")]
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
    /// Immediate parent bucket path (e.g. `"IG.EU"`), recorded for
    /// diagnostics only. The member's risk is **not** re-assigned to this
    /// bucket's factor — the parent level was already peeled at `k − 1` (if
    /// active); the sparse bucket's own variation moves into the issuer adder
    /// instead.
    pub folded_to: String,
    /// Eligible issuer count in this bucket before applying any folds.
    #[schemars(range(min = 1))]
    pub member_count: usize,
    /// Elected minimum for this level, strictly larger than the observed count.
    #[schemars(range(min = 2))]
    pub threshold: usize,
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
    /// Original Pearson block when projection ran, flattened row-major in covariance
    /// order restricted to positive standalone variances. This block failed PSD admission.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_active_correlation: Option<Vec<f64>>,
    /// Admitted nearest-correlation iterate, in the same order as `raw_active_correlation`,
    /// before conversion to covariance or any ridge addition.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repaired_active_correlation: Option<Vec<f64>>,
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
    /// Generic-factor application R² by range, with `(-inf,0.0)` for any negative results.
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

/// Origin of the published issuer rows and covariance.
///
/// A supplied model declares its coefficients directly. Only a replayable
/// calibration may claim fitted loadings or calibrated covariance diagnostics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CreditModelSource {
    /// Directly specified loadings and risk estimates without a fit.
    Supplied,
    /// Version one of the aligned credit calibration method.
    CalibratedV1 {
        /// Effective estimator choices, weighting and proxy authorizations.
        config: Box<CreditCalibrationConfig>,
        /// Original decimal spread observations and dated cross-section.
        inputs: Box<CreditCalibrationInputs>,
        /// Canonical digest of input observations, overrides and effective settings.
        input_id: String,
        /// Canonical digest of the frequency, calendar, observation cut and exact session grid.
        calendar_id: String,
    },
}

impl CreditModelSource {
    pub(crate) fn calibrated(
        config: &CreditCalibrationConfig,
        inputs: CreditCalibrationInputs,
    ) -> finstack_quant_core::Result<Self> {
        let input_id = content_hash(&(config, &inputs))?;
        Ok(Self::CalibratedV1 {
            input_id,
            calendar_id: content_hash(&(
                config.panel_frequency,
                &config.daily_calendar,
                &inputs.history_panel.observation_cut,
                &inputs.history_panel.dates,
            ))?,
            config: Box::new(config.clone()),
            inputs: Box::new(inputs),
        })
    }
}

/// Fully self-contained credit factor model artifact.
///
/// Produced by offline calibration and loaded at startup by attribution,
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
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub struct CreditModelData {
    /// Exact namespaced v1 schema marker.
    pub schema: CreditFactorModelSchema,
    /// Explicit source and calibration replay evidence.
    pub source: CreditModelSource,
    /// Calibration anchor date (`as_of`).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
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
    /// A calibrated source can replay its panel if this derived copy is omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor_histories: Option<FactorHistories>,
    /// Structured calibration diagnostics for programmatic coverage checks.
    pub diagnostics: CreditCalibrationDiagnostics,
}

/// Checked credit model with reusable validation and snapshot identity.
///
/// Calibration and deserialization establish validity. Field access borrows
/// the underlying [`CreditModelData`]. Any mutable borrow, including a nested
/// field edit, invalidates both results before the caller can make changes.
/// Construct supplied models with [`CreditFactorModel::try_from`].
#[derive(Debug, Clone, schemars::JsonSchema)]
#[serde(transparent)]
pub struct CreditFactorModel {
    data: CreditModelData,
    #[serde(skip)]
    verified: OnceLock<finstack_quant_core::Result<()>>,
    #[serde(skip)]
    basis: OnceLock<finstack_quant_core::Result<String>>,
}

impl Serialize for CreditFactorModel {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        self.data.serialize(serializer)
    }
}

impl Deref for CreditFactorModel {
    type Target = CreditModelData;

    fn deref(&self) -> &CreditModelData {
        &self.data
    }
}

impl DerefMut for CreditFactorModel {
    fn deref_mut(&mut self) -> &mut CreditModelData {
        self.verified.take();
        self.basis.take();
        &mut self.data
    }
}

impl TryFrom<CreditModelData> for CreditFactorModel {
    type Error = Error;

    fn try_from(data: CreditModelData) -> Result<Self, Error> {
        let model = Self::new(data);
        model.validate()?;
        Ok(model)
    }
}

// Nested attribution payloads must pass the same checks as standalone artifacts.
impl<'de> Deserialize<'de> for CreditFactorModel {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::try_from(CreditModelData::deserialize(deserializer)?)
            .map_err(serde::de::Error::custom)
    }
}

impl CreditFactorModel {
    fn new(data: CreditModelData) -> Self {
        Self {
            data,
            verified: OnceLock::new(),
            basis: OnceLock::new(),
        }
    }

    // Only the calibrator has just computed all derived fields from source.
    // Manual construction and restoration must replay instead.
    pub(in crate::credit) fn from_calibration(
        data: CreditModelData,
    ) -> finstack_quant_core::Result<Self> {
        let model = Self::new(data);
        model
            .verified
            .get_or_init(|| model.validate_structure())
            .clone()?;
        Ok(model)
    }

    pub(in crate::credit) fn snapshot_basis(&self) -> finstack_quant_core::Result<String> {
        self.validate()?;
        self.basis.get_or_init(|| content_hash(self)).clone()
    }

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
        self.validate()?;
        serde_json::to_string(&self.data).map_err(|error| {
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
    fn validate_annual_basis(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::Error;
        if self.config.horizon_years.to_bits() != 1.0_f64.to_bits() {
            return Err(Error::Validation(
                "credit forecast requires annual calibration".into(),
            ));
        }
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
            if annual.to_bits() != row.residual_variance(1.0)?.to_bits() {
                return Err(Error::Validation(format!(
                    "issuer {issuer} annual residual variance disagrees with calibrated volatility"
                )));
            }
        }
        Ok(())
    }

    /// Validate current model state before financial use.
    ///
    /// Reuse the preceding result until a mutable borrow invalidates it.
    /// For a restored or edited artifact, replay the pinned decimal panel with the
    /// stored settings. This also checks the observation and calendar digests
    /// and all estimated outputs. Supplied rows must declare direct loadings
    /// and annual residuals without claiming a fit.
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
    ///   a factor has no row in the covariance matrix.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.verified
            .get_or_init(|| self.validate_current())
            .clone()
    }

    fn validate_current(&self) -> finstack_quant_core::Result<()> {
        self.validate_structure()?;
        if let CreditModelSource::CalibratedV1 { config, inputs, .. } = &self.source {
            // Fresh calibration performs structural validation, so replay
            // cannot recurse. Compare operative fields, leaving an omitted
            // optional history and separately authorized runtime proxies alone.
            let replay = CreditCalibrator::new((**config).clone()).calibrate((**inputs).clone())?;
            if self.source != replay.source {
                return Err(Error::Validation(
                    "credit calibration input or calendar identity mismatch".into(),
                ));
            }
            if self.as_of != replay.as_of
                || self.calibration_window != replay.calibration_window
                || self.generic_factor != replay.generic_factor
                || self.policy != replay.policy
                || self.panel_frequency != replay.panel_frequency
                || self.use_returns_or_levels != replay.use_returns_or_levels
                || self.bucket_weighting != replay.bucket_weighting
                || self.hierarchy != replay.hierarchy
                || self.issuer_betas != replay.issuer_betas
                || self.anchor_state != replay.anchor_state
                || self.config.factors != replay.config.factors
                || self.config.covariance != replay.config.covariance
                || self.vol_state != replay.vol_state
                || self.static_correlation != replay.static_correlation
                || self.diagnostics != replay.diagnostics
                || self.factor_histories.is_some()
                    && self.factor_histories != replay.factor_histories
            {
                return Err(Error::Validation(
                    "credit model disagrees with its recorded calibration".into(),
                ));
            }
        }
        Ok(())
    }

    fn validate_structure(&self) -> finstack_quant_core::Result<()> {
        let settings = match &self.source {
            CreditModelSource::CalibratedV1 { config, .. } => {
                if !matches!(
                    &self.config.matching,
                    crate::MatchingConfig::CreditHierarchical(credit)
                        if credit.require_issuer_id && credit.dependency_filter == Default::default()
                ) {
                    return Err(Error::Validation(
                        "credit calibration requires a hierarchical matching view".into(),
                    ));
                }
                Some(config.as_ref())
            }
            CreditModelSource::Supplied => None,
        };
        if settings.is_some() != self.diagnostics.covariance.is_some() {
            return Err(Error::Validation(
                "credit covariance diagnostics require a calibrated source".into(),
            ));
        }
        if settings.is_none()
            && (self.diagnostics.r_squared_histogram.is_some()
                || !self.diagnostics.mode_counts.is_empty()
                || !self.diagnostics.bucket_sizes_per_level.is_empty()
                || !self.diagnostics.tag_taxonomy.is_empty())
        {
            return Err(Error::Validation(
                "a supplied credit model cannot claim calibration diagnostics".into(),
            ));
        }
        if self.calibration_window.start > self.calibration_window.end
            || self.calibration_window.end != self.as_of
            || !self.anchor_state.pc.is_finite()
            || self.generic_factor.name.trim().is_empty()
            || self.generic_factor.series_id.trim().is_empty()
        {
            return Err(Error::Validation(
                "invalid credit calibration window, generic factor or anchor".into(),
            ));
        }
        // Attribution accepts either the series alias or credit::generic.
        // A bucket alias or two separate generic axes would double-count one move.
        let series = FactorId::new(self.generic_factor.series_id.as_str());
        if crate::parse_bucket_factor_id(&series).is_some()
            || self
                .config
                .factors
                .iter()
                .filter(|f| f.id == series || f.id.as_str() == crate::CREDIT_GENERIC_FACTOR_ID)
                .count()
                > 1
        {
            return Err(Error::Validation(
                "ambiguous generic credit factor identity".into(),
            ));
        }
        if !self.anchor_state.by_level.is_empty()
            && self.anchor_state.by_level.len() != self.hierarchy.levels.len()
        {
            return Err(Error::Validation(
                "credit anchor hierarchy length mismatch".into(),
            ));
        }
        for (index, level) in self.anchor_state.by_level.iter().enumerate() {
            if level.level_index != index
                || self.hierarchy.levels.get(index) != Some(&level.dimension)
                || level.values.iter().any(|(path, value)| {
                    path.split('.').count() != index + 1
                        || path.split('.').any(|v| !valid_segment(v))
                        || !value.is_finite()
                })
            {
                return Err(Error::Validation(format!(
                    "invalid credit anchor level {index}"
                )));
            }
        }
        let mut thresholds = BTreeMap::new();
        let mut folded = BTreeSet::new();
        for fold in &self.diagnostics.fold_ups {
            if fold.level_index >= self.hierarchy.levels.len()
                || !folded.insert((&fold.issuer_id, fold.level_index))
                || fold.reason.trim().is_empty()
                || fold.member_count == 0
                || fold.member_count >= fold.threshold
                || thresholds
                    .insert(fold.level_index, fold.threshold)
                    .is_some_and(|threshold| threshold != fold.threshold)
            {
                return Err(Error::Validation("invalid credit fold record".into()));
            }
        }
        self.hierarchy.validate_dimensions()?;

        if let Some(pair) = self
            .issuer_betas
            .windows(2)
            .find(|r| r[0].issuer_id >= r[1].issuer_id)
        {
            return Err(Error::Validation(format!(
                "duplicate issuer_id or unsorted rows: {} and {}",
                pair[0].issuer_id, pair[1].issuer_id,
            )));
        }
        // Supplied models lack a calibration recipe. Check the original
        // membership of every level with a recorded fold directly, including
        // all sibling buckets and any members omitted from the fold log.
        let mut counts = BTreeMap::new();
        for &level in thresholds.keys() {
            for row in &self.issuer_betas {
                let path = self
                    .hierarchy
                    .bucket_path(&row.tags, level)
                    .ok_or_else(|| Error::Validation("invalid credit fold membership".into()))?;
                *counts.entry((level, path)).or_insert(0_usize) += 1;
            }
        }
        for fold in &self.diagnostics.fold_ups {
            let i = self
                .issuer_betas
                .binary_search_by(|row| row.issuer_id.cmp(&fold.issuer_id))
                .map_err(|_| Error::Validation("fold references unknown issuer".into()))?;
            let path = self
                .hierarchy
                .bucket_path(&self.issuer_betas[i].tags, fold.level_index);
            if path.as_deref() != Some(&fold.original_bucket)
                || counts.get(&(fold.level_index, fold.original_bucket.clone()))
                    != Some(&fold.member_count)
                || fold
                    .original_bucket
                    .rsplit_once('.')
                    .map_or("<root>", |p| p.0)
                    != fold.folded_to
            {
                return Err(Error::Validation("inconsistent fold path".into()));
            }
        }
        for row in &self.issuer_betas {
            let folds: Vec<bool> = (0..self.hierarchy.levels.len())
                .map(|level| folded.contains(&(&row.issuer_id, level)))
                .collect();
            if row.issuer_id.as_str().trim().is_empty() {
                return Err(Error::Validation("empty issuer identifier".into()));
            }
            let paths = self.hierarchy.bucket_paths(&row.tags).map_err(|key| {
                Error::Validation(format!(
                    "invalid or missing tag {key} for issuer {}",
                    row.issuer_id
                ))
            })?;
            for (&level, &threshold) in &thresholds {
                let count = counts.get(&(level, paths[level].clone()));
                if count.is_none_or(|&n| (n < threshold) != folds[level]) {
                    return Err(Error::Validation(
                        "inconsistent credit fold membership".into(),
                    ));
                }
            }
            row.validate_loadings(settings, &folds)?;
            for (level, anchor) in self.anchor_state.by_level.iter().enumerate() {
                if !folds[level] && !anchor.values.contains_key(&paths[level]) {
                    return Err(Error::Validation(format!(
                        "missing credit anchor for issuer {} at level {level}",
                        row.issuer_id
                    )));
                }
            }
            if settings.is_none()
                && (row.adder_vol_source != AdderVolSource::CallerSupplied
                    || row.fit_quality.is_some()
                    || row.level_fit_quality.iter().any(Option::is_some))
            {
                return Err(Error::Validation(format!(
                    "supplied issuer {} cannot claim a calibrated estimate",
                    row.issuer_id
                )));
            }
            if !row.adder_at_anchor.is_finite()
                || !row.adder_vol_annualized.is_finite()
                || row
                    .spread_duration
                    .is_some_and(|years| !years.is_finite() || years <= 0.0)
                || (self.bucket_weighting == BucketWeighting::Dts && row.spread_duration.is_none())
            {
                return Err(Error::Validation(format!(
                    "invalid residual or duration for {}",
                    row.issuer_id
                )));
            }
        }

        // Static correlation structural re-check and parity against authoritative covariance
        self.static_correlation.check_structure()?;

        // Every factor ID the matcher can emit must exist in config.factors;
        // an undeclared factor has no row in the covariance matrix.
        self.config.validate()?;
        self.validate_annual_basis()?;

        let expected_corr = FactorCorrelationMatrix::from_covariance(&self.config.covariance)?;
        if expected_corr != self.static_correlation {
            return Err(Error::Validation(
                "CreditFactorModel: static_correlation disagrees with config.covariance".into(),
            ));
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
        // with `config.factors`, so every stored value describes a model factor.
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
            // A directly supplied model need not use hierarchical matching,
            // so its configured bucket paths also need checking here.
            if settings.is_none()
                && fid.as_str().starts_with("credit::level")
                && self.hierarchy.parse_bucket_factor_id(fid).is_none()
            {
                return Err(Error::Validation(format!(
                    "credit bucket factor {fid} disagrees with supplied hierarchy"
                )));
            }
            let cov_var = self.config.covariance.variance_at(i)?;
            let stored_var = match self.vol_state.factors.get(fid) {
                Some(VolModel::Sample { variance } | VolModel::Ewma { variance }) => *variance,
                None => {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CreditFactorModel: vol_state.factors missing factor {fid}"
                    )));
                }
            };
            if !stored_var.is_finite() || stored_var.to_bits() != cov_var.to_bits() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CreditFactorModel: vol_state.factors[{fid}] = {stored_var} disagrees with config.covariance diagonal ({cov_var})"
                )));
            }
        }

        // Factor histories length consistency
        if let Some(hist) = &self.factor_histories {
            let expected = hist.dates.len();
            if expected == 0
                || hist.dates.windows(2).any(|d| d[0] >= d[1])
                || hist.dates[0] < self.calibration_window.start
                || hist.dates[expected - 1] != self.as_of
            {
                return Err(Error::Validation(
                    "invalid factor history observation dates".into(),
                ));
            }
            check_ids("factor_histories", hist.values.keys().collect())?;
            for (fid, vals) in &hist.values {
                if vals.len() != expected || vals.iter().any(|v| !v.is_finite()) {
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
