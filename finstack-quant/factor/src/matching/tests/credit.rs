use super::*;
use crate::credit::hierarchy::{
    AdderVolSource, HierarchyDimension, IssuerBetaMode, IssuerBetaRow, IssuerBetas, IssuerTags,
};
use crate::{DependencyType, MarketDependency};
use finstack_quant_core::types::{Attributes, CurveId, IssuerId};
use std::collections::BTreeMap;

fn three_level_spec() -> CreditHierarchySpec {
    CreditHierarchySpec {
        levels: vec![
            HierarchyDimension::Rating,
            HierarchyDimension::Region,
            HierarchyDimension::Sector,
        ],
    }
}

fn issuer_row(
    id: &str,
    pc: f64,
    levels: Vec<f64>,
    tags: BTreeMap<String, String>,
) -> IssuerBetaRow {
    let betas = IssuerBetas { pc, levels };
    IssuerBetaRow {
        issuer_id: IssuerId::new(id),
        tags: IssuerTags(tags),
        mode: IssuerBetaMode::IssuerBeta,
        loadings: betas.supplied_loadings(),
        betas,
        adder_at_anchor: 0.0,
        adder_vol_annualized: 0.01,
        adder_vol_source: AdderVolSource::CallerSupplied,
        fit_quality: None,
        level_fit_quality: vec![],
        spread_duration: Some(1.0),
    }
}

#[test]
fn horizon_restores_issuer_variance_only_once() {
    let mut row = issuer_row("A", 1.0, vec![], BTreeMap::new());
    // Decimal powers fixed independently. Each annual square is outside
    // binary64, but its horizon-scaled result is ordinary and positive.
    row.adder_vol_annualized = 1e180;
    let wide = row.residual_variance(1e-200).unwrap();
    assert!((wide - 1e160).abs() < 4e144);
    assert!(row.residual_variance(1.0).is_err());
    assert_eq!(row.residual_variance(0.0).unwrap(), 0.0);
    row.adder_vol_annualized = 1e-180;
    let tiny = row.residual_variance(1e200).unwrap();
    assert!((tiny - 1e-160).abs() < 4e-176);
    assert!(row.residual_variance(1.0).is_err());
    assert!(row.residual_variance(-1.0).is_err());
}

fn three_level_tags() -> BTreeMap<String, String> {
    let mut tags = BTreeMap::new();
    tags.insert("rating".to_owned(), "IG".to_owned());
    tags.insert("region".to_owned(), "EU".to_owned());
    tags.insert("sector".to_owned(), "FIN".to_owned());
    tags
}

fn matcher_with_one_issuer() -> CreditHierarchicalMatcher {
    let row = issuer_row("ISSUER-A", 0.9, vec![0.85, 0.8, 0.75], three_level_tags());
    CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter {
            dependency_type: Some(DependencyType::Credit),
            curve_type: None,
            id: None,
        },
        hierarchy: three_level_spec(),
        issuer_betas: vec![row],
        proxies: Default::default(),
        require_issuer_id: false,
    })
}

#[test]
fn runtime_tags_cannot_authorize_a_proxy_or_override_an_exact_row() {
    let matcher = matcher_with_one_issuer();
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("HAZARD"),
    };
    let attrs = Attributes::default()
        .with_meta("credit::rating", "HY")
        .with_meta("credit::region", "NA")
        .with_meta("credit::sector", "TECH");
    assert_eq!(
        matcher.match_factor(&dep, &attrs),
        Err(FactorMatchError::UnmatchedCreditIssuer { issuer_id: None })
    );
    let attrs = attrs.with_meta(ISSUER_ID_META_KEY, "NEWCO");
    assert_eq!(
        matcher.match_factor(&dep, &attrs),
        Err(FactorMatchError::UnmatchedCreditIssuer {
            issuer_id: Some("NEWCO".into())
        })
    );
    let known = attrs.with_meta(ISSUER_ID_META_KEY, "ISSUER-A");
    let entries = matcher.match_factor(&dep, &known).unwrap().unwrap().entries;
    assert_eq!(
        entries[1].factor_id,
        FactorId::new("credit::level0::Rating::IG")
    );
    assert_eq!(entries[1].beta, 0.85);
}

