//! Integration tests for [`finstack_quant_factor::credit::calibration`].

use std::collections::{BTreeMap, BTreeSet};

use finstack_quant_core::dates::{Date, DateExt, create_date};
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::credit::FactorCovarianceForecast;
use finstack_quant_factor::credit::calibration::{
    BetaShrinkage, BucketSizeThresholds, BucketWeighting, CorrelationRepairConfig,
    CovarianceStrategy, CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator,
    GenericFactorSeries, HistoryPanel, IssuerTagPanel, PanelFrequency, PanelSpace, VolModelChoice,
};
use finstack_quant_factor::credit::hierarchy::{
    AdderVolSource, BetaSource, CreditFactorModel, CreditHierarchySpec, FactorCorrelationMatrix,
    GenericFactorSpec, HierarchyDimension, IssuerBetaMode, IssuerBetaOverride, IssuerBetaPolicy,
    IssuerTags, ResidualUnavailable, VolModel,
};
use time::Month;

fn d(year: i32, month: Month, day: u8) -> Date {
    create_date(year, month, day).expect("valid date")
}

/// Regular grid of monthly dates ending at as_of.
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

pub(super) fn panel(
    generic: &[f64],
    rows: &[(&str, IssuerTags, &[f64])],
) -> CreditCalibrationInputs {
    let mut spreads = BTreeMap::new();
    let mut tags = BTreeMap::new();
    for (id, row_tags, series) in rows {
        tags.insert(IssuerId::new(*id), row_tags.clone());
        spreads.insert(
            IssuerId::new(*id),
            series.iter().copied().map(Some).collect(),
        );
    }
    CreditCalibrationInputs::from_panel(
        HistoryPanel {
            observation_cut: "close".into(),
            dates: monthly_dates(generic.len(), d(2024, Month::March, 31)),
            spreads,
        },
        IssuerTagPanel { tags },
        GenericFactorSeries {
            observation_cut: "close".into(),
            spec: GenericFactorSpec {
                name: "CDX IG 5Y".into(),
                series_id: "cdx.ig.5y".into(),
            },
            values: generic.to_vec(),
        },
        BTreeMap::new(),
    )
    .unwrap()
}

// Every leaf has two names and every rating has two distinct children.
fn fixture_panel() -> CreditCalibrationInputs {
    let series: [Vec<f64>; 7] =
        serde_json::from_str(include_str!("../data/monthly_credit.json")).unwrap();
    panel(
        &series[0],
        &[
            ("ISSUER-A", tags_for("IG", "EU"), &series[1]),
            ("ISSUER-B", tags_for("IG", "EU"), &series[2]),
            ("ISSUER-C", tags_for("IG", "NA"), &series[3]),
            ("ISSUER-D", tags_for("HY", "NA"), &series[4]),
            ("ISSUER-E", tags_for("HY", "NA"), &series[5]),
            ("ISSUER-F", tags_for("HY", "APAC"), &series[6]),
            (
                "ISSUER-G",
                tags_for("IG", "NA"),
                &[
                    0.012, 0.0123, 0.0122, 0.0124, 0.0121, 0.0122, 0.0122, 0.0125, 0.0122, 0.0120,
                    0.0121, 0.0122, 0.0125, 0.0124, 0.0122, 0.0121, 0.0120, 0.0121, 0.0122, 0.0124,
                    0.0126, 0.0124, 0.0125, 0.0123,
                ],
            ),
            (
                "ISSUER-H",
                tags_for("HY", "APAC"),
                &[
                    0.021, 0.0211, 0.0213, 0.0212, 0.0210, 0.0208, 0.0207, 0.0208, 0.0206, 0.0207,
                    0.0209, 0.0210, 0.0213, 0.0211, 0.0212, 0.0215, 0.0217, 0.0212, 0.0216, 0.0215,
                    0.0213, 0.0211, 0.0212, 0.0214,
                ],
            ),
        ],
    )
}

pub(super) fn config_with(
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
        correlation_repair: CorrelationRepairConfig {
            max_iter: 200,
            tol: 1e-10,
            max_distance: 0.25,
        },
        daily_calendar: None,
        allow_global_residual_proxy: false,
        min_residual_peers: None,
        allow_unit_beta_proxy: false,
    }
}

#[test]
fn equal_weighting_keeps_missing_durations_distinct_from_observed_years() {
    use finstack_quant_core::table::TableColumnData;

    let mut inputs = panel(
        &[0.005, 0.0051, 0.005],
        &[
            ("A", tags_for("IG", "EU"), &[0.010, 0.0103, 0.010]),
            ("B", tags_for("IG", "EU"), &[0.012, 0.0121, 0.012]),
        ],
    );
    inputs.spread_durations.insert(IssuerId::new("B"), 1.0);
    let mut config = config_with(
        IssuerBetaPolicy::GloballyOff,
        vec![HierarchyDimension::Rating],
    );
    config.min_bucket_size_per_level.per_level = vec![2];
    let model = CreditCalibrator::new(config.clone())
        .calibrate(inputs.clone())
        .unwrap();
    // Equal weights put the mean of 100 and 120 bp 60 bp above the 50 bp generic.
    assert!((model.anchor_state.by_level[0].values["IG"] - 60.).abs() < 1e-12);
    assert_eq!(model.issuer_betas[0].spread_duration, None);
    assert_eq!(model.issuer_betas[1].spread_duration, Some(1.0));
    assert_eq!(
        model
            .to_table()
            .unwrap()
            .column("spread_duration")
            .unwrap()
            .data,
        TableColumnData::NullableFloat64(vec![None, Some(1.0)])
    );
    let mut edited = model;
    edited.issuer_betas[0].spread_duration = Some(1.0);
    assert!(edited.to_table().is_err());
    config.bucket_weighting = BucketWeighting::Dts;
    let error = CreditCalibrator::new(config).calibrate(inputs).unwrap_err();
    assert!(error.to_string().contains("spread_duration"));
}

// Generic levels are 100, 101, 100, … bp. The issuer moves twice as far.
// After the elected unit loading both series of changes are +1, −1,
// 0, 0, 0, 0. The sum of squares is two. The annual variance is 24/5
// and volatility is √(24/5). Rounding 2/5 before annualization raises
// both results by one binary64 step.
#[test]
fn sample_annualization_rounds_only_the_requested_result() {
    let inputs = panel(
        &[0.01, 0.0101, 0.01, 0.01, 0.01, 0.01, 0.01],
        &[(
            "A",
            tags_for("IG", "EU"),
            &[0.02, 0.0202, 0.02, 0.02, 0.02, 0.02, 0.02],
        )],
    );
    let model = CreditCalibrator::new(config_with(IssuerBetaPolicy::GloballyOff, vec![]))
        .calibrate(inputs)
        .unwrap();
    let generic = finstack_quant_factor::FactorId::new("credit::generic");
    assert_eq!(
        model.vol_state.factors[&generic],
        VolModel::Sample { variance: 4.8 }
    );
    assert_eq!(
        model.issuer_betas[0].adder_vol_annualized,
        2.1908902300206643
    );
    assert_eq!(
        model.issuer_betas[0].adder_vol_source,
        AdderVolSource::FromHistory
    );
}

#[test]
fn calibration_is_bit_identical_for_same_inputs() {
    for covariance_strategy in [
        CovarianceStrategy::Diagonal,
        CovarianceStrategy::Ridge { alpha: 0.05 },
        CovarianceStrategy::FullSampleRepaired,
        CovarianceStrategy::LedoitWolf,
    ] {
        let cfg = CreditCalibrationConfig {
            covariance_strategy,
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
        let calibrator = CreditCalibrator::new(cfg);
        let a = calibrator.calibrate(fixture_panel()).unwrap();
        let b = calibrator.calibrate(fixture_panel()).unwrap();
        a.validate().unwrap();
        b.validate().unwrap();
        assert_eq!(
            a.to_json().unwrap(),
            b.to_json().unwrap(),
            "{covariance_strategy:?}"
        );
    }
}

#[test]
fn globally_off_uses_elected_unit_loadings_and_measured_residuals() {
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };
    let inputs = fixture_panel();
    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    assert_eq!(model.issuer_betas.len(), 8);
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

        assert_eq!(row.adder_vol_source, AdderVolSource::FromHistory);
        assert_eq!(row.loadings.len(), 3);
        for loading in &row.loadings {
            assert_eq!(loading.source, BetaSource::Elected);
            assert_eq!(loading.raw_slope, None);
            assert_eq!(loading.applied, 1.0);
        }
    }

    model.validate().expect("validate succeeds");
    let fh = model.factor_histories.as_ref().expect("factor histories");
    assert!(
        fh.values
            .contains_key(&finstack_quant_factor::FactorId::new("credit::generic"))
    );
    assert!(!model.vol_state.factors.is_empty());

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
    let inputs = fixture_panel();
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
    let inputs = fixture_panel();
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

