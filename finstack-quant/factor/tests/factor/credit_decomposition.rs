//! Integration tests for [`finstack_quant_factor::credit::decomposition`].
//!
//! Covers the six PR-3 acceptance tests plus structural error handling.

use std::collections::BTreeMap;

use finstack_quant_core::dates::create_date;
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::MatchingConfig;
use finstack_quant_factor::credit::decomposition::{
    DecompositionError, decompose_levels, decompose_period,
};
use finstack_quant_factor::credit::hierarchy::{
    AdderVolSource, CreditCalibrationDiagnostics, CreditFactorModel, CreditHierarchySpec,
    DateRange, FactorCorrelationMatrix, FoldUpRecord, GenericFactorSpec, HierarchyDimension,
    IssuerBetaMode, IssuerBetaPolicy, IssuerBetaRow, IssuerBetas, IssuerTags, LevelsAtAnchor,
    VolState,
};
use finstack_quant_factor::{FactorCovarianceMatrix, FactorModelConfig};
use time::Month;

// Test helpers

const TOL: f64 = 1e-10;

fn empty_factor_model_config() -> FactorModelConfig {
    FactorModelConfig {
        factors: vec![],
        covariance: FactorCovarianceMatrix::new(vec![], vec![]).unwrap(),
        matching: MatchingConfig::MappingTable(vec![]),

        risk_measure: Default::default(),
        bump_config: None,
        unmatched_policy: None,
    }
}

fn base_model(levels: Vec<HierarchyDimension>) -> CreditFactorModel {
    CreditFactorModel {
        schema: finstack_quant_factor::credit::hierarchy::CreditFactorModelSchema::CURRENT,
        as_of: create_date(2024, Month::March, 29).unwrap(),
        calibration_window: DateRange {
            start: create_date(2022, Month::March, 29).unwrap(),
            end: create_date(2024, Month::March, 29).unwrap(),
        },
        policy: IssuerBetaPolicy::GloballyOff,
        generic_factor: GenericFactorSpec {
            name: "CDX IG 5Y".to_owned(),
            series_id: "cdx.ig.5y".to_owned(),
        },
        hierarchy: CreditHierarchySpec { levels },
        panel_frequency: finstack_quant_factor::credit::calibration::PanelFrequency::Monthly,
        use_returns_or_levels: finstack_quant_factor::credit::calibration::PanelSpace::Returns,
        bucket_weighting: finstack_quant_factor::credit::calibration::BucketWeighting::Equal,
        config: empty_factor_model_config(),
        issuer_betas: vec![],
        anchor_state: LevelsAtAnchor {
            pc: 0.0,
            by_level: vec![],
        },
        static_correlation: FactorCorrelationMatrix::identity(vec![]),
        vol_state: VolState {
            factors: BTreeMap::new(),
            idiosyncratic: BTreeMap::new(),
        },
        factor_histories: None,
        diagnostics: CreditCalibrationDiagnostics {
            mode_counts: BTreeMap::new(),
            bucket_sizes_per_level: vec![],
            fold_ups: vec![],
            r_squared_histogram: None,
            tag_taxonomy: BTreeMap::new(),
            covariance: None,
        },
    }
}

fn tags_3d(rating: &str, region: &str, sector: &str) -> IssuerTags {
    let mut t = BTreeMap::new();
    t.insert("rating".to_owned(), rating.to_owned());
    t.insert("region".to_owned(), region.to_owned());
    t.insert("sector".to_owned(), sector.to_owned());
    IssuerTags(t)
}

fn issuer_row(id: &str, tags: IssuerTags, betas: IssuerBetas) -> IssuerBetaRow {
    IssuerBetaRow {
        issuer_id: IssuerId::new(id),
        tags,
        mode: IssuerBetaMode::IssuerBeta,
        betas,
        adder_at_anchor: 0.0,
        adder_vol_annualized: 0.01,
        adder_vol_source: AdderVolSource::Default,
        fit_quality: None,
        level_fit_quality: vec![],
        spread_duration: 1.0,
    }
}

