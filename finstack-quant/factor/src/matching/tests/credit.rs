use super::*;
use crate::credit::hierarchy::{
    AdderVolSource, IssuerBetaMode, IssuerBetaRow, IssuerBetas, IssuerTags,
};
use crate::{DependencyType, MarketDependency};
use finstack_quant_core::types::{Attributes, CurveId, IssuerId};
use std::collections::BTreeMap;

#[test]
fn parse_bucket_factor_id_inverts_format() {
    let id = format_bucket_factor_id(2, "Rating.Region.Sector", "IG.EU.FIN");
    assert_eq!(parse_bucket_factor_id(&id), Some((2, "IG.EU.FIN")));
    for bad in [
        CREDIT_GENERIC_FACTOR_ID,
        "credit::levelX::Rating::IG",
        "credit::level0::Rating",
        "rates::level0::Rating::IG",
    ] {
        assert_eq!(parse_bucket_factor_id(&FactorId::new(bad)), None, "{bad}");
    }
}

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
    IssuerBetaRow {
        issuer_id: IssuerId::new(id),
        tags: IssuerTags(tags),
        mode: IssuerBetaMode::IssuerBeta,
        betas: IssuerBetas { pc, levels },
        adder_at_anchor: 0.0,
        adder_vol_annualized: 0.01,
        adder_vol_source: AdderVolSource::Default,
        fit_quality: None,
        level_fit_quality: vec![],
        spread_duration: 1.0,
    }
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
        require_issuer_id: false,
    })
}

/// Runtime tags for unknown issuers must be read from the namespaced
/// `credit::<dimension>` meta keys, not bare keys: bare `"rating"` /
/// `"region"` / `"sector"` are generic instrument metadata (also consumed
/// by `AttributeFilter`) and silently reinterpreting them as
/// credit-hierarchy tags mis-buckets unrelated instruments.
#[test]
fn runtime_tags_use_namespaced_meta_keys() {
    let matcher = matcher_with_one_issuer();
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("NEWCO-HAZARD"),
    };

    // Namespaced keys: full hierarchy is emitted with unit betas.
    let attrs = Attributes::default()
        .with_meta(ISSUER_ID_META_KEY, "NEWCO")
        .with_meta("credit::rating", "HY")
        .with_meta("credit::region", "NA")
        .with_meta("credit::sector", "TECH");
    let entries = matcher
        .match_factor(&dep, &attrs)
        .expect("must succeed")
        .expect("must match");
    assert_eq!(entries.len(), 4, "PC + 3 levels from namespaced tags");
    assert_eq!(
        entries[1].factor_id,
        FactorId::new("credit::level0::Rating::HY")
    );

    // Bare keys are ignored: PC-only proxy fallback.
    let bare = Attributes::default()
        .with_meta(ISSUER_ID_META_KEY, "NEWCO")
        .with_meta("rating", "HY")
        .with_meta("region", "NA")
        .with_meta("sector", "TECH");
    let entries = matcher
        .match_factor(&dep, &bare)
        .expect("must succeed")
        .expect("must match");
    assert_eq!(
        entries.len(),
        1,
        "bare meta keys must not be read as credit tags"
    );
}

/// A runtime tag value containing '.' would mis-segment dotted bucket
/// paths and factor IDs (`HY.EU` vs `HY`, `EU`); calibration rejects such
/// values for calibrated issuers, and the matcher must reject them for
/// runtime issuers instead of silently corrupting factor identity.
#[test]
fn runtime_tags_with_dotted_values_are_rejected() {
    let matcher = matcher_with_one_issuer();
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("NEWCO-HAZARD"),
    };
    let attrs = Attributes::default()
        .with_meta(ISSUER_ID_META_KEY, "NEWCO")
        .with_meta("credit::rating", "A.BBB")
        .with_meta("credit::region", "NA")
        .with_meta("credit::sector", "TECH");
    let err = matcher
        .match_factor(&dep, &attrs)
        .expect_err("dotted runtime tag value must be rejected");
    assert!(
        err.to_string().contains("A.BBB"),
        "error must show the offending value: {err}"
    );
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
        .expect("must match");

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
fn matcher_resorts_unsorted_issuer_betas_before_binary_search() {
    // Rows deliberately supplied in reverse order; binary search over the
    // raw vector would miss "ISSUER-A" and silently fall back to β = 1.0.
    let row_a = issuer_row("ISSUER-A", 0.9, vec![0.85, 0.8, 0.75], three_level_tags());
    let row_z = issuer_row("ISSUER-Z", 1.1, vec![1.0, 1.0, 1.0], three_level_tags());
    let matcher = CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![row_z, row_a],
        require_issuer_id: false,
    });

    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("ISSUER-A-HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-A");
    let entries = matcher
        .match_factor(&dep, &attrs)
        .expect("must succeed")
        .expect("must match");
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

