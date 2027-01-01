//! Pure decomposition of issuer spreads into hierarchy-level factor values.
//!
//! Given a calibrated [`CreditFactorModel`]
//! and observed issuer spreads at a point in time,
//! [`decompose_levels`] peels off
//! the generic (PC) component and each hierarchy level in turn, producing a
//! [`LevelsAtDate`] snapshot.
//!
//! [`decompose_period`] then
//! differences two [`LevelsAtDate`]
//! snapshots into a
//! [`PeriodDecomposition`]
//! that preserves the linear reconciliation
//! invariant
//!
//! ```text
//! ΔS_i ≡ β_i^PC · Δgeneric
//!        + Σ_k β_i^level_k · ΔL_level_k(g_i^k)
//!        + Δadder_i
//! ```
//!
//! to absolute tolerance `1e-10` for every issuer present in both snapshots.
//!
//! # Determinism
//!
//! All keyed maps are [`std::collections::BTreeMap`] so the output is byte-stable for byte-stable
//! input. The function performs no I/O and reads no global state.

use std::collections::{BTreeMap, BTreeSet};

use crate::credit::hierarchy::{
    CreditFactorModel, CreditHierarchySpec, HierarchyDimension, IssuerBetas, IssuerProxy,
    IssuerTags, valid_segment,
};
use crate::credit::units::{decimal_to_bp, validate_decimal_spread};
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::IssuerId;
use finstack_quant_core::validation::{require_with, validate_f64_finite};

/// Per-level bucket values produced by a single decomposition.
///
/// The `values` map is keyed by the dotted bucket path (e.g. `"IG.EU.FIN"`),
/// matching the convention used elsewhere in the credit hierarchy artifact.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LevelValuesAtDate {
    /// Zero-based index of this level inside [`crate::credit::hierarchy::CreditHierarchySpec::levels`].
    pub level_index: usize,
    /// Dimension identifier for this level, copied from the hierarchy spec.
    pub dimension: HierarchyDimension,
    /// Bucket → mean residual at this level, computed across all issuers
    /// in the input spread set whose tags placed them in that bucket.
    pub values: BTreeMap<String, f64>,
}

/// Frozen issuer metadata needed to identify each level's contributors.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SnapshotIssuer {
    /// Model or explicitly authorized taxonomy.
    pub tags: IssuerTags,
    /// Applied generic and per-level loadings.
    pub betas: IssuerBetas,
    /// Structural exclusions in model order, independent of estimated zeros.
    pub folded: Vec<bool>,
    /// Authorization source for an issuer outside the calibrated universe.
    pub proxy_source: Option<String>,
    /// Sourced spread duration in years for DTS weighting.
    pub spread_duration: Option<f64>,
}

/// Snapshot of all hierarchy-level factor values at a single date,
/// produced from observed issuer spreads.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LevelsAtDate {
    /// Content identity of the frozen credit model.
    pub basis: String,
    /// Resolved assignments of observed issuers, including admitted proxies.
    pub issuers: BTreeMap<IssuerId, SnapshotIssuer>,
    /// Date the spreads were observed.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Generic (PC) factor value at `date`. Equal to the input
    /// `observed_generic` and propagated unchanged.
    pub generic: f64,
    /// Per-level bucket values, in hierarchy spec order.
    pub by_level: Vec<LevelValuesAtDate>,
    /// Per-issuer residual after peeling generic + every level.
    pub adder: BTreeMap<IssuerId, f64>,
}

/// Per-level bucket-value deltas produced by [`decompose_period`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LevelValuesDelta {
    /// Buckets present only at the end of the period.
    pub entered_buckets: Vec<String>,
    /// Buckets present only at the start of the period.
    pub exited_buckets: Vec<String>,
    /// Continuing buckets with a change in contributing issuers.
    pub changed_membership: Vec<String>,
    /// Zero-based level index, mirroring [`LevelValuesAtDate::level_index`].
    pub level_index: usize,
    /// Dimension for this level.
    pub dimension: HierarchyDimension,
    /// Bucket → `(to.values[bucket] - from.values[bucket])`. Only buckets
    /// present in **both** snapshots are included.
    pub deltas: BTreeMap<String, f64>,
}

