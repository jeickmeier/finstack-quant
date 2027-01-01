//! `FactorMatcher` trait and its built-in implementations.
//!
//! Three matchers are provided:
//! - `MappingTableMatcher`: flat rule-table lookup, first match wins.
//! - `HierarchicalMatcher`: tree traversal, deepest match wins.
//! - `CascadeMatcher`: ordered fallback chain over other matchers.
//!
//! A fourth matcher, `CreditHierarchicalMatcher`, is only constructed
//! through [`super::MatchingConfig::CreditHierarchical`] and lives in
//! [`super::credit`].

use super::filter::{AttributeFilter, DependencyFilter};
use crate::FactorId;
use crate::MarketDependency;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::types::Attributes;
use serde::{Deserialize, Serialize};

/// One factor match decorated with a beta loading.
///
/// For most matchers this collapses to `(factor_id, 1.0)` — one entry per
/// dependency, beta = 1. The credit hierarchy matcher emits multiple entries with
/// calibrated betas read from a [`crate::credit::hierarchy::IssuerBetaRow`].
#[derive(Debug, Clone, PartialEq)]
pub struct FactorMatchEntry {
    /// Matched factor identifier.
    pub factor_id: FactorId,
    /// Beta loading on the matched factor.
    pub beta: f64,
}

/// Successful match, including the path used to select the loading vector.
#[derive(Debug, Clone, PartialEq)]
pub struct FactorMatch {
    /// Ordered factors, with signed, dimensionless loadings.
    pub entries: Vec<FactorMatchEntry>,
    /// Origin of this assignment, including observed rule overlaps.
    pub evidence: MatchEvidence,
}

/// Authored matcher positions for one dependency and instrument.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatchEvidence {
    /// Zero-based matcher indices, outermost cascade first.
    pub cascade: Vec<usize>,
    /// Winner within the selected matcher.
    pub selection: MatchSelection,
}

/// Evidence retained for a single winning matcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum MatchSelection {
    /// All matching rules, in authored priority order.
    MappingTable {
        /// Zero-based index of the first matching rule.
        rule: usize,
        /// Later matching rule indices shadowed by the winning rule.
        overlaps: Vec<usize>,
    },
    /// Deepest eligible factor-bearing node, first in authored order on ties.
    Hierarchical {
        /// Zero-based child indices from the root. Empty selects the root.
        path: Vec<usize>,
    },
    /// Issuer row or explicitly authorized new-name proxy.
    Credit {
        /// Exact issuer metadata key value.
        issuer_id: String,
        /// Proxy authorization source, absent for a known issuer row.
        proxy_source: Option<String>,
        /// Zero-based hierarchy indices omitted because of a zero loading.
        zero_levels: Vec<usize>,
        /// Zero-based hierarchy indices skipped by a structural fold.
        folded_levels: Vec<usize>,
    },
}

impl FactorMatch {
    pub(super) fn new(entries: Vec<FactorMatchEntry>, selection: MatchSelection) -> Self {
        Self {
            entries,
            evidence: MatchEvidence {
                cascade: Vec::new(),
                selection,
            },
        }
    }
}

/// Error returned by [`FactorMatcher::match_factor`] when the
/// matcher can determine the dependency is in scope but cannot produce
/// a deterministic answer (e.g. a required issuer tag is missing).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FactorMatchError {
    /// A credit rule owns the dependency but has no authorized loading.
    /// This stops wildcard cascade fallback. Assignment reports incomplete
    /// coverage under Warn and fails under Strict.
    #[error("no authorized credit loading for issuer {issuer_id:?}")]
    UnmatchedCreditIssuer {
        /// Optional issuer metadata, absent only when the rule allows it.
        issuer_id: Option<String>,
    },
    /// A required issuer tag is missing for hierarchy bucketing.
    #[error(
        "credit-hierarchical matcher: issuer tag for dimension '{dimension}' is required but missing"
    )]
    MissingRequiredTag {
        /// Hierarchy dimension key that was not found.
        dimension: String,
    },
    /// A calibrated issuer row is structurally inconsistent with the
    /// hierarchy (e.g. `betas.levels` length disagrees with the number of
    /// hierarchy levels). Silently substituting β = 1.0 would misstate risk.
    #[error(
        "credit-hierarchical matcher: issuer '{issuer_id}' has {actual} level betas, \
         expected {expected}; the calibrated config is inconsistent"
    )]
    BetaShapeMismatch {
        /// Issuer whose beta row is malformed.
        issuer_id: String,
        /// Number of betas found on the row.
        actual: usize,
        /// Number of hierarchy levels expected.
        expected: usize,
    },
    /// Nonfinite credit loading or invalid explicit proxy.
    #[error("invalid credit loading or proxy authorization for issuer {issuer_id}")]
    InvalidCreditRow {
        /// Issuer whose exposure cannot be emitted.
        issuer_id: String,
    },
    /// The value is blank or contains a reserved path delimiter.
    #[error("invalid credit tag value {value:?} for dimension '{dimension}'")]
    InvalidTagValue {
        /// Hierarchy dimension key whose value is invalid.
        dimension: String,
        /// The offending tag value.
        value: String,
    },
}

