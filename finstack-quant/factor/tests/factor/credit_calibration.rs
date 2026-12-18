//! Integration tests for [`finstack_quant_factor::credit::calibration`].

use std::collections::{BTreeMap, BTreeSet};

use finstack_quant_core::dates::{Date, DateExt, create_date};
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::credit::calibration::{
    BetaShrinkage, BucketSizeThresholds, BucketWeighting, CovarianceStrategy,
    CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator, GenericFactorSeries,
    HistoryPanel, IssuerTagPanel, PanelFrequency, PanelSpace, VolModelChoice,
};
use finstack_quant_factor::credit::hierarchy::{
    AdderVolSource, CreditFactorModel, CreditHierarchySpec, GenericFactorSpec, HierarchyDimension,
    IssuerBetaMode, IssuerBetaOverride, IssuerBetaPolicy, IssuerTags, VolModel,
};
use time::Month;

fn d(year: i32, month: Month, day: u8) -> Date {
    create_date(year, month, day).expect("valid date")
}

/// 24-month grid of monthly dates ending at as_of.
fn monthly_dates(n: usize, end: Date) -> Vec<Date> {
    let mut out = Vec::with_capacity(n);
    let mut current = end;
    for _ in 0..n {
        out.push(current);
        current = if current == current.end_of_month() {
            current
                .add_months(-1)
                .expect("valid date shift")
                .end_of_month()
        } else {
            current.add_months(-1).expect("valid date shift")
        };
    }
    out.reverse();
    out
}

fn tags_for(rating: &str, region: &str) -> IssuerTags {
    let mut t = BTreeMap::new();
    t.insert("rating".to_owned(), rating.to_owned());
    t.insert("region".to_owned(), region.to_owned());
    IssuerTags(t)
}

fn tags_for_sector(rating: &str, region: &str, sector: &str) -> IssuerTags {
    let mut t = tags_for(rating, region).0;
    t.insert("sector".to_owned(), sector.to_owned());
    IssuerTags(t)
}

/// Decimal monthly panel, April 2022 through March 2024. Row 0 is CDX,
/// followed by issuers A through F. Loaded verbatim in the canonical test.
fn fixture_panel() -> CalibrationFixture {
    let n = 24;
    let as_of = d(2024, Month::March, 31);
    let dates = monthly_dates(n, as_of);

    let panel: [Vec<f64>; 7] =
        serde_json::from_str(include_str!("../data/monthly_credit.json")).unwrap();
    let generic_values = panel[0].clone();
    // 6 issuers — 3 IG (across regions) + 3 HY (across regions).
    let issuer_specs = [
        ("ISSUER-A", "IG", "EU"),
        ("ISSUER-B", "IG", "NA"),
        ("ISSUER-C", "IG", "APAC"),
        ("ISSUER-D", "HY", "EU"),
        ("ISSUER-E", "HY", "NA"),
        ("ISSUER-F", "HY", "APAC"),
    ];

    let mut spreads: BTreeMap<IssuerId, Vec<Option<f64>>> = BTreeMap::new();
    let mut tags: BTreeMap<IssuerId, IssuerTags> = BTreeMap::new();
    let mut as_of_spreads: BTreeMap<IssuerId, f64> = BTreeMap::new();

    for (idx, (id, rating, region)) in issuer_specs.iter().enumerate() {
        let issuer_id = IssuerId::new(*id);
        let series: Vec<_> = panel[idx + 1].iter().copied().map(Some).collect();
        as_of_spreads.insert(issuer_id.clone(), series[n - 1].unwrap());
        spreads.insert(issuer_id.clone(), series);
        tags.insert(issuer_id, tags_for(rating, region));
    }

    CalibrationFixture {
        history: HistoryPanel { dates, spreads },
        tags: IssuerTagPanel { tags },
        generic: GenericFactorSeries {
            spec: GenericFactorSpec {
                name: "CDX IG 5Y".to_owned(),
                series_id: "cdx.ig.5y".to_owned(),
            },
            values: generic_values,
        },
        as_of,
        as_of_spreads,
    }
}

struct CalibrationFixture {
    history: HistoryPanel,
    tags: IssuerTagPanel,
    generic: GenericFactorSeries,
    as_of: Date,
    as_of_spreads: BTreeMap<IssuerId, f64>,
}

impl CalibrationFixture {
    fn into_inputs(self) -> CreditCalibrationInputs {
        CreditCalibrationInputs {
            history_panel: self.history,
            issuer_tags: self.tags,
            generic_factor: self.generic,
            as_of: self.as_of,
            as_of_spreads: self.as_of_spreads,
            idiosyncratic_overrides: BTreeMap::new(),
            spread_durations: BTreeMap::new(),
        }
    }
}

fn config_with(
    policy: IssuerBetaPolicy,
    levels: Vec<HierarchyDimension>,
) -> CreditCalibrationConfig {
    CreditCalibrationConfig {
        policy,
        hierarchy: CreditHierarchySpec {
            levels: levels.clone(),
        },
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![5; levels.len()],
        },
        vol_model: VolModelChoice::Sample,
        covariance_strategy: CovarianceStrategy::Diagonal,
        beta_shrinkage: BetaShrinkage::None,
        use_returns_or_levels: PanelSpace::Returns,
        panel_frequency: PanelFrequency::Monthly,
        bucket_weighting: BucketWeighting::Equal,
    }
}

// PR-4 Test 1: bit-identical determinism

#[test]
fn calibration_is_bit_identical_for_same_inputs() {
    let policy = IssuerBetaPolicy::Dynamic {
        min_history: 12,
        overrides: BTreeMap::new(),
    };
    let cfg = config_with(
        policy,
        vec![HierarchyDimension::Rating, HierarchyDimension::Region],
    );
    // Lower bucket-size thresholds so the test fixture (1 issuer per leaf
    // bucket) doesn't hit fold-up by accident.
    let cfg_a = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..cfg
    };
    let cfg_b = cfg_a.clone();

    let inputs_a = fixture_panel().into_inputs();
    let inputs_b = fixture_panel().into_inputs();

    let model_a = CreditCalibrator::new(cfg_a)
        .calibrate(inputs_a)
        .expect("calibration A succeeds");
    let model_b = CreditCalibrator::new(cfg_b)
        .calibrate(inputs_b)
        .expect("calibration B succeeds");

    let json_a = serde_json::to_string(&model_a).expect("serialize A");
    let json_b = serde_json::to_string(&model_b).expect("serialize B");
    assert_eq!(json_a, json_b, "calibration must be bit-identical");

    // Validation must still pass.
    model_a.validate().expect("validate model A");
}

