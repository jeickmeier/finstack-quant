//! Configuration and metadata filters for dependency-scoped factor matching.
//!
use super::credit::{CreditHierarchicalConfig, CreditHierarchicalMatcher};
use super::filter::DependencyFilter;
use super::matchers::{
    CascadeMatcher, FactorMatcher, FactorNode, HierarchicalMatcher, MappingRule,
    MappingTableMatcher,
};
use crate::FactorId;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Declarative configuration for a dependency-scoped hierarchical matcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HierarchicalConfig {
    /// Dependency filter applied before any tree traversal.
    #[serde(default)]
    pub dependency_filter: DependencyFilter,
    /// Root of the attribute classification tree.
    pub root: FactorNode,
}

/// Declarative matcher configuration that can be serialized and rebuilt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum MatchingConfig {
    /// Flat mapping table with first-match-wins semantics.
    MappingTable(Vec<MappingRule>),
    /// Ordered matcher cascade.
    Cascade(Vec<MatchingConfig>),
    /// Hierarchical attribute-based tree matcher.
    Hierarchical(HierarchicalConfig),
    /// Calibrated credit hierarchy matcher.
    ///
    /// Emits `(credit::generic, β_pc)` plus
    /// `(credit::level{idx}::{dim_path}::{val_path}, β_level{idx})` entries
    /// using calibrated betas from
    /// [`crate::credit::hierarchy::CreditFactorModel`].
    CreditHierarchical(CreditHierarchicalConfig),
}

// Each cascade or tree edge adds two JSON containers. Leave headroom for
// enclosing model fields below the core 96-container artifact ceiling.
const MAX_DEPTH: usize = 32;
pub(super) const MAX_ITEMS: usize = 100_000;

#[derive(Default)]
struct References {
    descriptive: BTreeSet<FactorId>,
    credit: BTreeSet<FactorId>,
}

impl MatchingConfig {
    /// Compile an admitted rulebook with authored-order priority.
    ///
    /// # Arguments
    ///
    /// * `factor_ids` - Exact, nonblank, unique factor axis of the covariance.
    ///   Every factor any branch can emit must appear on this axis.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid factor reference, ambiguous
    /// credit identity or inadmissible loading. The combined cascade and
    /// tree depth is limited to 32. The rulebook admits up to 100,000 items
    /// counting matcher nodes, rules, attribute predicates and credit loadings.
    pub fn build_matcher(&self, factor_ids: &[FactorId]) -> Result<Box<dyn FactorMatcher>> {
        self.validate(factor_ids)?;
        Ok(self.compile())
    }

    /// Return descriptive references so the model can also exclude
    /// assignment-only factors outside the canonical credit namespace.
    pub(crate) fn validate(&self, factor_ids: &[FactorId]) -> Result<BTreeSet<FactorId>> {
        let known: BTreeSet<_> = factor_ids.iter().collect();
        if known.len() != factor_ids.len()
            || factor_ids.iter().any(|id| id.as_str().trim().is_empty())
        {
            return Err(Error::Validation(
                "matcher requires unique nonblank factor IDs".into(),
            ));
        }
        let refs = self.references()?;
        for id in refs.descriptive.iter().chain(&refs.credit) {
            if !known.contains(id) {
                return Err(Error::Validation(format!(
                    "FactorModelConfig: matcher references factor_id {id:?} not present in factors"
                )));
            }
        }
        let credits = self.credit_configs();
        if !credits.is_empty() {
            // A zero or folded bucket might never emit an entry. It is still
            // owned by the hierarchy, and cannot receive a table's unit beta.
            if let Some(id) = refs.descriptive.iter().find(|id| {
                id.as_str() == crate::CREDIT_GENERIC_FACTOR_ID
                    || id.as_str().starts_with("credit::level")
            }) {
                return Err(Error::Validation(format!(
                    "table or tree cannot supply assignment_credit loading for '{id}'"
                )));
            }
            for id in factor_ids
                .iter()
                .filter(|id| id.as_str().starts_with("credit::level"))
            {
                if !credits
                    .iter()
                    .any(|credit| credit.hierarchy.parse_bucket_factor_id(id).is_some())
                {
                    return Err(Error::Validation(format!(
                        "credit bucket factor {id} disagrees with declared hierarchy"
                    )));
                }
            }
        }
        Ok(refs.descriptive)
    }