/// Matches a market dependency and instrument attributes to factor identifiers.
pub trait FactorMatcher: Send + Sync {
    /// Returns ordered factor loadings and assignment evidence, or `None` for no match.
    ///
    /// Most matchers produce a single entry with `beta = 1.0`; the credit
    /// hierarchy matcher emits multiple entries per dependency.
    ///
    /// # Arguments
    ///
    /// * `dependency` - Market input to match against the configured rules.
    /// * `attributes` - Instrument metadata used for selection. Credit rules
    ///   resolve the issuer ID against authorized loading rows.
    ///
    /// # Errors
    ///
    /// Returns [`FactorMatchError`] when the matcher recognised the dependency
    /// but the inputs (typically issuer tags) violate the matcher's contract.
    /// [`FactorMatchError::UnmatchedCreditIssuer`] stops cascade fallback
    /// and lets the assignment policy determine whether to report or reject
    /// the incomplete coverage.
    fn match_factor(
        &self,
        dependency: &MarketDependency,
        attributes: &Attributes,
    ) -> Result<Option<FactorMatch>, FactorMatchError>;
}

/// Helper: lift a single matched factor id into the canonical
/// `Vec<FactorMatchEntry>` shape with `beta = 1.0`.
#[inline]
fn one_entry(factor_id: FactorId) -> Vec<FactorMatchEntry> {
    vec![FactorMatchEntry {
        factor_id,
        beta: 1.0,
    }]
}

/// A single matching rule from dependency and attribute filters to a factor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MappingRule {
    /// Dependency-side filter.
    pub dependency_filter: DependencyFilter,
    /// Instrument metadata filter.
    pub attribute_filter: AttributeFilter,
    /// Factor assigned when both filters match.
    #[schemars(with = "String", regex(pattern = r"\S"))]
    pub factor_id: FactorId,
}

/// Flat lookup-table matcher where the first matching rule wins.
#[derive(Debug, Clone, Default)]
pub(crate) struct MappingTableMatcher {
    rules: Vec<MappingRule>,
    /// Rule indices with an exact `dependency_filter.id`, grouped by that id
    /// in declaration order.
    exact_by_id: FxHashMap<String, Vec<usize>>,
    /// Rule indices with `dependency_filter.id == None`, in declaration order.
    wildcards: Vec<usize>,
}

impl MappingTableMatcher {
    /// Creates a matcher from an ordered set of rules.
    ///
    /// First-match-wins is preserved: an earlier wildcard still beats a later
    /// exact-id rule when both match.
    ///
    /// # Arguments
    ///
    /// * `rules` - Ordered mapping rules. Exact-id rules are indexed for
    ///   lookup; rules with no id remain a sequential wildcard scan.
    #[must_use]
    pub(crate) fn new(rules: Vec<MappingRule>) -> Self {
        let (exact_by_id, wildcards) = index_mapping_rules(&rules);
        Self {
            rules,
            exact_by_id,
            wildcards,
        }
    }
}

fn index_mapping_rules(rules: &[MappingRule]) -> (FxHashMap<String, Vec<usize>>, Vec<usize>) {
    let mut exact_by_id: FxHashMap<String, Vec<usize>> = FxHashMap::default();
    let mut wildcards = Vec::new();
    for (idx, rule) in rules.iter().enumerate() {
        match rule.dependency_filter.id.as_deref() {
            Some(id) => exact_by_id.entry(id.to_owned()).or_default().push(idx),
            None => wildcards.push(idx),
        }
    }
    (exact_by_id, wildcards)
}