#[test]
fn sparse_bucket_folds_to_parent() {
    // Threshold = 5 at level 0 means each rating bucket needs ≥ 5 IssuerBeta
    // issuers. The fixture has 4 IG + 4 HY → both buckets fold up.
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
    let inputs = fixture_panel();
    let model = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect("calibration succeeds");

    // Folded issuers must have β = 0 at level 0.
    for row in &model.issuer_betas {
        if matches!(row.mode, IssuerBetaMode::IssuerBeta) {
            assert_eq!(row.loadings[1].source, BetaSource::Folded);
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

    // Four names in IG and two in IG.EU, both below the elected five.
    use finstack_quant_core::types::{Attributes, CurveId};
    use finstack_quant_factor::{ISSUER_ID_META_KEY, MarketDependency, MatchSelection};
    let matcher = model
        .config
        .matching
        .build_matcher(model.config.covariance.factor_ids())
        .unwrap();
    let dep = MarketDependency::CreditCurve {
        id: CurveId::new("ISSUER-A-HAZARD"),
    };
    let attrs = Attributes::default().with_meta(ISSUER_ID_META_KEY, "ISSUER-A");
    let matched = matcher.match_factor(&dep, &attrs).unwrap().unwrap();
    assert_eq!(
        matched.evidence.selection,
        MatchSelection::Credit {
            issuer_id: "ISSUER-A".into(),
            proxy_source: None,
            zero_levels: vec![],
            folded_levels: vec![0, 1],
        }
    );
}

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
    let inputs = fixture_panel();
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
    let mut inputs = fixture_panel();
    inputs
        .history_panel
        .spreads
        .get_mut(&IssuerId::new("ISSUER-A"))
        .unwrap()[5] = None;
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
        msg.contains("missing an observation at index 5") && msg.contains("ISSUER-A"),
        "rejection must name the hole, got {msg}"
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
        .calibrate(fixture_panel())
        .expect("EWMA calibration succeeds");

    assert!(!model.vol_state.factors.is_empty());
    for (fid, vol_model) in &model.vol_state.factors {
        let VolModel::Ewma { variance } = vol_model else {
            panic!("factor {fid} must persist the EWMA estimator, got {vol_model:?}");
        };
        assert!(variance.is_finite() && *variance >= 0.0);
    }

    let back = CreditFactorModel::from_json(&model.to_json().unwrap()).unwrap();
    assert_eq!(back.vol_state, model.vol_state);
    assert_eq!(back.vol_state.idiosyncratic.len(), 8);
    assert!(
        back.vol_state
            .idiosyncratic
            .values()
            .all(|vol| matches!(vol, VolModel::Ewma { .. }))
    );
}

/// Ledoit-Wolf uses factor returns directly. Switching the volatility
/// estimator changes the standalone diagnostics without changing covariance.
#[test]
fn ledoit_wolf_covariance_is_independent_of_vol_model() {
    // Generic [1,-1,2,-2] and IG [1,-1,-2,2] have the same squared
    // changes. Annualized marginal estimates are 40 (n-1) and 40.8
    // (normalized weights 1:2:4:8). The centered Ledoit-Wolf example
    // has shrinkage 17/18 and annual covariance [[30,-1],[-1,30]].
    let inputs = panel(
        &[0.0050, 0.0051, 0.0050, 0.0052, 0.0050],
        &[
            (
                "A",
                tags_for("IG", "EU"),
                &[0.0100, 0.0102, 0.0100, 0.0100, 0.0100],
            ),
            (
                "B",
                tags_for("IG", "NA"),
                &[0.0120, 0.0122, 0.0120, 0.0120, 0.0120],
            ),
        ],
    );
    for (vol_model, standalone) in [
        (VolModelChoice::Sample, 40.),
        (VolModelChoice::Ewma { lambda: 0.5 }, 40.8),
    ] {
        let config = CreditCalibrationConfig {
            vol_model,
            covariance_strategy: CovarianceStrategy::LedoitWolf,
            min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![2] },
            ..config_with(
                IssuerBetaPolicy::GloballyOff,
                vec![HierarchyDimension::Rating],
            )
        };
        let model = CreditCalibrator::new(config)
            .calibrate(inputs.clone())
            .unwrap();
        let diagnostics = model.diagnostics.covariance.as_ref().unwrap();
        assert_eq!(diagnostics.vol_model, vol_model);
        assert_eq!(diagnostics.strategy, "ledoit_wolf");
        assert_eq!(diagnostics.observation_count, 4);
        // A five-date panel ending March 31 starts November 30. The first
        // spread change closes December 31, independent of the elected vol model.
        let span = diagnostics.observation_span.as_ref().unwrap();
        assert_eq!(span.start, d(2023, Month::December, 31));
        assert_eq!(span.end, d(2024, Month::March, 31));
        assert_eq!(model.panel_frequency, PanelFrequency::Monthly);
        assert_eq!(diagnostics.annualization_factor, 12.0);
        assert_eq!(model.config.factors[0].id.as_str(), "credit::generic");
        assert_eq!(
            model.config.factors[1].id.as_str(),
            "credit::level0::Rating::IG"
        );
        assert!((diagnostics.shrinkage_intensity.unwrap() - 0.9444444444444444).abs() < 1e-12);
        assert!(!diagnostics.repair_applied);
        assert!(diagnostics.raw_active_correlation.is_none());
        assert!(diagnostics.repaired_active_correlation.is_none());
        assert_eq!(model.vol_state.factors.len(), 2);
        for (id, estimate) in &model.vol_state.factors {
            assert!((diagnostics.standalone_factor_variances[id] - standalone).abs() < 1e-10);
            let ((VolModelChoice::Sample, VolModel::Sample { variance })
            | (VolModelChoice::Ewma { .. }, VolModel::Ewma { variance })) = (vol_model, estimate)
            else {
                panic!("wrong estimator for {id}")
            };
            assert!((variance - 30.).abs() < 1e-10);
        }
        assert_eq!(model.config.covariance.as_slice().len(), 4);
        for (v, expected) in model
            .config
            .covariance
            .as_slice()
            .iter()
            .zip([30., -1., -1., 30.])
        {
            assert!((v - expected).abs() < 1e-10);
        }
        assert!((model.static_correlation.data[0][1].unwrap() + 0.03333333333333333).abs() < 1e-12);
    }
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
        .calibrate(fixture_panel())
        .expect_err("lambda = 1.0 must be rejected");
    assert!(err.to_string().contains("ewma lambda"));
}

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
    let inputs = fixture_panel();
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
    let mut inputs = fixture_panel();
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
    let mut inputs = fixture_panel();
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
            .calibrate(fixture_panel())
            .is_err(),
        "ewma lambda must be in (0, 1)"
    );
}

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
        ..fixture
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

fn peer_policy() -> CreditCalibrationConfig {
    CreditCalibrationConfig {
        min_residual_peers: Some(2),
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1, 1],
        },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![
                HierarchyDimension::Rating,
                HierarchyDimension::Region,
                HierarchyDimension::Sector,
            ],
        )
    }
}