fn betas(pc: f64, levels: Vec<f64>) -> IssuerBetas {
    IssuerBetas { pc, levels }
}

/// 4-issuer sample model for reconciliation invariants.
///
/// Levels: rating → region → sector. Two rating buckets (IG, HY), two regions
/// (EU, NA), two sectors (FIN, TECH). Distinct beta vectors so mistakes
/// in the level-peel arithmetic show up.
fn sample_model() -> CreditFactorModel {
    let mut m = base_model(vec![
        HierarchyDimension::Rating,
        HierarchyDimension::Region,
        HierarchyDimension::Sector,
    ]);
    m.issuer_betas = vec![
        issuer_row(
            "ISSUER-A",
            tags_3d("IG", "EU", "FIN"),
            betas(1.10, vec![0.95, 1.05, 1.00]),
        ),
        issuer_row(
            "ISSUER-B",
            tags_3d("IG", "EU", "FIN"),
            betas(0.90, vec![1.05, 0.95, 1.00]),
        ),
        issuer_row(
            "ISSUER-C",
            tags_3d("IG", "NA", "TECH"),
            betas(1.00, vec![1.00, 1.10, 0.90]),
        ),
        issuer_row(
            "ISSUER-D",
            tags_3d("HY", "NA", "FIN"),
            betas(1.20, vec![1.20, 0.80, 1.10]),
        ),
    ];
    m
}

fn spread_map(entries: &[(&str, f64)]) -> BTreeMap<IssuerId, f64> {
    entries
        .iter()
        .map(|(id, s)| (IssuerId::new(*id), *s))
        .collect()
}

// Fixed bp references from an offline equal-weight peel of each named
// cross-section. TOL covers floating-point subtraction after conversion
// from decimal spreads. Check the full key set, including zero residuals.
fn check_buckets(actual: &BTreeMap<String, f64>, expected: &[(&str, f64)]) {
    assert_eq!(actual.len(), expected.len());
    for &(k, v) in expected {
        assert!((actual[k] - v).abs() < TOL, "{k}");
    }
}
fn check_adders(actual: &BTreeMap<IssuerId, f64>, expected: &[(&str, f64)]) {
    assert_eq!(actual.len(), expected.len());
    for &(k, v) in expected {
        assert!((actual[&IssuerId::new(k)] - v).abs() < TOL, "{k}");
    }
}

// Test 1 (and zero-th sanity check): decompose_levels reconciles each issuer

#[test]
fn decompose_levels_reconciles_each_issuer() {
    let model = sample_model();
    let spreads = spread_map(&[
        ("ISSUER-A", 1.50),
        ("ISSUER-B", 1.30),
        ("ISSUER-C", 1.10),
        ("ISSUER-D", 0.0340),
    ]);
    let generic = 0.80_f64;
    let as_of = create_date(2024, Month::April, 30).unwrap();

    let snap = decompose_levels(&model, &spreads, generic, as_of, None).unwrap();
    assert_eq!(snap.date, as_of);
    assert!((snap.generic - (8000.0)).abs() < TOL);
    assert_eq!(snap.by_level.len(), 3);
    check_buckets(&snap.by_level[0].values, &[("HY", -9260.0), ("IG", 5000.0)]);
    check_buckets(
        &snap.by_level[1].values,
        &[("HY.NA", 1852.0), ("IG.EU", 1000.0), ("IG.NA", -2000.0)],
    );
    check_buckets(
        &snap.by_level[2].values,
        &[
            ("HY.NA.FIN", 370.39999999999986),
            ("IG.EU.FIN", 0.0),
            ("IG.NA.TECH", 200.0),
        ],
    );
    check_adders(
        &snap.adder,
        &[
            ("ISSUER-A", 400.0),
            ("ISSUER-B", -400.0),
            ("ISSUER-C", 20.0),
            ("ISSUER-D", -37.04000000000002),
        ],
    );
}