/// With `require_issuer_id` set (the calibrated-artifact default), a
/// credit dependency whose attributes omit `credit::issuer_id` is a
/// data-plumbing failure, not a modelling choice: the matcher must fail
/// instead of silently downgrading the position to the PC-only proxy.
#[test]
fn require_issuer_id_rejects_missing_issuer_meta() {
    let row = issuer_row("ISSUER-A", 0.9, vec![0.85, 0.8, 0.75], three_level_tags());
    let matcher = CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter {
            dependency_type: Some(DependencyType::Credit),
            curve_type: None,
            id: None,
        },
        hierarchy: three_level_spec(),
        issuer_betas: vec![row],
        proxies: Default::default(),
        require_issuer_id: true,
    });
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("ISSUER-A-HAZARD"),
    };

    let err = matcher
        .match_factor(&dep, &Attributes::default())
        .expect_err("missing issuer id meta must be rejected when required");
    assert!(
        err.to_string().contains(ISSUER_ID_META_KEY),
        "error must name the required meta key: {err}"
    );

    // With the issuer id present the matcher works normally.
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-A");
    assert!(matcher.match_factor(&dep, &attrs).is_ok());
}

#[test]
fn credit_hierarchical_matcher_returns_generic_and_bucket_factors() {
    let matcher = matcher_with_one_issuer();
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("ISSUER-A-HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-A");

    let entries = matcher
        .match_factor(&dep, &attrs)
        .expect("must succeed")
        .expect("must match")
        .entries;

    assert_eq!(entries.len(), 4, "PC + 3 levels");
    assert_eq!(
        entries[0].factor_id,
        FactorId::new("credit::generic"),
        "PC factor must be first"
    );
    assert!((entries[0].beta - 0.9).abs() < 1e-12);

    assert_eq!(
        entries[1].factor_id,
        FactorId::new("credit::level0::Rating::IG")
    );
    assert!((entries[1].beta - 0.85).abs() < 1e-12);

    assert_eq!(
        entries[2].factor_id,
        FactorId::new("credit::level1::Rating.Region::IG.EU")
    );
    assert!((entries[2].beta - 0.8).abs() < 1e-12);

    assert_eq!(
        entries[3].factor_id,
        FactorId::new("credit::level2::Rating.Region.Sector::IG.EU.FIN")
    );
    assert!((entries[3].beta - 0.75).abs() < 1e-12);
}

#[test]
fn credit_hierarchical_matcher_errors_on_missing_required_tag() {
    let mut tags = three_level_tags();
    tags.remove("region"); // Known issuer, but tagged for only level 0.
    let row = issuer_row("ISSUER-MISSING", 1.0, vec![1.0, 1.0, 1.0], tags);
    let matcher = CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![row],
        proxies: Default::default(),
        require_issuer_id: false,
    });

    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("ISSUER-MISSING-HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-MISSING");

    let err = matcher
        .match_factor(&dep, &attrs)
        .expect_err("missing region tag must be reported as error");
    match err {
        FactorMatchError::MissingRequiredTag { dimension } => {
            assert_eq!(dimension, "region");
        }
        other => panic!("unexpected error variant: {other:?}"),
    }
}