// A and B move by [−d,0,d] bp with d=10/√12 and 30/√12 respectively.
// C and D have offsetting moves, so every bucket factor is constant.
// C and D carry overrides and must never enter the historical pool.
fn peer_panel(target: IssuerTags) -> CreditCalibrationInputs {
    let tech = tags_for_sector("IG", "EU", "TECH");
    let mut inputs = panel(
        &[0.005; 4],
        &[
            (
                "A",
                tech.clone(),
                &[0.0100, 0.009711324865405187, 0.009711324865405187, 0.0100],
            ),
            (
                "B",
                tech.clone(),
                &[0.0100, 0.009133974596215562, 0.009133974596215562, 0.0100],
            ),
            (
                "C",
                tech.clone(),
                &[0.0100, 0.010288675134594813, 0.010288675134594813, 0.0100],
            ),
            (
                "D",
                tech,
                &[0.0100, 0.010866025403784438, 0.010866025403784438, 0.0100],
            ),
            ("X", target, &[0.014; 4]),
            ("Y", tags_for_sector("IG", "EU", "AUTO"), &[0.015; 4]),
        ],
    );
    inputs.idiosyncratic_overrides =
        BTreeMap::from([(IssuerId::new("C"), 0.0), (IssuerId::new("D"), 0.008)]);
    inputs
}

#[test]
fn singleton_uses_deepest_qualified_pool_excluding_overrides_and_assigned_proxies() {
    for (target, expected_bucket) in [
        (tags_for_sector("IG", "EU", "FIN"), "IG.EU"),
        (tags_for_sector("IG", "NA", "FIN"), "IG"),
    ] {
        let model = CreditCalibrator::new(peer_policy())
            .calibrate(peer_panel(target))
            .unwrap();
        for (row, expected) in model.issuer_betas.iter().zip([10., 30., 0., 80., 20., 20.]) {
            assert!((row.adder_vol_annualized - expected).abs() < 1e-10);
        }
        assert_eq!(model.issuer_betas.len(), 6);
        assert_eq!(
            model.issuer_betas[0].adder_vol_source,
            AdderVolSource::FromHistory
        );
        assert_eq!(
            model.issuer_betas[2].adder_vol_source,
            AdderVolSource::CallerSupplied
        );
        for (row, bucket) in model.issuer_betas[4..]
            .iter()
            .zip([expected_bucket, "IG.EU"])
        {
            assert_eq!(
                row.adder_vol_source,
                AdderVolSource::BucketPeerProxy {
                    peer_bucket: bucket.into(),
                    eligible_count: 2,
                    reason: ResidualUnavailable::Singleton,
                }
            );
            let VolModel::Sample { variance } = &model.vol_state.idiosyncratic[&row.issuer_id]
            else {
                panic!("expected sample variance")
            };
            assert!((*variance - 400.0).abs() < 1e-9);
            let forecast = FactorCovarianceForecast::new(&model)
                .idiosyncratic_vol(&row.issuer_id, 0.25)
                .unwrap();
            assert!((forecast - 10.).abs() < 1e-10);
        }
    }
}

#[test]
fn global_pool_and_zero_override_require_explicit_authority() {
    let mut inputs = peer_panel(tags_for_sector("HY", "EU", "FIN"));
    let err = CreditCalibrator::new(peer_policy())
        .calibrate(inputs.clone())
        .unwrap_err();
    assert!(
        err.to_string().contains('X') && err.to_string().to_lowercase().contains("singleton"),
        "{err}"
    );
    let model = CreditCalibrator::new(CreditCalibrationConfig {
        allow_global_residual_proxy: true,
        ..peer_policy()
    })
    .calibrate(inputs.clone())
    .unwrap();
    assert_eq!(
        model.issuer_betas[4].adder_vol_source,
        AdderVolSource::GlobalPeerProxy {
            eligible_count: 2,
            reason: ResidualUnavailable::Singleton
        }
    );
    assert!((model.issuer_betas[4].adder_vol_annualized - 20.).abs() < 1e-10);
    inputs
        .idiosyncratic_overrides
        .insert(IssuerId::new("X"), 0.);
    let model = CreditCalibrator::new(peer_policy())
        .calibrate(inputs)
        .unwrap();
    assert_eq!(
        model.issuer_betas[4].adder_vol_source,
        AdderVolSource::CallerSupplied
    );
    assert_eq!(model.issuer_betas[4].adder_vol_annualized, 0.);
}

#[test]
fn peer_policy_cannot_resolve_singleton_from_one_peer_or_without_election() {
    let mut inputs = peer_panel(tags_for_sector("IG", "EU", "FIN"));
    for (min_residual_peers, allow_global_residual_proxy) in [
        (None, false),
        (None, true),
        (Some(1), false),
        (Some(3), true),
    ] {
        let cfg = CreditCalibrationConfig {
            min_residual_peers,
            allow_global_residual_proxy,
            ..peer_policy()
        };
        assert!(
            CreditCalibrator::new(cfg)
                .calibrate(inputs.clone())
                .is_err()
        );
    }
    inputs
        .idiosyncratic_overrides
        .insert(IssuerId::new("A"), 0.002);
    let err = CreditCalibrator::new(CreditCalibrationConfig {
        allow_global_residual_proxy: true,
        ..peer_policy()
    })
    .calibrate(inputs)
    .unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("singleton"),
        "{err}"
    );
}

fn fit_generic() -> CreditCalibrationConfig {
    config_with(
        IssuerBetaPolicy::Dynamic {
            min_history: 3,
            overrides: BTreeMap::from([(IssuerId::new("A"), IssuerBetaOverride::ForceIssuerBeta)]),
        },
        vec![],
    )
}

#[test]
fn leave_one_out_dts_uses_remaining_signal_and_inclusive_application() {
    // Generic changes [-1,0,1] are orthogonal to the two peers' residuals
    // [1,-2,1]. A has twice that residual and a 1e18 duration, so subtraction
    // from the inclusive total cannot recover the two peer weights.
    let inputs: CreditCalibrationInputs =
        serde_json::from_str(include_str!("../data/dominant_credit.json")).unwrap();
    let cfg = CreditCalibrationConfig {
        bucket_weighting: BucketWeighting::Dts,
        policy: IssuerBetaPolicy::Dynamic {
            min_history: 3,
            overrides: BTreeMap::new(),
        },
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![2] },
        hierarchy: CreditHierarchySpec {
            levels: vec![HierarchyDimension::Rating],
        },
        ..fit_generic()
    };
    let model = CreditCalibrator::new(cfg).calibrate(inputs).unwrap();
    let a = &model.issuer_betas[0];
    assert_eq!(a.loadings[1].source, BetaSource::Fitted);
    assert!((a.loadings[1].raw_slope.unwrap() - 2.).abs() < 1e-10);
    assert!((a.adder_at_anchor + 50.).abs() < 1e-9);
    // The inclusive factor is [2,-4,2]. Subtracting twice that
    // factor gives [-2,4,-2] and annualized sample volatility 12 bp.
    assert!((a.adder_vol_annualized - 12.).abs() < 1e-9);
    let quality = a.level_fit_quality[0].as_ref().unwrap();
    assert!((quality.residual_std - 2.8284271247461903).abs() < 1e-10);
    assert!(quality.r_squared.abs() < 1e-10);
}

#[test]
fn missing_leave_one_out_peers_and_structural_risk_require_separate_elections() {
    let mut inputs = panel(
        &[0.005, 0.0049, 0.0049, 0.005],
        &[("A", tags_for("IG", "EU"), &[0.0100, 0.0108, 0.0118, 0.0130])],
    );
    let mut cfg = CreditCalibrationConfig {
        hierarchy: CreditHierarchySpec {
            levels: vec![HierarchyDimension::Rating],
        },
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![1] },
        ..fit_generic()
    };
    let error = CreditCalibrator::new(cfg.clone())
        .calibrate(inputs.clone())
        .unwrap_err();
    assert!(error.to_string().contains("leave-one-out"), "{error}");
    cfg.allow_unit_beta_proxy = true;
    let error = CreditCalibrator::new(cfg.clone())
        .calibrate(inputs.clone())
        .unwrap_err();
    assert!(
        error.to_string().to_lowercase().contains("singleton"),
        "{error}"
    );
    inputs
        .idiosyncratic_overrides
        .insert(IssuerId::new("A"), 0.001);
    let model = CreditCalibrator::new(cfg).calibrate(inputs).unwrap();
    let a = &model.issuer_betas[0];
    assert_eq!(a.loadings[1].source, BetaSource::UnitProxy);
    assert_eq!(
        a.loadings[1].reason.as_deref(),
        Some("no leave-one-out peers")
    );
    assert_eq!(a.adder_vol_source, AdderVolSource::CallerSupplied);
    assert!((a.adder_vol_annualized - 10.).abs() < 1e-12);
}

