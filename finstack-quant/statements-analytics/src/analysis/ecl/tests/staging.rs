use super::*;
use crate::analysis::ecl::types::QualitativeFlags;

fn make_pd_curve() -> Curves {
    // A simple BBB curve: cumulative PD increases over time
    curves([(
        "BBB",
        vec![(0.0, 0.0), (1.0, 0.02), (5.0, 0.10), (10.0, 0.20)],
    )])
}

fn make_multi_rating_curves() -> Curves {
    curves([
        (
            "A",
            vec![(0.0, 0.0), (1.0, 0.005), (5.0, 0.03), (10.0, 0.06)],
        ),
        (
            "BBB",
            vec![(0.0, 0.0), (1.0, 0.02), (5.0, 0.10), (10.0, 0.20)],
        ),
        (
            "BB",
            vec![(0.0, 0.0), (1.0, 0.05), (5.0, 0.20), (10.0, 0.40)],
        ),
        (
            "B",
            vec![(0.0, 0.0), (1.0, 0.08), (5.0, 0.30), (10.0, 0.55)],
        ),
    ])
}

fn base_exposure() -> Exposure {
    Exposure {
        id: "EXP-001".to_string(),
        segments: vec!["corporate".to_string()],
        ead: 1_000_000.0,
        eir: 0.05,
        remaining_maturity_years: 5.0,
        lgd: 0.45,
        days_past_due: 0,
        current_rating: Some("BBB".to_string()),
        origination_rating: Some("BBB".to_string()),
        qualitative_flags: QualitativeFlags::default(),
        consecutive_performing_periods: 0,
        previous_stage: None,
        ead_schedule: None,
        undrawn: 0.0,
        ccf: 0.75,
    }
}

/// Config that disables PD-delta triggers so only the rating-downgrade
/// trigger can fire.
fn downgrade_only_config(notches: u32) -> StagingConfig {
    StagingConfig {
        pd_delta_absolute: 10.0,       // unreachable (cum PDs are <= 1)
        pd_delta_relative: Some(1e12), // unreachable
        rating_downgrade_notches: notches,
        ..StagingConfig::default()
    }
}

#[test]
fn rating_downgrade_at_threshold_triggers_stage2() {
    // Standard 10-state scale: A (index 2) -> B (index 5) = 3 notches.
    // Threshold 3 -> trigger fires -> Stage 2.
    let mut exposure = base_exposure();
    exposure.origination_rating = Some("A".to_string());
    exposure.current_rating = Some("B".to_string());

    let result = classify_from_curves(
        &exposure,
        &make_multi_rating_curves(),
        &make_multi_rating_curves(),
        0.0,
        &downgrade_only_config(3),
    )
    .unwrap();

    assert_eq!(result.stage, Stage::Stage2);
    assert!(result.triggers.iter().any(|t| matches!(
        t,
        StagingTrigger::RatingDowngrade {
            notches: 3,
            threshold: 3
        }
    )));
}

#[test]
fn rating_downgrade_below_threshold_does_not_trigger() {
    // BBB (3) -> B (5) = 2 notches < 3 -> no trigger -> Stage 1.
    let mut exposure = base_exposure();
    exposure.origination_rating = Some("BBB".to_string());
    exposure.current_rating = Some("B".to_string());

    let result = classify_from_curves(
        &exposure,
        &make_multi_rating_curves(),
        &make_multi_rating_curves(),
        0.0,
        &downgrade_only_config(3),
    )
    .unwrap();
    assert_eq!(result.stage, Stage::Stage1);

    // Upgrades never trigger.
    let mut upgraded = base_exposure();
    upgraded.origination_rating = Some("BB".to_string());
    upgraded.current_rating = Some("A".to_string());
    let result = classify_from_curves(
        &upgraded,
        &make_multi_rating_curves(),
        &make_multi_rating_curves(),
        0.0,
        &downgrade_only_config(1),
    )
    .unwrap();
    assert_eq!(result.stage, Stage::Stage1);
}

#[test]
fn rating_downgrade_custom_scale() {
    // Custom internal scale, 2-notch threshold: Strong (0) -> Weak (2) = 2.
    let mut config = downgrade_only_config(2);
    config.rating_scale_labels = Some(vec![
        "Strong".to_string(),
        "Medium".to_string(),
        "Weak".to_string(),
    ]);

    let mut exposure = base_exposure();
    exposure.origination_rating = Some("Strong".to_string());
    exposure.current_rating = Some("Weak".to_string());

    // PD-delta comparison needs curves for the custom labels: reuse the "A"
    // and "BB" knots under the custom names.
    let pd = curves([
        ("Strong", vec![(0.0, 0.0), (1.0, 0.005), (10.0, 0.06)]),
        ("Weak", vec![(0.0, 0.0), (1.0, 0.05), (10.0, 0.40)]),
    ]);
    let result = classify_from_curves(&exposure, &pd, &pd, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage2);
    assert!(result.triggers.iter().any(|t| matches!(
        t,
        StagingTrigger::RatingDowngrade {
            notches: 2,
            threshold: 2
        }
    )));
}