// unsorted issuer_betas must not break lookup
#[test]
fn matcher_indexes_unsorted_issuer_betas() {
    // Rows deliberately supplied in reverse order; binary search over the
    // raw vector would miss "ISSUER-A" and silently fall back to β = 1.0.
    let row_a = issuer_row("ISSUER-A", 0.9, vec![0.85, 0.8, 0.75], three_level_tags());
    let row_z = issuer_row("ISSUER-Z", 1.1, vec![1.0, 1.0, 1.0], three_level_tags());
    let matcher = CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![row_z, row_a],
        proxies: Default::default(),
        require_issuer_id: false,
    });

    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("ISSUER-A-HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-A");
    let entries = matcher
        .match_factor(&dep, &attrs)
        .expect("must succeed")
        .expect("must match")
        .entries;
    assert!(
        (entries[0].beta - 0.9).abs() < 1e-12,
        "calibrated pc beta must be found despite unsorted input; got {}",
        entries[0].beta
    );
}

// short beta vector is a typed error, not β = 1.0
#[test]
fn matcher_errors_on_beta_shape_mismatch() {
    // Two betas for a three-level hierarchy.
    let row = issuer_row("ISSUER-SHORT", 0.9, vec![0.85, 0.8], three_level_tags());
    let matcher = CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![row],
        proxies: Default::default(),
        require_issuer_id: false,
    });

    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("ISSUER-SHORT-HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-SHORT");
    let err = matcher
        .match_factor(&dep, &attrs)
        .expect_err("short beta vector must error");
    match err {
        FactorMatchError::BetaShapeMismatch {
            issuer_id,
            actual,
            expected,
        } => {
            assert_eq!(issuer_id, "ISSUER-SHORT");
            assert_eq!(actual, 2);
            assert_eq!(expected, 3);
        }
        other => panic!("unexpected error variant: {other:?}"),
    }
}

#[test]
fn supplied_bucket_only_rows_require_unit_loadings_on_every_active_factor() {
    use crate::MatchingConfig;
    use crate::credit::hierarchy::LoadingDecision;

    let ids = [
        "credit::generic",
        "credit::level0::Rating::IG",
        "credit::level1::Rating.Region::IG.EU",
        "credit::level2::Rating.Region.Sector::IG.EU.FIN",
    ]
    .map(FactorId::new);
    let config = |pc, levels| {
        let mut row = issuer_row("A", pc, levels, three_level_tags());
        row.mode = IssuerBetaMode::BucketOnly;
        CreditHierarchicalConfig {
            horizon_years: 1.0,
            dependency_filter: DependencyFilter::default(),
            hierarchy: three_level_spec(),
            issuer_betas: vec![row],
            proxies: Default::default(),
            require_issuer_id: true,
        }
    };

    // The supplied decisions agree with their coefficients in every case.
    // Only the declared BucketOnly mode contradicts the active loadings.
    for invalid in [
        config(5.0, vec![1.0, 1.0, 1.0]),
        config(1.0, vec![1.0, 0.0, 1.0]),
        config(1.0, vec![-1.0, 1.0, 1.0]),
        config(1.0, vec![1.0, 1.0, 1.0000000000000002]),
    ] {
        assert!(invalid.enumerate_factor_ids().is_err());
        let rule = MatchingConfig::CreditHierarchical(invalid);
        assert!(rule.build_matcher(&ids).is_err());
        let cascade = MatchingConfig::Cascade(vec![rule]);
        assert!(cascade.enumerate_factor_ids().is_err());
        assert!(cascade.build_matcher(&ids).is_err());
    }

    // With explicit fold evidence the zero at level one skips only that
    // bucket. The active child at level two still emits a unit exposure.
    let mut valid = config(1.0, vec![1.0, 0.0, 1.0]);
    valid.issuer_betas[0].loadings[2] = LoadingDecision::fixed(BetaSource::Folded, 0.0);
    assert_eq!(
        valid.enumerate_factor_ids().unwrap(),
        vec![ids[0].clone(), ids[1].clone(), ids[3].clone()]
    );
    let matcher = MatchingConfig::CreditHierarchical(valid)
        .build_matcher(&ids)
        .unwrap();
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("A-HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "A");
    let matched = matcher.match_factor(&dep, &attrs).unwrap().unwrap();
    assert_eq!(matched.entries.len(), 3);
    assert_eq!(matched.entries[2].factor_id, ids[3]);
    assert_eq!(matched.entries[2].beta, 1.0);
    assert_eq!(
        matched.evidence.selection,
        MatchSelection::Credit {
            issuer_id: "A".into(),
            proxy_source: None,
            zero_levels: vec![],
            folded_levels: vec![1],
        }
    );
}

// A supplied zero level is omitted, without claiming the level folded.
// The calibrated fold case is exercised by sparse_bucket_folds_to_parent.
#[test]
fn zero_beta_levels_are_skipped_in_matching_and_enumeration() {
    // Supplied level 1 has β = 0.0.
    let row = issuer_row("ISSUER-F", 0.9, vec![0.85, 0.0, 0.75], three_level_tags());
    let config = CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![row],
        proxies: Default::default(),
        require_issuer_id: false,
    };

    let ids = config.enumerate_factor_ids().unwrap();
    assert!(
        !ids.iter()
            .any(|id| id.as_str() == "credit::level1::Rating.Region::IG.EU"),
        "zero level-1 bucket must not be enumerated: {ids:?}"
    );

    let matcher = CreditHierarchicalMatcher::new(config);
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("ISSUER-F-HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-F");
    let entries = matcher
        .match_factor(&dep, &attrs)
        .expect("must succeed")
        .expect("must match")
        .entries;
    assert_eq!(entries.len(), 3, "PC + levels 0 and 2 only");
    assert!(
        entries
            .iter()
            .all(|e| e.factor_id.as_str() != "credit::level1::Rating.Region::IG.EU"),
        "zero level must not be emitted: {entries:?}"
    );
}

