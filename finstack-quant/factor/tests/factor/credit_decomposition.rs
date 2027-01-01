//! Integration tests for [`finstack_quant_factor::credit::decomposition`].

use super::credit_calibration::{config_with, panel};
use finstack_quant_core::dates::create_date;
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::MatchingConfig;
use finstack_quant_factor::credit::calibration::{
    BucketSizeThresholds, BucketWeighting, CreditCalibrationConfig, CreditCalibrator,
};
use finstack_quant_factor::credit::decomposition::{
    DecompositionError, decompose_levels, decompose_period,
};
use finstack_quant_factor::credit::hierarchy::{
    BetaSource, CreditFactorModel, HierarchyDimension, IssuerBetaPolicy, IssuerBetas, IssuerProxy,
    IssuerTags,
};
use std::collections::BTreeMap;
use time::Month;

const TOL: f64 = 1e-10;

fn calibrated(
    levels: Vec<HierarchyDimension>,
    thresholds: Vec<usize>,
    bucket_weighting: BucketWeighting,
) -> CreditFactorModel {
    let mut inputs = panel(
        &[0.005, 0.0051, 0.005],
        &[
            ("A", tags_3d("IG", "EU", "FIN"), &[0.0100, 0.0103, 0.0100]),
            ("B", tags_3d("IG", "EU", "FIN"), &[0.0120, 0.0121, 0.0120]),
            ("C", tags_3d("IG", "NA", "TECH"), &[0.0160, 0.0162, 0.0160]),
            ("D", tags_3d("HY", "NA", "FIN"), &[0.0180, 0.0181, 0.0180]),
        ],
    );
    inputs.idiosyncratic_overrides = spread_map(&[("C", 0.001), ("D", 0.002)]);
    inputs.spread_durations = spread_map(&[("A", 5.), ("B", 5.), ("C", 5.), ("D", 5.)]);
    let cfg = CreditCalibrationConfig {
        bucket_weighting,
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: thresholds,
        },
        ..config_with(IssuerBetaPolicy::GloballyOff, levels)
    };
    CreditCalibrator::new(cfg).calibrate(inputs).unwrap()
}

fn rating_model() -> CreditFactorModel {
    calibrated(
        vec![HierarchyDimension::Rating],
        vec![1],
        BucketWeighting::Equal,
    )
}

fn sample_model() -> CreditFactorModel {
    calibrated(
        vec![
            HierarchyDimension::Rating,
            HierarchyDimension::Region,
            HierarchyDimension::Sector,
        ],
        vec![1, 1, 1],
        BucketWeighting::Equal,
    )
}
fn tags_3d(rating: &str, region: &str, sector: &str) -> IssuerTags {
    let mut t = BTreeMap::new();
    t.insert("rating".to_owned(), rating.to_owned());
    t.insert("region".to_owned(), region.to_owned());
    t.insert("sector".to_owned(), sector.to_owned());
    IssuerTags(t)
}

fn proxy(id: &str, tags: IssuerTags, betas: IssuerBetas) -> (IssuerId, IssuerProxy) {
    (
        IssuerId::new(id),
        IssuerProxy {
            tags,
            betas,
            source: "credit committee".into(),
            spread_duration: None,
        },
    )
}
fn betas(pc: f64, levels: Vec<f64>) -> IssuerBetas {
    IssuerBetas { pc, levels }
}

// Explicit proxy loadings stress the non-unit peel on all three declared axes.
fn proxies() -> BTreeMap<IssuerId, IssuerProxy> {
    BTreeMap::from([
        proxy(
            "ISSUER-A",
            tags_3d("IG", "EU", "FIN"),
            betas(1.10, vec![0.95, 1.05, 1.00]),
        ),
        proxy(
            "ISSUER-B",
            tags_3d("IG", "EU", "FIN"),
            betas(0.90, vec![1.05, 0.95, 1.00]),
        ),
        proxy(
            "ISSUER-C",
            tags_3d("IG", "NA", "TECH"),
            betas(1.00, vec![1.00, 1.10, 0.90]),
        ),
        proxy(
            "ISSUER-D",
            tags_3d("HY", "NA", "FIN"),
            betas(1.20, vec![1.20, 0.80, 1.10]),
        ),
    ])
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

    let snap = decompose_levels(&model, &spreads, generic, as_of, Some(&proxies())).unwrap();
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
            ("HY.NA.FIN", 370.4),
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
            ("ISSUER-D", -37.04),
        ],
    );
}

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

    let snap1 = decompose_levels(&model, &s1, g1, d1, Some(&proxies())).unwrap();
    let snap2 = decompose_levels(&model, &s2, g2, d2, Some(&proxies())).unwrap();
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
            ("HY.NA.FIN", 370.4),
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
            ("ISSUER-D", -37.04),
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