    fn compile(&self) -> Box<dyn FactorMatcher> {
        match self {
            Self::MappingTable(rules) => Box::new(MappingTableMatcher::new(rules.clone())),
            Self::Cascade(configs) => Box::new(CascadeMatcher::new(
                configs.iter().map(Self::compile).collect(),
            )),
            Self::Hierarchical(config) => Box::new(HierarchicalMatcher::new(
                config.dependency_filter.clone(),
                config.root.clone(),
            )),
            Self::CreditHierarchical(config) => {
                Box::new(CreditHierarchicalMatcher::new(config.clone()))
            }
        }
    }

    /// Collect every [`CreditHierarchicalConfig`] contained within `self`
    /// (including any nested inside cascades).
    #[must_use]
    pub fn credit_configs(&self) -> Vec<&CreditHierarchicalConfig> {
        let mut stack = vec![self];
        let mut out = Vec::new();
        while let Some(config) = stack.pop() {
            match config {
                Self::Cascade(configs) => stack.extend(configs.iter().rev()),
                Self::CreditHierarchical(credit) => out.push(credit),
                Self::MappingTable(_) | Self::Hierarchical(_) => {}
            }
        }
        out
    }

    /// Return all possible emissions, including explicit proxies, in ID order.
    ///
    /// # Errors
    ///
    /// Rejects excessive size or nesting, malformed credit rows and duplicate
    /// issuer IDs across all cascade members.
    pub fn enumerate_factor_ids(&self) -> Result<Vec<FactorId>> {
        let mut refs = self.references()?;
        refs.descriptive.append(&mut refs.credit);
        Ok(refs.descriptive.into_iter().collect())
    }

    fn references(&self) -> Result<References> {
        let mut stack = vec![(self, 1)];
        let mut remaining = MAX_ITEMS;
        let mut refs = References::default();
        let mut issuers = BTreeSet::new();
        let mut horizon = None;
        while let Some((config, depth)) = stack.pop() {
            check_depth(depth)?;
            take_items(&mut remaining, 1)?;
            match config {
                Self::MappingTable(rules) => {
                    take_items(&mut remaining, rules.len())?;
                    for rule in rules {
                        take_predicates(&mut remaining, &rule.attribute_filter)?;
                        refs.descriptive.insert(rule.factor_id.clone());
                    }
                }
                Self::Cascade(children) => {
                    check_width(remaining, stack.len(), children.len())?;
                    stack.extend(children.iter().rev().map(|child| (child, depth + 1)));
                }
                Self::Hierarchical(config) => {
                    let mut nodes = vec![(&config.root, depth + 1)];
                    while let Some((node, level)) = nodes.pop() {
                        check_depth(level)?;
                        take_items(&mut remaining, 1)?;
                        take_predicates(&mut remaining, &node.filter)?;
                        refs.descriptive.extend(node.factor_id.iter().cloned());
                        check_width(remaining, nodes.len(), node.children.len())?;
                        nodes.extend(node.children.iter().map(|child| (child, level + 1)));
                    }
                }
                Self::CreditHierarchical(credit) => {
                    check_depth(depth.saturating_add(credit.hierarchy.levels.len()))?;
                    let rows = credit
                        .issuer_betas
                        .len()
                        .saturating_add(credit.proxies.len());
                    take_items(
                        &mut remaining,
                        rows.saturating_mul(credit.hierarchy.levels.len() + 1),
                    )?;
                    if horizon.replace(credit.horizon_years).is_some_and(|h| {
                        h.partial_cmp(&credit.horizon_years) != Some(std::cmp::Ordering::Equal)
                    }) {
                        return Err(Error::Validation(
                            "credit matching configurations must share one horizon_years".into(),
                        ));
                    }
                    refs.credit.extend(credit.collect_ids(&mut issuers)?);
                }
            }
        }
        Ok(refs)
    }
}

pub(super) fn check_depth(depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(Error::Validation(format!(
            "matching depth exceeds {MAX_DEPTH}"
        )));
    }
    Ok(())
}

pub(super) fn take_items(remaining: &mut usize, count: usize) -> Result<()> {
    *remaining = remaining
        .checked_sub(count)
        .ok_or_else(|| Error::Validation(format!("matching size exceeds {MAX_ITEMS} items")))?;
    Ok(())
}