#[test]
fn globally_off_singletons_have_unit_betas_histories_and_default_adder_vols() {
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };
    let inputs = fixture_panel().into_inputs();
    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    assert_eq!(model.issuer_betas.len(), 6);
    for row in &model.issuer_betas {
        assert!(
            matches!(row.mode, IssuerBetaMode::BucketOnly),
            "mode must be BucketOnly under GloballyOff"
        );
        assert!(
            (row.betas.pc - 1.0).abs() < 1e-12,
            "pc beta must be 1.0; got {}",
            row.betas.pc
        );
        for (k, b) in row.betas.levels.iter().enumerate() {
            assert!(
                (b - 1.0).abs() < 1e-12,
                "level {k} beta must be 1.0; got {b}"
            );
        }
        assert!(row.fit_quality.is_none());

        // Each rating × region bucket has one member, so the last peel
        // leaves neither a usable residual history nor any peers.
        assert!(
            matches!(row.adder_vol_source, AdderVolSource::Default),
            "identically-zero singleton residuals must fall through to the \
             Default source (no usable history, no peers anywhere); \
             got {:?} for {:?}",
            row.adder_vol_source,
            row.issuer_id.as_str()
        );
        assert!(
            row.adder_vol_annualized.abs() < 1e-9,
            "with no from-history vols anywhere the Default fallback is 0.0; \
             got {} for {:?}",
            row.adder_vol_annualized,
            row.issuer_id.as_str()
        );
    }

    model.validate().expect("validate succeeds");
    let fh = model.factor_histories.as_ref().expect("factor histories");
    assert!(
        fh.values
            .contains_key(&finstack_quant_factor::FactorId::new("credit::generic"))
    );
    assert!(!model.vol_state.factors.is_empty());

    // M-4: verify tag_taxonomy for a two-level Rating × Region hierarchy.
    let taxonomy = &model.diagnostics.tag_taxonomy;
    assert!(
        taxonomy.contains_key("rating"),
        "tag_taxonomy must contain dimension key 'rating'"
    );
    assert!(
        taxonomy.contains_key("region"),
        "tag_taxonomy must contain dimension key 'region'"
    );
    assert_eq!(
        taxonomy["rating"],
        BTreeSet::from(["IG".to_owned(), "HY".to_owned()]),
        "rating dimension must observe exactly IG and HY"
    );
    assert_eq!(
        taxonomy["region"],
        BTreeSet::from(["EU".to_owned(), "NA".to_owned(), "APAC".to_owned()]),
        "region dimension must observe exactly EU, NA, and APAC"
    );
}

// PR-4 Test 3: Dynamic policy classifies short history as BucketOnly

#[test]
fn dynamic_policy_classifies_short_history_as_bucket_only() {
    // Set min_history above the fixture's 24 months so every issuer fails the
    // gate.
    let policy = IssuerBetaPolicy::Dynamic {
        min_history: 36,
        overrides: BTreeMap::new(),
    };
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            policy,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };
    let inputs = fixture_panel().into_inputs();
    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    for row in &model.issuer_betas {
        assert!(
            matches!(row.mode, IssuerBetaMode::BucketOnly),
            "issuer {:?} should be BucketOnly with insufficient history",
            row.issuer_id.as_str()
        );
        assert!((row.betas.pc - 1.0).abs() < 1e-12);
        for b in &row.betas.levels {
            assert!((b - 1.0).abs() < 1e-12);
        }
    }
}

// PR-4 Test 4: ForceIssuerBeta override wins over short-history rule

#[test]
fn override_force_issuer_beta_wins() {
    let mut overrides = BTreeMap::new();
    overrides.insert(
        IssuerId::new("ISSUER-A"),
        IssuerBetaOverride::ForceIssuerBeta,
    );
    let policy = IssuerBetaPolicy::Dynamic {
        min_history: 100, // way above the fixture's 24
        overrides,
    };
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            policy,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };
    let inputs = fixture_panel().into_inputs();
    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    let row_a = model
        .issuer_betas
        .iter()
        .find(|r| r.issuer_id.as_str() == "ISSUER-A")
        .expect("ISSUER-A row present");
    assert!(
        matches!(row_a.mode, IssuerBetaMode::IssuerBeta),
        "ForceIssuerBeta override must produce IssuerBeta mode despite short history"
    );

    // All others must remain BucketOnly because they hit the min_history gate.
    for row in &model.issuer_betas {
        if row.issuer_id.as_str() == "ISSUER-A" {
            continue;
        }
        assert!(matches!(row.mode, IssuerBetaMode::BucketOnly));
    }
}

// PR-4 Test 5: Sparse bucket folds to parent

#[test]
fn sparse_bucket_folds_to_parent() {
    // Threshold = 5 at level 0 means each rating bucket needs ≥ 5 IssuerBeta
    // issuers. The fixture has 3 IG + 3 HY → both buckets fold up.
    let policy = IssuerBetaPolicy::Dynamic {
        min_history: 12,
        overrides: BTreeMap::new(),
    };
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![5, 5],
        },
        ..config_with(
            policy,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };
    let inputs = fixture_panel().into_inputs();
    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    // Folded issuers must have β = 0 at level 0.
    for row in &model.issuer_betas {
        if matches!(row.mode, IssuerBetaMode::IssuerBeta) {
            assert!(
                (row.betas.levels[0]).abs() < 1e-12,
                "issuer {:?} level0 beta should be 0 after fold-up; got {}",
                row.issuer_id.as_str(),
                row.betas.levels[0]
            );
        }
    }

    // FoldUpRecord must be populated.
    assert!(
        !model.diagnostics.fold_ups.is_empty(),
        "diagnostics.fold_ups must record the fold-ups"
    );
    let any_level0 = model
        .diagnostics
        .fold_ups
        .iter()
        .any(|f| f.level_index == 0);
    assert!(any_level0, "fold-up at level 0 must be recorded");
}

// PR-4 Test 6: Single-level hierarchy → expected factor IDs

#[test]
fn single_level_hierarchy_builds_expected_factor_ids() {
    let policy = IssuerBetaPolicy::Dynamic {
        min_history: 12,
        overrides: BTreeMap::new(),
    };
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![1] },
        ..config_with(policy, vec![HierarchyDimension::Rating])
    };
    let inputs = fixture_panel().into_inputs();
    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    let factor_ids: Vec<String> = model
        .config
        .factors
        .iter()
        .map(|f| f.id.as_str().to_owned())
        .collect();

    let expected = vec![
        "credit::generic".to_owned(),
        "credit::level0::Rating::HY".to_owned(),
        "credit::level0::Rating::IG".to_owned(),
    ];
    assert_eq!(factor_ids, expected);

    // M-4: verify tag_taxonomy contains the expected dimension and observed values.
    let taxonomy = &model.diagnostics.tag_taxonomy;
    assert!(
        taxonomy.contains_key("rating"),
        "tag_taxonomy must contain dimension key 'rating'"
    );
    let rating_values = &taxonomy["rating"];
    assert_eq!(
        *rating_values,
        BTreeSet::from(["IG".to_owned(), "HY".to_owned()]),
        "rating dimension must observe exactly IG and HY"
    );
    // Single-level hierarchy: only 'rating' should appear as a key.
    assert_eq!(
        taxonomy.len(),
        1,
        "single-level Rating hierarchy must produce exactly one taxonomy key"
    );
}

