//! Calibrated credit-hierarchy matcher.
//!
//! Maps a [`MarketDependency::CreditCurve`] (or `Curve` with hazard role) plus
//! issuer tags into the canonical list of credit factors:
//!
//! - `credit::generic` (the PC factor) with the issuer's calibrated `pc` beta;
//! - `credit::level{idx}::{dim_path}::{val_path}` for each hierarchy level the
//!   issuer is tagged for, with its calibrated `levels[idx]` beta.
//!
//! Unknown issuers (no row in `issuer_betas`) are treated as `BucketOnly`:
//! every emitted factor carries beta = 1.0. An unknown issuer with **no**
//! hierarchy tags at all maps to the PC factor only (the documented
//! index-proxy fallback); an unknown issuer with a *partial* tag set is a
//! contract violation and returns
//! [`FactorMatchError::MissingRequiredTag`] — silently truncating the
//! hierarchy would under-map specific credit risk. Known issuers must carry a
//! complete tag set and a beta vector matching the hierarchy depth
//! ([`FactorMatchError::BetaShapeMismatch`] otherwise). Entries with the
//! folded-level sentinel β = 0.0 are not emitted.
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
    CreditHierarchySpec, HierarchyDimension, IssuerBetaRow, IssuerTags, dimension_key,
};
use crate::{DependencyType, MarketDependency};
use finstack_quant_core::types::Attributes;
use serde::{Deserialize, Serialize};

/// Reserved key in [`Attributes::meta`] used to thread the issuer identifier
/// from the position into the matcher.
///
/// Set this key on the instrument's [`Attributes`] before calling the matcher.
/// If the key is absent the issuer is treated as unknown (`BucketOnly`).
pub const ISSUER_ID_META_KEY: &str = "credit::issuer_id";

/// Canonical factor ID for the generic credit (PC) factor.
pub const CREDIT_GENERIC_FACTOR_ID: &str = "credit::generic";

/// Declarative configuration for a calibrated credit-hierarchy matcher.
///
/// The matcher emits PC + per-level credit factors with calibrated betas
/// looked up from `issuer_betas`. `issuer_betas` must be sorted by
/// `issuer_id` (binary search is used). `hierarchy` defines the level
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
    /// Require the [`ISSUER_ID_META_KEY`] meta key on every credit dependency.
    ///
    /// When `true`, a credit dependency whose attributes omit the issuer id
    /// is rejected with [`FactorMatchError::MissingRequiredTag`] instead of
    /// being silently downgraded to the PC-only proxy — an absent key is
    /// usually a data-plumbing failure, and the proxy fallback drops both
    /// hierarchy exposure and idiosyncratic risk. Calibrated artifacts set
    /// this to `true`; hand-built configs default to `false` (`serde`
    /// default) so index-proxy workflows without issuer identities keep
    /// working.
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
    /// known issuer in `issuer_betas`. The list is deduplicated and sorted
    /// for stable output.
    ///
    /// # Limitations
    ///
    /// This method only enumerates factor IDs for issuers known to the calibrated
    /// `issuer_betas`. If a runtime issuer with full tags is treated as `BucketOnly`,
    /// its bucket factor IDs are not checked here.
    #[must_use]
    pub fn enumerate_factor_ids(&self) -> Vec<FactorId> {
        use std::collections::BTreeSet;
        let mut ids: BTreeSet<FactorId> = BTreeSet::new();
        ids.insert(FactorId::new(CREDIT_GENERIC_FACTOR_ID));
        let dim_paths: Vec<String> = (0..self.hierarchy.levels.len())
            .map(|k| dimension_path(&self.hierarchy, k))
            .collect();
        let mut path_buf = String::new();
        let mut seen: BTreeSet<(usize, String)> = BTreeSet::new();
        for row in &self.issuer_betas {
            for level_idx in 0..self.hierarchy.levels.len() {
                // β = 0.0 is the calibration sentinel for "level folded /
                // skipped"; folded buckets have no factor definition or
                // covariance row, so they are not enumerated (and the matcher
                // emits no entry for them either).
                if row.betas.levels.get(level_idx).copied().unwrap_or(0.0) == 0.0 {
                    continue;
                }
                if !self
                    .hierarchy
                    .write_bucket_path(&row.tags, level_idx, &mut path_buf)
                {
                    continue;
                }
                if !seen.insert((level_idx, path_buf.clone())) {
                    continue;
                }
                if let Some(dim_path) = dim_paths.get(level_idx) {
                    ids.insert(format_bucket_factor_id(level_idx, dim_path, &path_buf));
                }
            }
        }
        ids.into_iter().collect()
    }
}