fn rule_matches(
    rule: &MappingRule,
    dependency: &MarketDependency,
    attributes: &Attributes,
) -> bool {
    rule.dependency_filter.matches_without_id(dependency)
        && rule.attribute_filter.matches(attributes)
}

impl FactorMatcher for MappingTableMatcher {
    fn match_factor(
        &self,
        dependency: &MarketDependency,
        attributes: &Attributes,
    ) -> Result<Option<FactorMatch>, FactorMatchError> {
        let lookup_id = dependency.lookup_id();
        let mut hits: Vec<usize> = self
            .exact_by_id
            .get(lookup_id.as_ref())
            .into_iter()
            .flatten()
            .chain(&self.wildcards)
            .copied()
            .filter(|&idx| {
                self.rules
                    .get(idx)
                    .is_some_and(|rule| rule_matches(rule, dependency, attributes))
            })
            .collect();
        hits.sort_unstable();
        let Some((&rule, overlaps)) = hits.split_first() else {
            return Ok(None);
        };
        Ok(self.rules.get(rule).map(|selected| {
            FactorMatch::new(
                one_entry(selected.factor_id.clone()),
                MatchSelection::MappingTable {
                    rule,
                    overlaps: overlaps.to_vec(),
                },
            )
        }))
    }
}

/// A node in a hierarchical factor classification tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorNode {
    /// Factor assigned at this node when it is a valid classification level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("pattern" = r"\S"))]
    pub factor_id: Option<FactorId>,
    /// Filter that must match for this node to participate in traversal.
    pub filter: AttributeFilter,
    /// Child nodes representing more specific classifications.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<FactorNode>,
}

/// Tree-based matcher where the deepest matching factor assignment wins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HierarchicalMatcher {
    dependency_filter: DependencyFilter,
    root: FactorNode,
}

impl HierarchicalMatcher {
    /// Creates a matcher scoped to dependencies satisfying the provided filter.
    #[must_use]
    pub(crate) fn new(dependency_filter: DependencyFilter, root: FactorNode) -> Self {
        Self {
            dependency_filter,
            root,
        }
    }

    fn find_best_match(
        node: &FactorNode,
        attrs: &Attributes,
        path: &mut Vec<usize>,
        best: &mut Option<(Vec<usize>, FactorId)>,
    ) {
        if !node.filter.matches(attrs) {
            return;
        }
        if let Some(id) = &node.factor_id
            && best
                .as_ref()
                .is_none_or(|(prior, _)| prior.len() < path.len())
        {
            *best = Some((path.clone(), id.clone()));
        }
        for (index, child) in node.children.iter().enumerate() {
            path.push(index);
            Self::find_best_match(child, attrs, path, best);
            path.pop();
        }
    }
}

impl FactorMatcher for HierarchicalMatcher {
    fn match_factor(
        &self,
        dependency: &MarketDependency,
        attributes: &Attributes,
    ) -> Result<Option<FactorMatch>, FactorMatchError> {
        if !self.dependency_filter.matches(dependency) {
            return Ok(None);
        }
        let mut best = None;
        Self::find_best_match(&self.root, attributes, &mut Vec::new(), &mut best);
        Ok(best.map(|(path, factor_id)| {
            FactorMatch::new(one_entry(factor_id), MatchSelection::Hierarchical { path })
        }))
    }
}

/// Ordered matcher chain that returns the first successful factor match.
pub(crate) struct CascadeMatcher {
    matchers: Vec<Box<dyn FactorMatcher>>,
}

impl CascadeMatcher {
    /// Creates a cascade from matchers tried in priority order.
    #[must_use]
    pub(crate) fn new(matchers: Vec<Box<dyn FactorMatcher>>) -> Self {
        Self { matchers }
    }
}

