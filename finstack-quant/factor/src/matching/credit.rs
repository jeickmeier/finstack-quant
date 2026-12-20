//! Calibrated credit-hierarchy matcher.
//!
//! Maps a [`MarketDependency::CreditCurve`] (or `Curve` with hazard role) plus
//! issuer tags into the canonical list of credit factors:
//!
//! - `credit::generic` (the PC factor) with the issuer's calibrated `pc` beta;
//! - `credit::level{idx}::{dim_path}::{val_path}` for each hierarchy level the
//!   issuer is tagged for, with its calibrated `levels[idx]` beta.
//!
//! Unknown issuers match only through an explicitly authorized proxy on
//! the declared factor axis. Runtime tags never authorize exposure.
//! A zero loading emits no hierarchy exposure. Loadings on the issuer
//! row distinguish estimates of zero from structural folds.
//!
//! The matcher delegates the dependency-side gating to the existing
//! [`DependencyFilter`]; it does not duplicate the tree-walking semantics of
//! `HierarchicalMatcher`. Factor identities are computed
//! deterministically from the calibrated [`CreditHierarchySpec`] and issuer
//! tags rather than enumerated as nodes in a tree.

use super::filter::DependencyFilter;
use super::matchers::{FactorMatchEntry, FactorMatchError, FactorMatcher};
use crate::FactorId;
use crate::credit::hierarchy::{
    CreditHierarchySpec, HierarchyDimension, IssuerBetaRow, IssuerBetas, IssuerProxy, IssuerTags,
    valid_segment,
};
use crate::{DependencyType, MarketDependency};
use finstack_quant_core::types::{Attributes, IssuerId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Reserved key in [`Attributes::meta`] used to thread the issuer identifier
/// from the position into the matcher.
///
/// Set this key on the instrument's [`Attributes`] before calling the matcher.
/// Without the key the issuer is unmatched or rejected when required.
pub const ISSUER_ID_META_KEY: &str = "credit::issuer_id";

/// Canonical factor ID for the generic credit (PC) factor.
pub const CREDIT_GENERIC_FACTOR_ID: &str = "credit::generic";

/// Declarative configuration for a calibrated credit-hierarchy matcher.
///
/// The matcher emits PC + per-level credit factors with calibrated betas
/// looked up from `issuer_betas`. `issuer_betas` must be unique by
/// `issuer_id`. `hierarchy` defines the level
/// ordering and dimension keys used to build factor IDs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditHierarchicalConfig {
    /// Finite nonnegative year fraction already applied to the systematic
    /// covariance. Portfolio risk applies it once to annual issuer variance.
    #[schemars(with = "finstack_quant_core::wire::NonNegativeF64Wire")]
    pub horizon_years: f64,
    /// Dependency filter; defaults to "any credit-curve dependency".
    #[serde(default)]
    pub dependency_filter: DependencyFilter,
    /// Hierarchy specification (level ordering and dimension keys).
    pub hierarchy: CreditHierarchySpec,
    /// Issuer beta rows, sorted by `issuer_id`.
    #[serde(default)]
    pub issuer_betas: Vec<IssuerBetaRow>,
    /// Explicitly authorized loadings for issuers outside the calibrated universe.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub proxies: BTreeMap<IssuerId, IssuerProxy>,
    /// When true, absence of the issuer ID is a missing-tag error.
    /// Otherwise a missing identity is unmatched.
    #[serde(default, skip_serializing_if = "is_false")]
    pub require_issuer_id: bool,
}

/// `skip_serializing_if` helper keeping pre-existing artifacts byte-stable.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(value: &bool) -> bool {
    !*value
}

impl CreditHierarchicalConfig {
    /// Returns the deterministic list of factor IDs this config can emit.
    ///
    /// The list is the union of `credit::generic` and every
    /// `credit::level{idx}::{dim_path}::{val_path}` that appears for any
    /// known issuer or authorized proxy. Only nonzero level exposures emit IDs.
    #[must_use]
    pub fn enumerate_factor_ids(&self) -> Vec<FactorId> {
        let mut ids = BTreeSet::from([FactorId::new(CREDIT_GENERIC_FACTOR_ID)]);
        for (tags, betas) in self
            .issuer_betas
            .iter()
            .map(|row| (&row.tags, &row.betas))
            .chain(self.proxies.values().map(|row| (&row.tags, &row.betas)))
        {
            for (level, &beta) in betas.levels.iter().enumerate() {
                if beta != 0.0
                    && let Some(id) = bucket_factor_id(&self.hierarchy, tags, level)
                {
                    ids.insert(id);
                }
            }
        }
        ids.into_iter().collect()
    }
}

type PreparedEntries = Result<Vec<FactorMatchEntry>, FactorMatchError>;

/// Exact issuer lookup with one immutable emission list per issuer.
#[derive(Debug, Clone)]
pub(crate) struct CreditHierarchicalMatcher {
    dependency_filter: DependencyFilter,
    require_issuer_id: bool,
    issuers: BTreeMap<String, PreparedEntries>,
}