#[derive(serde::Deserialize)]
struct HostCases {
    tiny_config: CreditCalibrationConfig,
    tiny_inputs: CreditCalibrationInputs,
    tiny_variance: f64,
    tiny_quarter_volatility: f64,
    fit_config: CreditCalibrationConfig,
    fit_inputs: CreditCalibrationInputs,
    short_inputs: CreditCalibrationInputs,
}

fn host_cases() -> HostCases {
    serde_json::from_str(include_str!("../data/credit_host_cases.json")).unwrap()
}

#[test]
fn subnormal_monthly_variance_survives_model_restoration_and_forecast() {
    // [0, 2^-537] bp has annualized variance 6u. Quarterly volatility
    // requires the root before rounding the 1.5u quarterly variance.
    let cases = host_cases();
    let model = CreditCalibrator::new(cases.tiny_config)
        .calibrate(cases.tiny_inputs)
        .unwrap();
    let restored = CreditFactorModel::from_json(&model.to_json().unwrap()).unwrap();
    let a = IssuerId::new("A");
    assert_eq!(cases.tiny_variance.to_bits(), 6);
    for m in [&model, &restored] {
        assert_eq!(m.config.covariance.as_slice(), &[cases.tiny_variance]);
        let VolModel::Sample { variance } = m.vol_state.idiosyncratic[&a] else {
            panic!("sample")
        };
        assert_eq!(variance, cases.tiny_variance);
        assert_eq!(
            m.issuer_betas[0].adder_vol_source,
            AdderVolSource::FromHistory
        );
        let quarter = FactorCovarianceForecast::new(m)
            .idiosyncratic_vol(&a, 0.25)
            .unwrap();
        assert!((quarter - cases.tiny_quarter_volatility).abs() < 2.73e-176);
    }
}

#[test]
fn fit_preserves_signed_application_quality_and_raw_slope_under_shrinkage() {
    // For changes x=[−1,0,1], y=[8,10,12] the fitted slope is 2.
    // Applying βx alone leaves three 10 bp residuals. RSS=300, TSS=8.

    let cases = host_cases();
    let calibrator = CreditCalibrator::new(cases.fit_config.clone());
    assert!(calibrator.calibrate(cases.short_inputs).is_err());
    let model = calibrator.calibrate(cases.fit_inputs.clone()).unwrap();
    let row = &model.issuer_betas[0];
    let decision = &row.loadings[0];
    assert_eq!(decision.source, BetaSource::Fitted);
    assert_eq!(decision.aligned_count, 3);
    assert!((decision.raw_slope.unwrap() - 2.).abs() < 1e-12);
    assert!((decision.applied - 2.).abs() < 1e-12);
    let quality = row.fit_quality.as_ref().unwrap();
    assert!((quality.residual_std - 10.).abs() < 1e-12);
    assert!((quality.r_squared + 36.5).abs() < 1e-10);
    let bins = model.diagnostics.r_squared_histogram.as_ref().unwrap();
    assert_eq!(bins["(-inf,0.0)"], 1);
    assert_eq!(bins["[0.0,0.2)"], 0);
    let shrunk = CreditCalibrator::new(CreditCalibrationConfig {
        beta_shrinkage: BetaShrinkage::TowardOne { alpha: 0.5 },
        ..cases.fit_config
    })
    .calibrate(cases.fit_inputs)
    .unwrap();
    let decision = &shrunk.issuer_betas[0].loadings[0];
    assert!((decision.raw_slope.unwrap() - 2.).abs() < 1e-12);
    assert!((decision.applied - 1.5).abs() < 1e-12);
    let mut forged = model;
    forged.issuer_betas[0].loadings[0].aligned_count = 2;
    assert!(forged.validate().is_err());
    assert!(
        FactorCovarianceForecast::new(&forged)
            .covariance_at(1.)
            .is_err()
    );
    assert!(forged.to_json().is_err());
    assert!(CreditFactorModel::from_json(&serde_json::to_string(&*forged).unwrap()).is_err());
}

#[test]
fn unavailable_fits_need_a_separate_election_from_issuer_mode() {
    assert!(serde_json::from_str::<CreditCalibrationConfig>("{}").is_err());
    let mut wire = serde_json::to_value(fit_generic()).unwrap();
    for key in [
        "allow_unit_beta_proxy",
        "allow_global_residual_proxy",
        "min_residual_peers",
    ] {
        wire.as_object_mut().unwrap().remove(key);
    }
    let omitted: CreditCalibrationConfig = serde_json::from_value(wire).unwrap();
    assert!(!omitted.allow_unit_beta_proxy && !omitted.allow_global_residual_proxy);
    assert_eq!(omitted.min_residual_peers, None);
    for (generic, spreads, count) in [
        (&[0.005, 0.0049, 0.005][..], &[0.01, 0.0102, 0.0103][..], 2),
        (&[0.005; 4][..], &[0.01, 0.0102, 0.0103, 0.0100][..], 3),
    ] {
        let inputs = panel(generic, &[("A", tags_for("IG", "EU"), spreads)]);
        assert!(
            CreditCalibrator::new(fit_generic())
                .calibrate(inputs.clone())
                .is_err()
        );
        let model = CreditCalibrator::new(CreditCalibrationConfig {
            allow_unit_beta_proxy: true,
            ..fit_generic()
        })
        .calibrate(inputs)
        .unwrap();
        let decision = &model.issuer_betas[0].loadings[0];
        assert_eq!(decision.source, BetaSource::UnitProxy);
        assert_eq!(decision.aligned_count, count);
        assert!(decision.reason.is_some());
        assert_eq!(decision.applied, 1.);
        assert_eq!(decision.raw_slope, None);
        assert_eq!(model.issuer_betas[0].fit_quality, None);
    }
}

#[test]
fn measured_zero_and_sub_picobasis_point_volatilities_are_qualified_in_both_modes() {
    // Orthogonal changes x=[1,−2,1] and y=[−d,0,d] give a fitted slope
    // of zero. For elected unit loading use a constant generic instead.
    for (cfg, generic) in [
        (fit_generic(), [0.005, 0.0051, 0.0049, 0.005]),
        (
            config_with(IssuerBetaPolicy::GloballyOff, vec![]),
            [0.005; 4],
        ),
    ] {
        for (spreads, expected) in [
            ([1e-17; 4], 0.),
            ([2e-17, 1e-17, 1e-17, 2e-17], 3.4641016151377545e-13),
        ] {
            let model = CreditCalibrator::new(cfg.clone())
                .calibrate(panel(&generic, &[("A", tags_for("IG", "EU"), &spreads)]))
                .unwrap();
            let row = &model.issuer_betas[0];
            assert_eq!(row.adder_vol_source, AdderVolSource::FromHistory);
            assert!((row.adder_vol_annualized - expected).abs() < 1e-25);
        }
    }
}

#[test]
fn perfectly_opposed_sibling_buckets_keep_exact_marginals() {
    // IG has no move. Its equally sized children have opposite changes
    // [−5,0,5] and [5,0,−5]. Both annual variances and the magnitude
    // of the covariance are 300 bp². Squaring rounded √300 would give
    // 300.00000000000006, outside the Cauchy–Schwarz bound.
    let eu = [0.01, 0.0095, 0.0095, 0.01];
    let na = [0.01, 0.0105, 0.0105, 0.01];
    let inputs = panel(
        &[0.005; 4],
        &[
            ("A", tags_for("IG", "EU"), &eu),
            ("B", tags_for("IG", "EU"), &eu),
            ("C", tags_for("IG", "NA"), &na),
            ("D", tags_for("IG", "NA"), &na),
        ],
    );
    let config = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::FullSampleRepaired,
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![2, 2],
        },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    };
    let model = CreditCalibrator::new(config).calibrate(inputs).unwrap();
    let cov = &model.config.covariance;
    let eu = finstack_quant_factor::FactorId::new("credit::level1::Rating.Region::IG.EU");
    let na = finstack_quant_factor::FactorId::new("credit::level1::Rating.Region::IG.NA");
    assert_eq!(cov.variance(&eu).unwrap(), 300.);
    assert_eq!(cov.variance(&na).unwrap(), 300.);
    assert!((cov.covariance(&eu, &na).unwrap() + 300.).abs() < 1e-12);
    assert!(cov.covariance(&eu, &na).unwrap() >= -300.);
    model.validate().unwrap();
}