#[test]
fn explicit_proxy_emits_signed_authorized_loadings_only() {
    let mut config = CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![],
        proxies: BTreeMap::from([(
            IssuerId::new("NEW"),
            IssuerProxy {
                tags: IssuerTags(three_level_tags()),
                betas: IssuerBetas {
                    pc: 0.5,
                    levels: vec![0.0, -0.4, 1.25],
                },
                source: "desk".into(),
                spread_duration: None,
            },
        )]),
        require_issuer_id: true,
    };
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("NEW-HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "NEW");
    let matched = CreditHierarchicalMatcher::new(config.clone())
        .match_factor(&dep, &attrs)
        .unwrap()
        .unwrap();
    assert_eq!(
        matched.evidence.selection,
        MatchSelection::Credit {
            issuer_id: "NEW".into(),
            proxy_source: Some("desk".into()),
            zero_levels: vec![],
            folded_levels: vec![0],
        }
    );
    let entries = matched.entries;
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].beta, 0.5);
    assert_eq!(entries[1].beta, -0.4);
    assert_eq!(
        entries[1].factor_id,
        FactorId::new("credit::level1::Rating.Region::IG.EU")
    );
    assert_eq!(entries[2].beta, 1.25);
    assert!(
        config
            .enumerate_factor_ids()
            .unwrap()
            .contains(&entries[2].factor_id)
    );
    config.proxies.values_mut().next().unwrap().source.clear();
    assert!(
        CreditHierarchicalMatcher::new(config)
            .match_factor(&dep, &attrs)
            .is_err()
    );
}

// Non-credit dependency falls through to None
#[test]
fn non_credit_dependency_falls_through() {
    let matcher = matcher_with_one_issuer();
    let dep = MarketDependency::Spot { id: "AAPL".into() };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-A");
    let result = matcher.match_factor(&dep, &attrs).unwrap();
    assert!(result.is_none());
}