// unknown issuer with partial tags is an error;
// with no tags at all it stays the PC-only proxy fallback
#[test]
fn unknown_issuer_with_partial_tags_errors_instead_of_truncating() {
    let matcher = CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![],
        require_issuer_id: false,
    });
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("UNKNOWN-HAZARD"),
    };

    // Partial tags (rating only) → error naming the first missing dim.
    let attrs_partial = Attributes::default()
        .with_meta(ISSUER_ID_META_KEY, "UNKNOWN")
        .with_meta("credit::rating", "IG");
    let err = matcher
        .match_factor(&dep, &attrs_partial)
        .expect_err("partial tags must error, not silently truncate");
    match err {
        FactorMatchError::MissingRequiredTag { dimension } => {
            assert_eq!(dimension, "region");
        }
        other => panic!("unexpected error variant: {other:?}"),
    }

    // No hierarchy tags at all → documented PC-only fallback.
    let attrs_none = Attributes::default().with_meta(ISSUER_ID_META_KEY, "UNKNOWN");
    let entries = matcher
        .match_factor(&dep, &attrs_none)
        .expect("must succeed")
        .expect("must match");
    assert_eq!(entries.len(), 1, "PC-only proxy");
    assert_eq!(
        entries[0].factor_id,
        FactorId::new(CREDIT_GENERIC_FACTOR_ID)
    );
}

// Folded-level sentinel: β = 0.0 levels emit no entry and are not
// enumerated
#[test]
fn zero_beta_levels_are_skipped_in_matching_and_enumeration() {
    // Level 1 folded (β = 0.0).
    let row = issuer_row("ISSUER-F", 0.9, vec![0.85, 0.0, 0.75], three_level_tags());
    let config = CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![row],
        require_issuer_id: false,
    };

    let ids = config.enumerate_factor_ids();
    assert!(
        !ids.iter()
            .any(|id| id.as_str() == "credit::level1::Rating.Region::IG.EU"),
        "folded level-1 bucket must not be enumerated: {ids:?}"
    );

    let matcher = CreditHierarchicalMatcher::new(config);
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("ISSUER-F-HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-F");
    let entries = matcher
        .match_factor(&dep, &attrs)
        .expect("must succeed")
        .expect("must match");
    assert_eq!(entries.len(), 3, "PC + levels 0 and 2 only");
    assert!(
        entries
            .iter()
            .all(|e| e.factor_id.as_str() != "credit::level1::Rating.Region::IG.EU"),
        "folded level must not be emitted: {entries:?}"
    );
}

#[test]
fn credit_hierarchical_matcher_treats_unknown_issuer_as_bucket_only_when_tags_exist() {
    // Configure with NO known issuers; all matches must come from instrument tags.
    let matcher = CreditHierarchicalMatcher::new(CreditHierarchicalConfig {
        horizon_years: 1.0,
        dependency_filter: DependencyFilter::default(),
        hierarchy: three_level_spec(),
        issuer_betas: vec![],
        require_issuer_id: false,
    });

    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("UNKNOWN-HAZARD"),
    };
    let attrs = Attributes::default()
        .with_meta(ISSUER_ID_META_KEY, "UNKNOWN-ISSUER")
        .with_meta("credit::rating", "IG")
        .with_meta("credit::region", "EU")
        .with_meta("credit::sector", "FIN");

    let entries = matcher
        .match_factor(&dep, &attrs)
        .expect("must succeed")
        .expect("must match (bucket-only)");

    assert_eq!(entries.len(), 4);
    for entry in &entries {
        assert!(
            (entry.beta - 1.0).abs() < 1e-12,
            "BucketOnly betas must all be 1.0"
        );
    }
    assert_eq!(entries[0].factor_id, FactorId::new("credit::generic"));
    assert_eq!(
        entries[3].factor_id,
        FactorId::new("credit::level2::Rating.Region.Sector::IG.EU.FIN")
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
        require_issuer_id: false,
    });

    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("X"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISS-X");

    let entries = matcher.match_factor(&dep, &attrs).unwrap().unwrap();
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
        require_issuer_id: false,
    };
    let ids = config.enumerate_factor_ids();
    assert!(ids.contains(&FactorId::new("credit::generic")));
    assert!(ids.contains(&FactorId::new("credit::level0::Rating::IG")));
    assert!(ids.contains(&FactorId::new("credit::level1::Rating.Region::IG.EU")));
    assert!(ids.contains(&FactorId::new(
        "credit::level2::Rating.Region.Sector::IG.EU.FIN"
    )));
}

// Issuer betas are looked up via binary search; sort order matters.
#[test]
fn binary_search_finds_issuer_in_sorted_vec() {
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
        require_issuer_id: false,
    });
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("X"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "CCC");
    let entries = matcher.match_factor(&dep, &attrs).unwrap().unwrap();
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
        require_issuer_id: false,
    };
    let json = serde_json::to_string(&config).unwrap();
    let back: CreditHierarchicalConfig = serde_json::from_str(&json).unwrap();
    let json2 = serde_json::to_string(&back).unwrap();
    assert_eq!(json, json2);
}