// Test 2: PR-3 named test — period reconciliation

#[test]
fn decompose_period_reconciles_each_issuer() {
    let model = sample_model();

    let s1 = spread_map(&[
        ("ISSUER-A", 1.50),
        ("ISSUER-B", 1.30),
        ("ISSUER-C", 1.10),
        ("ISSUER-D", 0.0340),
    ]);
    let s2 = spread_map(&[
        ("ISSUER-A", 1.65),
        ("ISSUER-B", 1.42),
        ("ISSUER-C", 1.22),
        ("ISSUER-D", 0.0380),
    ]);
    let g1 = 0.80_f64;
    let g2 = 0.90_f64;
    let d1 = create_date(2024, Month::April, 30).unwrap();
    let d2 = create_date(2024, Month::May, 31).unwrap();

    let snap1 = decompose_levels(&model, &s1, g1, d1, None).unwrap();
    let snap2 = decompose_levels(&model, &s2, g2, d2, None).unwrap();
    let period = decompose_period(&snap1, &snap2).unwrap();

    assert!((snap1.generic - (8000.0)).abs() < TOL);
    assert_eq!(snap1.by_level.len(), 3);
    check_buckets(
        &snap1.by_level[0].values,
        &[("HY", -9260.0), ("IG", 5000.0)],
    );
    check_buckets(
        &snap1.by_level[1].values,
        &[("HY.NA", 1852.0), ("IG.EU", 1000.0), ("IG.NA", -2000.0)],
    );
    check_buckets(
        &snap1.by_level[2].values,
        &[
            ("HY.NA.FIN", 370.39999999999986),
            ("IG.EU.FIN", 0.0),
            ("IG.NA.TECH", 200.0),
        ],
    );
    check_adders(
        &snap1.adder,
        &[
            ("ISSUER-A", 400.0),
            ("ISSUER-B", -400.0),
            ("ISSUER-C", 20.0),
            ("ISSUER-D", -37.04000000000002),
        ],
    );
    assert!((snap2.generic - (9000.0)).abs() < TOL);
    assert_eq!(snap2.by_level.len(), 3);
    check_buckets(
        &snap2.by_level[0].values,
        &[("HY", -10420.0), ("IG", 5300.0)],
    );
    check_buckets(
        &snap2.by_level[1].values,
        &[("HY.NA", 2084.0), ("IG.EU", 1050.0), ("IG.NA", -2100.0)],
    );
    check_buckets(
        &snap2.by_level[2].values,
        &[
            ("HY.NA.FIN", 416.79999999999995),
            ("IG.EU.FIN", 0.0),
            ("IG.NA.TECH", 210.0),
        ],
    );
    check_adders(
        &snap2.adder,
        &[
            ("ISSUER-A", 462.5),
            ("ISSUER-B", -462.5),
            ("ISSUER-C", 21.0),
            ("ISSUER-D", -41.68000000000001),
        ],
    );
    assert!((period.d_generic - (1000.0)).abs() < TOL);
    assert_eq!(period.by_level.len(), 3);
    check_buckets(
        &period.by_level[0].deltas,
        &[("HY", -1160.0), ("IG", 300.0)],
    );
    check_buckets(
        &period.by_level[1].deltas,
        &[("HY.NA", 232.0), ("IG.EU", 50.0), ("IG.NA", -100.0)],
    );
    check_buckets(
        &period.by_level[2].deltas,
        &[
            ("HY.NA.FIN", 46.40000000000009),
            ("IG.EU.FIN", 0.0),
            ("IG.NA.TECH", 10.0),
        ],
    );
    check_adders(
        &period.d_adder,
        &[
            ("ISSUER-A", 62.5),
            ("ISSUER-B", -62.5),
            ("ISSUER-C", 1.0),
            ("ISSUER-D", -4.639999999999986),
        ],
    );
}

// Test 3: PR-3 named test — runtime issuer with tags is BucketOnly