#[test]
fn ridge_marginals_correlation_and_forecast_use_final_covariance() {
    // Monthly generic [−1,0,1], rating residual [0,−2,2]. Annual
    // sample covariance [[12,12],[12,48]]. Add 4 bp² to the diagonal.
    let inputs = panel(
        &[0.005, 0.0049, 0.0049, 0.005],
        &[
            ("A", tags_for("IG", "EU"), &[0.01, 0.0099, 0.0097, 0.01]),
            ("B", tags_for("IG", "NA"), &[0.012, 0.0119, 0.0117, 0.012]),
        ],
    );
    let cfg = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::Ridge { alpha: 4. },
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![2] },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };
    let model = CreditCalibrator::new(cfg).calibrate(inputs).unwrap();
    let restored = CreditFactorModel::from_json(&model.to_json().unwrap()).unwrap();
    for m in [&model, &restored] {
        let cov = &m.config.covariance;
        assert_eq!(cov.factor_ids().len(), 2);
        for (id, expected) in cov.factor_ids().iter().zip([16., 52.]) {
            let VolModel::Sample { variance } = m.vol_state.factors[id] else {
                panic!("sample")
            };
            assert!((variance - expected).abs() < 1e-10);
        }
        let diag = m.diagnostics.covariance.as_ref().unwrap();
        assert!(
            (diag.pre_ridge_correlation.as_ref().unwrap().data[0][1].unwrap() - 0.5).abs() < 1e-12
        );
        assert!((m.static_correlation.data[0][1].unwrap() - 0.41602514716892186).abs() < 1e-12);
        let half_year = FactorCovarianceForecast::new(m).covariance_at(0.5).unwrap();
        for (v, expected) in half_year.as_slice().iter().zip([8., 6., 6., 26.]) {
            assert!((v - expected).abs() < 1e-10);
        }
    }
}

/// `CreditCalibrationConfig` must round-trip through JSON without loss.
///
/// Tests the simple config as well as structured variants of each enum
/// field to confirm the serde derives are correct and match the schema
/// (snake_case unit variants, externally-tagged struct variants).
#[test]
fn calibration_config_round_trips_through_json() {
    // 1. Simple config (the simple case: all unit-variant enums).
    let simple_cfg = CreditCalibrationConfig {
        bucket_weighting: BucketWeighting::Dts,
        covariance_strategy: CovarianceStrategy::FullSampleRepaired,
        ..config_with(IssuerBetaPolicy::GloballyOff, vec![])
    };
    let json = serde_json::to_string(&simple_cfg).expect("serialize simple config");
    let back: CreditCalibrationConfig =
        serde_json::from_str(&json).expect("deserialize simple config");
    assert_eq!(simple_cfg, back);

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
        correlation_repair: CorrelationRepairConfig {
            max_iter: 200,
            tol: 1e-10,
            max_distance: 0.25,
        },
        daily_calendar: None,
        allow_global_residual_proxy: false,
        min_residual_peers: None,
        allow_unit_beta_proxy: false,
    };
    let json2 = serde_json::to_string(&complex_cfg).expect("serialize complex config");
    let back2: CreditCalibrationConfig =
        serde_json::from_str(&json2).expect("deserialize complex config");
    assert_eq!(complex_cfg, back2);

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

/// Serialize an explicit `CreditCalibrationConfig` and validate the JSON against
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
        correlation_repair: CorrelationRepairConfig {
            max_iter: 200,
            tol: 1e-10,
            max_distance: 0.25,
        },
        daily_calendar: None,
        allow_global_residual_proxy: false,
        min_residual_peers: None,
        allow_unit_beta_proxy: false,
    };

    let instance: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&cfg).expect("serialize config"))
            .expect("re-parse as Value");

    let validator = jsonschema::validator_for(&schema).expect("schema must compile");
    let errors: Vec<String> = validator
        .iter_errors(&instance)
        .map(|e| {
            let path = e.instance_path().to_string();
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
    let mut inputs = fixture_panel();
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
    let mut inputs = fixture_panel();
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
    let mut inputs = fixture_panel();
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
    let mut inputs = fixture_panel();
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

    let mut inputs = fixture_panel();
    inputs.history_panel.dates[1] = inputs.history_panel.dates[0];
    assert_eq!(inputs.history_panel.dates.len(), n);
    let err = CreditCalibrator::new(cfg)
        .calibrate(inputs)
        .expect_err("duplicated dates must be rejected");
    assert!(err.to_string().contains("strictly increasing"));
}

#[test]
fn frequencies_and_panel_space_annualize_the_same_three_moves_once() {
    // Changes [-1,0,1] bp have unbiased sample variance 1 bp².
    for (frequency, dates, expected) in [
        (
            PanelFrequency::Daily,
            vec![
                d(2024, Month::March, 25),
                d(2024, Month::March, 26),
                d(2024, Month::March, 27),
                d(2024, Month::March, 28),
            ],
            252.,
        ),
        (
            PanelFrequency::Monthly,
            vec![
                d(2023, Month::December, 31),
                d(2024, Month::January, 31),
                d(2024, Month::February, 29),
                d(2024, Month::March, 31),
            ],
            12.,
        ),
        (
            PanelFrequency::Quarterly,
            vec![
                d(2023, Month::June, 30),
                d(2023, Month::September, 30),
                d(2023, Month::December, 31),
                d(2024, Month::March, 31),
            ],
            4.,
        ),
    ] {
        let mut inputs = panel(
            &[0.005, 0.0049, 0.0049, 0.005],
            &[("A", tags_for("IG", "EU"), &[0.01, 0.0099, 0.0099, 0.01])],
        );
        inputs.as_of = dates[3];
        inputs.history_panel.dates = dates;
        for space in [PanelSpace::Returns, PanelSpace::Levels] {
            let config = CreditCalibrationConfig {
                panel_frequency: frequency,
                daily_calendar: (frequency == PanelFrequency::Daily).then(|| "usny".into()),
                use_returns_or_levels: space,
                ..config_with(IssuerBetaPolicy::GloballyOff, vec![])
            };
            let model = CreditCalibrator::new(config)
                .calibrate(inputs.clone())
                .unwrap();
            assert_eq!(
                model
                    .diagnostics
                    .covariance
                    .as_ref()
                    .unwrap()
                    .observation_count,
                3
            );
            assert!((model.config.covariance.as_slice()[0] - expected).abs() < 1e-10);
            assert_eq!(
                model.issuer_betas[0].adder_vol_source,
                AdderVolSource::FromHistory
            );
            assert!(model.issuer_betas[0].adder_vol_annualized < 1e-10);
        }
    }
}

#[test]
fn constant_monthly_changes_give_zero_sample_vs_48_ewma_and_reject_pearson_strategies() {
    let as_of = d(2024, Month::March, 31);
    let dates = monthly_dates(3, as_of); // 3 dates -> 2 monthly changes of +2 bp
    let a = IssuerId::new("ISSUER-A");
    let b = IssuerId::new("ISSUER-B");
    let make_inputs = || CreditCalibrationInputs {
        history_panel: HistoryPanel {
            observation_cut: "close".into(),
            dates: dates.clone(),
            spreads: BTreeMap::from([
                (a.clone(), vec![Some(0.0100), Some(0.0102), Some(0.0104)]),
                (b.clone(), vec![Some(0.0120), Some(0.0122), Some(0.0124)]),
            ]),
        },
        issuer_tags: IssuerTagPanel {
            tags: BTreeMap::from([
                (a.clone(), tags_for("IG", "EU")),
                (b.clone(), tags_for("IG", "EU")),
            ]),
        },
        generic_factor: GenericFactorSeries {
            observation_cut: "close".into(),
            spec: GenericFactorSpec {
                name: "CDX".to_owned(),
                series_id: "cdx".to_owned(),
            },
            values: vec![0.0080, 0.0082, 0.0084],
        },
        as_of,
        as_of_spreads: BTreeMap::from([(a.clone(), 0.0104), (b.clone(), 0.0124)]),
        idiosyncratic_overrides: BTreeMap::new(),
        spread_durations: BTreeMap::new(),
    };

    let base_diag = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::Diagonal,
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![1] },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };
    let sample_diag = CreditCalibrator::new(base_diag.clone())
        .calibrate(make_inputs())
        .expect("Diagonal sample succeeds with zero variance");
    let first_id = &sample_diag.config.covariance.factor_ids()[0];
    assert_eq!(
        sample_diag.config.covariance.variance(first_id).unwrap(),
        0.0
    );
    assert!(sample_diag.static_correlation.data[0][0].is_none());

    let ewma_diag = CreditCalibrator::new(CreditCalibrationConfig {
        vol_model: VolModelChoice::Ewma { lambda: 0.94 },
        ..base_diag
    })
    .calibrate(make_inputs())
    .expect("Diagonal EWMA succeeds with 48 bp^2");
    let ewma_first_id = &ewma_diag.config.covariance.factor_ids()[0];
    assert!((ewma_diag.config.covariance.variance(ewma_first_id).unwrap() - 48.0).abs() < 1e-12);
    assert_eq!(ewma_diag.static_correlation.data[0][0], Some(1.0));

    // Constant changes with positive EWMA variance have undefined Pearson correlation,
    // so FullSampleRepaired and Ridge must fail cleanly rather than inventing zeros.
    for strategy in [
        CovarianceStrategy::FullSampleRepaired,
        CovarianceStrategy::Ridge { alpha: 0.25 },
    ] {
        let err = CreditCalibrator::new(CreditCalibrationConfig {
            vol_model: VolModelChoice::Ewma { lambda: 0.94 },
            covariance_strategy: strategy,
            min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![1] },
            ..config_with(
                IssuerBetaPolicy::GloballyOff,
                vec![HierarchyDimension::Rating],
            )
        })
        .calibrate(make_inputs())
        .expect_err("undefined Pearson correlation on constant changes must fail");
        assert!(err.to_string().contains("Pearson"));
    }
}

