//! Factor assignment report: which factors each position maps to and which
//! dependencies matched no factor.
//!
use crate::types::PositionId;
use finstack_quant_core::{Error as CoreError, types::Attributes};
use finstack_quant_factor::{FactorId, MarketDependency};
use finstack_quant_factor::{FactorMatcher, MatchEvidence};
use std::collections::HashSet;

/// Assignment results for a portfolio-level factor mapping pass.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorAssignmentReport {
    /// Per-position matched dependencies and factor identifiers.
    pub assignments: Vec<PositionAssignment>,
    /// Dependencies that did not match any configured factor.
    pub unmatched: Vec<UnmatchedEntry>,
}

/// Matched factor assignments for a single portfolio position.
///
/// Every factor matched for a dependency is recorded — hierarchical matchers
/// (e.g. the credit matcher) emit one `(dependency, factor_id, beta)` triple
/// per level, so a single dependency may appear in several mappings.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionAssignment {
    /// Portfolio position identifier.
    pub position_id: PositionId,
    /// Matched `(dependency, factor_id, beta)` triples for this position.
    pub mappings: Vec<(MarketDependency, FactorId, f64)>,
    /// Selected rule, hierarchy path or issuer authorization per matched dependency.
    pub evidence: Vec<(MarketDependency, MatchEvidence)>,
}

/// Single unmatched dependency surfaced during assignment.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnmatchedEntry {
    /// Portfolio position identifier.
    pub position_id: PositionId,
    /// Dependency that could not be matched.
    pub dependency: MarketDependency,
}

impl FactorAssignmentReport {
    pub(super) fn checked(
        assignments: Vec<PositionAssignment>,
        unmatched: Vec<UnmatchedEntry>,
    ) -> crate::Result<Self> {
        let report = Self {
            assignments,
            unmatched,
        };
        report.validate_links()?;
        Ok(report)
    }

    pub(crate) fn validate(&self) -> finstack_quant_core::Result<()> {
        for row in &self.assignments {
            row.validate()?;
        }
        self.validate_links()
    }

    fn validate_links(&self) -> finstack_quant_core::Result<()> {
        let mut positions = HashSet::new();
        let mut seen = HashSet::new();
        for row in &self.assignments {
            if !positions.insert(&row.position_id) {
                return Err(CoreError::Validation(
                    "duplicate position in assignment report".into(),
                ));
            }
            for (dep, _) in &row.evidence {
                seen.insert((&row.position_id, dep));
            }
        }
        for row in &self.unmatched {
            if !positions.contains(&row.position_id) {
                return Err(CoreError::Validation(
                    "unmatched dependency has no assignment row".into(),
                ));
            }
            if !seen.insert((&row.position_id, &row.dependency)) {
                return Err(CoreError::Validation(
                    "unmatched dependency already accounted for in assignment report".into(),
                ));
            }
        }
        Ok(())
    }
}

impl<'de> serde::Deserialize<'de> for FactorAssignmentReport {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            assignments: Vec<PositionAssignment>,
            unmatched: Vec<UnmatchedEntry>,
        }
        let wire = Wire::deserialize(deserializer)?;
        Self::checked(wire.assignments, wire.unmatched).map_err(serde::de::Error::custom)
    }
}

impl PositionAssignment {
    fn checked(
        position_id: PositionId,
        mappings: Vec<(MarketDependency, FactorId, f64)>,
        evidence: Vec<(MarketDependency, MatchEvidence)>,
    ) -> crate::Result<Self> {
        let row = Self {
            position_id,
            mappings,
            evidence,
        };
        row.validate()?;
        Ok(row)
    }

    fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.position_id.as_str().trim().is_empty() {
            return Err(CoreError::Validation("blank assignment position ID".into()));
        }
        // One winning matcher per dependency can emit several consecutive loadings.
        let mut dependencies = HashSet::new();
        let mut groups = self.mappings.chunk_by(|a, b| a.0 == b.0);
        for (dep, evidence) in &self.evidence {
            let Some(group) = groups.next().filter(|rows| &rows[0].0 == dep) else {
                return Err(CoreError::Validation(
                    "assignment evidence disagrees with mappings".into(),
                ));
            };
            if !dependencies.insert(dep) {
                return Err(CoreError::Validation(
                    "duplicate dependency in assignment evidence".into(),
                ));
            }
            evidence.validate_mappings(group)?;
        }
        if groups.next().is_some() {
            return Err(CoreError::Validation(
                "assignment mappings lack evidence".into(),
            ));
        }
        Ok(())
    }
}

impl<'de> serde::Deserialize<'de> for PositionAssignment {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            position_id: PositionId,
            mappings: Vec<(MarketDependency, FactorId, f64)>,
            evidence: Vec<(MarketDependency, MatchEvidence)>,
        }
        let wire = Wire::deserialize(deserializer)?;
        Self::checked(wire.position_id, wire.mappings, wire.evidence)
            .map_err(serde::de::Error::custom)
    }
}