/// A panel with a `None` hole is rejected: calibration requires a fully
/// aligned grid (no missing issuer observations).
#[test]
fn calibration_rejects_missing_observation_and_names_the_issuer() {
    let n = 12usize; // 12-month panel
    let as_of = d(2024, Month::December, 31);
    let dates = monthly_dates(n, as_of);

    let generic_values = vec![
        0.0,
        0.008414709848078966,
        0.009092974268256818,
        0.001411200080598672,
        -0.0075680249530792835,
        -0.009589242746631385,
        -0.0027941549819892587,
        0.006569865987187891,
        0.009893582466233819,
        0.004121184852417566,
        -0.005440211108893698,
        -0.009999902065507035,
    ];
    // Two issuers: IG (sole member of its bucket) and HY (sole member of its bucket).
    // IG is missing on date index 5.
    let mut spreads: BTreeMap<IssuerId, Vec<Option<f64>>> = BTreeMap::new();
    let mut issuer_tags_map: BTreeMap<IssuerId, IssuerTags> = BTreeMap::new();
    let mut as_of_spreads: BTreeMap<IssuerId, f64> = BTreeMap::new();

    let ig_id = IssuerId::new("ISSUER-IG");
    let hy_id = IssuerId::new("ISSUER-HY");

    // IG series: present on all dates except index 5.
    let mut ig_series: Vec<_> = [
        0.060000000000000005,
        0.04374688317187016,
        -0.0035329624127516668,
        -0.038370664765543336,
        -0.02873660100564402,
        0.016511715075856206,
        0.05577319034692689,
        0.05295100550691555,
        0.010639864282556376,
        -0.03225956521229979,
        -0.036305745340937584,
        0.0022213632469969117,
    ]
    .into_iter()
    .map(Some)
    .collect();
    ig_series[5] = None;
    as_of_spreads.insert(ig_id.clone(), ig_series[n - 1].unwrap());
    spreads.insert(ig_id.clone(), ig_series);
    let mut ig_tags_map = BTreeMap::new();
    ig_tags_map.insert("rating".to_owned(), "IG".to_owned());
    issuer_tags_map.insert(ig_id, IssuerTags(ig_tags_map));

    // HY series: fully observed.
    let hy_series: Vec<_> = [
        0.02,
        0.05534178136193166,
        0.058190491926678634,
        0.025927040338514423,
        -0.011785704802932988,
        -0.020274819535851814,
        0.008264549075645115,
        0.04759343714618914,
        0.06155304635818204,
        0.03730897638015378,
        -0.002848886657353531,
        -0.021999588675129543,
    ]
    .into_iter()
    .map(Some)
    .collect();
    as_of_spreads.insert(hy_id.clone(), hy_series[n - 1].unwrap());
    spreads.insert(hy_id.clone(), hy_series);
    let mut hy_tags_map = BTreeMap::new();
    hy_tags_map.insert("rating".to_owned(), "HY".to_owned());
    issuer_tags_map.insert(hy_id, IssuerTags(hy_tags_map));

    let inputs = CreditCalibrationInputs {
        history_panel: HistoryPanel { dates, spreads },
        issuer_tags: IssuerTagPanel {
            tags: issuer_tags_map,
        },
        generic_factor: GenericFactorSeries {
            spec: GenericFactorSpec {
                name: "CDX".to_owned(),
                series_id: "cdx".to_owned(),
            },
            values: generic_values,
        },
        as_of,
        as_of_spreads,
        idiosyncratic_overrides: BTreeMap::new(),
        spread_durations: BTreeMap::new(),
    };

    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![1] },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };

    let err = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect_err("a None hole must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("missing an observation at index 5") && msg.contains("ISSUER-IG"),
        "rejection must name the hole, got {msg}"
    );
}

// Additional: unsupported PR-5a/b features error cleanly

/// PR-5b: Ridge covariance is now supported (replaces the old rejection test).
#[test]
fn ridge_covariance_accepted() {
    let cfg = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::Ridge { alpha: 0.1 },
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![1] },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };
    let inputs = fixture_panel().into_inputs();
    assert!(
        CreditCalibrator::new(cfg).calibrate(inputs).is_ok(),
        "Ridge covariance strategy must succeed in PR-5b"
    );
}

/// EWMA vol model calibrates and persists the estimator in vol_state.
#[test]
fn ewma_vol_model_calibrates_and_persists_estimator() {
    let cfg = CreditCalibrationConfig {
        vol_model: VolModelChoice::Ewma { lambda: 0.94 },
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![1] },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };
    let model = CreditCalibrator::new(cfg)
        .calibrate(fixture_panel().into_inputs())
        .expect("EWMA calibration succeeds");

    assert!(!model.vol_state.factors.is_empty());
    for (fid, vol_model) in &model.vol_state.factors {
        let VolModel::Ewma { variance } = vol_model else {
            panic!("factor {fid} must persist the EWMA estimator, got {vol_model:?}");
        };
        assert!(variance.is_finite() && *variance >= 0.0);
    }

    // JSON round-trip preserves the EWMA vol state. Compared field-wise
    // (rather than via the derived `PartialEq` on the whole `vol_state`)
    // because serde_json's default f64 parser does not guarantee a
    // bit-exact round trip; that guarantee is only available behind the
    // opt-in `float_roundtrip` feature, which this crate deliberately does
    // not enable (see .claude/rules/rust/testing-standards.md on documented
    // float tolerances). `variance` is a computed quantity and is compared
    // with a tight relative tolerance.
    let json = serde_json::to_string(&model).expect("serialize");
    let back: CreditFactorModel = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(
        model.vol_state.factors.len(),
        back.vol_state.factors.len(),
        "round-trip must preserve the same number of factor vol entries"
    );
    for (fid, orig_vol_model) in &model.vol_state.factors {
        let back_vol_model = back
            .vol_state
            .factors
            .get(fid)
            .unwrap_or_else(|| panic!("round-tripped vol_state missing factor {fid}"));
        let VolModel::Ewma {
            variance: orig_variance,
        } = orig_vol_model
        else {
            panic!("factor {fid} must persist the EWMA estimator, got {orig_vol_model:?}");
        };
        let VolModel::Ewma {
            variance: back_variance,
        } = back_vol_model
        else {
            panic!(
                "round-tripped factor {fid} must persist the EWMA estimator, got {back_vol_model:?}"
            );
        };
        let rel_diff = (orig_variance - back_variance).abs() / orig_variance.abs().max(1e-300);
        assert!(
            rel_diff < 1e-9,
            "round-tripped EWMA variance drifted beyond tolerance: {orig_variance} vs {back_variance}"
        );
    }

    // Verify idiosyncratic vol_state round-trip. Cascade-assigned idiosyncratic
    // vols must also be stamped Ewma when configured; this block mirrors the
    // factors verification above.
    assert_eq!(
        model.vol_state.idiosyncratic.len(),
        back.vol_state.idiosyncratic.len(),
        "round-trip must preserve the same number of idiosyncratic vol entries"
    );
    for (issuer_id, orig_vol_model) in &model.vol_state.idiosyncratic {
        let back_vol_model = back
            .vol_state
            .idiosyncratic
            .get(issuer_id)
            .unwrap_or_else(|| {
                panic!("round-tripped vol_state missing idiosyncratic for issuer {issuer_id}")
            });
        let VolModel::Ewma {
            variance: orig_variance,
        } = orig_vol_model
        else {
            panic!("issuer {issuer_id} must persist the EWMA estimator, got {orig_vol_model:?}");
        };
        let VolModel::Ewma {
            variance: back_variance,
        } = back_vol_model
        else {
            panic!(
                "round-tripped idiosyncratic {issuer_id} must persist the EWMA estimator, got {back_vol_model:?}"
            );
        };
        let rel_diff = (orig_variance - back_variance).abs() / orig_variance.abs().max(1e-300);
        assert!(
            rel_diff < 1e-9,
            "round-tripped EWMA variance drifted beyond tolerance: {orig_variance} vs {back_variance}"
        );
    }
}