#[test]
fn near_singular_pearson_projection_is_budgeted_and_published_before_ridge() {
    // Monthly generic, HY, IG changes after the unit peel are permutations
    // of [2,-1,-1] bp. Centered sums of squares are 6 and cross-products -3.
    // The population of three factors thus has correlation -1/2 at the PSD
    // boundary. Normalizing by sqrt(6) in binary64 puts the estimated
    // off-diagonals one ulp outside. The zero budget cannot admit any move.
    let inputs = panel(
        &[0.0150, 0.0152, 0.0151, 0.0150],
        &[
            ("A", tags_for("IG", "EU"), &[0.0165, 0.0166, 0.0167, 0.0165]),
            ("B", tags_for("IG", "NA"), &[0.0165, 0.0166, 0.0167, 0.0165]),
            ("C", tags_for("HY", "EU"), &[0.0200, 0.0201, 0.0199, 0.0200]),
            ("D", tags_for("HY", "NA"), &[0.0200, 0.0201, 0.0199, 0.0200]),
        ],
    );
    let mut cfg = CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::Ridge { alpha: 1.0 },
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![2] },
        correlation_repair: CorrelationRepairConfig {
            max_iter: 200,
            tol: 1e-10,
            max_distance: 0.0,
        },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };
    let err = CreditCalibrator::new(cfg.clone())
        .calibrate(inputs.clone())
        .unwrap_err();
    assert!(err.to_string().contains("max_distance"));

    // A budget of 1e-13 permits eigensolver roundoff for this 3×3 case.
    cfg.correlation_repair.max_distance = 1e-13;
    let model = CreditCalibrator::new(cfg).calibrate(inputs).unwrap();
    let diagnostics = model.diagnostics.covariance.as_ref().unwrap();
    assert!(diagnostics.repair_applied);
    let distance = diagnostics.repair_distance.unwrap();
    assert!(distance > 0.0 && distance <= 1e-13);
    let raw = diagnostics.raw_active_correlation.as_ref().unwrap();
    let repaired = diagnostics.repaired_active_correlation.as_ref().unwrap();
    assert_eq!(raw.len(), 9);
    assert_eq!(repaired.len(), 9);
    for i in [1, 2, 3, 5, 6, 7] {
        assert_eq!(raw[i], -0.5000000000000001);
        assert!((repaired[i] + 0.5).abs() < 1e-13);
    }
    // Monthly sample divisor 2, annualization 12, ridge 1 bp².
    // 4e-12 bp² covers the 1e-13 correlation budget at scale 36.
    for (actual, expected) in model
        .config
        .covariance
        .as_slice()
        .iter()
        .zip([37., -18., -18., -18., 37., -18., -18., -18., 37.])
    {
        assert!((actual - expected).abs() < 4e-12);
    }
}

#[test]
fn correlation_repair_diagnostics_and_max_distance_cap_and_restore_forecast() {
    // Seven factors from three monthly observations give a rank-deficient panel.
    let make_inputs = || {
        panel(
            &[0.0100, 0.0101, 0.0100, 0.0103],
            &[
                ("A", tags_for("IG", "EU"), &[0.011, 0.0112, 0.0113, 0.0110]),
                ("B", tags_for("IG", "EU"), &[0.012, 0.0121, 0.0122, 0.0120]),
                ("C", tags_for("IG", "NA"), &[0.013, 0.0135, 0.0132, 0.0131]),
                ("D", tags_for("IG", "NA"), &[0.013, 0.0132, 0.0133, 0.0132]),
                ("E", tags_for("HY", "EU"), &[0.019, 0.0197, 0.0196, 0.0194]),
                ("F", tags_for("HY", "EU"), &[0.020, 0.0209, 0.0201, 0.0204]),
                ("G", tags_for("HY", "NA"), &[0.022, 0.0227, 0.0228, 0.0229]),
                ("H", tags_for("HY", "NA"), &[0.021, 0.0216, 0.0217, 0.0214]),
            ],
        )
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
    let repaired = CreditCalibrator::new(cfg.clone())
        .calibrate(make_inputs())
        .expect("repair within default cap succeeds");
    let diag = repaired
        .diagnostics
        .covariance
        .as_ref()
        .expect("cov diagnostics");
    assert_eq!(diag.strategy, "full_sample_repaired");
    assert_eq!(diag.observation_count, 3);
    assert_eq!(repaired.config.covariance.factor_ids().len(), 7);
    repaired.validate().unwrap();
    assert_eq!(
        diag.max_repair_distance,
        Some(cfg.correlation_repair.max_distance)
    );
    if diag.repair_applied {
        let actual_dist = diag.repair_distance.expect("repair_distance recorded");
        assert!(actual_dist > 0.0 && actual_dist <= cfg.correlation_repair.max_distance);
    }

    // Invalid correlation_repair bounds must fail config validation.
    let bad_cap_cfg = CreditCalibrationConfig {
        correlation_repair: CorrelationRepairConfig {
            max_distance: -0.01,
            ..cfg.correlation_repair
        },
        ..cfg
    };
    assert!(
        CreditCalibrator::new(bad_cap_cfg)
            .calibrate(make_inputs())
            .is_err()
    );

    // Wire round-trip preserves Ridge/LedoitWolf forecast and rejects tampered correlation,
    // tampered vol_state.factors, or out-of-range repair_distance.
    let ridge_model = CreditCalibrator::new(CreditCalibrationConfig {
        covariance_strategy: CovarianceStrategy::Ridge { alpha: 0.5 },
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![1, 1],
        },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating, HierarchyDimension::Region],
        )
    })
    .calibrate(fixture_panel())
    .expect("ridge succeeds");
    let json = ridge_model.to_json().unwrap();
    let restored = CreditFactorModel::from_json(&json).unwrap();
    let forecast_orig = FactorCovarianceForecast::new(&ridge_model)
        .covariance_at(0.5)
        .unwrap();
    let forecast_rest = FactorCovarianceForecast::new(&restored)
        .covariance_at(0.5)
        .unwrap();
    assert_eq!(forecast_orig, forecast_rest);

    let mut tampered = restored.clone();
    tampered.static_correlation =
        FactorCorrelationMatrix::identity(tampered.static_correlation.factor_ids.clone()).unwrap();
    assert!(tampered.to_json().is_err());
    let tampered_json = serde_json::to_string(&*tampered).unwrap();
    assert!(
        CreditFactorModel::from_json(&tampered_json).is_err(),
        "restoring mismatched static_correlation must fail validation"
    );

    let mut tampered_vol = restored.clone();
    if let Some(VolModel::Sample { variance }) = tampered_vol.vol_state.factors.values_mut().next()
    {
        *variance += 10.0;
    }
    assert!(tampered_vol.to_json().is_err());
    let tampered_vol_json = serde_json::to_string(&*tampered_vol).unwrap();
    assert!(
        CreditFactorModel::from_json(&tampered_vol_json).is_err(),
        "restoring mismatched vol_state.factors must fail validation"
    );

    let mut tampered_repair = restored;
    if let Some(cov_diag) = tampered_repair.diagnostics.covariance.as_mut() {
        cov_diag.repair_applied = true;
        cov_diag.repair_distance = Some(0.5);
        cov_diag.max_repair_distance = Some(0.25);
    }
    assert!(tampered_repair.to_json().is_err());
    let tampered_repair_json = serde_json::to_string(&*tampered_repair).unwrap();
    assert!(
        CreditFactorModel::from_json(&tampered_repair_json).is_err(),
        "restoring repair_distance exceeding max_repair_distance must fail validation"
    );
}