#[test]
fn new_issuer_with_tags_is_bucket_only() {
    // Model has only A, B, C; we observe a brand-new D-prime that's not in
    // the calibrated artifact but is supplied via runtime_tags.
    let mut model = base_model(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);
    model.issuer_betas = vec![
        issuer_row(
            "ISSUER-A",
            tags_3d("IG", "EU", "FIN"),
            betas(1.0, vec![1.0, 1.0]),
        ),
        issuer_row(
            "ISSUER-B",
            tags_3d("IG", "EU", "FIN"),
            betas(1.0, vec![1.0, 1.0]),
        ),
    ];

    let mut runtime_tags = BTreeMap::new();
    runtime_tags.insert(
        IssuerId::new("ISSUER-NEW"),
        tags_3d("IG", "EU", "FIN"), // sector is irrelevant — only first two levels.
    );

    let spreads = spread_map(&[("ISSUER-A", 1.10), ("ISSUER-B", 1.20), ("ISSUER-NEW", 1.30)]);
    let snap = decompose_levels(
        &model,
        &spreads,
        0.50,
        create_date(2024, Month::April, 30).unwrap(),
        Some(&runtime_tags),
    )
    .unwrap();

    assert_eq!(snap.by_level.len(), 2);
    check_buckets(&snap.by_level[0].values, &[("IG", 7000.)]);
    check_buckets(&snap.by_level[1].values, &[("IG.EU", 0.)]);
    check_adders(
        &snap.adder,
        &[
            ("ISSUER-A", -1000.),
            ("ISSUER-B", 0.),
            ("ISSUER-NEW", 1000.),
        ],
    );
}

// Test 4: PR-3 named test — missing tag returns error

#[test]
fn missing_required_tag_returns_error() {
    let mut model = base_model(vec![
        HierarchyDimension::Rating,
        HierarchyDimension::Region,
        HierarchyDimension::Sector,
    ]);
    // ISSUER-A in the model is missing 'sector'.
    let mut bad_tags = BTreeMap::new();
    bad_tags.insert("rating".to_owned(), "IG".to_owned());
    bad_tags.insert("region".to_owned(), "EU".to_owned());
    model.issuer_betas = vec![issuer_row(
        "ISSUER-A",
        IssuerTags(bad_tags),
        betas(1.0, vec![1.0, 1.0, 1.0]),
    )];

    let spreads = spread_map(&[("ISSUER-A", 1.0)]);
    let err = decompose_levels(
        &model,
        &spreads,
        0.5,
        create_date(2024, Month::April, 30).unwrap(),
        None,
    )
    .unwrap_err();

    match err {
        DecompositionError::MissingTag {
            issuer_id,
            dimension,
        } => {
            assert_eq!(issuer_id.as_str(), "ISSUER-A");
            assert_eq!(dimension, "sector");
        }
        other => panic!("expected MissingTag, got {other:?}"),
    }
}

// Test 5: PR-3 named test — empty bucket at as_of degrades gracefully

#[test]
fn empty_bucket_at_as_of_degrades_to_zero_level() {
    // Model has issuers spanning 'IG' and 'HY' rating buckets, but observed
    // spreads at as_of include only IG issuers. The HY bucket should simply
    // be absent from the resulting LevelsAtDate (as documented).
    let mut model = base_model(vec![HierarchyDimension::Rating]);
    model.issuer_betas = vec![
        issuer_row(
            "ISSUER-A",
            tags_3d("IG", "EU", "FIN"),
            betas(1.0, vec![1.0]),
        ),
        issuer_row(
            "ISSUER-B",
            tags_3d("HY", "EU", "FIN"),
            betas(1.0, vec![1.0]),
        ),
    ];

    let spreads = spread_map(&[("ISSUER-A", 1.0)]);
    let snap = decompose_levels(
        &model,
        &spreads,
        0.5,
        create_date(2024, Month::April, 30).unwrap(),
        None,
    )
    .unwrap();

    assert_eq!(snap.by_level.len(), 1);
    assert!(snap.by_level[0].values.contains_key("IG"));
    assert!(
        !snap.by_level[0].values.contains_key("HY"),
        "expected HY bucket omitted (no current issuers); got {:?}",
        snap.by_level[0].values
    );
}