/// Calibrated issuer row paired with precomputed per-level bucket factor IDs.
#[derive(Debug, Clone)]
struct PreparedIssuer {
    row: IssuerBetaRow,
    /// One slot per hierarchy level. `None` means the level is folded (`beta == 0`)
    /// or a required hierarchy tag was absent from `row.tags`.
    level_ids: Vec<Option<FactorId>>,
}

/// Calibrated credit-hierarchy matcher.
///
/// See the module-level docs for the semantics.
#[derive(Debug, Clone)]
pub(crate) struct CreditHierarchicalMatcher {
    dependency_filter: DependencyFilter,
    hierarchy: CreditHierarchySpec,
    require_issuer_id: bool,
    generic_id: FactorId,
    issuers: Vec<PreparedIssuer>,
    dim_paths: Vec<String>,
}

impl CreditHierarchicalMatcher {
    /// Creates a matcher from a calibrated config.
    #[must_use]
    pub(crate) fn new(mut config: CreditHierarchicalConfig) -> Self {
        config
            .issuer_betas
            .sort_by(|a, b| a.issuer_id.as_str().cmp(b.issuer_id.as_str()));
        let dim_paths: Vec<String> = (0..config.hierarchy.levels.len())
            .map(|k| dimension_path(&config.hierarchy, k))
            .collect();
        let mut val_path = String::new();
        let issuers = config
            .issuer_betas
            .into_iter()
            .map(|row| prepare_issuer(&config.hierarchy, &dim_paths, &mut val_path, row))
            .collect();
        Self {
            dependency_filter: config.dependency_filter,
            hierarchy: config.hierarchy,
            require_issuer_id: config.require_issuer_id,
            generic_id: FactorId::new(CREDIT_GENERIC_FACTOR_ID),
            issuers,
            dim_paths,
        }
    }

    fn lookup_row(&self, issuer_id: &str) -> Option<&PreparedIssuer> {
        let idx = self
            .issuers
            .binary_search_by(|prepared| prepared.row.issuer_id.as_str().cmp(issuer_id))
            .ok()?;
        self.issuers.get(idx)
    }
}

fn prepare_issuer(
    spec: &CreditHierarchySpec,
    dim_paths: &[String],
    val_path: &mut String,
    row: IssuerBetaRow,
) -> PreparedIssuer {
    let mut level_ids = Vec::with_capacity(spec.levels.len());
    for (level_idx, dim_path) in dim_paths.iter().enumerate() {
        let beta = row.betas.levels.get(level_idx).copied().unwrap_or(0.0);
        if beta == 0.0 || !spec.write_bucket_path(&row.tags, level_idx, val_path) {
            level_ids.push(None);
        } else {
            level_ids.push(Some(format_bucket_factor_id(level_idx, dim_path, val_path)));
        }
    }
    PreparedIssuer { row, level_ids }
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

        // Look up calibrated betas if available; otherwise fall back to 1.0.
        let prepared = issuer_id_str.and_then(|id| self.lookup_row(id));

        // A calibrated row whose beta vector disagrees with the hierarchy
        // depth is an inconsistent config; substituting β = 1.0 silently
        // would misstate risk.
        if let Some(p) = prepared
            && p.row.betas.levels.len() != self.hierarchy.levels.len()
        {
            return Err(FactorMatchError::BetaShapeMismatch {
                issuer_id: p.row.issuer_id.as_str().to_owned(),
                actual: p.row.betas.levels.len(),
                expected: self.hierarchy.levels.len(),
            });
        }

        // Emit PC factor first.
        let mut entries = Vec::with_capacity(1 + self.hierarchy.levels.len());
        let pc_beta = prepared.map_or(1.0, |p| p.row.betas.pc);
        entries.push(FactorMatchEntry {
            factor_id: self.generic_id.clone(),
            beta: pc_beta,
        });

        if let Some(p) = prepared {
            for dim in &self.hierarchy.levels {
                if !p.row.tags.0.contains_key(dimension_key(dim)) {
                    return Err(FactorMatchError::MissingRequiredTag {
                        dimension: dimension_key(dim).to_owned(),
                    });
                }
            }
            for (&beta, cached) in p.row.betas.levels.iter().zip(&p.level_ids) {
                if beta != 0.0
                    && let Some(factor_id) = cached
                {
                    entries.push(FactorMatchEntry {
                        factor_id: factor_id.clone(),
                        beta,
                    });
                }
            }
            return Ok(Some(entries));
        }

        // Unknown issuers: tags come from instrument attributes. A complete
        // absence of hierarchy tags is the documented PC-only proxy fallback;
        // a *partial* tag set is treated as a contract violation just like a
        // known issuer's missing tag — silently truncating the hierarchy
        // would under-map specific credit risk without any signal a strict
        // unmatched policy could observe.
        let tags = tags_from_attributes(&self.hierarchy, attributes)?;
        let any_hierarchy_tag_present = !tags.0.is_empty();

        let mut val_path = String::new();
        for (level_idx, dim) in self.hierarchy.levels.iter().enumerate() {
            if !tags.0.contains_key(dimension_key(dim)) {
                if any_hierarchy_tag_present {
                    return Err(FactorMatchError::MissingRequiredTag {
                        dimension: dimension_key(dim).to_owned(),
                    });
                }
                break;
            }

            if self
                .hierarchy
                .write_bucket_path(&tags, level_idx, &mut val_path)
            {
                let dim_path = self.dim_paths.get(level_idx).map_or("", String::as_str);
                entries.push(FactorMatchEntry {
                    factor_id: format_bucket_factor_id(level_idx, dim_path, &val_path),
                    beta: 1.0,
                });
            }
        }

        Ok(Some(entries))
    }
}