// Custom dimension keys read from `Custom(name)`
#[test]
fn custom_hierarchy_dimension_uses_caller_supplied_key() {
    let spec = CreditHierarchySpec {
        levels: vec![
            HierarchyDimension::Rating,
            HierarchyDimension::Custom("Currency".into()),
        ],
    };
    let mut tags = BTreeMap::new();
    tags.insert("rating".to_owned(), "IG".to_owned());
    tags.insert("Currency".to_owned(), "USD".to_owned());

    let row = issuer_row("ISS-X", 1.0, vec![1.0, 1.0], tags);
    let matcher = CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: spec,
        issuer_betas: vec![row],
        proxies: Default::default(),
        require_issuer_id: false,
    });

    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("X"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISS-X");

    let entries = matcher.match_factor(&dep, &attrs).unwrap().unwrap().entries;
    assert_eq!(entries.len(), 3);
    assert_eq!(
        entries[2].factor_id,
        FactorId::new("credit::level1::Rating.Currency::IG.USD")
    );
}

// enumerate_factor_ids covers every bucket present in calibrated rows
#[test]
fn enumerate_factor_ids_returns_pc_and_all_buckets() {
    let row = issuer_row("ISSUER-A", 0.9, vec![0.85, 0.8, 0.75], three_level_tags());
    let config = CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter {
            dependency_type: Some(DependencyType::Credit),
            curve_type: None,
            id: None,
        },
        hierarchy: three_level_spec(),
        issuer_betas: vec![row],
        proxies: Default::default(),
        require_issuer_id: false,
    };
    let ids = config.enumerate_factor_ids().unwrap();
    assert!(ids.contains(&FactorId::new("credit::generic")));
    assert!(ids.contains(&FactorId::new("credit::level0::Rating::IG")));
    assert!(ids.contains(&FactorId::new("credit::level1::Rating.Region::IG.EU")));
    assert!(ids.contains(&FactorId::new(
        "credit::level2::Rating.Region.Sector::IG.EU.FIN"
    )));
}

// The prepared index supports exact lookup across the issuer list.
#[test]
fn matcher_finds_issuer_in_sorted_vec() {
    let mut rows = Vec::new();
    for tag in ["AAA", "BBB", "CCC", "DDD"] {
        rows.push(issuer_row(
            tag,
            1.5,
            vec![1.0, 1.0, 1.0],
            three_level_tags(),
        ));
    }
    let matcher = CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: rows,
        proxies: Default::default(),
        require_issuer_id: false,
    });
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("X"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "CCC");
    let entries = matcher.match_factor(&dep, &attrs).unwrap().unwrap().entries;
    assert!((entries[0].beta - 1.5).abs() < 1e-12);
}

// Serde round-trip on the config
#[test]
fn credit_hierarchical_config_serde_roundtrip() {
    let config = CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter {
            dependency_type: Some(DependencyType::Credit),
            curve_type: None,
            id: None,
        },
        hierarchy: three_level_spec(),
        issuer_betas: vec![issuer_row(
            "ISSUER-A",
            0.9,
            vec![0.85, 0.8, 0.75],
            three_level_tags(),
        )],
        proxies: Default::default(),
        require_issuer_id: false,
    };
    let json = serde_json::to_string(&config).unwrap();
    let back: CreditHierarchicalConfig = serde_json::from_str(&json).unwrap();
    let json2 = serde_json::to_string(&back).unwrap();
    assert_eq!(json, json2);
}

#[test]
fn matcher_rejects_issuer_id_colliding_between_betas_and_proxies() {
    use crate::credit::hierarchy::IssuerProxy;
    let id = IssuerId::new("ISSUER-A");
    let proxy = IssuerProxy {
        source: "desk".into(),
        tags: IssuerTags(three_level_tags()),
        betas: IssuerBetas {
            pc: 1.0,
            levels: vec![1.0, 1.0, 1.0],
        },
        spread_duration: Some(3.0),
    };
    let matcher = CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![issuer_row(
            "ISSUER-A",
            0.9,
            vec![0.85, 0.8, 0.75],
            three_level_tags(),
        )],
        proxies: BTreeMap::from([(id, proxy)]),
        require_issuer_id: true,
    });
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-A");
    assert_eq!(
        matcher.match_factor(&dep, &attrs),
        Err(FactorMatchError::InvalidCreditRow {
            issuer_id: "ISSUER-A".into(),
        })
    );
}