// Test 6: PR-3 named test — empty hierarchy

#[test]
fn empty_hierarchy_decomposes_to_generic_and_adder() {
    let mut model = base_model(vec![]);
    model.issuer_betas = vec![
        issuer_row("ISSUER-A", IssuerTags(BTreeMap::new()), betas(1.10, vec![])),
        issuer_row("ISSUER-B", IssuerTags(BTreeMap::new()), betas(0.90, vec![])),
    ];

    let spreads = spread_map(&[("ISSUER-A", 1.50), ("ISSUER-B", 1.10)]);
    let generic = 0.80_f64;
    let snap = decompose_levels(
        &model,
        &spreads,
        generic,
        create_date(2024, Month::April, 30).unwrap(),
        None,
    )
    .unwrap();

    assert!(snap.by_level.is_empty());
    let a = snap.adder[&IssuerId::new("ISSUER-A")];
    let b = snap.adder[&IssuerId::new("ISSUER-B")];
    // adder = S - β_PC · generic
    assert!((a - 6200.0).abs() < TOL);
    assert!((b - 3800.0).abs() < TOL);
}

// Test 7: round-trip — decompose_levels twice, then decompose_period

#[test]
fn decompose_levels_then_decompose_period_round_trip() {
    let model = sample_model();
    let s1 = spread_map(&[
        ("ISSUER-A", 1.30),
        ("ISSUER-B", 1.50),
        ("ISSUER-C", 1.05),
        ("ISSUER-D", 0.0310),
    ]);
    let s2 = spread_map(&[
        ("ISSUER-A", 1.42),
        ("ISSUER-B", 1.66),
        ("ISSUER-C", 1.20),
        ("ISSUER-D", 0.0345),
    ]);
    let g1 = 0.75_f64;
    let g2 = 0.92_f64;
    let d1 = create_date(2024, Month::April, 30).unwrap();
    let d2 = create_date(2024, Month::May, 31).unwrap();

    let snap1 = decompose_levels(&model, &s1, g1, d1, None).unwrap();
    let snap2 = decompose_levels(&model, &s2, g2, d2, None).unwrap();
    let period = decompose_period(&snap1, &snap2).unwrap();

    assert!((snap1.generic - (7500.0)).abs() < TOL);
    assert_eq!(snap1.by_level.len(), 3);
    check_buckets(
        &snap1.by_level[0].values,
        &[("HY", -8690.0), ("IG", 5333.333333333333)],
    );
    check_buckets(
        &snap1.by_level[1].values,
        &[
            ("HY.NA", 1738.0),
            ("IG.EU", 1166.666666666667),
            ("IG.NA", -2333.333333333333),
        ],
    );
    check_buckets(
        &snap1.by_level[2].values,
        &[
            ("HY.NA.FIN", 347.5999999999999),
            ("IG.EU.FIN", 0.0),
            ("IG.NA.TECH", 233.33333333333348),
        ],
    );
    check_adders(
        &snap1.adder,
        &[
            ("ISSUER-A", -1541.6666666666665),
            ("ISSUER-B", 1541.6666666666665),
            ("ISSUER-C", 23.333333333333343),
            ("ISSUER-D", -34.76000000000005),
        ],
    );
    assert!((snap2.generic - (9200.0)).abs() < TOL);
    assert_eq!(snap2.by_level.len(), 3);
    check_buckets(
        &snap2.by_level[0].values,
        &[("HY", -10695.0), ("IG", 5066.666666666667)],
    );
    check_buckets(
        &snap2.by_level[1].values,
        &[
            ("HY.NA", 2139.0),
            ("IG.EU", 1133.333333333333),
            ("IG.NA", -2266.666666666667),
        ],
    );
    check_buckets(
        &snap2.by_level[2].values,
        &[
            ("HY.NA.FIN", 427.79999999999995),
            ("IG.EU.FIN", 0.0),
            ("IG.NA.TECH", 226.66666666666697),
        ],
    );
    check_adders(
        &snap2.adder,
        &[
            ("ISSUER-A", -1923.3333333333328),
            ("ISSUER-B", 1923.3333333333328),
            ("ISSUER-C", 22.666666666666686),
            ("ISSUER-D", -42.78000000000003),
        ],
    );
    assert!((period.d_generic - (1700.0)).abs() < TOL);
    assert_eq!(period.by_level.len(), 3);
    check_buckets(
        &period.by_level[0].deltas,
        &[("HY", -2005.0), ("IG", -266.66666666666606)],
    );
    check_buckets(
        &period.by_level[1].deltas,
        &[
            ("HY.NA", 401.0),
            ("IG.EU", -33.33333333333394),
            ("IG.NA", 66.66666666666606),
        ],
    );
    check_buckets(
        &period.by_level[2].deltas,
        &[
            ("HY.NA.FIN", 80.20000000000005),
            ("IG.EU.FIN", 0.0),
            ("IG.NA.TECH", -6.666666666666515),
        ],
    );
    check_adders(
        &period.d_adder,
        &[
            ("ISSUER-A", -381.6666666666663),
            ("ISSUER-B", 381.6666666666663),
            ("ISSUER-C", -0.6666666666666572),
            ("ISSUER-D", -8.019999999999982),
        ],
    );
}