// NumPy reference on the 23 monthly decimal changes converted to bp.
// Annual sample covariance with 0 or 0.25 diagonal ridge, or annualized
// Ledoit-Wolf population covariance shrunk toward the trace-scaled identity.
// 1e-12 covers floating point variation in centered OLS and moments.
// The sparse three-date fixture has unit betas and two monthly bp
// changes per factor. Its rank-one sample covariance reaches 345,600
// bp squared. The sparse allowance is about 100 machine epsilons
// at that scale to include rounding at the PSD boundary.
fn check_covariance(model: &CreditFactorModel, case: &str, tolerance: f64) {
    type Mat = Vec<Vec<f64>>;
    let reference: BTreeMap<String, (Mat, Mat)> =
        serde_json::from_str(include_str!("../data/monthly_covariance.json")).unwrap();
    let (cov, corr) = &reference[case];
    let actual = &model.config.covariance;
    assert_eq!(
        actual.factor_ids(),
        model.static_correlation.factor_ids.as_slice()
    );
    assert_eq!(actual.factor_ids().len(), cov.len());
    assert_eq!(model.static_correlation.data.len(), corr.len());
    for (i, row) in cov.iter().enumerate() {
        assert_eq!(row.len(), cov.len());
        assert_eq!(model.static_correlation.data[i].len(), corr.len());
        for (j, expected) in row.iter().enumerate() {
            let value = actual.covariance_at(i, j);
            assert!(
                (value - expected).abs() < tolerance,
                "{case} {i},{j}: {value} vs {expected}"
            );
            assert!(
                (model.static_correlation.data[i][j] - corr[i][j]).abs() < 1e-12,
                "corr {case} {i},{j}: {} vs {}",
                model.static_correlation.data[i][j],
                corr[i][j]
            );
        }
    }
}
/// Ledoit-Wolf uses factor returns directly. Switching the volatility
/// estimator must change the stored variances without changing covariance.
#[test]
fn ledoit_wolf_covariance_is_independent_of_vol_model() {
    let base = || CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::LedoitWolf,
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![1] },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };

    let sample_model = CreditCalibrator::new(CreditCalibrationConfig {
        vol_model: VolModelChoice::Sample,
        ..base()
    })
    .calibrate(fixture_panel().into_inputs())
    .expect("Sample + LedoitWolf calibration succeeds");
    let ewma_model = CreditCalibrator::new(CreditCalibrationConfig {
        vol_model: VolModelChoice::Ewma { lambda: 0.94 },
        ..base()
    })
    .calibrate(fixture_panel().into_inputs())
    .expect("Ewma + LedoitWolf calibration succeeds");

    let sample_cov = &sample_model.config.covariance;
    let ewma_cov = &ewma_model.config.covariance;
    let ids = sample_cov.factor_ids();
    assert_eq!(
        ids,
        ewma_cov.factor_ids(),
        "both calibrations must produce the same factor set"
    );
    assert!(ids.len() >= 2, "expected generic + bucket factors");

    check_covariance(&sample_model, "ledoit", 1e-12);
    check_covariance(&ewma_model, "ledoit", 1e-12);
    assert_eq!(sample_cov.as_slice(), ewma_cov.as_slice());
    assert_eq!(ewma_model.vol_state.factors.len(), ids.len());
    let mut vols_differ = false;
    for fid in ids {
        let Some(VolModel::Sample {
            variance: sample_var,
        }) = sample_model.vol_state.factors.get(fid)
        else {
            panic!("factor {fid} must persist the sample estimator")
        };
        let Some(VolModel::Ewma { variance: ewma_var }) = ewma_model.vol_state.factors.get(fid)
        else {
            panic!("factor {fid} must persist the EWMA estimator")
        };
        assert!(
            ewma_var.is_finite() && *ewma_var >= 0.0,
            "invalid EWMA variance {ewma_var} for {fid}"
        );
        vols_differ |= (sample_var - ewma_var).abs() > 1e-12;
    }
    assert!(
        vols_differ,
        "fixture must distinguish the Sample and Ewma estimators, otherwise the \
         covariance-equality assertion above is vacuous"
    );
}

/// Out-of-range lambda is rejected before any estimation runs.
#[test]
fn ewma_lambda_out_of_range_rejected_by_calibrate() {
    let cfg = CreditCalibrationConfig {
        vol_model: VolModelChoice::Ewma { lambda: 1.0 },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };
    let err = CreditCalibrator::new(cfg)
        .calibrate(fixture_panel().into_inputs())
        .expect_err("lambda = 1.0 must be rejected");
    assert!(err.to_string().contains("ewma lambda"));
}

/// PR-5b I3: Ridge must reject negative alpha.
#[test]
fn ridge_covariance_rejects_negative_alpha() {
    let cfg = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::Ridge { alpha: -0.01 },
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![1] },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };
    let inputs = fixture_panel().into_inputs();
    assert!(
        CreditCalibrator::new(cfg).calibrate(inputs).is_err(),
        "Ridge covariance with negative alpha must return an error"
    );
}

#[test]
fn calibration_rejects_non_finite_generic_values() {
    let cfg = config_with(
        IssuerBetaPolicy::GloballyOff,
        vec![HierarchyDimension::Rating],
    );
    let mut inputs = fixture_panel().into_inputs();
    inputs.generic_factor.values[0] = f64::NAN;

    assert!(
        CreditCalibrator::new(cfg).calibrate(inputs).is_err(),
        "calibration must reject NaN generic factor inputs"
    );
}

#[test]
fn calibration_rejects_non_finite_spread_values() {
    let cfg = config_with(
        IssuerBetaPolicy::GloballyOff,
        vec![HierarchyDimension::Rating],
    );
    let mut inputs = fixture_panel().into_inputs();
    let series = inputs
        .history_panel
        .spreads
        .get_mut(&IssuerId::new("ISSUER-A"))
        .expect("fixture issuer exists");
    series[0] = Some(f64::INFINITY);

    assert!(
        CreditCalibrator::new(cfg).calibrate(inputs).is_err(),
        "calibration must reject infinite issuer spread inputs"
    );
}

#[test]
fn calibration_rejects_invalid_numeric_config_values() {
    let cfg = CreditCalibrationConfig {
        vol_model: VolModelChoice::Ewma { lambda: 0.0 },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };

    assert!(
        CreditCalibrator::new(cfg)
            .calibrate(fixture_panel().into_inputs())
            .is_err(),
        "ewma lambda must be in (0, 1)"
    );
}

// PR-5a Test 1: caller override wins over IssuerBeta history

/// An idiosyncratic override supplied for an `IssuerBeta` issuer must win over
/// the vol computed from that issuer's residual history, and the source must
/// record `CallerSupplied`.
#[test]
fn idiosyncratic_override_wins_over_history() {
    // Use Dynamic policy with low min_history so ISSUER-A gets IssuerBeta mode.
    let policy = IssuerBetaPolicy::Dynamic {
        min_history: 12,
        overrides: BTreeMap::new(),
    };
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            policy,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };

    let fixture = fixture_panel();
    let override_vol = 0.9999_f64;
    let mut overrides = BTreeMap::new();
    // Caller inputs are decimal spread volatility; model rows retain bp units.
    overrides.insert(IssuerId::new("ISSUER-A"), 0.00009999);

    let inputs = CreditCalibrationInputs {
        idiosyncratic_overrides: overrides,
        ..fixture.into_inputs()
    };

    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    let row_a = model
        .issuer_betas
        .iter()
        .find(|r| r.issuer_id.as_str() == "ISSUER-A")
        .expect("ISSUER-A row present");

    assert!(
        matches!(row_a.mode, IssuerBetaMode::IssuerBeta),
        "ISSUER-A must be IssuerBeta"
    );
    assert!(
        (row_a.adder_vol_annualized - override_vol).abs() < 1e-12,
        "adder_vol_annualized must equal override; got {}",
        row_a.adder_vol_annualized
    );
    assert!(
        matches!(row_a.adder_vol_source, AdderVolSource::CallerSupplied),
        "adder_vol_source must be CallerSupplied; got {:?}",
        row_a.adder_vol_source
    );
}

// PR-5a Test 2: caller override wins over BucketOnly peer proxy

/// An idiosyncratic override supplied for a `BucketOnly` issuer must win over
/// the peer-proxy fallback, and the source must record `CallerSupplied`.
#[test]
fn idiosyncratic_override_wins_over_bucket_only_peer_proxy() {
    // GloballyOff → all issuers are BucketOnly.
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };

    let fixture = fixture_panel();
    let override_vol = 0.7777_f64;
    let mut overrides = BTreeMap::new();
    // Caller inputs are decimal spread volatility; model rows retain bp units.
    overrides.insert(IssuerId::new("ISSUER-D"), 0.00007777);

    let inputs = CreditCalibrationInputs {
        idiosyncratic_overrides: overrides,
        ..fixture.into_inputs()
    };

    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    let row_d = model
        .issuer_betas
        .iter()
        .find(|r| r.issuer_id.as_str() == "ISSUER-D")
        .expect("ISSUER-D row present");

    assert!(
        matches!(row_d.mode, IssuerBetaMode::BucketOnly),
        "ISSUER-D must be BucketOnly"
    );
    assert!(
        (row_d.adder_vol_annualized - override_vol).abs() < 1e-12,
        "adder_vol_annualized must equal override; got {}",
        row_d.adder_vol_annualized
    );
    assert!(
        matches!(row_d.adder_vol_source, AdderVolSource::CallerSupplied),
        "adder_vol_source must be CallerSupplied; got {:?}",
        row_d.adder_vol_source
    );
}