#[test]
fn rating_downgrade_skips_unknown_labels_and_zero_threshold() {
    // Notched label "BBB+" is not on the default 10-state scale: no trigger,
    // no error (preserves pre-change behavior for unmatched labels).
    let mut exposure = base_exposure();
    exposure.origination_rating = Some("BBB".to_string());
    exposure.current_rating = Some("BBB".to_string());
    let pd = make_multi_rating_curves();
    let mut config = downgrade_only_config(0); // threshold 0 must never fire
    let result = classify_from_curves(&exposure, &pd, &pd, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage1);

    config = downgrade_only_config(3);
    config.rating_scale_labels = Some(vec!["AAA".to_string(), "D".to_string()]);
    // Ratings absent from the configured scale: skipped.
    let result = classify_from_curves(&exposure, &pd, &pd, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage1);
}

#[test]
fn staging_trigger_display_is_the_stable_reason_contract() {
    // The exact strings are consumed by host bindings (Python
    // `classify_stage` trigger reasons); a change here is a wire break.
    let cases: Vec<(StagingTrigger, &str)> = vec![
        (
            StagingTrigger::DpdStage3 {
                dpd: 90,
                threshold: 90,
            },
            "dpd_stage3 (dpd=90 >= 90)",
        ),
        (
            StagingTrigger::DpdStage2 {
                dpd: 30,
                threshold: 30,
            },
            "dpd_stage2 (dpd=30 >= 30)",
        ),
        (
            StagingTrigger::PdDeltaAbsolute {
                delta: 0.0123456,
                threshold: 0.01,
            },
            "pd_delta_absolute (delta=0.0123 > 0.0100)",
        ),
        (
            StagingTrigger::PdDeltaRelative {
                ratio: 2.345,
                threshold: 2.0,
            },
            "pd_delta_relative (ratio=2.35x > 2.00x)",
        ),
        (
            StagingTrigger::RatingDowngrade {
                notches: 3,
                threshold: 3,
            },
            "rating_downgrade (3 >= 3 notches)",
        ),
        (
            StagingTrigger::Qualitative {
                flag: "watchlist".to_string(),
            },
            "qualitative:watchlist",
        ),
        (
            StagingTrigger::Stage3Qualitative {
                flag: "bankruptcy".to_string(),
            },
            "stage3_qualitative:bankruptcy",
        ),
        (StagingTrigger::NoTrigger, "no_trigger"),
    ];
    for (trigger, expected) in cases {
        assert_eq!(trigger.to_string(), expected);
    }
}

#[test]
fn staging_config_serde_is_additive() {
    // Pre-change StagingConfig JSON (no rating_scale_labels) must still parse
    // under deny_unknown_fields.
    let json = r#"{
        "pd_delta_absolute": 0.01, "pd_delta_relative": 2.0,
        "rating_downgrade_notches": 3, "dpd_stage2_threshold": 30,
        "dpd_stage3_threshold": 90, "qualitative_triggers_enabled": true,
        "stage3_qualitative_triggers_enabled": true,
        "cure_periods_stage2_to_1": 3, "cure_periods_stage3_to_2": 12
    }"#;
    let parsed: StagingConfig = serde_json::from_str(json).unwrap();
    assert!(parsed.rating_scale_labels.is_none());
}

#[test]
fn test_stage1_default() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let exposure = base_exposure();

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage1);
    assert!(!result.cured);
}

#[test]
fn test_stage3_dpd_backstop() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.days_past_due = 90;

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage3);
    assert!(matches!(
        result.triggers[0],
        StagingTrigger::DpdStage3 {
            dpd: 90,
            threshold: 90
        }
    ));
}

#[test]
fn test_stage2_dpd_backstop() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.days_past_due = 30;

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage2);
    assert!(result.triggers.iter().any(|t| matches!(
        t,
        StagingTrigger::DpdStage2 {
            dpd: 30,
            threshold: 30
        }
    )));
}

#[test]
fn test_stage2_pd_delta() {
    let curves = make_multi_rating_curves();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    // Origination was A, now BBB -> PD increased significantly
    exposure.origination_rating = Some("A".to_string());
    exposure.current_rating = Some("BB".to_string());

    let result = classify_from_curves(&exposure, &curves, &curves, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage2);
    assert!(
        result
            .triggers
            .iter()
            .any(|t| matches!(t, StagingTrigger::PdDeltaAbsolute { .. }))
    );
}