// Defensive structural tests — model inconsistency, snapshot shape mismatch

#[test]
fn decompose_levels_rejects_inconsistent_betas_length() {
    let mut model = base_model(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);
    // Wrong length: only one level beta when hierarchy has two.
    model.issuer_betas = vec![issuer_row(
        "ISSUER-A",
        tags_3d("IG", "EU", "FIN"),
        betas(1.0, vec![1.0]),
    )];
    let spreads = spread_map(&[("ISSUER-A", 1.0)]);
    let err = decompose_levels(
        &model,
        &spreads,
        0.5,
        create_date(2024, Month::April, 30).unwrap(),
        None,
    )
    .unwrap_err();
    assert!(matches!(err, DecompositionError::ModelInconsistent { .. }));
}

#[test]
fn decompose_levels_rejects_unknown_issuer_without_runtime_tags() {
    let model = base_model(vec![HierarchyDimension::Rating]);
    // ISSUER-X is in spreads but not in the model.
    let spreads = spread_map(&[("ISSUER-X", 1.0)]);
    let err = decompose_levels(
        &model,
        &spreads,
        0.5,
        create_date(2024, Month::April, 30).unwrap(),
        None,
    )
    .unwrap_err();
    match err {
        DecompositionError::UnknownIssuer { issuer_id } => {
            assert_eq!(issuer_id.as_str(), "ISSUER-X");
        }
        other => panic!("expected UnknownIssuer, got {other:?}"),
    }
}

#[test]
fn decompose_period_rejects_swapped_dates() {
    let model = sample_model();
    let s = spread_map(&[
        ("ISSUER-A", 1.0),
        ("ISSUER-B", 1.0),
        ("ISSUER-C", 1.0),
        ("ISSUER-D", 1.0),
    ]);
    let early = decompose_levels(
        &model,
        &s,
        0.5,
        create_date(2024, Month::April, 30).unwrap(),
        None,
    )
    .unwrap();
    let late = decompose_levels(
        &model,
        &s,
        0.5,
        create_date(2024, Month::May, 31).unwrap(),
        None,
    )
    .unwrap();
    let err = decompose_period(&late, &early).unwrap_err();
    assert!(matches!(
        err,
        DecompositionError::DateMismatchInPeriod { .. }
    ));
}