/// Difference between two [`LevelsAtDate`] snapshots.
///
/// Issuer and bucket deltas are restricted to continuing names so that
/// the linear reconciliation invariant on `ΔS_i` holds for every common entry.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PeriodDecomposition {
    /// Issuers appearing only at the end of the period.
    pub entered_issuers: Vec<IssuerId>,
    /// Issuers appearing only at the start of the period.
    pub exited_issuers: Vec<IssuerId>,
    /// Earlier snapshot date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub from: Date,
    /// Later snapshot date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub to: Date,
    /// `to.generic - from.generic`.
    pub d_generic: f64,
    /// Per-level bucket deltas. Same length and same `level_index` /
    /// `dimension` ordering as [`LevelsAtDate::by_level`].
    pub by_level: Vec<LevelValuesDelta>,
    /// Per-issuer adder deltas (`to - from`), restricted to issuers present
    /// in both snapshots.
    pub d_adder: BTreeMap<IssuerId, f64>,
}

/// Deserialize `json` as `T`, naming `type_name` in the validation error.
fn parse_json<T: serde::de::DeserializeOwned>(
    json: &str,
    type_name: &str,
) -> finstack_quant_core::Result<T> {
    finstack_quant_core::wire::parse_json(json, &format!("invalid {type_name} JSON"))
}

/// Serialize `value` to compact JSON, naming `type_name` in the error.
fn to_json_text<T: serde::Serialize>(
    value: &T,
    type_name: &str,
) -> finstack_quant_core::Result<String> {
    serde_json::to_string(value).map_err(|error| {
        finstack_quant_core::Error::Validation(format!("cannot serialize {type_name}: {error}"))
    })
}

fn level_out_of_range(level_index: usize, n_levels: usize) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!(
        "level_index {level_index} out of range (n_levels={n_levels})"
    ))
}

type Membership<'a> = Vec<BTreeMap<String, Vec<&'a IssuerId>>>;

fn only_in<K: Ord + Clone, V>(a: &BTreeMap<K, V>, b: &BTreeMap<K, V>) -> Vec<K> {
    a.keys().filter(|k| !b.contains_key(*k)).cloned().collect()
}

fn consistent_changes<K: Ord, V>(common: &BTreeMap<K, V>, entered: &[K], exited: &[K]) -> bool {
    [entered, exited].iter().all(|ids| {
        ids.windows(2).all(|w| w[0] < w[1]) && ids.iter().all(|id| !common.contains_key(id))
    }) && entered.iter().all(|id| exited.binary_search(id).is_err())
}

impl LevelsAtDate {
    /// Bucket values for one hierarchy level.
    ///
    /// # Arguments
    ///
    /// * `level_index` - Zero-based position in [`Self::by_level`], i.e. the
    ///   hierarchy spec's level order; must be less than `by_level.len()`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `level_index`
    /// is not a valid level position.
    pub fn level(&self, level_index: usize) -> finstack_quant_core::Result<&LevelValuesAtDate> {
        self.by_level
            .get(level_index)
            .ok_or_else(|| level_out_of_range(level_index, self.by_level.len()))
    }

    /// Load and validate a snapshot from its canonical JSON form.
    ///
    /// # Arguments
    ///
    /// * `json` - `LevelsAtDate` JSON as produced by [`Self::to_json`]:
    ///   `date` (ISO-8601), `generic`, `by_level` and `adder`, all levels in
    ///   basis points.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the JSON is
    /// malformed or does not match the snapshot shape, or when a numeric
    /// field is non-finite (see [`Self::validate`]).
    pub fn from_json(json: &str) -> finstack_quant_core::Result<Self> {
        let levels: Self = parse_json(json, "LevelsAtDate")?;
        levels.validate()?;
        Ok(levels)
    }

    /// Serialize the snapshot to compact canonical JSON.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when a numeric
    /// field is non-finite, which JSON cannot represent.
    pub fn to_json(&self) -> finstack_quant_core::Result<String> {
        self.validate()?;
        to_json_text(self, "LevelsAtDate")
    }

