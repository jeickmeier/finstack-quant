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
use super::matchers::{
    FactorMatch, FactorMatchEntry, FactorMatchError, FactorMatcher, MatchSelection,
};
use crate::FactorId;
use crate::credit::factor_id::{
    CREDIT_GENERIC_FACTOR_ID, bucket_factor_id, bucket_factor_id_from_path,
};
use crate::credit::hierarchy::{
    BetaSource, CreditHierarchySpec, IssuerBetaRow, IssuerBetas, IssuerProxy, IssuerTags,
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
    ///
    /// # Errors
    ///
    /// Rejects malformed hierarchy dimensions, tags, proxies, loadings,
    /// duplicate issuers, invalid forecast horizons and issuer variances.
    pub fn enumerate_factor_ids(&self) -> finstack_quant_core::Result<Vec<FactorId>> {
        self.collect_ids(&mut BTreeSet::new())
    }

    pub(super) fn collect_ids<'a>(
        &'a self,
        issuers: &mut BTreeSet<&'a IssuerId>,
    ) -> finstack_quant_core::Result<Vec<FactorId>> {
        use finstack_quant_core::{Error, validation::validate_f64_non_negative};
        validate_f64_non_negative(self.horizon_years, "credit horizon_years")?;
        self.hierarchy.validate_dimensions()?;
        for row in &self.issuer_betas {
            if !issuers.insert(&row.issuer_id) {
                return Err(Error::Validation(format!(
                    "FactorModelConfig: duplicate issuer_id {:?} in credit hierarchical matching config",
                    row.issuer_id
                )));
            }
            if row.issuer_id.as_str().trim().is_empty()
                || row.betas.levels.len() != self.hierarchy.levels.len()
                || !row.matching_loadings_valid()
                || self.hierarchy.bucket_paths(&row.tags).is_err()
            {
                return Err(Error::Validation(format!(
                    "invalid credit tags or loading dimensions for issuer {}",
                    row.issuer_id
                )));
            }
            row.residual_variance(self.horizon_years)?;
        }
        for (id, proxy) in &self.proxies {
            if id.as_str().trim().is_empty()
                || !proxy.valid_for(&self.hierarchy)
                || !issuers.insert(id)
            {
                return Err(Error::Validation(format!(
                    "invalid or duplicate credit proxy {id}"
                )));
            }
        }
        let mut ids = BTreeSet::from([FactorId::new(CREDIT_GENERIC_FACTOR_ID)]);
        for (tags, betas) in self
            .issuer_betas
            .iter()
            .map(|row| (&row.tags, &row.betas))
            .chain(self.proxies.values().map(|row| (&row.tags, &row.betas)))
        {
            for (level, &beta) in betas.levels.iter().enumerate() {
                if beta != 0.0 {
                    let id = bucket_factor_id(&self.hierarchy, tags, level).ok_or_else(|| {
                        Error::Validation(format!("invalid credit bucket at level {level}"))
                    })?;
                    ids.insert(id);
                }
            }
        }
        Ok(ids.into_iter().collect())
    }
}

type PreparedEntries = Result<FactorMatch, FactorMatchError>;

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
                let folded = row
                    .loadings
                    .iter()
                    .skip(1)
                    .enumerate()
                    .filter_map(|(i, d)| (d.source == BetaSource::Folded).then_some(i))
                    .collect();
                prepare_issuer(
                    &config.hierarchy,
                    &row.issuer_id,
                    &row.tags,
                    &row.betas,
                    folded,
                    None,
                )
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
                let folded = proxy
                    .folds()
                    .enumerate()
                    .filter_map(|(i, folded)| folded.then_some(i))
                    .collect();
                prepare_issuer(
                    &config.hierarchy,
                    &id,
                    &proxy.tags,
                    &proxy.betas,
                    folded,
                    Some(proxy.source),
                )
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
    folded_levels: Vec<usize>,
    proxy_source: Option<String>,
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
    let mut zero_levels = Vec::new();
    for (i, (path, &beta)) in paths.iter().zip(&betas.levels).enumerate() {
        if beta != 0.0 {
            let factor_id = bucket_factor_id_from_path(spec, i, path).ok_or_else(|| {
                FactorMatchError::InvalidCreditRow {
                    issuer_id: id.to_string(),
                }
            })?;
            entries.push(FactorMatchEntry { factor_id, beta });
        } else if !folded_levels.contains(&i) {
            zero_levels.push(i);
        }
    }
    Ok(FactorMatch::new(
        entries,
        MatchSelection::Credit {
            issuer_id: id.to_string(),
            proxy_source,
            zero_levels,
            folded_levels,
        },
    ))
}

impl FactorMatcher for CreditHierarchicalMatcher {
    fn match_factor(
        &self,
        dependency: &MarketDependency,
        attributes: &Attributes,
    ) -> Result<Option<FactorMatch>, FactorMatchError> {
        if !self.dependency_filter.matches(dependency) {
            return Ok(None);
        }
        // The matcher only emits factors for credit-side dependencies
        // regardless of how the user configured `dependency_filter`.
        if !dependency.matches_dependency_type(DependencyType::Credit) {
            return Ok(None);
        }

        let issuer_id_str = attributes.get_meta(ISSUER_ID_META_KEY);
        if let Some(issuer_id) = issuer_id_str
            && issuer_id.trim().is_empty()
        {
            return Err(FactorMatchError::InvalidTagValue {
                dimension: ISSUER_ID_META_KEY.to_owned(),
                value: issuer_id.to_owned(),
            });
        }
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

#[cfg(test)]
#[path = "tests/credit.rs"]
mod tests;