#[test]
fn decompose_period_rejects_shape_mismatch() {
    let model_a = base_model(vec![HierarchyDimension::Rating]);
    let mut model_a = model_a;
    model_a.issuer_betas = vec![issuer_row(
        "ISSUER-A",
        tags_3d("IG", "EU", "FIN"),
        betas(1.0, vec![1.0]),
    )];

    let mut model_b = base_model(vec![HierarchyDimension::Rating, HierarchyDimension::Region]);
    model_b.issuer_betas = vec![issuer_row(
        "ISSUER-A",
        tags_3d("IG", "EU", "FIN"),
        betas(1.0, vec![1.0, 1.0]),
    )];

    let s = spread_map(&[("ISSUER-A", 1.0)]);
    let snap_a = decompose_levels(
        &model_a,
        &s,
        0.5,
        create_date(2024, Month::April, 30).unwrap(),
        None,
    )
    .unwrap();
    let snap_b = decompose_levels(
        &model_b,
        &s,
        0.5,
        create_date(2024, Month::May, 31).unwrap(),
        None,
    )
    .unwrap();
    let err = decompose_period(&snap_a, &snap_b).unwrap_err();
    assert!(matches!(
        err,
        DecompositionError::SnapshotShapeMismatch { .. }
    ));
}

#[test]
fn decompose_levels_excludes_folded_issuers_from_bucket_means() {
    let mut model = base_model(vec![HierarchyDimension::Rating]);
    model.issuer_betas = vec![
        issuer_row(
            "ISSUER-FOLDED",
            tags_3d("IG", "EU", "FIN"),
            betas(1.0, vec![0.0]),
        ),
        issuer_row(
            "ISSUER-ACTIVE",
            tags_3d("IG", "EU", "FIN"),
            betas(1.0, vec![1.0]),
        ),
    ];
    model.diagnostics.fold_ups = vec![FoldUpRecord {
        issuer_id: IssuerId::new("ISSUER-FOLDED"),
        level_index: 0,
        original_bucket: "IG".to_owned(),
        folded_to: "<root>".to_owned(),
        reason: "test fold-up".to_owned(),
    }];

    let spreads = spread_map(&[("ISSUER-FOLDED", 0.0100), ("ISSUER-ACTIVE", 0.0010)]);
    let snap = decompose_levels(
        &model,
        &spreads,
        0.0,
        create_date(2024, Month::April, 30).unwrap(),
        None,
    )
    .unwrap();

    assert_eq!(snap.by_level[0].values.get("IG").copied(), Some(10.0));
    assert_eq!(
        snap.adder.get(&IssuerId::new("ISSUER-FOLDED")).copied(),
        Some(100.0)
    );
    assert_eq!(
        snap.adder.get(&IssuerId::new("ISSUER-ACTIVE")).copied(),
        Some(0.0)
    );
}

// non-finite inputs are rejected before they poison bucket means

#[test]
fn decompose_levels_rejects_non_finite_inputs() {
    let model = sample_model();
    let as_of = model.as_of;

    // NaN spread for one issuer must be a typed error, not a poisoned cascade.
    let mut spreads = spread_map(&[("ISSUER-A", 0.0120), ("ISSUER-B", 0.0095)]);
    spreads.insert(IssuerId::new("ISSUER-A"), f64::NAN);
    let err = decompose_levels(&model, &spreads, 0.0100, as_of, None)
        .expect_err("NaN spread must be rejected");
    assert!(
        err.to_string().contains("ISSUER-A"),
        "error must name the offending issuer: {err}"
    );

    // Non-finite generic is rejected too.
    let spreads = spread_map(&[("ISSUER-A", 0.0120)]);
    let err = decompose_levels(&model, &spreads, f64::INFINITY, as_of, None)
        .expect_err("non-finite generic must be rejected");
    assert!(
        err.to_string().contains("observed_generic"),
        "error must name the generic input: {err}"
    );
}