impl FactorMatcher for CascadeMatcher {
    fn match_factor(
        &self,
        dependency: &MarketDependency,
        attributes: &Attributes,
    ) -> Result<Option<FactorMatch>, FactorMatchError> {
        for (index, matcher) in self.matchers.iter().enumerate() {
            if let Some(mut matched) = matcher.match_factor(dependency, attributes)?
                && !matched.entries.is_empty()
            {
                matched.evidence.cascade.insert(0, index);
                return Ok(Some(matched));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
pub(crate) fn deepest_match(
    matcher: &dyn FactorMatcher,
    dependency: &crate::MarketDependency,
    attributes: &finstack_quant_core::types::Attributes,
) -> Option<crate::FactorId> {
    matcher
        .match_factor(dependency, attributes)
        .expect("valid dependency and matcher")
        .and_then(|matched| matched.entries.last().map(|entry| entry.factor_id.clone()))
}

#[cfg(test)]
mod tests_mapping_table {
    use super::*;
    use crate::{CurveType, DependencyType, MarketDependency};
    use finstack_quant_core::types::CurveId;

    #[test]
    fn test_empty_table_matches_nothing() {
        let matcher = MappingTableMatcher::new(vec![]);
        let dep = MarketDependency::Spot { id: "AAPL".into() };
        let attrs = Attributes::default();
        assert_eq!(deepest_match(&matcher, &dep, &attrs), None);
    }

    #[test]
    fn test_first_match_wins() {
        let matcher = MappingTableMatcher::new(vec![
            MappingRule {
                dependency_filter: DependencyFilter {
                    dependency_type: Some(DependencyType::Credit),
                    curve_type: None,
                    id: None,
                },
                attribute_filter: AttributeFilter {
                    tags: vec!["energy".into()],
                    meta: vec![("rating".into(), "CCC".into())],
                },
                factor_id: FactorId::new("NA-Energy-CCC"),
            },
            MappingRule {
                dependency_filter: DependencyFilter {
                    dependency_type: Some(DependencyType::Credit),
                    curve_type: None,
                    id: None,
                },
                attribute_filter: AttributeFilter::default(),
                factor_id: FactorId::new("Generic-Credit"),
            },
        ]);

        let dep = MarketDependency::CreditCurve {
            id: CurveId::new("ACME-HAZARD"),
        };

        let attrs1 = Attributes::default()
            .with_tag("energy")
            .with_meta("rating", "CCC");
        assert_eq!(
            deepest_match(&matcher, &dep, &attrs1),
            Some(FactorId::new("NA-Energy-CCC"))
        );

        let attrs2 = Attributes::default().with_tag("financials");
        assert_eq!(
            deepest_match(&matcher, &dep, &attrs2),
            Some(FactorId::new("Generic-Credit"))
        );
    }

    #[test]
    fn earlier_wildcard_beats_later_exact_id() {
        let matcher = MappingTableMatcher::new(vec![
            MappingRule {
                dependency_filter: DependencyFilter {
                    dependency_type: Some(DependencyType::Credit),
                    curve_type: None,
                    id: None,
                },
                attribute_filter: AttributeFilter::default(),
                factor_id: FactorId::new("Wildcard-Credit"),
            },
            MappingRule {
                dependency_filter: DependencyFilter {
                    dependency_type: Some(DependencyType::Credit),
                    curve_type: None,
                    id: Some("ACME-HAZARD".into()),
                },
                attribute_filter: AttributeFilter::default(),
                factor_id: FactorId::new("ACME-Specific"),
            },
        ]);
        let dep = MarketDependency::CreditCurve {
            id: CurveId::new("ACME-HAZARD"),
        };
        assert_eq!(
            deepest_match(&matcher, &dep, &Attributes::default()),
            Some(FactorId::new("Wildcard-Credit"))
        );
    }

    #[test]
    fn exact_id_hit_does_not_require_later_exact_rules() {
        let matcher = MappingTableMatcher::new(vec![
            MappingRule {
                dependency_filter: DependencyFilter {
                    dependency_type: Some(DependencyType::Discount),
                    curve_type: None,
                    id: Some("CURVE-0".into()),
                },
                attribute_filter: AttributeFilter::default(),
                factor_id: FactorId::new("First"),
            },
            MappingRule {
                dependency_filter: DependencyFilter {
                    dependency_type: Some(DependencyType::Discount),
                    curve_type: None,
                    id: Some("CURVE-LAST".into()),
                },
                attribute_filter: AttributeFilter::default(),
                factor_id: FactorId::new("Last"),
            },
        ]);
        let dep = MarketDependency::Curve {
            id: CurveId::new("CURVE-LAST"),
            curve_type: CurveType::Discount,
        };
        assert_eq!(
            deepest_match(&matcher, &dep, &Attributes::default()),
            Some(FactorId::new("Last"))
        );
    }

    #[test]
    fn test_no_match_returns_none() {
        let matcher = MappingTableMatcher::new(vec![MappingRule {
            dependency_filter: DependencyFilter {
                dependency_type: Some(DependencyType::Credit),
                curve_type: None,
                id: None,
            },
            attribute_filter: AttributeFilter::default(),
            factor_id: FactorId::new("Credit"),
        }]);

        let dep = MarketDependency::Curve {
            id: CurveId::new("USD-OIS"),
            curve_type: CurveType::Discount,
        };
        let attrs = Attributes::default();
        assert_eq!(deepest_match(&matcher, &dep, &attrs), None);
    }

    #[test]
    fn test_config_serde_roundtrip() {
        let rules = vec![MappingRule {
            dependency_filter: DependencyFilter::default(),
            attribute_filter: AttributeFilter {
                tags: vec!["energy".into()],
                meta: vec![],
            },
            factor_id: FactorId::new("Energy"),
        }];
        let json_result = serde_json::to_string(&rules);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        let roundtrip_result: Result<Vec<MappingRule>, _> = serde_json::from_str(&json);
        assert!(roundtrip_result.is_ok());
        let Ok(roundtrip) = roundtrip_result else {
            return;
        };

        assert_eq!(rules, roundtrip);
    }
}

#[cfg(test)]
mod tests_hierarchical {
    use super::*;
    use crate::MarketDependency;
    use finstack_quant_core::types::CurveId;

    fn credit_tree() -> FactorNode {
        FactorNode {
            factor_id: Some(FactorId::new("Generic-Credit")),
            filter: AttributeFilter::default(),
            children: vec![
                FactorNode {
                    factor_id: Some(FactorId::new("NA-Credit")),
                    filter: AttributeFilter {
                        tags: vec![],
                        meta: vec![("region".into(), "NA".into())],
                    },
                    children: vec![FactorNode {
                        factor_id: None,
                        filter: AttributeFilter {
                            tags: vec!["energy".into()],
                            meta: vec![],
                        },
                        children: vec![
                            FactorNode {
                                factor_id: Some(FactorId::new("NA-Energy-CCC")),
                                filter: AttributeFilter {
                                    tags: vec![],
                                    meta: vec![("rating".into(), "CCC".into())],
                                },
                                children: vec![],
                            },
                            FactorNode {
                                factor_id: Some(FactorId::new("NA-Energy-IG")),
                                filter: AttributeFilter {
                                    tags: vec![],
                                    meta: vec![("rating".into(), "IG".into())],
                                },
                                children: vec![],
                            },
                        ],
                    }],
                },
                FactorNode {
                    factor_id: Some(FactorId::new("EU-Credit")),
                    filter: AttributeFilter {
                        tags: vec![],
                        meta: vec![("region".into(), "EU".into())],
                    },
                    children: vec![],
                },
            ],
        }
    }

    #[test]
    fn test_deepest_match_wins() {
        let matcher = HierarchicalMatcher::new(DependencyFilter::default(), credit_tree());
        let dep = MarketDependency::CreditCurve {
            id: CurveId::new("X"),
        };

        let attrs = Attributes::default()
            .with_meta("region", "NA")
            .with_tag("energy")
            .with_meta("rating", "CCC");

        assert_eq!(
            deepest_match(&matcher, &dep, &attrs),
            Some(FactorId::new("NA-Energy-CCC"))
        );
    }

    #[test]
    fn test_rolls_up_to_parent() {
        let matcher = HierarchicalMatcher::new(DependencyFilter::default(), credit_tree());
        let dep = MarketDependency::CreditCurve {
            id: CurveId::new("X"),
        };

        let attrs = Attributes::default()
            .with_meta("region", "NA")
            .with_tag("financials");

        assert_eq!(
            deepest_match(&matcher, &dep, &attrs),
            Some(FactorId::new("NA-Credit"))
        );
    }

    #[test]
    fn test_root_fallback() {
        let matcher = HierarchicalMatcher::new(DependencyFilter::default(), credit_tree());
        let dep = MarketDependency::CreditCurve {
            id: CurveId::new("X"),
        };

        let attrs = Attributes::default().with_meta("region", "APAC");

        assert_eq!(
            deepest_match(&matcher, &dep, &attrs),
            Some(FactorId::new("Generic-Credit"))
        );
    }

    #[test]
    fn test_eu_branch() {
        let matcher = HierarchicalMatcher::new(DependencyFilter::default(), credit_tree());
        let dep = MarketDependency::CreditCurve {
            id: CurveId::new("X"),
        };

        let attrs = Attributes::default().with_meta("region", "EU");

        assert_eq!(
            deepest_match(&matcher, &dep, &attrs),
            Some(FactorId::new("EU-Credit"))
        );
    }

    #[test]
    fn test_energy_without_rating_rolls_up_to_na() {
        let matcher = HierarchicalMatcher::new(DependencyFilter::default(), credit_tree());
        let dep = MarketDependency::CreditCurve {
            id: CurveId::new("X"),
        };

        let attrs = Attributes::default()
            .with_meta("region", "NA")
            .with_tag("energy");

        assert_eq!(
            deepest_match(&matcher, &dep, &attrs),
            Some(FactorId::new("NA-Credit"))
        );
    }

    #[test]
    fn test_factor_node_serde_roundtrip() {
        let tree = credit_tree();
        let json_result = serde_json::to_string(&tree);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        let roundtrip_result: Result<FactorNode, _> = serde_json::from_str(&json);
        assert!(roundtrip_result.is_ok());
        let Ok(roundtrip) = roundtrip_result else {
            return;
        };

        assert_eq!(roundtrip.children.len(), 2);
    }

    #[test]
    fn test_scoped_hierarchical_matcher_filters_dependency_class() {
        let matcher = HierarchicalMatcher::new(
            DependencyFilter {
                dependency_type: Some(crate::DependencyType::Credit),
                curve_type: None,
                id: None,
            },
            credit_tree(),
        );
        let credit_dep = MarketDependency::CreditCurve {
            id: CurveId::new("X"),
        };
        let spot_dep = MarketDependency::Spot { id: "AAPL".into() };
        let attrs = Attributes::default().with_meta("region", "EU");

        assert_eq!(
            deepest_match(&matcher, &credit_dep, &attrs),
            Some(FactorId::new("EU-Credit"))
        );
        assert_eq!(deepest_match(&matcher, &spot_dep, &attrs), None);
    }
}

#[cfg(test)]
mod tests_cascade {
    use super::*;
    use crate::{DependencyType, MarketDependency};
    use finstack_quant_core::types::CurveId;

    #[test]
    fn test_cascade_tries_in_order() {
        let exact = MappingTableMatcher::new(vec![MappingRule {
            dependency_filter: DependencyFilter {
                dependency_type: Some(DependencyType::Credit),
                curve_type: None,
                id: Some("ACME-HAZARD".into()),
            },
            attribute_filter: AttributeFilter::default(),
            factor_id: FactorId::new("ACME-Specific"),
        }]);

        let fallback = MappingTableMatcher::new(vec![MappingRule {
            dependency_filter: DependencyFilter {
                dependency_type: Some(DependencyType::Credit),
                curve_type: None,
                id: None,
            },
            attribute_filter: AttributeFilter::default(),
            factor_id: FactorId::new("Generic-Credit"),
        }]);

        let cascade = CascadeMatcher::new(vec![Box::new(exact), Box::new(fallback)]);
        let attrs = Attributes::default();

        let dep1 = MarketDependency::CreditCurve {
            id: CurveId::new("ACME-HAZARD"),
        };
        assert_eq!(
            deepest_match(&cascade, &dep1, &attrs),
            Some(FactorId::new("ACME-Specific"))
        );

        let dep2 = MarketDependency::CreditCurve {
            id: CurveId::new("OTHER-HAZARD"),
        };
        assert_eq!(
            deepest_match(&cascade, &dep2, &attrs),
            Some(FactorId::new("Generic-Credit"))
        );

        let dep3 = MarketDependency::Spot { id: "AAPL".into() };
        assert_eq!(deepest_match(&cascade, &dep3, &attrs), None);
    }

    #[test]
    fn test_empty_cascade() {
        let cascade = CascadeMatcher::new(vec![]);
        let dep = MarketDependency::Spot { id: "AAPL".into() };
        assert_eq!(deepest_match(&cascade, &dep, &Attributes::default()), None);
    }
}