// PR-5a Test 3: BucketOnly uses peer proxy at deepest level

/// Fixture: 1 BucketOnly issuer X tagged `{rating: IG, region: EU, sector: TECH}`
/// plus 2 IssuerBeta peers tagged `{rating: IG, region: EU, sector: BANK}`.
/// X is alone in `IG.EU.TECH` so its residual is degenerate and the cascade
/// walks up to `IG.EU`, the deepest bucket that has FromHistory peers.
#[test]
fn bucket_only_uses_peer_proxy_at_deepest_level() {
    let n = 24usize;
    let as_of = d(2024, Month::March, 31);
    let dates = monthly_dates(n, as_of);

    let panel: [Vec<f64>; 5] =
        serde_json::from_str(include_str!("../data/peer_credit.json")).unwrap();
    let generic_values = panel[0].clone();

    let mut spreads: BTreeMap<IssuerId, Vec<Option<f64>>> = BTreeMap::new();
    let mut issuer_tags_map: BTreeMap<IssuerId, IssuerTags> = BTreeMap::new();
    let mut as_of_spreads: BTreeMap<IssuerId, f64> = BTreeMap::new();

    // 2 IssuerBeta peers in IG.EU.BANK.
    for (idx, id) in ["PEER-1", "PEER-2"].iter().enumerate() {
        let issuer_id = IssuerId::new(*id);
        let series: Vec<_> = panel[idx + 1].iter().copied().map(Some).collect();
        as_of_spreads.insert(issuer_id.clone(), series[n - 1].unwrap());
        spreads.insert(issuer_id.clone(), series);
        issuer_tags_map.insert(issuer_id, tags_for_sector("IG", "EU", "BANK"));
    }

    // BucketOnly issuer X in IG.EU.TECH — singleton at the deepest level, so
    // the residual is identically zero and the peer-proxy cascade engages.
    let x_id = IssuerId::new("ISSUER-X");
    let x_series: Vec<_> = panel[3].iter().copied().map(Some).collect();
    as_of_spreads.insert(x_id.clone(), x_series[n - 1].unwrap());
    spreads.insert(x_id.clone(), x_series);
    issuer_tags_map.insert(x_id.clone(), tags_for_sector("IG", "EU", "TECH"));

    // The standard history rule admits both peers. Exercise the public
    // bucket-only policy for X on the same complete monthly panel.
    let policy = IssuerBetaPolicy::Dynamic {
        min_history: 12,
        overrides: BTreeMap::from([(x_id, IssuerBetaOverride::ForceBucketOnly)]),
    };
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1, 1],
        },
        ..config_with(
            policy,
            vec![
                HierarchyDimension::Rating,
                HierarchyDimension::Region,
                HierarchyDimension::Sector,
            ],
        )
    };

    let inputs = CreditCalibrationInputs {
        history_panel: HistoryPanel { dates, spreads },
        issuer_tags: IssuerTagPanel {
            tags: issuer_tags_map,
        },
        generic_factor: GenericFactorSeries {
            spec: GenericFactorSpec {
                name: "CDX".to_owned(),
                series_id: "cdx".to_owned(),
            },
            values: generic_values,
        },
        as_of,
        as_of_spreads,
        idiosyncratic_overrides: BTreeMap::new(),
        spread_durations: BTreeMap::new(),
    };

    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    // Independent least-squares projections on monthly bp changes, with
    // leave-one-out level regressors. Sample residual standard deviations
    // annualized by sqrt(12), 1e-9 bp allowance for regression roundoff.
    for (id, vol) in [
        ("PEER-1", 545.5169608644644),
        ("PEER-2", 453.08881963045684),
    ] {
        let peer = model
            .issuer_betas
            .iter()
            .find(|r| r.issuer_id.as_str() == id)
            .expect("peer");
        assert_eq!(peer.mode, IssuerBetaMode::IssuerBeta);
        assert!(
            (peer.adder_vol_annualized - vol).abs() < 1e-9,
            "{id} {} vs {vol}",
            peer.adder_vol_annualized
        );
    }
    let expected_mean = 499.3028902474606;
    let row_x = model
        .issuer_betas
        .iter()
        .find(|r| r.issuer_id.as_str() == "ISSUER-X")
        .expect("ISSUER-X row present");

    assert!(
        matches!(row_x.mode, IssuerBetaMode::BucketOnly),
        "ISSUER-X must be BucketOnly"
    );
    assert!(
        (row_x.adder_vol_annualized - expected_mean).abs() < 1e-9,
        "adder_vol must equal mean of IG.EU peers ({expected_mean}); got {}",
        row_x.adder_vol_annualized
    );
    // peer_bucket must be "IG.EU" (the deepest level path where peers exist).
    assert!(
        matches!(
            &row_x.adder_vol_source,
            AdderVolSource::BucketPeerProxy { peer_bucket }
            if peer_bucket == "IG.EU"
        ),
        "adder_vol_source must be BucketPeerProxy {{ peer_bucket: \"IG.EU\" }}; got {:?}",
        row_x.adder_vol_source
    );
}

// PR-5a Test 4: peer proxy falls back to parent bucket level