#[test]
fn checked_credit_dispatch_stops_unauthorized_cascade_and_keeps_zero_loading() {
    use crate::{AttributeFilter, MappingRule, MatchingConfig};
    let config = CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![issuer_row("A", 0., vec![0., -0.75, 0.], three_level_tags())],
        proxies: BTreeMap::from([(
            IssuerId::new("B"),
            IssuerProxy {
                tags: IssuerTags(three_level_tags()),
                betas: IssuerBetas {
                    pc: 1.,
                    levels: vec![0., 0., -0.5],
                },
                source: "issuer committee".into(),
                spread_duration: None,
            },
        )]),
        require_issuer_id: true,
    };
    let rulebook = MatchingConfig::Cascade(vec![
        MatchingConfig::CreditHierarchical(config.clone()),
        MatchingConfig::MappingTable(vec![MappingRule {
            dependency_filter: DependencyFilter::default(),
            attribute_filter: AttributeFilter::default(),
            factor_id: FactorId::new("wildcard"),
        }]),
    ]);
    let mut ids = [
        "wildcard",
        "credit::generic",
        "credit::level1::Rating.Region::IG.EU",
        "credit::level2::Rating.Region.Sector::IG.EU.FIN",
    ]
    .map(FactorId::new);
    assert!(rulebook.build_matcher(&ids[..3]).is_err());
    let matcher = rulebook.build_matcher(&ids).unwrap();
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "A");
    let matched = matcher.match_factor(&dep, &attrs).unwrap().unwrap();
    assert_eq!(
        matched.entries,
        vec![
            FactorMatchEntry {
                factor_id: FactorId::new("credit::generic"),
                beta: 0.
            },
            FactorMatchEntry {
                factor_id: FactorId::new("credit::level1::Rating.Region::IG.EU"),
                beta: -0.75
            },
        ]
    );
    assert_eq!(
        matched.evidence.selection,
        MatchSelection::Credit {
            issuer_id: "A".into(),
            proxy_source: None,
            zero_levels: vec![0, 2],
            folded_levels: vec![],
        }
    );
    assert_eq!(
        matcher.match_factor(
            &dep,
            &Attributes::default().with_meta(ISSUER_ID_META_KEY, "a")
        ),
        Err(FactorMatchError::UnmatchedCreditIssuer {
            issuer_id: Some("a".into())
        })
    );
    assert_eq!(
        matcher.match_factor(&dep, &Attributes::default()),
        Err(FactorMatchError::MissingRequiredTag {
            dimension: ISSUER_ID_META_KEY.into()
        })
    );

    let blank = Attributes::default().with_meta(ISSUER_ID_META_KEY, " ");
    assert_eq!(
        matcher.match_factor(&dep, &blank),
        Err(FactorMatchError::InvalidTagValue {
            dimension: ISSUER_ID_META_KEY.into(),
            value: " ".into(),
        })
    );

    ids[0] = FactorId::new("credit::level1::Region.Rating::IG.EU");
    assert!(
        MatchingConfig::CreditHierarchical(config.clone())
            .build_matcher(&ids)
            .is_err()
    );
    ids[0] = FactorId::new("wildcard");
    for tag in [" ", "FIN::TECH", "FIN.TECH", ":FIN", "FIN:"] {
        let mut bad = config.clone();
        bad.issuer_betas[0]
            .tags
            .0
            .insert("sector".into(), tag.into());
        assert!(
            MatchingConfig::CreditHierarchical(bad)
                .build_matcher(&ids)
                .is_err()
        );
    }
    let mut bad = config;
    bad.proxies.get_mut(&IssuerId::new("B")).unwrap().betas.pc = f64::INFINITY;
    assert!(
        MatchingConfig::CreditHierarchical(bad)
            .build_matcher(&ids)
            .is_err()
    );
}