#[test]
fn issuer_replacement_reports_membership_and_continuing_residual_change() {
    let model = rating_model();
    let early = decompose_levels(
        &model,
        &spread_map(&[("A", 0.010), ("B", 0.012)]),
        0.005,
        model.as_of,
        None,
    )
    .unwrap();
    let late = decompose_levels(
        &model,
        &spread_map(&[("A", 0.010), ("C", 0.016)]),
        0.005,
        create_date(2024, Month::April, 30).unwrap(),
        None,
    )
    .unwrap();
    check_buckets(&early.by_level[0].values, &[("IG", 60.)]);
    check_buckets(&late.by_level[0].values, &[("IG", 80.)]);
    let delta = decompose_period(&early, &late).unwrap();
    check_buckets(&delta.by_level[0].deltas, &[("IG", 20.)]);
    check_adders(&delta.d_adder, &[("A", -20.)]);
    assert_eq!(delta.entered_issuers, [IssuerId::new("C")]);
    assert_eq!(delta.exited_issuers, [IssuerId::new("B")]);
    assert_eq!(delta.by_level[0].changed_membership, ["IG"]);
    assert!(delta.by_level[0].entered_buckets.is_empty());
    let hy = decompose_levels(
        &model,
        &spread_map(&[("D", 0.018)]),
        0.005,
        create_date(2024, Month::May, 31).unwrap(),
        None,
    )
    .unwrap();
    let rotation = decompose_period(&late, &hy).unwrap();
    assert_eq!(rotation.by_level[0].entered_buckets, ["HY"]);
    assert_eq!(rotation.by_level[0].exited_buckets, ["IG"]);
    assert!(rotation.by_level[0].deltas.is_empty());
    assert!(rotation.d_adder.is_empty());
}

#[test]
fn new_names_need_explicit_authority_and_known_names_keep_calibrated_tags() {
    let model = rating_model();
    let spreads = spread_map(&[("A", 0.01), ("NEW", 0.012)]);
    let snapshot = |auth: Option<&BTreeMap<IssuerId, IssuerProxy>>| {
        decompose_levels(&model, &spreads, 0.005, model.as_of, auth)
    };
    assert!(matches!(
        snapshot(None),
        Err(DecompositionError::UnknownIssuer { .. })
    ));
    let mut authorized = BTreeMap::from([
        proxy("NEW", tags_3d("IG", "EU", "FIN"), betas(1., vec![1.])),
        proxy("A", tags_3d("HY", "NA", "TECH"), betas(0., vec![0.])),
    ]);
    let snap = snapshot(Some(&authorized)).unwrap();
    check_buckets(&snap.by_level[0].values, &[("IG", 60.)]);
    check_adders(&snap.adder, &[("A", -10.), ("NEW", 10.)]);
    for bad in ["IG.EU", "IG::EU", "UNDECLARED", ""] {
        authorized.get_mut(&IssuerId::new("NEW")).unwrap().tags = tags_3d(bad, "EU", "FIN");
        assert!(matches!(
            snapshot(Some(&authorized)),
            Err(DecompositionError::InvalidProxy { .. })
        ));
    }
    let mut invalid = BTreeMap::from([proxy(
        "NEW",
        tags_3d("IG", "EU", "FIN"),
        betas(1., vec![1.]),
    )]);
    invalid
        .get_mut(&IssuerId::new("NEW"))
        .unwrap()
        .source
        .clear();
    assert!(snapshot(Some(&invalid)).is_err());
}