    /// Check basis, issuer metadata, bucket membership and finite values.
    ///
    /// `serde_json` encodes `NaN`/`±inf` as `null`, so [`Self::from_json`]
    /// and [`Self::to_json`] call this on every round trip.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] naming the first
    /// non-finite field.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.validated_membership().map(|_| ())
    }

    fn validated_membership(&self) -> finstack_quant_core::Result<Membership<'_>> {
        validate_f64_finite(self.generic, "generic")?;
        require_with(
            !self.basis.trim().is_empty() && self.issuers.keys().eq(self.adder.keys()),
            || "snapshot requires a model basis and exact issuer coverage".into(),
        )?;
        let hierarchy = CreditHierarchySpec {
            levels: self.by_level.iter().map(|l| l.dimension.clone()).collect(),
        };
        hierarchy.validate_dimensions()?;
        let n = self.by_level.len();
        let mut members: Membership<'_> = vec![BTreeMap::new(); n];
        for (issuer, row) in &self.issuers {
            require_with(
                !issuer.as_str().trim().is_empty()
                    && row.folded.len() == n
                    && row.betas.levels.len() == n
                    && row.betas.pc.is_finite()
                    && row.betas.levels.iter().zip(&row.folded).all(|(&v, &fold)| {
                        // Only a calibrated row can have an active, fitted zero.
                        v.is_finite()
                            && (!fold || v == 0.0)
                            && (row.proxy_source.is_none() || fold || v != 0.0)
                    })
                    && row
                        .proxy_source
                        .as_ref()
                        .is_none_or(|s| !s.trim().is_empty())
                    && row.spread_duration.is_none_or(|d| d.is_finite() && d > 0.0),
                || format!("invalid snapshot metadata for {issuer}"),
            )?;
            let paths = hierarchy.bucket_paths(&row.tags).map_err(|key| {
                finstack_quant_core::Error::Validation(format!("invalid {key} for {issuer}"))
            })?;
            for (level, path) in paths.into_iter().enumerate() {
                if !row.folded[level] {
                    members[level].entry(path).or_default().push(issuer);
                }
            }
        }
        for (i, level) in self.by_level.iter().enumerate() {
            require_with(
                level.level_index == i && members[i].keys().eq(level.values.keys()),
                || format!("inconsistent snapshot membership at level {i}"),
            )?;
            for (bucket, value) in &level.values {
                require_with(value.is_finite(), || {
                    format!(
                        "Invalid by_level[{}].values[{bucket}]: must be finite, got {value}",
                        level.level_index
                    )
                })?;
            }
        }
        for (issuer, value) in &self.adder {
            require_with(value.is_finite(), || {
                format!(
                    "Invalid adder[{}]: must be finite, got {value}",
                    issuer.as_str()
                )
            })?;
        }
        Ok(members)
    }
}

impl PeriodDecomposition {
    /// Bucket deltas for one hierarchy level.
    ///
    /// # Arguments
    ///
    /// * `level_index` - Zero-based position in [`Self::by_level`], i.e. the
    ///   hierarchy spec's level order; must be less than `by_level.len()`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `level_index`
    /// is not a valid level position.
    pub fn level(&self, level_index: usize) -> finstack_quant_core::Result<&LevelValuesDelta> {
        self.by_level
            .get(level_index)
            .ok_or_else(|| level_out_of_range(level_index, self.by_level.len()))
    }

    /// Load and validate a period decomposition from its canonical JSON form.
    ///
    /// # Arguments
    ///
    /// * `json` - `PeriodDecomposition` JSON as produced by [`Self::to_json`]:
    ///   `from` and `to` (ISO-8601), `d_generic`, `by_level` and `d_adder`,
    ///   all deltas in basis points.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the JSON is
    /// malformed or does not match the decomposition shape, or when a numeric
    /// field is non-finite (see [`Self::validate`]).
    pub fn from_json(json: &str) -> finstack_quant_core::Result<Self> {
        let period: Self = parse_json(json, "PeriodDecomposition")?;
        period.validate()?;
        Ok(period)
    }

    /// Serialize the decomposition to compact canonical JSON.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when a numeric
    /// field is non-finite, which JSON cannot represent.
    pub fn to_json(&self) -> finstack_quant_core::Result<String> {
        self.validate()?;
        to_json_text(self, "PeriodDecomposition")
    }

    /// Validate dates, issuer and bucket changes, and all deltas.
    ///
    /// See [`LevelsAtDate::validate`] for the rationale.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] naming the first
    /// non-finite field.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        validate_f64_finite(self.d_generic, "d_generic")?;
        require_with(
            self.from <= self.to
                && consistent_changes(&self.d_adder, &self.entered_issuers, &self.exited_issuers)
                && self
                    .d_adder
                    .keys()
                    .chain(&self.entered_issuers)
                    .chain(&self.exited_issuers)
                    .all(|id| !id.as_str().trim().is_empty()),
            || "invalid period dates or issuer changes".into(),
        )?;
        CreditHierarchySpec {
            levels: self
                .by_level
                .iter()
                .map(|level| level.dimension.clone())
                .collect(),
        }
        .validate_dimensions()?;
        for (i, level) in self.by_level.iter().enumerate() {
            require_with(
                level.level_index == i
                    && consistent_changes(
                        &level.deltas,
                        &level.entered_buckets,
                        &level.exited_buckets,
                    )
                    && level.changed_membership.windows(2).all(|w| w[0] < w[1])
                    && level
                        .changed_membership
                        .iter()
                        .all(|k| level.deltas.contains_key(k))
                    && level
                        .deltas
                        .keys()
                        .chain(&level.entered_buckets)
                        .chain(&level.exited_buckets)
                        .all(|path| {
                            path.split('.').count() == i + 1 && path.split('.').all(valid_segment)
                        }),
                || format!("invalid period bucket changes at level {i}"),
            )?;
            for (bucket, value) in &level.deltas {
                require_with(value.is_finite(), || {
                    format!(
                        "Invalid by_level[{}].deltas[{bucket}]: must be finite, got {value}",
                        level.level_index
                    )
                })?;
            }
        }
        for (issuer, value) in &self.d_adder {
            require_with(value.is_finite(), || {
                format!(
                    "Invalid d_adder[{}]: must be finite, got {value}",
                    issuer.as_str()
                )
            })?;
        }
        Ok(())
    }
}