#[test]
fn adjacent_decimal_levels_round_to_bp_before_differencing() {
    use finstack_quant_factor::FactorId;

    // The next binary64 numbers above .01 and .02 round to the next
    // binary64 numbers above 100 and 200 bp after conversion. Their bp
    // spacings are 2^-46 and 2^-45, respectively. The IG component leaves
    // one 2^-46 move after the generic peel.
    let inputs = panel(
        &[0.01, 0.010000000000000002, 0.01],
        &[
            (
                "A",
                tags_for("IG", "EU"),
                &[0.02, 0.020000000000000004, 0.02],
            ),
            (
                "B",
                tags_for("IG", "NA"),
                &[0.02, 0.020000000000000004, 0.02],
            ),
        ],
    );
    let cfg = CreditCalibrationConfig {
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![2] },
        ..config_with(
            IssuerBetaPolicy::GloballyOff,
            vec![HierarchyDimension::Rating],
        )
    };
    let model = CreditCalibrator::new(cfg).calibrate(inputs).unwrap();
    let history = model.factor_histories.as_ref().unwrap();
    for id in ["credit::generic", "credit::level0::Rating::IG"] {
        assert_eq!(
            history.values[&FactorId::new(id)],
            [1.4210854715202004e-14, -1.4210854715202004e-14]
        );
    }
}

#[test]
fn dts_uses_separate_move_level_anchor_and_snapshot_weights() {
    use finstack_quant_factor::FactorId;
    use finstack_quant_factor::credit::decomposition::decompose_levels;
    let mut inputs = panel(
        &[0.002, 0.002, 0.002],
        &[
            ("A", tags_for("IG", "EU"), &[0.01, 0.02, 0.02]),
            ("B", tags_for("IG", "NA"), &[0.03, 0.03, 0.01]),
        ],
    );
    inputs.spread_durations = BTreeMap::from([(IssuerId::new("A"), 1.), (IssuerId::new("B"), 1.)]);
    let other_quotes = BTreeMap::from([(IssuerId::new("A"), 0.01), (IssuerId::new("B"), 0.01)]);
    // Hand-calculated from 100/300, 200/300, 200/100 bp levels.
    // Changes use prior weights and levels their own weights after
    // a 20 bp generic peel. FACTOR-011 fixes the anchor at the last
    // observation, giving (200×180 + 100×80) / 300 = 440/3 bp.
    // The same 1e-12 bp tolerance as for peeled levels covers binary64
    // rounding of this non-terminating quotient.
    for (space, expected) in [
        (PanelSpace::Returns, &[25., -120.][..]),
        (PanelSpace::Levels, &[230., 240., 146.66666666666666][..]),
    ] {
        let cfg = CreditCalibrationConfig {
            min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![2] },
            bucket_weighting: BucketWeighting::Dts,
            use_returns_or_levels: space,
            ..config_with(
                IssuerBetaPolicy::GloballyOff,
                vec![HierarchyDimension::Rating],
            )
        };
        let calibrator = CreditCalibrator::new(cfg);
        let mut mismatched = inputs.clone();
        mismatched.as_of_spreads = other_quotes.clone();
        let err = calibrator.calibrate(mismatched).unwrap_err();
        assert!(err.to_string().contains("final panel observation"), "{err}");
        let model = calibrator.calibrate(inputs.clone()).unwrap();
        let history = model.factor_histories.as_ref().unwrap();
        let series = &history.values[&FactorId::new("credit::level0::Rating::IG")];
        assert_eq!(series.len(), expected.len());
        for (v, target) in series.iter().zip(expected) {
            assert!((v - target).abs() < 1e-12);
        }
        assert!((model.anchor_state.by_level[0].values["IG"] - 146.66666666666666).abs() < 1e-12);
        // A separate 100/100 bp snapshot has the original exact 80 bp level.
        let other = decompose_levels(&model, &other_quotes, 0.002, model.as_of, None).unwrap();
        assert_eq!(other.by_level[0].values["IG"], 80.);
        // The new 200/400 bp quotes give 940/3 bp after the generic peel.
        let current = BTreeMap::from([(IssuerId::new("A"), 0.02), (IssuerId::new("B"), 0.04)]);
        let snapshot = decompose_levels(&model, &current, 0.002, model.as_of, None).unwrap();
        assert!((snapshot.by_level[0].values["IG"] - 313.3333333333333).abs() < 1e-12);
    }
}

#[test]
fn invalid_credit_observations_report_generic_then_first_issuer_in_date_order() {
    let mut inputs = panel(
        &[0.01, 0.02, 0.01],
        &[
            ("A", tags_for("IG", "EU"), &[0.02, 0.03, 0.04]),
            ("B", tags_for("IG", "NA"), &[0.05, 0.07, 0.06]),
        ],
    );
    inputs.history_panel.spreads.insert(
        IssuerId::new("B"),
        vec![Some(f64::INFINITY), Some(0.07), Some(0.06)],
    );
    inputs
        .history_panel
        .spreads
        .insert(IssuerId::new("A"), vec![Some(0.02), Some(2.0), None]);
    let calibrator = CreditCalibrator::new(config_with(IssuerBetaPolicy::GloballyOff, vec![]));
    let mut invalid_generic = inputs.clone();
    invalid_generic.generic_factor.values[2] = f64::NAN;
    let error = calibrator.calibrate(invalid_generic).unwrap_err();
    assert!(
        matches!(error, finstack_quant_core::Error::Validation(ref message)
        if message.contains("generic_factor.values[2]"))
    );
    let error = calibrator.calibrate(inputs).unwrap_err();
    assert!(
        matches!(error, finstack_quant_core::Error::Validation(ref message)
        if message.contains("issuer \"A\" at index 1"))
    );
}