/// Dotted dimension-name path through the first `level_idx + 1` levels of
/// the hierarchy spec, e.g. `"Rating.Region"` for level index 1.
fn dimension_path(spec: &CreditHierarchySpec, level_idx: usize) -> String {
    let mut out = String::new();
    write_dimension_path(spec, level_idx, &mut out);
    out
}

fn write_dimension_path(spec: &CreditHierarchySpec, level_idx: usize, out: &mut String) {
    out.clear();
    for (i, dim) in spec.levels.iter().take(level_idx + 1).enumerate() {
        if i > 0 {
            out.push('.');
        }
        out.push_str(match dim {
            HierarchyDimension::Rating => "Rating",
            HierarchyDimension::Region => "Region",
            HierarchyDimension::Sector => "Sector",
            HierarchyDimension::Custom(name) => name.as_str(),
        });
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
    let rest = id.as_str().strip_prefix("credit::level")?;
    let mut parts = rest.splitn(3, "::");
    let level_idx = parts.next()?.parse::<usize>().ok()?;
    let _dim_path = parts.next()?;
    let val_path = parts.next()?;
    Some((level_idx, val_path))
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
    if level_idx >= spec.levels.len() {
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

/// Meta key under which a runtime credit-hierarchy tag is read from
/// [`Attributes::meta`]: `credit::<dimension_key>` (e.g. `credit::rating`).
///
/// Namespaced like [`ISSUER_ID_META_KEY`] so that generic instrument metadata
/// using bare keys such as `"rating"` (also consumed by `AttributeFilter`)
/// is never silently reinterpreted as a credit-hierarchy tag.
fn credit_tag_meta_key(dim: &HierarchyDimension) -> String {
    format!("credit::{}", dimension_key(dim))
}

/// Build an [`IssuerTags`] view from `attributes.meta` using the namespaced
/// [`credit_tag_meta_key`] convention.
///
/// Used as a fallback for unknown issuers (no calibrated row). Tag values
/// containing `'.'` are rejected: the dot is the bucket-path separator, and a
/// dotted runtime value would mis-segment bucket paths and factor IDs
/// (calibration enforces the same rule for calibrated issuers).
fn tags_from_attributes(
    spec: &CreditHierarchySpec,
    attrs: &Attributes,
) -> Result<IssuerTags, FactorMatchError> {
    use std::collections::BTreeMap;
    let mut map = BTreeMap::new();
    for dim in &spec.levels {
        let key = dimension_key(dim);
        if let Some(v) = attrs.get_meta(&credit_tag_meta_key(dim)) {
            if v.contains('.') {
                return Err(FactorMatchError::InvalidTagValue {
                    dimension: key.to_owned(),
                    value: v.to_owned(),
                });
            }
            map.insert(key.to_owned(), v.to_owned());
        }
    }
    Ok(IssuerTags(map))
}

#[cfg(test)]
#[path = "tests/credit.rs"]
mod tests;