/// Failure modes for the decomposition routines.
#[derive(Debug, Clone, PartialEq, thiserror::Error, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DecompositionError {
    /// An issuer appeared in `observed_spreads` but had no
    /// [`super::hierarchy::IssuerBetaRow`] in the model and no entry in `proxies`.
    #[error(
        "issuer {issuer_id} is not in CreditFactorModel.issuer_betas and no \
         authorized proxy was supplied"
    )]
    UnknownIssuer {
        /// The issuer that could not be resolved.
        issuer_id: IssuerId,
    },
    /// An explicit proxy was malformed or contradicted the model.
    #[error("invalid credit proxy for issuer {issuer_id}: {reason}")]
    InvalidProxy {
        /// Identity for which the proxy would be applied.
        issuer_id: IssuerId,
        /// Invalid authorization, taxonomy, duration, loading or factor axis.
        reason: String,
    },
    /// An issuer (model-resident or runtime-supplied) was missing the tag for
    /// a hierarchy dimension.
    #[error("issuer {issuer_id} is missing the tag for dimension {dimension}")]
    MissingTag {
        /// The issuer with the missing tag.
        issuer_id: IssuerId,
        /// Canonical key (per [`crate::credit::hierarchy::dimension_key`]) of the missing dimension.
        dimension: String,
    },
    /// The model is internally inconsistent — typically `IssuerBetas.levels`
    /// or `LevelsAtAnchor.by_level` does not match `hierarchy.levels.len()`.
    #[error("CreditFactorModel is inconsistent: {reason}")]
    ModelInconsistent {
        /// Free-form diagnostic explaining the mismatch.
        reason: String,
    },
    /// The two snapshots passed to [`decompose_period`] disagree on the number
    /// of hierarchy levels or on the dimension assigned to each level.
    #[error("snapshot shape mismatch: {reason}")]
    SnapshotShapeMismatch {
        /// Free-form diagnostic explaining the mismatch.
        reason: String,
    },
    /// The two snapshots passed to [`decompose_period`] are out of order
    /// (`from.date > to.date`).
    #[error("decompose_period requires from.date <= to.date, got from={from} to={to}")]
    DateMismatchInPeriod {
        /// Date supplied as `from` (the later of the two).
        from: Date,
        /// Date supplied as `to` (the earlier of the two).
        to: Date,
    },
    /// An observed spread or the generic factor value was not a finite
    /// decimal in `(-0.5, 2.0)`.
    ///
    /// Callers pass decimal spreads (`0.01` = 100 bp). Values such as
    /// `100.0` are rejected as looking like basis points. A single NaN
    /// would otherwise silently poison every bucket mean.
    #[error("invalid decimal spread: {label} = {value}")]
    InvalidDecimalSpread {
        /// Which input was invalid (issuer id or "observed_generic").
        label: String,
        /// The offending value.
        value: f64,
    },
    /// DTS bucket weighting could not be formed for an observed issuer.
    ///
    /// Typical causes: a [`BucketWeighting::Dts`][crate::credit::calibration::BucketWeighting::Dts]
    /// artifact is missing a persisted spread duration, or
    /// `spread_duration × current_spread_bp` is not `> 0`.
    #[error("invalid DTS weight: {reason}")]
    InvalidDtsWeight {
        /// Why the DTS weight could not be formed.
        reason: String,
    },
}

impl DecompositionError {
    /// Classify this error for host-language exception mapping: an issuer
    /// with no model row or authorized proxy is a not-found error, an internally
    /// inconsistent model a computation error, and every other variant
    /// rejects the input (validation).
    #[must_use]
    pub fn kind(&self) -> finstack_quant_core::ErrorKind {
        use finstack_quant_core::ErrorKind;
        match self {
            Self::UnknownIssuer { .. } => ErrorKind::NotFound,
            Self::ModelInconsistent { .. } => ErrorKind::Computation,
            Self::MissingTag { .. }
            | Self::InvalidProxy { .. }
            | Self::SnapshotShapeMismatch { .. }
            | Self::DateMismatchInPeriod { .. }
            | Self::InvalidDecimalSpread { .. }
            | Self::InvalidDtsWeight { .. } => ErrorKind::Validation,
        }
    }
}