#[test]
fn configured_proxy_is_used_and_conflicting_requests_are_rejected() {
    let mut model = rating_model();
    let MatchingConfig::CreditHierarchical(matching) = &mut model.config.matching else {
        panic!("hierarchical calibration")
    };
    matching.proxies = BTreeMap::from([proxy(
        "NEW",
        tags_3d("IG", "EU", "FIN"),
        betas(1., vec![1.]),
    )]);
    model.validate().unwrap();
    let spreads = spread_map(&[("A", 0.010), ("NEW", 0.012)]);
    let configured = decompose_levels(&model, &spreads, 0.005, model.as_of, None).unwrap();
    check_buckets(&configured.by_level[0].values, &[("IG", 60.)]);
    check_adders(&configured.adder, &[("A", -10.), ("NEW", 10.)]);
    assert_eq!(
        configured.issuers[&IssuerId::new("NEW")]
            .proxy_source
            .as_deref(),
        Some("credit committee")
    );
    let conflict = BTreeMap::from([proxy(
        "NEW",
        tags_3d("HY", "NA", "TECH"),
        betas(1., vec![1.]),
    )]);
    assert!(matches!(
        decompose_levels(&model, &spreads, 0.005, model.as_of, Some(&conflict)),
        Err(DecompositionError::InvalidProxy { .. })
    ));
}

#[test]
fn restored_snapshots_cannot_activate_a_zero_proxy_or_alias_a_dimension() {
    let model = rating_model();
    let spreads = spread_map(&[("A", 0.010), ("NEW", 0.012)]);
    let auth = BTreeMap::from([proxy(
        "NEW",
        tags_3d("IG", "EU", "FIN"),
        betas(1., vec![0.]),
    )]);
    let snapshot = decompose_levels(&model, &spreads, 0.005, model.as_of, Some(&auth)).unwrap();
    // Only A contributes 100 − 50 bp. NEW retains its full 120 − 50 bp residual.
    check_buckets(&snapshot.by_level[0].values, &[("IG", 50.)]);
    check_adders(&snapshot.adder, &[("A", 0.), ("NEW", 70.)]);
    let mut invalid = snapshot.clone();
    invalid
        .issuers
        .get_mut(&IssuerId::new("NEW"))
        .unwrap()
        .folded[0] = false;
    assert!(invalid.validate().is_err());
    let alias = HierarchyDimension::Custom("Rating".into());
    let mut period = decompose_period(&snapshot, &snapshot).unwrap();
    period.by_level[0].dimension = alias.clone();
    assert!(period.validate().unwrap_err().to_string().contains("alias"));
    let mut malformed = snapshot;
    malformed.by_level[0].dimension = alias;
    assert!(
        malformed
            .validate()
            .unwrap_err()
            .to_string()
            .contains("alias")
    );
}

#[test]
fn dts_requires_positive_duration_and_spread_for_every_contributor() {
    let model = calibrated(
        vec![HierarchyDimension::Rating],
        vec![1],
        BucketWeighting::Dts,
    );
    // Equal durations. Spreads 100 and 300 bp give weights 1:3 and,
    // after removing the 50 bp generic, a 200 bp bucket at this date.
    let (name, mut new) = proxy("NEW", tags_3d("IG", "EU", "FIN"), betas(1., vec![1.]));
    new.spread_duration = Some(5.);
    let authorized = BTreeMap::from([(name, new)]);
    let snapshot = decompose_levels(
        &model,
        &spread_map(&[("A", 0.01), ("NEW", 0.03)]),
        0.005,
        model.as_of,
        Some(&authorized),
    )
    .unwrap();
    check_buckets(&snapshot.by_level[0].values, &[("IG", 200.)]);
    check_adders(&snapshot.adder, &[("A", -150.), ("NEW", 50.)]);
    for duration in [None, Some(0.), Some(-1.), Some(f64::NAN)] {
        let (name, mut new) = proxy("NEW", tags_3d("IG", "EU", "FIN"), betas(1., vec![1.]));
        new.spread_duration = duration;
        let auth = BTreeMap::from([(name, new)]);
        assert!(
            decompose_levels(
                &model,
                &spread_map(&[("A", 0.01), ("NEW", 0.012)]),
                0.005,
                model.as_of,
                Some(&auth)
            )
            .is_err()
        );
    }
    for spread in [0., -0.01, f64::NAN, f64::INFINITY] {
        assert!(
            decompose_levels(
                &model,
                &spread_map(&[("A", spread), ("B", 0.012)]),
                0.005,
                model.as_of,
                None
            )
            .is_err()
        );
    }
}