#[test]
fn test_stage2_qualitative_watchlist() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.qualitative_flags.watchlist = true;

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage2);
    assert!(
        result
            .triggers
            .iter()
            .any(|t| matches!(t, StagingTrigger::Qualitative { .. }))
    );
}

#[test]
fn test_stage2_qualitative_disabled() {
    let curve = make_pd_curve();
    let config = StagingConfig {
        qualitative_triggers_enabled: false,
        ..Default::default()
    };
    let mut exposure = base_exposure();
    exposure.qualitative_flags.watchlist = true;

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    // With qualitative triggers disabled, watchlist alone doesn't trigger Stage 2
    assert_eq!(result.stage, Stage::Stage1);
}

#[test]
fn test_curing_stage2_to_stage1() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.previous_stage = Some(Stage::Stage2);
    exposure.consecutive_performing_periods = 3;

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage1);
    assert!(result.cured);
}

#[test]
fn test_curing_stage2_insufficient_periods() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.previous_stage = Some(Stage::Stage2);
    exposure.consecutive_performing_periods = 2; // Need 3

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage2);
    assert!(!result.cured);
}

#[test]
fn test_curing_stage3_to_stage2() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.previous_stage = Some(Stage::Stage3);
    // Default cure_periods_stage3_to_2 is 12 (EBA GL) and
    // cure_periods_stage2_to_1 is 3, so 12 performing periods is
    // enough for Stage 3 → Stage 2 but not yet Stage 2 → Stage 1.
    exposure.consecutive_performing_periods = 12;

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage2);
    assert!(result.cured);
}

#[test]
fn test_curing_stage3_to_stage1() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.previous_stage = Some(Stage::Stage3);
    // 12 + 3 = fully cured from Stage 3 all the way to Stage 1.
    exposure.consecutive_performing_periods = 15;

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage1);
    assert!(result.cured);
}

/// Regression: if the exposure was Stage 3 last period and today
/// shows Stage 2 triggers (e.g. watchlist, PD delta) but has NOT
/// accumulated enough performing periods to clear the cure
/// probation, the classification must stay Stage 3. Previously the
/// code short-circuited to Stage 2 on any trigger hit, bypassing
/// probation. IFRS 9 B5.5.26 / EBA GL on default do not permit
/// this.
#[test]
fn test_stage3_probation_blocks_downgrade_to_stage2_via_triggers() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.previous_stage = Some(Stage::Stage3);
    exposure.consecutive_performing_periods = 3; // < 12 = cure_periods_stage3_to_2
    exposure.qualitative_flags.watchlist = true; // fires a Stage-2 trigger

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(
        result.stage,
        Stage::Stage3,
        "Stage 3 probation must override Stage 2 triggers"
    );
    assert!(!result.cured);
}

/// Sibling test: once probation *is* complete, Stage 2 triggers
/// correctly move the exposure to Stage 2.
#[test]
fn test_stage3_probation_complete_allows_stage2_via_triggers() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.previous_stage = Some(Stage::Stage3);
    exposure.consecutive_performing_periods = 12; // == cure_periods_stage3_to_2
    exposure.qualitative_flags.watchlist = true;

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage2);
}

/// Objective evidence of default (IFRS 9 B5.5.37) triggers Stage 3
/// independently of DPD.
#[test]
fn test_stage3_bankruptcy_flag() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.qualitative_flags.bankruptcy = true;

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage3);
    assert!(
        result
            .triggers
            .iter()
            .any(|t| matches!(t, StagingTrigger::Stage3Qualitative { .. }))
    );
}

/// Distressed modification is Stage 3 evidence. Plain forbearance
/// (no NPV loss) remains a Stage 2 SICR trigger.
#[test]
fn test_distressed_modification_stage3_vs_forbearance_stage2() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();

    let mut exposure_distressed = base_exposure();
    exposure_distressed
        .qualitative_flags
        .distressed_modification = true;
    let r = classify_from_curves(&exposure_distressed, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(r.stage, Stage::Stage3);

    let mut exposure_forbearance = base_exposure();
    exposure_forbearance.qualitative_flags.forbearance = true;
    let r = classify_from_curves(&exposure_forbearance, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(r.stage, Stage::Stage2);
}

/// Operator can disable Stage 3 qualitative triggers when an
/// upstream engine already maps default evidence into DPD.
#[test]
fn test_stage3_qualitative_can_be_disabled() {
    let curve = make_pd_curve();
    let config = StagingConfig {
        stage3_qualitative_triggers_enabled: false,
        ..StagingConfig::default()
    };
    let mut exposure = base_exposure();
    exposure.qualitative_flags.bankruptcy = true;

    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    // Without DPD and with Stage-3 qualitatives disabled, the
    // obligor falls back through the Stage-2 waterfall. Bankruptcy
    // is not one of the SICR flags, so we end up at Stage 1.
    assert_eq!(result.stage, Stage::Stage1);
}

#[test]
fn supplied_ratings_missing_from_snapshot_are_errors() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.origination_rating = Some("A".to_string());
    assert!(classify_from_curves(&exposure, &curve, &curve, 0.0, &config).is_err());
    exposure.origination_rating = Some("BBB".to_string());
    exposure.current_rating = Some("A".to_string());
    assert!(classify_from_curves(&exposure, &curve, &curve, 0.0, &config).is_err());
}