// decompose_levels

/// Decompose observed issuer spreads at `as_of` into per-level factor values
/// and per-issuer residual adders.
///
/// # Algorithm
///
/// 1. Check model validity and get its canonical snapshot identity. Reuse
///    these checks until a mutable borrow invalidates the model state.
/// 2. **PC peel.** For each issuer `i` with observed spread `S_i`, compute
///    `r_1_i = S_i - β_i^PC · observed_generic`.
/// 3. **Level peel.** For each level `k` in `0..L`:
///    - Group issuers by their bucket path at level `k`
///      (e.g. `"IG.EU"` for level 1).
///    - Compute `L_k(g)` as the **weighted** mean of residuals in `g`
///      (equal or DTS per [`super::hierarchy::CreditModelData::bucket_weighting`]).
///    - Update `r_(k+2)_i = r_(k+1)_i - β_i^level_k · L_k(g_i^k)`.
///   4. The remaining residual `r_(L+1)_i` is the per-issuer adder.
///
/// # Universe-difference handling (design §5.4)
///
/// Known issuers retain their model rows. Unknown issuers require explicit
/// authorization for all active levels. Buckets with no contributors are
/// absent from the output.
/// # Arguments
///
/// * `model` - Calibrated credit-factor model that defines hierarchy buckets,
///   factor loadings, issuer tags, and anchor state.
/// * `observed_spreads` - Current issuer spread observations, keyed by issuer.
///   Values are **decimal** (`0.01` = 100 bp) and must lie in `(-0.5, 2.0)`.
///   They are converted to bp before peeling; returned factor levels and
///   adders are in bp.
/// * `observed_generic` - Current generic principal-component factor value in
///   the same **decimal** units as `observed_spreads`.
/// * `as_of` - Observation date attached to the resulting factor snapshot.
/// * `proxies` - Optional authorized loadings and tags for new issuers on
///   declared model axes. DTS weights require positive duration in years.
///   Entries for known issuers are ignored. A proxy in the model's
///   matching configuration also authorizes snapshots. If both sources
///   name the same new issuer, they must agree.
///
/// # Errors
///
/// - [`DecompositionError::ModelInconsistent`] when an issuer's `betas.levels`
///   length disagrees with `hierarchy.levels.len()`.
/// - [`DecompositionError::UnknownIssuer`] when an issuer is in
///   `observed_spreads` but neither in the model nor in `proxies`.
/// - [`DecompositionError::InvalidProxy`] for malformed or conflicting
///   authorizations and undeclared proxy axes.
/// - [`DecompositionError::MissingTag`] when an issuer's tags do not cover
///   every hierarchy dimension.
/// - [`DecompositionError::InvalidDecimalSpread`] when a spread or the generic
///   level is non-finite, outside `(-0.5, 2.0)`, or looks like basis points.
/// - [`DecompositionError::InvalidDtsWeight`] when the model uses DTS
///   weighting and an observed issuer is missing a persisted duration or
///   `SD × current_spread_bp` is not `> 0`.
pub fn decompose_levels(
    model: &CreditFactorModel,
    observed_spreads: &BTreeMap<IssuerId, f64>,
    observed_generic: f64,
    as_of: Date,
    proxies: Option<&BTreeMap<IssuerId, IssuerProxy>>,
) -> Result<LevelsAtDate, DecompositionError> {
    let inconsistent = |error: finstack_quant_core::Error| DecompositionError::ModelInconsistent {
        reason: error.to_string(),
    };
    let basis = model.snapshot_basis().map_err(inconsistent)?;
    let num_levels = model.hierarchy.levels.len();

    // Reject non-decimal inputs up front, then convert to bp so the peel
    // and every output (generic, bucket levels, adders) stay in bp.
    if validate_decimal_spread("observed_generic", observed_generic).is_err() {
        return Err(DecompositionError::InvalidDecimalSpread {
            label: "observed_generic".to_owned(),
            value: observed_generic,
        });
    }
    let observed_generic = decimal_to_bp(observed_generic);
    let mut observed_spreads_bp = BTreeMap::new();
    for (issuer, spread) in observed_spreads {
        if validate_decimal_spread(issuer.as_str(), *spread).is_err() {
            return Err(DecompositionError::InvalidDecimalSpread {
                label: issuer.as_str().to_owned(),
                value: *spread,
            });
        }
        observed_spreads_bp.insert(issuer.clone(), decimal_to_bp(*spread));
    }
    let observed_spreads = &observed_spreads_bp;

    let mut folded_owned: BTreeMap<IssuerId, Vec<bool>> = BTreeMap::new();
    for record in &model.diagnostics.fold_ups {
        folded_owned
            .entry(record.issuer_id.clone())
            .or_insert_with(|| vec![false; num_levels])[record.level_index] = true;
    }
    let axis: BTreeSet<_> = model.config.covariance.factor_ids().iter().collect();
    if !axis.contains(&crate::FactorId::new(
        super::factor_id::CREDIT_GENERIC_FACTOR_ID,
    )) {
        return Err(DecompositionError::ModelInconsistent {
            reason: "undeclared generic credit factor".into(),
        });
    }
    let matching = model.config.matching.credit_configs();
    let mut issuers = BTreeMap::new();
    let mut bucket_paths = BTreeMap::new();
    let mut durations = BTreeMap::new();
    for issuer in observed_spreads.keys() {
        // Validation guarantees a unique sorted issuer table.
        let resolved = if let Ok(index) = model
            .issuer_betas
            .binary_search_by(|row| row.issuer_id.cmp(issuer))
        {
            let row = &model.issuer_betas[index];
            SnapshotIssuer {
                tags: row.tags.clone(),
                betas: row.betas.clone(),
                folded: folded_owned
                    .get(issuer)
                    .cloned()
                    .unwrap_or_else(|| vec![false; num_levels]),
                proxy_source: None,
                spread_duration: if model.bucket_weighting
                    == super::calibration::BucketWeighting::Dts
                {
                    row.spread_duration
                } else {
                    None
                },
            }
        } else {
            let requested = proxies.and_then(|m| m.get(issuer));
            let configured = matching
                .iter()
                .find_map(|config| config.proxies.get(issuer));
            let proxy =
                configured
                    .or(requested)
                    .ok_or_else(|| DecompositionError::UnknownIssuer {
                        issuer_id: issuer.clone(),
                    })?;
            if requested.is_some_and(|other| other != proxy) {
                return Err(DecompositionError::InvalidProxy {
                    issuer_id: issuer.clone(),
                    reason: "authorization disagrees with model matching configuration".into(),
                });
            }
            if issuer.as_str().trim().is_empty() || !proxy.valid_for(&model.hierarchy) {
                return Err(DecompositionError::InvalidProxy{issuer_id:issuer.clone(),reason:"expected a named source, canonical tags, finite loadings and positive duration when supplied".into()});
            }
            let folded: Vec<bool> = proxy.folds().collect();
            if folded.iter().any(|&f| f) {
                folded_owned.insert(issuer.clone(), folded.clone());
            }
            SnapshotIssuer {
                tags: proxy.tags.clone(),
                betas: proxy.betas.clone(),
                folded,
                proxy_source: Some(proxy.source.clone()),
                spread_duration: proxy.spread_duration,
            }
        };
        let paths = model
            .hierarchy
            .bucket_paths(&resolved.tags)
            .map_err(|dimension| DecompositionError::MissingTag {
                issuer_id: issuer.clone(),
                dimension,
            })?;
        for (k, path) in paths.iter().enumerate() {
            if !resolved.folded[k]
                && super::factor_id::bucket_factor_id_from_path(&model.hierarchy, k, path)
                    .is_none_or(|id| !axis.contains(&id))
            {
                let reason =
                    format!("undeclared credit axis for {issuer} at level {k}, bucket {path}");
                return Err(if resolved.proxy_source.is_some() {
                    DecompositionError::InvalidProxy {
                        issuer_id: issuer.clone(),
                        reason,
                    }
                } else {
                    DecompositionError::ModelInconsistent { reason }
                });
            }
        }
        if let Some(d) = resolved.spread_duration {
            durations.insert(issuer.clone(), d);
        }
        bucket_paths.insert(issuer.clone(), paths);
        issuers.insert(issuer.clone(), resolved);
    }
    let betas_ref = issuers.iter().map(|(id, row)| (id, &row.betas)).collect();
    let weights = super::peel::issuer_bucket_weights(
        model.bucket_weighting,
        observed_spreads.keys(),
        &durations,
        observed_spreads,
    )
    .map_err(|err| DecompositionError::InvalidDtsWeight {
        reason: match err {
            finstack_quant_core::Error::Validation(msg) => msg,
            other => other.to_string(),
        },
    })?;
    let peel = super::peel::peel_single_observation(super::peel::PeelSingleObservation {
        observed_spreads,
        observed_generic,
        betas: &betas_ref,
        bucket_paths: &bucket_paths,
        folded: &folded_owned,
        num_levels,
        weights: &weights,
    })
    .map_err(inconsistent)?;
    let by_level: Vec<LevelValuesAtDate> = peel
        .by_level
        .into_iter()
        .enumerate()
        .map(|(k, values)| LevelValuesAtDate {
            level_index: k,
            dimension: model.hierarchy.levels[k].clone(),
            values,
        })
        .collect();

    let snapshot = LevelsAtDate {
        basis,
        issuers,
        date: as_of,
        generic: observed_generic,
        by_level,
        adder: peel.adder,
    };
    snapshot.validate().map_err(inconsistent)?;
    Ok(snapshot)
}