impl CreditHierarchicalMatcher {
    #[must_use]
    pub(crate) fn new(config: CreditHierarchicalConfig) -> Self {
        let mut issuers = BTreeMap::new();
        for row in config.issuer_betas {
            let issuer_id = row.issuer_id.to_string();
            let entries = if issuer_id.trim().is_empty()
                || issuers.contains_key(&issuer_id)
                || !row.matching_loadings_valid()
            {
                Err(FactorMatchError::InvalidCreditRow {
                    issuer_id: issuer_id.clone(),
                })
            } else {
                prepare_issuer(&config.hierarchy, &row.issuer_id, &row.tags, &row.betas)
            };
            issuers.insert(issuer_id, entries);
        }
        for (id, proxy) in config.proxies {
            let issuer_id = id.to_string();
            let entries = if issuer_id.trim().is_empty()
                || issuers.contains_key(&issuer_id)
                || !proxy.valid_for(&config.hierarchy)
            {
                Err(FactorMatchError::InvalidCreditRow {
                    issuer_id: issuer_id.clone(),
                })
            } else {
                prepare_issuer(&config.hierarchy, &id, &proxy.tags, &proxy.betas)
            };
            issuers.insert(issuer_id, entries);
        }
        Self {
            dependency_filter: config.dependency_filter,
            require_issuer_id: config.require_issuer_id,
            issuers,
        }
    }
}

fn prepare_issuer(
    spec: &CreditHierarchySpec,
    id: &IssuerId,
    tags: &IssuerTags,
    betas: &IssuerBetas,
) -> PreparedEntries {
    if betas.levels.len() != spec.levels.len() {
        return Err(FactorMatchError::BetaShapeMismatch {
            issuer_id: id.to_string(),
            actual: betas.levels.len(),
            expected: spec.levels.len(),
        });
    }
    if !betas.pc.is_finite() || betas.levels.iter().any(|v| !v.is_finite()) {
        return Err(FactorMatchError::InvalidCreditRow {
            issuer_id: id.to_string(),
        });
    }
    let paths = spec.bucket_paths(tags).map_err(|dimension| {
        if let Some(value) = tags.0.get(&dimension) {
            FactorMatchError::InvalidTagValue {
                dimension,
                value: value.clone(),
            }
        } else {
            FactorMatchError::MissingRequiredTag { dimension }
        }
    })?;
    let mut entries = Vec::with_capacity(1 + paths.len());
    entries.push(FactorMatchEntry {
        factor_id: FactorId::new(CREDIT_GENERIC_FACTOR_ID),
        beta: betas.pc,
    });
    for (i, (path, &beta)) in paths.iter().zip(&betas.levels).enumerate() {
        if beta != 0.0 {
            let factor_id = bucket_factor_id_from_path(spec, i, path).ok_or_else(|| {
                FactorMatchError::InvalidCreditRow {
                    issuer_id: id.to_string(),
                }
            })?;
            entries.push(FactorMatchEntry { factor_id, beta });
        }
    }
    Ok(entries)
}

impl FactorMatcher for CreditHierarchicalMatcher {
    fn match_factor(
        &self,
        dependency: &MarketDependency,
        attributes: &Attributes,
    ) -> Result<Option<Vec<FactorMatchEntry>>, FactorMatchError> {
        if !self.dependency_filter.matches(dependency) {
            return Ok(None);
        }
        // The matcher only emits factors for credit-side dependencies
        // regardless of how the user configured `dependency_filter`.
        if !dependency.matches_dependency_type(DependencyType::Credit) {
            return Ok(None);
        }

        let issuer_id_str = attributes.get_meta(ISSUER_ID_META_KEY);
        if self.require_issuer_id && issuer_id_str.is_none() {
            // A credit dependency with no issuer identity is a data-plumbing
            // gap when the config demands one (calibrated artifacts do):
            // silently proxying to PC-only would drop hierarchy exposure and
            // idiosyncratic risk without any signal.
            return Err(FactorMatchError::MissingRequiredTag {
                dimension: ISSUER_ID_META_KEY.to_owned(),
            });
        }

        // This dependency is in scope. An ordinary miss would allow a later
        // cascade wildcard to invent unit exposure to an unrelated factor.
        issuer_id_str
            .and_then(|id| self.issuers.get(id))
            .ok_or_else(|| FactorMatchError::UnmatchedCreditIssuer {
                issuer_id: issuer_id_str.map(str::to_owned),
            })?
            .clone()
            .map(Some)
    }
}

fn dimension_label(dim: &HierarchyDimension) -> &str {
    match dim {
        HierarchyDimension::Rating => "Rating",
        HierarchyDimension::Region => "Region",
        HierarchyDimension::Sector => "Sector",
        HierarchyDimension::Custom(name) => name.as_str(),
    }
}