/// Fixture: BucketOnly issuer X tagged `{rating: IG, region: APAC}` but there
/// are no IG.APAC IssuerBeta peers. There ARE IG.EU IssuerBeta peers.
/// X must proxy from IG level (level-0, the coarsest), not IG.APAC.
/// `peer_bucket = "IG"`.
#[test]
fn bucket_peer_proxy_falls_back_to_parent() {
    let n = 24usize;
    let as_of = d(2024, Month::March, 31);
    let dates = monthly_dates(n, as_of);

    let panel: [Vec<f64>; 5] =
        serde_json::from_str(include_str!("../data/peer_credit.json")).unwrap();
    let generic_values = panel[0].clone();

    let mut spreads: BTreeMap<IssuerId, Vec<Option<f64>>> = BTreeMap::new();
    let mut issuer_tags_map: BTreeMap<IssuerId, IssuerTags> = BTreeMap::new();
    let mut as_of_spreads: BTreeMap<IssuerId, f64> = BTreeMap::new();

    // 2 IssuerBeta peers in IG.EU bucket (different region from X).
    for (idx, id) in ["PEER-EU-1", "PEER-EU-2"].iter().enumerate() {
        let issuer_id = IssuerId::new(*id);
        let series: Vec<_> = panel[idx + 1].iter().copied().map(Some).collect();
        as_of_spreads.insert(issuer_id.clone(), series[n - 1].unwrap());
        spreads.insert(issuer_id.clone(), series);
        issuer_tags_map.insert(issuer_id, tags_for("IG", "EU"));
    }

    // BucketOnly issuer X in IG.APAC — no IG.APAC IssuerBeta peers.
    let x_id = IssuerId::new("ISSUER-X");
    // Full panel: X is alone in IG.APAC, so the residual is degenerate and
    // the peer-proxy cascade walks up to IG.
    let x_series: Vec<_> = panel[3].iter().copied().map(Some).collect();
    as_of_spreads.insert(x_id.clone(), x_series[n - 1].unwrap());
    spreads.insert(x_id.clone(), x_series);
    issuer_tags_map.insert(x_id.clone(), tags_for("IG", "APAC"));

    // The standard history rule admits both peers. Exercise the public
    // bucket-only policy for X on the same complete monthly panel.
    let policy = IssuerBetaPolicy::Dynamic {
        min_history: 12,
        overrides: BTreeMap::from([(x_id, IssuerBetaOverride::ForceBucketOnly)]),
    };
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            policy,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };

    let inputs = CreditCalibrationInputs {
        history_panel: HistoryPanel { dates, spreads },
        issuer_tags: IssuerTagPanel {
            tags: issuer_tags_map,
        },
        generic_factor: GenericFactorSeries {
            spec: GenericFactorSpec {
                name: "CDX".to_owned(),
                series_id: "cdx".to_owned(),
            },
            values: generic_values,
        },
        as_of,
        as_of_spreads,
        idiosyncratic_overrides: BTreeMap::new(),
        spread_durations: BTreeMap::new(),
    };

    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    // Independent least-squares projections on monthly bp changes, with
    // leave-one-out level regressors. Sample residual standard deviations
    // annualized by sqrt(12), 1e-9 bp allowance for regression roundoff.
    for (id, vol) in [
        ("PEER-EU-1", 506.53305650706847),
        ("PEER-EU-2", 452.69097760510886),
    ] {
        let peer = model
            .issuer_betas
            .iter()
            .find(|r| r.issuer_id.as_str() == id)
            .expect("peer");
        assert_eq!(peer.mode, IssuerBetaMode::IssuerBeta);
        assert!(
            (peer.adder_vol_annualized - vol).abs() < 1e-9,
            "{id} {} vs {vol}",
            peer.adder_vol_annualized
        );
    }
    let expected_mean = 479.6120170560887;
    let row_x = model
        .issuer_betas
        .iter()
        .find(|r| r.issuer_id.as_str() == "ISSUER-X")
        .expect("ISSUER-X row present");

    assert!(
        (row_x.adder_vol_annualized - expected_mean).abs() < 1e-9,
        "adder_vol must equal mean of IG-level peers ({expected_mean}); got {}",
        row_x.adder_vol_annualized
    );
    // Level-1 bucket IG.APAC has no peers → fell back to level-0 bucket "IG".
    assert!(
        matches!(
            &row_x.adder_vol_source,
            AdderVolSource::BucketPeerProxy { peer_bucket }
            if peer_bucket == "IG"
        ),
        "adder_vol_source must be BucketPeerProxy {{ peer_bucket: \"IG\" }}; got {:?}",
        row_x.adder_vol_source
    );
}

// PR-5a Test 5: peer proxy cascade falls back to global mean

/// Fixture: BucketOnly issuer X tagged `{rating: HY, region: APAC}` but there
/// are NO HY.APAC or HY IssuerBeta peers anywhere. There are IG IssuerBeta
/// peers in a completely different rating bucket. X's vol must equal the global
/// mean of all IssuerBeta vols. Source = `Default`.
#[test]
fn peer_proxy_cascade_falls_back_to_global() {
    let n = 24usize;
    let as_of = d(2024, Month::March, 31);
    let dates = monthly_dates(n, as_of);

    let panel: [Vec<f64>; 5] =
        serde_json::from_str(include_str!("../data/peer_credit.json")).unwrap();
    let generic_values = panel[0].clone();

    let mut spreads: BTreeMap<IssuerId, Vec<Option<f64>>> = BTreeMap::new();
    let mut issuer_tags_map: BTreeMap<IssuerId, IssuerTags> = BTreeMap::new();
    let mut as_of_spreads: BTreeMap<IssuerId, f64> = BTreeMap::new();

    // 2 IssuerBeta peers in IG.EU bucket (different rating bucket from X).
    for (idx, id) in ["IG-PEER-1", "IG-PEER-2"].iter().enumerate() {
        let issuer_id = IssuerId::new(*id);
        let series: Vec<_> = panel[idx + 1].iter().copied().map(Some).collect();
        as_of_spreads.insert(issuer_id.clone(), series[n - 1].unwrap());
        spreads.insert(issuer_id.clone(), series);
        issuer_tags_map.insert(issuer_id, tags_for("IG", "EU"));
    }

    // BucketOnly issuer X in HY.APAC — no HY IssuerBeta peers at any level.
    let x_id = IssuerId::new("ISSUER-X");
    // Full panel: X is alone in HY.APAC with no HY IssuerBeta peers, so the
    // cascade lands on the global Default mean.
    let x_series: Vec<_> = panel[4].iter().copied().map(Some).collect();
    as_of_spreads.insert(x_id.clone(), x_series[n - 1].unwrap());
    spreads.insert(x_id.clone(), x_series);
    issuer_tags_map.insert(x_id.clone(), tags_for("HY", "APAC"));

    // The standard history rule admits both peers. Exercise the public
    // bucket-only policy for X on the same complete monthly panel.
    let policy = IssuerBetaPolicy::Dynamic {
        min_history: 12,
        overrides: BTreeMap::from([(x_id, IssuerBetaOverride::ForceBucketOnly)]),
    };
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            policy,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };

    let inputs = CreditCalibrationInputs {
        history_panel: HistoryPanel { dates, spreads },
        issuer_tags: IssuerTagPanel {
            tags: issuer_tags_map,
        },
        generic_factor: GenericFactorSeries {
            spec: GenericFactorSpec {
                name: "CDX".to_owned(),
                series_id: "cdx".to_owned(),
            },
            values: generic_values,
        },
        as_of,
        as_of_spreads,
        idiosyncratic_overrides: BTreeMap::new(),
        spread_durations: BTreeMap::new(),
    };

    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    // Independent least-squares projections on monthly bp changes, with
    // leave-one-out level regressors. Sample residual standard deviations
    // annualized by sqrt(12), 1e-9 bp allowance for regression roundoff.
    for (id, vol) in [
        ("IG-PEER-1", 355.25542839220185),
        ("IG-PEER-2", 355.25542839220185),
    ] {
        let peer = model
            .issuer_betas
            .iter()
            .find(|r| r.issuer_id.as_str() == id)
            .expect("peer");
        assert_eq!(peer.mode, IssuerBetaMode::IssuerBeta);
        assert!(
            (peer.adder_vol_annualized - vol).abs() < 1e-9,
            "{id} {} vs {vol}",
            peer.adder_vol_annualized
        );
    }
    let global_mean = 355.25542839220185;
    let row_x = model
        .issuer_betas
        .iter()
        .find(|r| r.issuer_id.as_str() == "ISSUER-X")
        .expect("ISSUER-X row present");

    assert!(
        (row_x.adder_vol_annualized - global_mean).abs() < 1e-9,
        "adder_vol must equal global mean ({global_mean}); got {}",
        row_x.adder_vol_annualized
    );
    assert!(
        matches!(row_x.adder_vol_source, AdderVolSource::Default),
        "adder_vol_source must be Default (global fallback); got {:?}",
        row_x.adder_vol_source
    );
}