fn check_width(mut remaining: usize, pending: usize, children: usize) -> Result<()> {
    take_items(&mut remaining, pending)?;
    take_items(&mut remaining, children)
}

fn take_predicates(remaining: &mut usize, filter: &super::filter::AttributeFilter) -> Result<()> {
    take_items(remaining, filter.tags.len())?;
    take_items(remaining, filter.meta.len())
}

#[cfg(test)]
mod tests {
    use super::super::deepest_match;
    use super::*;
    use crate::FactorId;
    use crate::matching::{AttributeFilter, DependencyFilter};
    use crate::{DependencyType, MarketDependency};
    use finstack_quant_core::types::{Attributes, CurveId};

    #[test]
    fn test_matching_config_mapping_table() {
        let config = MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter {
                dependency_type: Some(DependencyType::Credit),
                curve_type: None,
                id: None,
            },
            attribute_filter: AttributeFilter::default(),
            factor_id: FactorId::new("Credit"),
        }]);

        let matcher = config.build_matcher(&[FactorId::new("Credit")]).unwrap();
        let dep = MarketDependency::CreditCurve {
            id: CurveId::new("X"),
        };
        assert_eq!(
            deepest_match(matcher.as_ref(), &dep, &Attributes::default()),
            Some(FactorId::new("Credit"))
        );
    }

    #[test]
    fn test_matching_config_cascade() {
        let config = MatchingConfig::Cascade(vec![
            MatchingConfig::MappingTable(vec![MappingRule {
                dependency_filter: DependencyFilter {
                    dependency_type: Some(DependencyType::Spot),
                    curve_type: None,
                    id: Some("SPECIAL".into()),
                },
                attribute_filter: AttributeFilter::default(),
                factor_id: FactorId::new("Special"),
            }]),
            MatchingConfig::MappingTable(vec![MappingRule {
                dependency_filter: DependencyFilter::default(),
                attribute_filter: AttributeFilter::default(),
                factor_id: FactorId::new("Fallback"),
            }]),
        ]);

        let matcher = config
            .build_matcher(&[FactorId::new("Special"), FactorId::new("Fallback")])
            .unwrap();

        let dep1 = MarketDependency::Spot {
            id: "SPECIAL".into(),
        };
        assert_eq!(
            deepest_match(matcher.as_ref(), &dep1, &Attributes::default()),
            Some(FactorId::new("Special"))
        );

        let dep2 = MarketDependency::Spot { id: "OTHER".into() };
        assert_eq!(
            deepest_match(matcher.as_ref(), &dep2, &Attributes::default()),
            Some(FactorId::new("Fallback"))
        );
    }

    #[test]
    fn test_matching_config_serde_roundtrip() {
        let config = MatchingConfig::Cascade(vec![
            MatchingConfig::MappingTable(vec![]),
            MatchingConfig::Hierarchical(HierarchicalConfig {
                dependency_filter: DependencyFilter {
                    dependency_type: Some(DependencyType::Credit),
                    curve_type: None,
                    id: None,
                },
                root: FactorNode {
                    factor_id: Some(FactorId::new("Root")),
                    filter: AttributeFilter::default(),
                    children: vec![],
                },
            }),
        ]);
        let json_result = serde_json::to_string(&config);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        let roundtrip_result: std::result::Result<MatchingConfig, _> = serde_json::from_str(&json);
        assert!(roundtrip_result.is_ok());
        let Ok(roundtrip) = roundtrip_result else {
            return;
        };

        assert_eq!(config, roundtrip);
    }

    #[test]
    fn restored_fx_inventory_retains_authored_overlaps_and_cascade_path() {
        use crate::{MatchEvidence, MatchSelection};
        use finstack_quant_core::currency::Currency;
        let config: MatchingConfig = serde_json::from_str(r#"{
            "cascade":[
                {"mapping_table":[]},
                {"cascade":[{"mapping_table":[
                    {"dependency_filter":{"dependency_type":"fx"},"attribute_filter":{"tags":["desk"]},"factor_id":"broad"},
                    {"dependency_filter":{"id":"USD/EUR"},"attribute_filter":{},"factor_id":"direct"},
                    {"dependency_filter":{"id":"EUR/USD"},"attribute_filter":{},"factor_id":"reverse"},
                    {"dependency_filter":{},"attribute_filter":{"meta":[["country","US"]]},"factor_id":"country"}
                ]}]}
            ]
        }"#).unwrap();
        let ids = ["broad", "direct", "reverse", "country"].map(FactorId::new);
        assert!(config.build_matcher(&ids[..3]).is_err());
        let matcher = config.build_matcher(&ids).unwrap();
        let direct = MarketDependency::FxPair {
            base: Currency::USD,
            quote: Currency::EUR,
        };
        let reverse = MarketDependency::FxPair {
            base: Currency::EUR,
            quote: Currency::USD,
        };
        let attrs = Attributes::default()
            .with_tag("desk")
            .with_meta("country", "US");
        let matched = matcher.match_factor(&direct, &attrs).unwrap().unwrap();
        assert_eq!(matched.entries[0].factor_id, FactorId::new("broad"));
        assert_eq!(
            matched.evidence,
            MatchEvidence {
                cascade: vec![1, 0],
                selection: MatchSelection::MappingTable {
                    rule: 0,
                    overlaps: vec![1, 3]
                },
            }
        );
        let matched = matcher
            .match_factor(&reverse, &Attributes::default())
            .unwrap()
            .unwrap();
        assert_eq!(matched.entries[0].factor_id, FactorId::new("reverse"));
        assert_eq!(
            matched.evidence.selection,
            MatchSelection::MappingTable {
                rule: 2,
                overlaps: vec![]
            }
        );
        let other = MarketDependency::Series { id: "CPI".into() };
        assert_eq!(
            matcher
                .match_factor(&other, &Attributes::default())
                .unwrap(),
            None
        );
    }

    #[test]
    fn restored_tree_prunes_parents_and_keeps_first_deep_tie() {
        let config: MatchingConfig = serde_json::from_str(
            r#"{
            "hierarchical":{"root":{"filter":{},"factor_id":"broad","children":[
                {"filter":{"tags":["excluded"]},"children":[
                    {"filter":{},"factor_id":"excluded"}
                ]},
                {"filter":{},"children":[
                    {"filter":{},"factor_id":"winner"},
                    {"filter":{},"factor_id":"tied"}
                ]}
            ]}}
        }"#,
        )
        .unwrap();
        let ids = ["broad", "excluded", "winner", "tied"].map(FactorId::new);
        assert!(config.build_matcher(&ids[..3]).is_err());
        let matcher = config.build_matcher(&ids).unwrap();
        let dep = MarketDependency::Spot { id: "AAPL".into() };
        let matched = matcher
            .match_factor(&dep, &Attributes::default())
            .unwrap()
            .unwrap();
        assert_eq!(matched.entries[0].factor_id, FactorId::new("winner"));
        assert_eq!(
            matched.evidence.selection,
            crate::MatchSelection::Hierarchical { path: vec![1, 0] }
        );
    }

    #[test]
    fn size_and_depth_checked_before_recursive_compilation() {
        let mut config = MatchingConfig::MappingTable(vec![]);
        for _ in 1..32 {
            config = MatchingConfig::Cascade(vec![config]);
        }
        assert!(config.build_matcher(&[]).is_ok());
        let deep = MatchingConfig::Cascade(vec![config]);
        assert!(deep.build_matcher(&[]).is_err());
        let json = serde_json::to_string(&deep).unwrap();
        let restored: MatchingConfig = serde_json::from_str(&json).unwrap();
        assert!(restored.build_matcher(&[]).is_err());

        let mut root = FactorNode {
            filter: AttributeFilter::default(),
            factor_id: None,
            children: vec![],
        };
        for _ in 1..32 {
            root = FactorNode {
                filter: AttributeFilter::default(),
                factor_id: None,
                children: vec![root],
            };
        }
        let deep = MatchingConfig::Hierarchical(HierarchicalConfig {
            root,
            dependency_filter: DependencyFilter::default(),
        });
        assert!(deep.build_matcher(&[]).is_err());

        let wide = MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter::default(),
            attribute_filter: AttributeFilter {
                tags: vec!["x".into(); 99_999],
                meta: vec![],
            },
            factor_id: FactorId::new("Rates"),
        }]);
        assert!(wide.build_matcher(&[FactorId::new("Rates")]).is_err());
        let encoding = serde_json::to_string(&wide).unwrap();
        let restored: MatchingConfig = serde_json::from_str(&encoding).unwrap();
        assert!(restored.build_matcher(&[FactorId::new("Rates")]).is_err());
    }
}