// decompose_period

/// Difference two [`LevelsAtDate`] snapshots component-wise.
///
/// Difference only continuing issuers and buckets. Report entries, exits
/// and changes in contributing membership separately. Both snapshots must
/// share one frozen model basis and unchanged metadata for continuing names.
///
/// # Arguments
///
/// * `from` - Earlier levels snapshot produced by the applicable model vintage.
/// * `to` - Later levels snapshot from the same model vintage and unchanged
///   issuer tag assignments.
///
/// # Errors
///
/// - [`DecompositionError::DateMismatchInPeriod`] when `from.date > to.date`.
/// - [`DecompositionError::SnapshotShapeMismatch`] when the two snapshots
///   disagree on hierarchy depth or on the dimension at any level.
pub fn decompose_period(
    from: &LevelsAtDate,
    to: &LevelsAtDate,
) -> Result<PeriodDecomposition, DecompositionError> {
    if from.date > to.date {
        return Err(DecompositionError::DateMismatchInPeriod {
            from: from.date,
            to: to.date,
        });
    }
    let mismatch = |error: finstack_quant_core::Error| DecompositionError::SnapshotShapeMismatch {
        reason: error.to_string(),
    };
    let first = from.validated_membership().map_err(mismatch)?;
    let last = to.validated_membership().map_err(mismatch)?;
    if from.basis != to.basis
        || from
            .issuers
            .iter()
            .any(|(id, row)| to.issuers.get(id).is_some_and(|other| row != other))
    {
        return Err(DecompositionError::SnapshotShapeMismatch {
            reason: "frozen credit model or continuing issuer metadata changed".into(),
        });
    }
    if from.by_level.len() != to.by_level.len() {
        return Err(DecompositionError::SnapshotShapeMismatch {
            reason: format!(
                "from.by_level.len() = {}, to.by_level.len() = {}",
                from.by_level.len(),
                to.by_level.len()
            ),
        });
    }
    for (a, b) in from.by_level.iter().zip(to.by_level.iter()) {
        if a.level_index != b.level_index || a.dimension != b.dimension {
            return Err(DecompositionError::SnapshotShapeMismatch {
                reason: format!(
                    "level {}/{}: dimensions disagree (from={:?}, to={:?})",
                    a.level_index, b.level_index, a.dimension, b.dimension
                ),
            });
        }
    }

    let d_generic = to.generic - from.generic;

    let mut by_level = Vec::with_capacity(from.by_level.len());
    for (a, b) in from.by_level.iter().zip(to.by_level.iter()) {
        let mut deltas: BTreeMap<String, f64> = BTreeMap::new();
        for (bucket, v_from) in &a.values {
            if let Some(v_to) = b.values.get(bucket) {
                deltas.insert(bucket.clone(), v_to - v_from);
            }
        }
        let i = a.level_index;
        let changed_membership = deltas
            .keys()
            .filter(|k| first[i][*k] != last[i][*k])
            .cloned()
            .collect();
        by_level.push(LevelValuesDelta {
            entered_buckets: only_in(&b.values, &a.values),
            exited_buckets: only_in(&a.values, &b.values),
            changed_membership,
            level_index: a.level_index,
            dimension: a.dimension.clone(),
            deltas,
        });
    }

    let mut d_adder: BTreeMap<IssuerId, f64> = BTreeMap::new();
    for (issuer, v_from) in &from.adder {
        if let Some(v_to) = to.adder.get(issuer) {
            d_adder.insert(issuer.clone(), v_to - v_from);
        }
    }

    let period = PeriodDecomposition {
        entered_issuers: only_in(&to.adder, &from.adder),
        exited_issuers: only_in(&from.adder, &to.adder),
        from: from.date,
        to: to.date,
        d_generic,
        by_level,
        d_adder,
    };
    period.validate().map_err(mismatch)?;
    Ok(period)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    fn levels() -> (LevelsAtDate, LevelsAtDate) {
        let model = CreditFactorModel::from_json(include_str!(
            "../../tests/data/canonical/credit_factor_model.json"
        ))
        .unwrap();
        let proxy = IssuerProxy {
            source: "desk-auth".into(),
            tags: IssuerTags(BTreeMap::from([
                ("rating".into(), "IG".into()),
                ("region".into(), "EU".into()),
            ])),
            betas: IssuerBetas {
                pc: 1.0,
                levels: vec![0.85, 0.0],
            },
            spread_duration: Some(1.0),
        };
        let proxies = BTreeMap::from([(IssuerId::new("A"), proxy)]);
        let observe = |day, spread, generic| {
            decompose_levels(
                &model,
                &BTreeMap::from([(IssuerId::new("A"), spread)]),
                generic,
                finstack_quant_core::dates::create_date(2024, Month::March, day).unwrap(),
                Some(&proxies),
            )
            .unwrap()
        };
        (observe(28, 0.0110, 0.0100), observe(29, 0.0111, 0.0101))
    }

    #[test]
    fn period_checks_frozen_assignments_and_derived_range() {
        let (mut from, mut to) = levels();
        let mut changed = to.clone();
        changed
            .issuers
            .get_mut(&IssuerId::new("A"))
            .unwrap()
            .betas
            .pc = 0.5;
        assert!(matches!(
            decompose_period(&from, &changed),
            Err(DecompositionError::SnapshotShapeMismatch { .. })
        ));
        let mut malformed = to.clone();
        malformed.by_level[0].values.insert("HY".into(), 0.);
        assert!(malformed.validate().is_err());
        from.generic = -1e308;
        to.generic = 1e308;
        let error = decompose_period(&from, &to).unwrap_err();
        assert!(error.to_string().contains("d_generic"), "{error}");
    }

    #[test]
    fn json_round_trips_and_rejects_non_finite_values() {
        let (mut from, to) = levels();
        // The issuer is 10 bp over the index on each date. The 0.85
        // loading leaves 1.5 bp after the IG peel. The regional level
        // folds. In exact binary64 input arithmetic, 10 − 10 × 0.85 is
        // 6755399441055745 / 2^52, one ulp above 1.5 after a fused peel.
        let issuer = IssuerId::new("A");
        for snapshot in [&from, &to] {
            assert_eq!(snapshot.by_level[0].values["IG"], 10.0);
            assert_eq!(snapshot.issuers[&issuer].folded, vec![false, true]);
            assert!(snapshot.by_level[1].values.is_empty());
            assert!((snapshot.adder[&issuer] - 1.5).abs() <= f64::EPSILON);
            assert_eq!(snapshot.adder[&issuer], 1.5000000000000002);
        }
        let json = from.to_json().unwrap();
        assert_eq!(LevelsAtDate::from_json(&json).unwrap(), from);

        let period = decompose_period(&from, &to).unwrap();
        assert_eq!(period.d_generic, 1.0);
        assert_eq!(period.by_level[0].deltas["IG"], 0.0);
        assert_eq!(period.d_adder[&issuer], 0.0);
        let json = period.to_json().unwrap();
        assert_eq!(PeriodDecomposition::from_json(&json).unwrap(), period);

        // NaN cannot be written, and the `null` serde_json would write for it
        // cannot be read back.
        from.generic = f64::NAN;
        assert!(from.to_json().is_err());
        let null_generic = json.replace("\"d_generic\":1.0", "\"d_generic\":null");
        assert_ne!(null_generic, json);
        assert!(PeriodDecomposition::from_json(&null_generic).is_err());
        assert!(LevelsAtDate::from_json("{").is_err());
    }

    #[test]
    fn proxy_zero_bucket_beta_marks_level_folded() {
        let model = CreditFactorModel::from_json(include_str!(
            "../../tests/data/canonical/credit_factor_model.json"
        ))
        .unwrap();
        let proxy_id = IssuerId::new("PROXY-ZERO-L0");
        let proxy = IssuerProxy {
            source: "desk-auth".into(),
            tags: IssuerTags(BTreeMap::from([
                ("rating".into(), "NR".into()),
                ("region".into(), "EU".into()),
            ])),
            betas: IssuerBetas {
                pc: 1.0,
                levels: vec![0.0, 0.0],
            },
            spread_duration: Some(4.0),
        };
        let spreads = BTreeMap::from([
            (IssuerId::new("ISSUER-A"), 0.012),
            (proxy_id.clone(), 0.015),
        ]);
        let proxies = BTreeMap::from([(proxy_id.clone(), proxy)]);
        let snapshot = decompose_levels(&model, &spreads, 0.01, model.as_of, Some(&proxies))
            .expect("zero-beta proxy levels should fold without requiring undeclared axes");
        assert_eq!(snapshot.issuers[&proxy_id].folded, vec![true, true]);
    }
}