/// The `Default` 0.0 fallback now only applies when no issuer anywhere has
/// enough residual history for a `FromHistory` estimate (fewer than 2 usable
/// observations in the working panel).
#[test]
fn adder_vol_defaults_to_zero_when_history_too_short_everywhere() {
    let as_of = d(2024, Month::March, 31);
    let dates = monthly_dates(2, as_of);
    let generic_values = vec![0.01, 0.01005];

    let issuer = IssuerId::new("ISSUER-A");
    let mut spreads: BTreeMap<IssuerId, Vec<Option<f64>>> = BTreeMap::new();
    spreads.insert(issuer.clone(), vec![Some(0.012), Some(0.0121)]);
    let mut tags: BTreeMap<IssuerId, IssuerTags> = BTreeMap::new();
    tags.insert(issuer.clone(), tags_for("IG", "EU"));
    let mut as_of_spreads = BTreeMap::new();
    as_of_spreads.insert(issuer, 0.0121);

    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };

    let inputs = CreditCalibrationInputs {
        history_panel: HistoryPanel { dates, spreads },
        issuer_tags: IssuerTagPanel { tags },
        generic_factor: GenericFactorSeries {
            spec: GenericFactorSpec {
                name: "CDX".to_owned(),
                series_id: "cdx".to_owned(),
            },
            values: generic_values,
        },
        as_of,
        as_of_spreads,
        idiosyncratic_overrides: BTreeMap::new(),
        spread_durations: BTreeMap::new(),
    };

    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    let row = &model.issuer_betas[0];
    assert!(
        row.adder_vol_annualized.abs() < 1e-12,
        "one usable return is below the FromHistory minimum; vol must be 0.0"
    );
    assert!(
        matches!(row.adder_vol_source, AdderVolSource::Default),
        "adder_vol_source must be Default; got {:?}",
        row.adder_vol_source
    );
}

// PR-5b Test 1: Ridge covariance adds alpha to diagonal

/// Verify that `CovarianceStrategy::Ridge { alpha }` produces Σ where:
/// - off-diagonal entries equal D·ρ·D (sample covariance off-diagonals)
/// - diagonal entries equal D·ρ·D diagonal + alpha
#[test]
fn ridge_covariance_adds_alpha_to_diagonal() {
    let alpha = 0.25_f64;
    let cfg_ridge = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::Ridge { alpha },
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            IssuerBetaPolicy::Dynamic {
                min_history: 12,
                overrides: BTreeMap::new(),
            },
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };
    // Baseline with alpha=0 to get the unridged D·ρ·D covariance.
    let cfg_zero = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::Ridge { alpha: 0.0 },
        ..cfg_ridge.clone()
    };

    let model_ridge = CreditCalibrator::new(cfg_ridge)
        .calibrate(fixture_panel().into_inputs())
        .expect("ridge calibration succeeds");
    let model_zero = CreditCalibrator::new(cfg_zero)
        .calibrate(fixture_panel().into_inputs())
        .expect("zero-alpha ridge calibration succeeds");

    check_covariance(&model_ridge, "ridge", 1e-12);
    check_covariance(&model_zero, "zero", 1e-12);
    assert_eq!(
        model_ridge.config.covariance.factor_ids(),
        model_zero.config.covariance.factor_ids()
    );
}

// PR-5b Test 2: FullSampleRepaired covariance is PSD

/// Two observations on nine factors make the sample covariance singular.
/// Verify that `CovarianceStrategy::FullSampleRepaired` produces a covariance
/// matrix with all non-negative eigenvalues.
#[test]
fn full_sample_repaired_covariance_is_psd() {
    use finstack_quant_core::math::linalg::symmetric_eigen;

    let n = 3usize; // 3 dates → 2 returns
    let as_of = d(2024, Month::March, 31);
    let dates = monthly_dates(n, as_of);
    let generic_values: Vec<f64> = vec![0.0, 0.01, -0.004];

    let issuer_specs = [
        ("ISSUER-A", "IG", "EU"),
        ("ISSUER-B", "IG", "NA"),
        ("ISSUER-C", "IG", "APAC"),
        ("ISSUER-D", "HY", "EU"),
        ("ISSUER-E", "HY", "NA"),
        ("ISSUER-F", "HY", "APAC"),
    ];

    let mut spreads: BTreeMap<IssuerId, Vec<Option<f64>>> = BTreeMap::new();
    let mut tags: BTreeMap<IssuerId, IssuerTags> = BTreeMap::new();
    let mut as_of_spreads: BTreeMap<IssuerId, f64> = BTreeMap::new();

    for (idx, (id, rating, region)) in issuer_specs.iter().enumerate() {
        let issuer_id = IssuerId::new(*id);
        let series: Vec<_> = [
            [0.01, 0.028414709848078964, 0.015092974268256818],
            [
                0.01241120008059867,
                0.013431975046920714,
                -0.0025892427466313855,
            ],
            [
                0.009205845018010741,
                0.02856986598718789,
                0.01789358246623382,
            ],
            [
                0.017121184852417568,
                0.0175597888911063,
                -0.0009999020655070343,
            ],
            [
                0.00863427081999565,
                0.02820167036826641,
                0.019906073556948706,
            ],
            [
                0.021502878401571168,
                0.022120966833349347,
                0.0013860250812044311,
            ],
        ][idx]
            .into_iter()
            .map(Some)
            .collect();
        as_of_spreads.insert(issuer_id.clone(), series[n - 1].unwrap());
        spreads.insert(issuer_id.clone(), series);
        tags.insert(issuer_id, tags_for(rating, region));
    }

    let inputs = CreditCalibrationInputs {
        history_panel: HistoryPanel { dates, spreads },
        issuer_tags: IssuerTagPanel { tags },
        generic_factor: GenericFactorSeries {
            spec: GenericFactorSpec {
                name: "CDX".to_owned(),
                series_id: "cdx".to_owned(),
            },
            values: generic_values,
        },
        as_of,
        as_of_spreads,
        idiosyncratic_overrides: BTreeMap::new(),
        spread_durations: BTreeMap::new(),
    };

    let cfg = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::FullSampleRepaired,
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };

    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("FullSampleRepaired calibration must succeed");

    // Generic, two ratings and six rating-region buckets.
    assert_eq!(model.config.factors.len(), 9);
    check_covariance(&model, "sparse", 8e-9);

    model.validate().expect("model must validate");

    // Extract the covariance data and verify all eigenvalues ≥ 0.
    let cov = &model.config.covariance;
    let n_f = cov.factor_ids().len();
    assert!(n_f > 0, "at least one factor must be present");

    let (eigenvalues, _) =
        symmetric_eigen(cov.as_slice(), n_f).expect("symmetric_eigen must succeed on covariance");

    assert_eq!(eigenvalues.len(), n_f);
    assert!(eigenvalues.iter().all(|v| v.is_finite()));
    let min_eig = eigenvalues.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(
        min_eig >= -1e-10,
        "FullSampleRepaired covariance must have all eigenvalues ≥ 0; min = {min_eig}"
    );
}

// PR-5b Test 3: Ridge covariance preserves determinism

#[test]
fn ridge_covariance_preserves_determinism() {
    let cfg = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::Ridge { alpha: 0.05 },
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            IssuerBetaPolicy::Dynamic {
                min_history: 12,
                overrides: BTreeMap::new(),
            },
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };

    let model_a = CreditCalibrator::new(cfg.clone())
        .calibrate(fixture_panel().into_inputs())
        .expect("calibration A");
    let model_b = CreditCalibrator::new(cfg)
        .calibrate(fixture_panel().into_inputs())
        .expect("calibration B");

    let json_a = serde_json::to_string(&model_a).expect("serialize A");
    let json_b = serde_json::to_string(&model_b).expect("serialize B");
    assert_eq!(
        json_a, json_b,
        "Ridge calibration must be bit-identical for same inputs"
    );
}

// PR-5b Test 4: FullSampleRepaired preserves determinism

#[test]
fn full_sample_repaired_preserves_determinism() {
    let cfg = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::FullSampleRepaired,
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            IssuerBetaPolicy::Dynamic {
                min_history: 12,
                overrides: BTreeMap::new(),
            },
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };

    let model_a = CreditCalibrator::new(cfg.clone())
        .calibrate(fixture_panel().into_inputs())
        .expect("calibration A");
    let model_b = CreditCalibrator::new(cfg)
        .calibrate(fixture_panel().into_inputs())
        .expect("calibration B");

    let json_a = serde_json::to_string(&model_a).expect("serialize A");
    let json_b = serde_json::to_string(&model_b).expect("serialize B");
    assert_eq!(
        json_a, json_b,
        "FullSampleRepaired calibration must be bit-identical for same inputs"
    );
}