/// Assign factor identifiers to a single position's market dependencies.
///
/// Records every matched `(dependency, factor_id, beta)` triple — not just
/// the deepest hierarchy level — so the assignment report fully represents
/// multi-factor (e.g. credit hierarchical) assignments.
/// A recognized credit dependency with no authorized issuer row enters the
/// unmatched report, so the caller applies the configured coverage policy.
///
/// # Errors
///
/// Propagates [`finstack_quant_factor::FactorMatchError`] (as a
/// validation error) when the matcher recognises a dependency but cannot
/// produce a deterministic answer (e.g. a required issuer tag is missing),
/// matching the fail-loud behavior of the sensitivity path.
pub(crate) fn assign_position_factors(
    position_id: &PositionId,
    dependencies: &[MarketDependency],
    attributes: &Attributes,
    matcher: &dyn FactorMatcher,
) -> crate::Result<(PositionAssignment, Vec<UnmatchedEntry>)> {
    let mut mappings = Vec::new();
    let mut evidence = Vec::new();
    let mut unmatched = Vec::new();

    for dependency in dependencies {
        let entries = match matcher.match_factor(dependency, attributes) {
            Ok(entries) => entries,
            Err(finstack_quant_factor::FactorMatchError::UnmatchedCreditIssuer { .. }) => None,
            Err(error) => {
                return Err(crate::Error::invalid_input(format!(
                    "factor assignment failed for position '{position_id}': {error}"
                )));
            }
        };
        match entries {
            Some(matched) if !matched.entries.is_empty() => {
                evidence.push((dependency.clone(), matched.evidence));
                for entry in matched.entries {
                    mappings.push((dependency.clone(), entry.factor_id, entry.beta));
                }
            }
            _ => unmatched.push(UnmatchedEntry {
                position_id: position_id.clone(),
                dependency: dependency.clone(),
            }),
        }
    }

    Ok((
        PositionAssignment::checked(position_id.clone(), mappings, evidence)?,
        unmatched,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::types::{Attributes, CurveId};
    use finstack_quant_factor::{
        AttributeFilter, DependencyFilter, MappingRule, MatchSelection, MatchingConfig,
    };
    use finstack_quant_factor::{CurveType, DependencyType, FactorId, MarketDependency};

    #[test]
    fn test_assign_position_factors_reports_matches_and_unmatched() {
        let matcher = MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter {
                dependency_type: Some(DependencyType::Discount),
                curve_type: Some(CurveType::Discount),
                id: None,
            },
            attribute_filter: AttributeFilter::default(),
            factor_id: FactorId::new("Rates"),
        }])
        .build_matcher(&[FactorId::new("Rates")])
        .expect("valid rule");
        let dependencies = vec![
            MarketDependency::Curve {
                id: CurveId::new("USD-OIS"),
                curve_type: CurveType::Discount,
            },
            MarketDependency::Spot { id: "AAPL".into() },
        ];

        let (assignment, unmatched) = assign_position_factors(
            &PositionId::new("pos-1"),
            &dependencies,
            &Attributes::default(),
            matcher.as_ref(),
        )
        .expect("assignment should succeed");

        assert_eq!(assignment.position_id, PositionId::new("pos-1"));
        assert_eq!(assignment.mappings.len(), 1);
        assert_eq!(
            assignment.evidence,
            vec![(
                dependencies[0].clone(),
                MatchEvidence {
                    cascade: vec![],
                    selection: MatchSelection::MappingTable {
                        rule: 0,
                        overlaps: vec![]
                    },
                }
            )]
        );
        assert_eq!(assignment.mappings[0].1, FactorId::new("Rates"));
        assert!((assignment.mappings[0].2 - 1.0).abs() < 1e-12);
        assert_eq!(unmatched.len(), 1);
        assert_eq!(unmatched[0].position_id, PositionId::new("pos-1"));
        assert_eq!(
            unmatched[0].dependency,
            MarketDependency::Spot { id: "AAPL".into() }
        );
    }

    fn credit_matcher() -> Box<dyn FactorMatcher> {
        use finstack_quant_factor::credit::hierarchy::{
            CreditHierarchySpec, HierarchyDimension, IssuerBetas, IssuerProxy, IssuerTags,
        };
        let config = finstack_quant_factor::CreditHierarchicalConfig {
            horizon_years: 1.0,
            dependency_filter: DependencyFilter::default(),
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Sector],
            },
            issuer_betas: vec![],
            proxies: [(
                finstack_quant_core::types::IssuerId::new("ISSUER"),
                IssuerProxy {
                    tags: IssuerTags([("sector".into(), "Banks".into())].into()),
                    betas: IssuerBetas {
                        pc: 0.8,
                        levels: vec![0.5],
                    },
                    source: "Credit desk".into(),
                    spread_duration: None,
                },
            )]
            .into(),
            require_issuer_id: true,
        };
        MatchingConfig::CreditHierarchical(config)
            .build_matcher(&[
                FactorId::new("credit::generic"),
                FactorId::new("credit::level0::Sector::Banks"),
            ])
            .expect("authorized issuer proxy")
    }

    #[test]
    fn test_assign_position_factors_records_all_matched_factors_with_betas() {
        let dependencies = vec![MarketDependency::CreditCurve {
            id: "ISSUER".into(),
        }];
        let (assignment, unmatched) = assign_position_factors(
            &PositionId::new("pos-1"),
            &dependencies,
            &Attributes::new().with_meta(finstack_quant_factor::ISSUER_ID_META_KEY, "ISSUER"),
            credit_matcher().as_ref(),
        )
        .expect("assignment should succeed");

        assert!(unmatched.is_empty());
        assert_eq!(assignment.mappings.len(), 2);
        assert_eq!(assignment.mappings[0].1, FactorId::new("credit::generic"));
        assert!((assignment.mappings[0].2 - 0.8).abs() < 1e-12);
        assert_eq!(
            assignment.mappings[1].1,
            FactorId::new("credit::level0::Sector::Banks")
        );
        assert!((assignment.mappings[1].2 - 0.5).abs() < 1e-12);
        assert_eq!(
            assignment.evidence,
            vec![(
                dependencies[0].clone(),
                MatchEvidence {
                    cascade: vec![],
                    selection: MatchSelection::Credit {
                        issuer_id: "ISSUER".into(),
                        proxy_source: Some("Credit desk".into()),
                        zero_levels: vec![],
                        folded_levels: vec![],
                    },
                }
            )]
        );
    }

    #[test]
    fn test_assign_position_factors_propagates_factor_match_error() {
        let result = assign_position_factors(
            &PositionId::new("pos-1"),
            &[MarketDependency::CreditCurve {
                id: "ISSUER".into(),
            }],
            &Attributes::default(),
            credit_matcher().as_ref(),
        );
        let error = result.expect_err("missing required metadata must propagate");
        let message = error.to_string();
        assert!(message.contains("pos-1"), "error names position: {message}");
        assert!(
            message.contains("credit::issuer_id"),
            "error names dimension: {message}"
        );
    }
}
