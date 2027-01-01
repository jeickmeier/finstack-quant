//! Structural checks shared by assignment production and report restoration.

use super::config::{MAX_ITEMS, check_depth, take_items};
use super::matchers::{MatchEvidence, MatchSelection};
use crate::credit::factor_id::parse_bucket_paths;
use crate::credit::hierarchy::{CreditHierarchySpec, HierarchyDimension};
use crate::{CREDIT_GENERIC_FACTOR_ID, DependencyType, FactorId, MarketDependency};
use finstack_quant_core::{Error, Result};
use std::collections::BTreeSet;

type Mapping = (MarketDependency, FactorId, f64);

impl MatchEvidence {
    /// Check the shape of one selected loading vector against the recorded
    /// matcher. This cannot establish which predicates won without a rulebook.
    ///
    /// # Arguments
    ///
    /// * `mappings` - All consecutive rows for one dependency in emission order,
    ///   each containing its exact dependency, nonblank factor ID and finite
    ///   signed dimensionless beta. Table and tree matches emit a single unit
    ///   loading. Credit matches emit the generic loading before active levels.
    ///
    /// # Errors
    ///
    /// Rejects impossible paths, rule order, issuer identity, factor order,
    /// zero or fold evidence, or a loading inconsistent with its matcher.
    pub fn validate_mappings(&self, mappings: &[(MarketDependency, FactorId, f64)]) -> Result<()> {
        let Some((dep, _, _)) = mappings.first() else {
            return Err(Error::Validation("empty assignment mapping".into()));
        };
        if mappings
            .iter()
            .any(|(d, id, beta)| d != dep || id.as_str().trim().is_empty() || !beta.is_finite())
        {
            return Err(Error::Validation(
                "invalid assignment dependency, factor or beta".into(),
            ));
        }
        // The root belongs to the item budget. At each step the selected
        // child and all earlier siblings must fit in an admitted rulebook.
        let mut budget = MAX_ITEMS - 1;
        let depth = self.cascade.len() + 1;
        check_depth(depth)?;
        take_path(&mut budget, &self.cascade)?;
        match &self.selection {
            MatchSelection::MappingTable { rule, overlaps } => {
                if !std::iter::once(rule)
                    .chain(overlaps)
                    .is_sorted_by(|a, b| a < b)
                {
                    return Err(Error::Validation(
                        "assignment overlaps must follow the winning rule in order".into(),
                    ));
                }
                take_items(
                    &mut budget,
                    overlaps.last().unwrap_or(rule).saturating_add(1),
                )?;
                unit_loading(mappings)
            }
            MatchSelection::Hierarchical { path } => {
                check_depth(depth + 1 + path.len())?;
                take_items(&mut budget, 1)?;
                take_path(&mut budget, path)?;
                unit_loading(mappings)
            }
            MatchSelection::Credit {
                issuer_id,
                proxy_source,
                zero_levels,
                folded_levels,
            } => {
                if !dep.matches_dependency_type(DependencyType::Credit)
                    || issuer_id.trim().is_empty()
                    // Uncalibrated names have no fitted zeros. A proxy
                    // authorizes each omitted level as a structural fold.
                    || proxy_source.as_ref().is_some_and(|source| {
                        source.trim().is_empty() || !zero_levels.is_empty()
                    })
                {
                    return Err(Error::Validation(
                        "invalid credit dependency, issuer or proxy source in assignment".into(),
                    ));
                }
                let levels = mappings.len() - 1 + zero_levels.len() + folded_levels.len();
                check_depth(depth + levels)?;
                take_items(&mut budget, levels + 1)?;
                credit_loadings(mappings, zero_levels, folded_levels, levels)
            }
        }
    }
}

fn take_path(budget: &mut usize, path: &[usize]) -> Result<()> {
    for index in path {
        take_items(budget, index.saturating_add(1))?;
    }
    Ok(())
}

fn unit_loading(mappings: &[Mapping]) -> Result<()> {
    if mappings.len() != 1 || mappings[0].2.to_bits() != 1.0_f64.to_bits() {
        return Err(Error::Validation(
            "a table or tree assignment requires exactly one unit loading".into(),
        ));
    }
    Ok(())
}

fn credit_loadings(
    mappings: &[Mapping],
    zeros: &[usize],
    folds: &[usize],
    levels: usize,
) -> Result<()> {
    // A zero generic beta remains explicit. Every hierarchy level appears
    // once, either as a nonzero loading or in exactly one omission list.
    if mappings[0].1.as_str() != CREDIT_GENERIC_FACTOR_ID
        || !zeros.is_sorted_by(|a, b| a < b)
        || !folds.is_sorted_by(|a, b| a < b)
    {
        return Err(Error::Validation(
            "invalid generic credit loading or omitted level order".into(),
        ));
    }
    let mut covered: BTreeSet<_> = zeros.iter().chain(folds).copied().collect();
    let mut previous = None;
    for (_, id, beta) in &mappings[1..] {
        let Some((level, dimensions, values)) = parse_bucket_paths(id) else {
            return Err(Error::Validation(
                "noncanonical credit assignment bucket".into(),
            ));
        };
        if *beta == 0.0
            || level >= levels
            || previous
                .is_some_and(|(d, v)| !extends_path(dimensions, d) || !extends_path(values, v))
        {
            return Err(Error::Validation(
                "inconsistent credit assignment level, path or beta".into(),
            ));
        }
        covered.insert(level);
        previous = Some((dimensions, values));
    }
    // Check the deepest visible dimension path with the same key rules
    // as matcher admission. For example, Rating.rating aliases one key.
    if let Some((path, _)) = previous {
        CreditHierarchySpec {
            levels: path
                .split('.')
                .map(|label| match label {
                    "Rating" => HierarchyDimension::Rating,
                    "Region" => HierarchyDimension::Region,
                    "Sector" => HierarchyDimension::Sector,
                    custom => HierarchyDimension::Custom(custom.into()),
                })
                .collect(),
        }
        .validate_dimensions()?;
    }
    if !covered.into_iter().eq(0..levels) {
        return Err(Error::Validation(
            "missing or duplicate credit assignment level".into(),
        ));
    }
    Ok(())
}

fn extends_path(path: &str, parent: &str) -> bool {
    path.strip_prefix(parent)
        .is_some_and(|suffix| suffix.starts_with('.'))
}