fn write_dimension_path(spec: &CreditHierarchySpec, level_idx: usize, out: &mut String) {
    out.clear();
    for (i, dim) in spec.levels.iter().take(level_idx + 1).enumerate() {
        if i > 0 {
            out.push('.');
        }
        out.push_str(dimension_label(dim));
    }
}

fn format_bucket_factor_id(level_idx: usize, dim_path: &str, val_path: &str) -> FactorId {
    FactorId::new(format!("credit::level{level_idx}::{dim_path}::{val_path}"))
}

/// Parses a canonical credit bucket factor ID
/// `credit::level{idx}::{dim_path}::{val_path}` back into its level index and
/// bucket value path, the inverse of the IDs [`bucket_factor_id`] builds.
///
/// # Arguments
///
/// * `id` - Factor identifier to inspect. The generic credit factor
///   ([`CREDIT_GENERIC_FACTOR_ID`]) and non-credit IDs are not bucket IDs.
///
/// # Returns
///
/// `Some((level_idx, val_path))` with the zero-based hierarchy level and the
/// `.`-joined bucket value path (for example `"IG.EU"`), or `None` when `id`
/// is not a credit bucket factor ID or its level index is not an integer.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_factor::parse_bucket_factor_id;
/// use finstack_quant_factor::FactorId;
///
/// let id = FactorId::new("credit::level1::Rating.Region::IG.EU");
/// assert_eq!(parse_bucket_factor_id(&id), Some((1, "IG.EU")));
/// assert_eq!(parse_bucket_factor_id(&FactorId::new("credit::generic")), None);
/// ```
#[must_use]
pub fn parse_bucket_factor_id(id: &FactorId) -> Option<(usize, &str)> {
    let (level, _, values) = parse_bucket_paths(id)?;
    Some((level, values))
}

impl CreditHierarchySpec {
    /// Extract a canonical bucket's index and value path only if its entire
    /// dimension path belongs to this hierarchy.
    ///
    /// # Arguments
    ///
    /// * `id` - Factor identifier with case-sensitive dimensions. Invalid
    ///   strings, unrelated factors and mismatched paths return `None`.
    #[must_use]
    pub fn parse_bucket_factor_id<'a>(&self, id: &'a FactorId) -> Option<(usize, &'a str)> {
        let (level, dimensions, values) = parse_bucket_paths(id)?;
        let expected = self.levels.get(..=level)?.iter().map(dimension_label);
        dimensions
            .split('.')
            .eq(expected)
            .then_some((level, values))
    }
}

fn parse_bucket_paths(id: &FactorId) -> Option<(usize, &str, &str)> {
    let rest = id.as_str().strip_prefix("credit::level")?;
    let mut parts = rest.splitn(3, "::");
    let raw = parts.next()?;
    if !raw.bytes().all(|c| c.is_ascii_digit()) || (raw.len() > 1 && raw.starts_with('0')) {
        return None;
    }
    let level_idx = raw.parse::<usize>().ok()?;
    let dim_path = parts.next()?;
    let val_path = parts.next()?;
    if [dim_path, val_path].iter().any(|path| {
        path.split('.').count().checked_sub(1) != Some(level_idx)
            || !path.split('.').all(valid_segment)
    }) {
        return None;
    }
    Some((level_idx, dim_path, val_path))
}

/// Builds the canonical factor ID `credit::level{idx}::{dim_path}::{val_path}`
/// for the given hierarchy level and prebuilt `val_path`. Returns `None` if
/// `level_idx >= spec.levels.len()`.
#[must_use]
pub(crate) fn bucket_factor_id_from_path(
    spec: &CreditHierarchySpec,
    level_idx: usize,
    val_path: &str,
) -> Option<FactorId> {
    if level_idx >= spec.levels.len()
        || val_path.split('.').count() != level_idx + 1
        || !val_path.split('.').all(valid_segment)
    {
        return None;
    }
    let mut dim_path = String::new();
    write_dimension_path(spec, level_idx, &mut dim_path);
    Some(format_bucket_factor_id(level_idx, &dim_path, val_path))
}

/// Builds the canonical factor ID `credit::level{idx}::{dim_path}::{val_path}`
/// for the given hierarchy level. Returns `None` if any required tag is missing.
///
/// # Arguments
///
/// * `spec` - Credit hierarchy that determines the ordered dimensions and
///   canonical dimension names in the factor identifier.
/// * `tags` - Issuer tag map containing a value for every dimension through
///   `level_idx`; a missing value returns `None`.
/// * `level_idx` - Zero-based hierarchy level to encode; an index outside the
///   specification returns `None`.
#[must_use]
pub fn bucket_factor_id(
    spec: &CreditHierarchySpec,
    tags: &IssuerTags,
    level_idx: usize,
) -> Option<FactorId> {
    let mut val_path = String::new();
    if !spec.write_bucket_path(tags, level_idx, &mut val_path) {
        return None;
    }
    bucket_factor_id_from_path(spec, level_idx, &val_path)
}

#[cfg(test)]
#[path = "tests/credit.rs"]
mod tests;