// Serde round-trip tests (PR-9 Fix 1)

/// `CreditCalibrationConfig` must round-trip through JSON without loss.
///
/// Tests the default config as well as non-default variants of each enum
/// field to confirm the serde derives are correct and match the schema
/// (snake_case unit variants, externally-tagged struct variants).
#[test]
fn calibration_config_round_trips_through_json() {
    // 1. Default config (the simple case: all unit-variant enums).
    let default_cfg = CreditCalibrationConfig::default();
    let json = serde_json::to_string(&default_cfg).expect("serialize default config");
    let back: CreditCalibrationConfig =
        serde_json::from_str(&json).expect("deserialize default config");
    // Compare field-by-field via Debug since CreditCalibrationConfig doesn't impl PartialEq.
    assert_eq!(format!("{:?}", default_cfg), format!("{:?}", back));

    // 2. Config with struct-variant enums (Ridge, TowardOne, Ewma).
    let complex_cfg = CreditCalibrationConfig {
        policy: IssuerBetaPolicy::GloballyOff,
        hierarchy: CreditHierarchySpec {
            levels: vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        },
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![3, 5],
        },
        vol_model: VolModelChoice::Ewma { lambda: 0.94 },
        covariance_strategy: CovarianceStrategy::Ridge { alpha: 0.01 },
        beta_shrinkage: BetaShrinkage::TowardOne { alpha: 0.2 },
        use_returns_or_levels: PanelSpace::Returns,
        panel_frequency: PanelFrequency::Monthly,
        bucket_weighting: BucketWeighting::Equal,
    };
    let json2 = serde_json::to_string(&complex_cfg).expect("serialize complex config");
    let back2: CreditCalibrationConfig =
        serde_json::from_str(&json2).expect("deserialize complex config");
    assert_eq!(format!("{:?}", complex_cfg), format!("{:?}", back2));

    // Spot-check that struct variants serialize in schema-compatible form.
    let v: serde_json::Value = serde_json::from_str(&json2).expect("parse complex config as Value");
    assert_eq!(
        v["vol_model"],
        serde_json::json!({"ewma": {"lambda": 0.94}}),
        "VolModelChoice::Ewma must serialize as {{\"ewma\": {{\"lambda\": ...}}}}"
    );
    assert_eq!(
        v["covariance_strategy"],
        serde_json::json!({"ridge": {"alpha": 0.01}}),
        "CovarianceStrategy::Ridge must serialize as {{\"ridge\": {{\"alpha\": ...}}}}"
    );
    assert_eq!(
        v["beta_shrinkage"],
        serde_json::json!({"toward_one": {"alpha": 0.2}}),
        "BetaShrinkage::TowardOne must serialize as {{\"toward_one\": {{\"alpha\": ...}}}}"
    );
}

/// Serialize a default `CreditCalibrationConfig` and validate the JSON against
/// `credit_calibration_config.schema.json`.
#[test]
fn calibration_config_serialization_matches_schema() {
    let schema = finstack_quant_core::schema::find_schema_artifact(
        finstack_quant_factor::schema::ARTIFACTS,
        "credit_calibration_config.schema.json",
    )
    .expect("CreditCalibrationConfig schema artifact must exist")
    .generate()
    .expect("embedded schema must be valid JSON");

    // Use a non-trivial config so validation exercises required fields.
    let cfg = CreditCalibrationConfig {
        policy: IssuerBetaPolicy::GloballyOff,
        hierarchy: CreditHierarchySpec {
            levels: vec![HierarchyDimension::Rating],
        },
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![5] },
        vol_model: VolModelChoice::Sample,
        covariance_strategy: CovarianceStrategy::Diagonal,
        beta_shrinkage: BetaShrinkage::None,
        use_returns_or_levels: PanelSpace::Returns,
        panel_frequency: PanelFrequency::Monthly,
        bucket_weighting: BucketWeighting::Equal,
    };

    let instance: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&cfg).expect("serialize config"))
            .expect("re-parse as Value");

    let validator = jsonschema::validator_for(&schema).expect("schema must compile");
    let errors: Vec<String> = validator
        .iter_errors(&instance)
        .map(|e| {
            let path = e.instance_path.to_string();
            if path.is_empty() {
                e.to_string()
            } else {
                format!("{path}: {e}")
            }
        })
        .collect();
    assert!(
        errors.is_empty(),
        "CreditCalibrationConfig serialization failed schema validation:\n  {}",
        errors.join("\n  ")
    );
}

// as_of_spreads must cover exactly the calibrated universe

/// A history issuer missing from `as_of_spreads` previously got a silent
/// `adder_at_anchor = 0.0` and shifted every bucket peer's anchor mean.
#[test]
fn calibration_rejects_asof_spreads_missing_a_history_issuer() {
    let mut inputs = fixture_panel().into_inputs();
    inputs.as_of_spreads.remove(&IssuerId::new("ISSUER-B"));

    let cfg = config_with(
        IssuerBetaPolicy::GloballyOff,
        vec![HierarchyDimension::Rating, HierarchyDimension::Region],
    );
    let err = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect_err("missing as_of spread must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("ISSUER-B") && msg.contains("as_of_spreads"),
        "error must name the missing issuer: {msg}"
    );
}

/// An asof-only issuer would silently enter anchor bucket means with unit
/// betas while receiving no artifact row.
#[test]
fn calibration_rejects_asof_only_issuer() {
    let mut inputs = fixture_panel().into_inputs();
    inputs
        .as_of_spreads
        .insert(IssuerId::new("ISSUER-GHOST"), 175.0);

    let cfg = config_with(
        IssuerBetaPolicy::GloballyOff,
        vec![HierarchyDimension::Rating, HierarchyDimension::Region],
    );
    let err = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect_err("asof-only issuer must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("ISSUER-GHOST"),
        "error must name the anchor-only issuer: {msg}"
    );
}

// '.' in hierarchy tag values corrupts factor identity

#[test]
fn calibration_rejects_dotted_tag_values() {
    let mut inputs = fixture_panel().into_inputs();
    // "Cons.Disc" would mis-segment bucket paths in synth_tags_from_path,
    // the fold-up parent computation, and the matcher's factor IDs.
    inputs.issuer_tags.tags.insert(
        IssuerId::new("ISSUER-A"),
        IssuerTags(BTreeMap::from([
            ("rating".to_owned(), "IG".to_owned()),
            ("region".to_owned(), "Cons.Disc".to_owned()),
        ])),
    );

    let cfg = config_with(
        IssuerBetaPolicy::GloballyOff,
        vec![HierarchyDimension::Rating, HierarchyDimension::Region],
    );
    let err = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect_err("dotted tag value must be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("Cons.Disc") && msg.contains("separator"),
        "error must name the offending tag value: {msg}"
    );
}

// unsorted/duplicated date grids are rejected

#[test]
fn calibration_rejects_unsorted_or_duplicated_dates() {
    let mut inputs = fixture_panel().into_inputs();
    let n = inputs.history_panel.dates.len();
    inputs.history_panel.dates.swap(0, 1);

    let cfg = config_with(
        IssuerBetaPolicy::GloballyOff,
        vec![HierarchyDimension::Rating, HierarchyDimension::Region],
    );
    let err = CreditCalibrator::new(cfg.clone())
        .calibrate(inputs)
        .expect_err("unsorted dates must be rejected");
    assert!(err.to_string().contains("strictly increasing"));

    let mut inputs = fixture_panel().into_inputs();
    inputs.history_panel.dates[1] = inputs.history_panel.dates[0];
    assert_eq!(inputs.history_panel.dates.len(), n);
    let err = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect_err("duplicated dates must be rejected");
    assert!(err.to_string().contains("strictly increasing"));
}