#[test]
fn daily_calendar_requires_every_session_and_one_common_cut() {
    // Federal Reserve release calendar, https://www.federalreserve.gov/newsevents/2024-july.htm
    // USNY is closed on Thursday 4 July 2024. Friday 5 July is a trading
    // day and Monday 8 July follows it. The two moves +1, -1 bp have
    // sample variance 2 bp², or 504 bp² annually. Tolerance covers
    // decimal-to-bp conversion and binary64 sample variance arithmetic.
    let mut inputs = panel(
        &[0.0100, 0.0101, 0.0100],
        &[("A", tags_for("IG", "EU"), &[0.0100, 0.0101, 0.0100])],
    );
    inputs.history_panel.dates = vec![
        d(2024, Month::July, 3),
        d(2024, Month::July, 5),
        d(2024, Month::July, 8),
    ];
    inputs.as_of = d(2024, Month::July, 8);
    let cfg = CreditCalibrationConfig {
        daily_calendar: Some("usny".into()),
        panel_frequency: PanelFrequency::Daily,
        ..config_with(IssuerBetaPolicy::GloballyOff, vec![])
    };
    let calibrator = CreditCalibrator::new(cfg.clone());
    let model = calibrator.calibrate(inputs.clone()).unwrap();
    assert!((model.config.covariance.as_slice()[0] - 504.).abs() < 1e-10);
    // Independent SHA-256 of the c2 domain prefix "finstack-canon/c2" plus
    // one NUL byte and the exact UTF-8 observation calendar below.
    // ["daily","usny","close",["2024-07-03","2024-07-05","2024-07-08"]]
    let finstack_quant_factor::credit::hierarchy::CreditModelSource::CalibratedV1 {
        calendar_id,
        ..
    } = &model.source
    else {
        panic!("calibrated source required")
    };
    assert_eq!(
        calendar_id,
        "sha256:cd8c5d4c673568b0f2c2b0e1dbe7f26f561fc9ea8241386f0f52883a497ceb7b"
    );

    for calendar in [
        None,
        Some("weekends_only".into()),
        Some("no-such-calendar".into()),
    ] {
        let bad = CreditCalibrationConfig {
            daily_calendar: calendar,
            ..cfg.clone()
        };
        assert!(
            CreditCalibrator::new(bad)
                .calibrate(inputs.clone())
                .is_err()
        );
    }
    let mut missing = inputs.clone();
    missing.history_panel.dates[0] = d(2024, Month::July, 2);
    let err = calibrator.calibrate(missing).unwrap_err();
    assert!(err.to_string().contains("Daily grid gap"), "{err}");
    let mut holiday = inputs.clone();
    holiday.history_panel.dates[1] = d(2024, Month::July, 4);
    let err = calibrator.calibrate(holiday).unwrap_err();
    assert!(err.to_string().contains("holiday"), "{err}");
    for (issuer, generic) in [("16:00 UTC", "17:00 UTC"), ("  ", "  ")] {
        let mut inconsistent = inputs.clone();
        inconsistent.history_panel.observation_cut = issuer.into();
        inconsistent.generic_factor.observation_cut = generic.into();
        let err = calibrator.calibrate(inconsistent).unwrap_err();
        assert!(err.to_string().contains("observation_cut"), "{err}");
    }
}

#[test]
fn daily_grid_accepts_a_documented_closure_longer_than_a_week() {
    // Shanghai Stock Exchange notice 47 (2023), §1(2), closes Feb 9–18.
    // https://www.sse.com.cn/disclosure/announcement/general/c/c_20231226_5733939.shtml
    // Feb 8 and 19 are adjacent sessions despite being eleven days apart.
    let mut inputs = panel(
        &[0.0100, 0.0101, 0.0100],
        &[("A", tags_for("IG", "APAC"), &[0.0100, 0.0101, 0.0100])],
    );
    inputs.history_panel.dates = vec![
        d(2024, Month::February, 8),
        d(2024, Month::February, 19),
        d(2024, Month::February, 20),
    ];
    inputs.as_of = d(2024, Month::February, 20);
    let model = CreditCalibrator::new(CreditCalibrationConfig {
        daily_calendar: Some("sse".into()),
        panel_frequency: PanelFrequency::Daily,
        ..config_with(IssuerBetaPolicy::GloballyOff, vec![])
    })
    .calibrate(inputs)
    .unwrap();
    // Same +1 and −1 bp changes, variance and binary64 bound as the USNY case.
    assert!((model.config.covariance.as_slice()[0] - 504.).abs() < 1e-10);
}

#[test]
fn calibration_rejects_an_independent_anchor_even_one_decimal_ulp_away() {
    let mut inputs = panel(
        &[0.0100, 0.0101, 0.0100],
        &[("A", tags_for("IG", "EU"), &[0.0100, 0.0101, 0.0100])],
    );
    inputs
        .as_of_spreads
        .insert(IssuerId::new("A"), 0.010000000000000002);
    let err = CreditCalibrator::new(config_with(IssuerBetaPolicy::GloballyOff, vec![]))
        .calibrate(inputs)
        .unwrap_err();
    assert!(err.to_string().contains("final panel observation"), "{err}");
}

#[test]
fn issuer_beta_override_requires_an_observed_issuer_even_if_a_tag_exists() {
    let mut inputs = fixture_panel();
    let typo = IssuerId::new("ISSEUR-A");
    inputs
        .issuer_tags
        .tags
        .insert(typo.clone(), tags_for("IG", "EU"));
    let cfg = config_with(
        IssuerBetaPolicy::Dynamic {
            min_history: 24,
            overrides: BTreeMap::from([(typo, IssuerBetaOverride::ForceIssuerBeta)]),
        },
        vec![],
    );
    let err = CreditCalibrator::new(cfg).calibrate(inputs).unwrap_err();
    assert!(
        err.to_string()
            .contains("beta override for issuer ISSEUR-A"),
        "{err}"
    );
}

#[test]
fn thresholds_are_exact_per_level_and_only_the_admitted_universe_counts() {
    let mut inputs = fixture_panel();
    inputs
        .issuer_tags
        .tags
        .insert(IssuerId::new("EXTRA"), tags_for("IG", "EU"));
    let mut cfg = config_with(
        IssuerBetaPolicy::GloballyOff,
        vec![HierarchyDimension::Rating],
    );
    for thresholds in [vec![], vec![0], vec![4, 4]] {
        cfg.min_bucket_size_per_level.per_level = thresholds;
        let err = CreditCalibrator::new(cfg.clone())
            .calibrate(inputs.clone())
            .unwrap_err();
        assert!(err.to_string().contains("threshold"), "{err}");
    }
    // Each rating has four eligible BucketOnly names. The fifth IG tag
    // outside the history universe cannot prevent the 4-to-5 discontinuity.
    cfg.min_bucket_size_per_level.per_level = vec![4];
    let active = CreditCalibrator::new(cfg.clone())
        .calibrate(inputs.clone())
        .unwrap();
    assert!(active.diagnostics.fold_ups.is_empty());
    assert_eq!(active.diagnostics.bucket_sizes_per_level[0]["IG"], 4);
    assert_eq!(active.config.factors.len(), 3);
    cfg.min_bucket_size_per_level.per_level = vec![5];
    let folded = CreditCalibrator::new(cfg).calibrate(inputs).unwrap();
    assert_eq!(folded.config.factors.len(), 1);
    assert_eq!(folded.diagnostics.fold_ups.len(), 8);
    for fold in &folded.diagnostics.fold_ups {
        assert_eq!(fold.member_count, 4);
        assert_eq!(fold.threshold, 5);
    }
}

#[test]
fn month_grid_preserves_origin_across_short_months() {
    // January 30 is not month end. A leap-day adjustment must not make
    // March 31 the next observation. A November 30 quarter-end origin, in
    // contrast, carries month end through February to May 31.
    for (frequency, dates, invalid_end, expected) in [
        (
            PanelFrequency::Monthly,
            [
                d(2024, Month::January, 30),
                d(2024, Month::February, 29),
                d(2024, Month::March, 30),
            ],
            d(2024, Month::March, 31),
            24.,
        ),
        (
            PanelFrequency::Quarterly,
            [
                d(2023, Month::November, 30),
                d(2024, Month::February, 29),
                d(2024, Month::May, 31),
            ],
            d(2024, Month::May, 30),
            8.,
        ),
    ] {
        let mut inputs = panel(
            &[0.0100, 0.0101, 0.0100],
            &[("A", tags_for("IG", "EU"), &[0.0100, 0.0101, 0.0100])],
        );
        inputs.history_panel.dates = dates.to_vec();
        inputs.as_of = dates[2];
        let calibrator = CreditCalibrator::new(CreditCalibrationConfig {
            panel_frequency: frequency,
            ..config_with(IssuerBetaPolicy::GloballyOff, vec![])
        });
        // Sample variance of +1,-1 bp is 2 bp². The 1e-10 bp² bound
        // covers binary64 decimal conversion and variance annualization.
        let model = calibrator.calibrate(inputs.clone()).unwrap();
        assert!((model.config.covariance.as_slice()[0] - expected).abs() < 1e-10);
        inputs.history_panel.dates[2] = invalid_end;
        inputs.as_of = invalid_end;
        let err = calibrator.calibrate(inputs).unwrap_err();
        assert!(err.to_string().contains("regular"), "{err}");
    }
}