#[test]
fn absent_exposure_rating_explicitly_uses_non_pd_triggers() {
    let curve = make_pd_curve();
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.origination_rating = None;
    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage1);
    exposure.days_past_due = 30;
    let result = classify_from_curves(&exposure, &curve, &curve, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage2);
}

#[test]
fn staging_rejects_invalid_age_or_no_origination_survival() {
    let curve = make_pd_curve();
    let exposure = base_exposure();
    let config = StagingConfig::default();
    for age in [-0.1, f64::NAN, f64::INFINITY] {
        assert!(classify_from_curves(&exposure, &curve, &curve, age, &config).is_err());
    }
    let exhausted = curves([("BBB", vec![(0.0, 0.0), (1.0, 1.0)])]);
    assert!(classify_from_curves(&exposure, &curve, &exhausted, 1.0, &config).is_err());
}

#[test]
fn staging_rejects_unrepresentable_relative_pd_ratio() {
    let exposure = base_exposure();
    let mut config = StagingConfig::default();
    assert!(classify_stage_with_pds(&exposure, &config, || Ok(Some((1e-320, 1.0)))).is_err());
    config.pd_delta_relative = None;
    let result = classify_stage_with_pds(&exposure, &config, || Ok(Some((1e-320, 1.0)))).unwrap();
    assert_eq!(result.stage, Stage::Stage2);
    assert!(serde_json::to_string(&result).is_ok());
}

#[test]
fn zero_origination_pd_requires_a_defined_or_disabled_relative_test() {
    let exposure = base_exposure();
    let mut config = StagingConfig::default();
    // The 0.1 pp absolute increase is below the default absolute trigger.
    assert!(classify_stage_with_pds(&exposure, &config, || Ok(Some((0.0, 0.001)))).is_err());
    let unchanged = classify_stage_with_pds(&exposure, &config, || Ok(Some((0.0, 0.0)))).unwrap();
    assert_eq!(unchanged.stage, Stage::Stage1);
    assert!(
        unchanged
            .triggers
            .iter()
            .all(|trigger| !matches!(trigger, StagingTrigger::PdDeltaRelative { .. }))
    );
    config.pd_delta_relative = None;
    let absolute_only =
        classify_stage_with_pds(&exposure, &config, || Ok(Some((0.0, 0.001)))).unwrap();
    assert_eq!(absolute_only.stage, Stage::Stage1);
}

#[test]
fn disabled_relative_threshold_round_trips_and_infinite_threshold_fails() {
    let config = StagingConfig {
        pd_delta_relative: None,
        ..StagingConfig::default()
    };
    let json = serde_json::to_string(&config).unwrap();
    let restored: StagingConfig = serde_json::from_str(&json).unwrap();
    assert!(restored.pd_delta_relative.is_none());
    let invalid = StagingConfig {
        pd_delta_relative: Some(f64::INFINITY),
        ..StagingConfig::default()
    };
    assert!(classify_stage_with_pds(&base_exposure(), &invalid, || Ok(None)).is_err());
}

#[test]
fn rating_pd_map_fires_pd_delta_across_ratings() {
    let map = curves([
        (
            "A",
            vec![(0.0, 0.0), (1.0, 0.005), (5.0, 0.03), (10.0, 0.06)],
        ),
        (
            "BB",
            vec![(0.0, 0.0), (1.0, 0.05), (5.0, 0.20), (10.0, 0.40)],
        ),
    ]);
    let config = StagingConfig::default();
    let mut exposure = base_exposure();
    exposure.origination_rating = Some("A".to_string());
    exposure.current_rating = Some("BB".to_string());

    let result = classify_from_curves(&exposure, &map, &map, 0.0, &config).unwrap();
    assert_eq!(result.stage, Stage::Stage2);
    assert!(
        result
            .triggers
            .iter()
            .any(|t| matches!(t, StagingTrigger::PdDeltaAbsolute { .. }))
    );
}