#[test]
fn empty_hierarchy_decomposes_to_generic_and_adder() {
    let model = calibrated(vec![], vec![], BucketWeighting::Equal);
    let auth = BTreeMap::from([
        proxy("ISSUER-A", IssuerTags(BTreeMap::new()), betas(1.10, vec![])),
        proxy("ISSUER-B", IssuerTags(BTreeMap::new()), betas(0.90, vec![])),
    ]);
    let snap = decompose_levels(
        &model,
        &spread_map(&[("ISSUER-A", 1.50), ("ISSUER-B", 1.10)]),
        0.80,
        model.as_of,
        Some(&auth),
    )
    .unwrap();
    assert!(snap.by_level.is_empty());
    check_adders(&snap.adder, &[("ISSUER-A", 6200.), ("ISSUER-B", 3800.)]);
}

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

    let snap1 = decompose_levels(&model, &s1, g1, d1, Some(&proxies())).unwrap();
    let snap2 = decompose_levels(&model, &s2, g2, d2, Some(&proxies())).unwrap();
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

#[test]
fn malformed_calibration_fails_before_peeling() {
    let model = sample_model();
    let spreads = spread_map(&[("A", 0.010)]);
    let mut bad_tags = model.clone();
    bad_tags.issuer_betas[0].tags.0.remove("sector");
    let mut bad_betas = model.clone();
    bad_betas.issuer_betas[0].betas.levels.pop();
    for invalid in [bad_tags, bad_betas] {
        assert!(invalid.validate().is_err());
        assert!(decompose_levels(&invalid, &spreads, 0.005, model.as_of, None).is_err());
    }
    assert!(
        decompose_levels(
            &model,
            &spread_map(&[("A", f64::NAN)]),
            0.005,
            model.as_of,
            None
        )
        .is_err()
    );
    assert!(decompose_levels(&model, &spreads, f64::INFINITY, model.as_of, None).is_err());
}

#[test]
fn dates_and_basis_must_match_across_snapshots() {
    let model = rating_model();
    let spreads = spread_map(&[("A", 0.01), ("B", 0.012)]);
    let early = decompose_levels(&model, &spreads, 0.005, model.as_of, None).unwrap();
    let late_date = create_date(2024, Month::April, 30).unwrap();
    let late = decompose_levels(&model, &spreads, 0.005, late_date, None).unwrap();
    assert!(decompose_period(&late, &early).is_err());
    for other in [
        sample_model(),
        calibrated(
            vec![HierarchyDimension::Rating],
            vec![1],
            BucketWeighting::Dts,
        ),
    ] {
        let different = decompose_levels(&other, &spreads, 0.005, late_date, None).unwrap();
        assert!(decompose_period(&early, &different).is_err());
    }
}

#[test]
fn folded_parent_keeps_an_active_child_on_its_own_axis() {
    let model = calibrated(
        vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        vec![5, 2],
        BucketWeighting::Equal,
    );
    // Three IG names cannot clear five, but two IG.EU names clear two.
    let fold = &model.diagnostics.fold_ups[0];
    assert_eq!(fold.issuer_id, IssuerId::new("A"));
    assert_eq!(fold.level_index, 0);
    assert_eq!(fold.original_bucket, "IG");
    assert_eq!(fold.member_count, 3);
    assert_eq!(fold.threshold, 5);
    let wire = model.to_json().unwrap();
    for (key, value) in [("member_count", 2), ("threshold", 4)] {
        let mut tampered: serde_json::Value = serde_json::from_str(&wire).unwrap();
        tampered["diagnostics"]["fold_ups"][0][key] = value.into();
        assert!(CreditFactorModel::from_json(&tampered.to_string()).is_err());
    }
    let model = CreditFactorModel::from_json(&wire).unwrap();
    assert_eq!(model.issuer_betas[0].loadings[1].source, BetaSource::Folded);
    assert_eq!(
        model.issuer_betas[0].loadings[2].source,
        BetaSource::Elected
    );
    let snap = decompose_levels(
        &model,
        &spread_map(&[("A", 0.010), ("B", 0.012), ("C", 0.016)]),
        0.005,
        model.as_of,
        None,
    )
    .unwrap();
    assert!(snap.by_level[0].values.is_empty());
    check_buckets(&snap.by_level[1].values, &[("IG.EU", 60.)]);
    check_adders(&snap.adder, &[("A", -10.), ("B", 10.), ("C", 110.)]);
}
