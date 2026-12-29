use super::*;
use crate::analysis::ecl::staging::StageResult;
use crate::analysis::ecl::types::{QualitativeFlags, RawPdCurve};

/// Probability-weighted ECL with every scenario's PD source present.
fn compute_ecl_weighted_from_curves(
    exposure: &Exposure,
    stage: Stage,
    pd_sources: &[(&MacroScenario, &PdTermStructure)],
    config: &EclConfig,
) -> Result<WeightedEclResult> {
    let available = pd_sources
        .iter()
        .map(|&(scenario, source)| (scenario, Some(source)))
        .collect::<Vec<_>>();
    measure_weighted(exposure, stage, &available, config)
}

struct Staged {
    stage_result: StageResult,
    ecl_result: WeightedEclResult,
}

fn stage_and_measure(
    exposure: &Exposure,
    current: &PdTermStructure,
    current_pd: f64,
    origination_pd: f64,
) -> Staged {
    let config = EclConfig::default();
    let scenario = MacroScenario {
        id: "base".into(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: None,
    };
    let stage_result = crate::analysis::classify_stage(
        exposure,
        current_pd,
        origination_pd,
        &crate::analysis::StagingConfig::default(),
    )
    .unwrap();
    let pd_sources = vec![(&scenario, current)];
    let ecl_result =
        compute_ecl_weighted_from_curves(exposure, stage_result.stage, &pd_sources, &config)
            .unwrap();
    Staged {
        stage_result,
        ecl_result,
    }
}

fn make_exposure() -> Exposure {
    Exposure {
        id: "EXP-001".to_string(),
        currency: finstack_quant_core::currency::Currency::USD,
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
        ccf: Some(0.75),
    }
}

fn make_pd_curve() -> PdTermStructure {
    PdTermStructure::Curve(
        RawPdCurve::new(
            "BBB",
            vec![(0.0, 0.0), (1.0, 0.02), (2.0, 0.04), (5.0, 0.10)],
        )
        .expect("valid BBB PD curve"),
    )
}

#[test]
fn test_ecl_config_valid() {
    let config = EclConfig {
        bucket_width_years: 0.5,
        ..Default::default()
    };
    config.validate().unwrap();
    assert_eq!(config.bucket_width_years, 0.5);
}

#[test]
fn weighted_ecl_rejects_invalid_scenario_weights() {
    let scenario = MacroScenario {
        id: "base".into(),
        weight: finstack_quant_core::wire::DecimalWire("0.8".parse().unwrap()),
        lgd_override: None,
    };
    let curve = make_pd_curve();
    let result = compute_ecl_weighted_from_curves(
        &make_exposure(),
        Stage::Stage1,
        &[(&scenario, &curve)],
        &EclConfig::default(),
    );
    assert!(result.is_err());
}

#[test]
fn test_ecl_config_invalid_bucket_width() {
    let config = EclConfig {
        bucket_width_years: 0.0,
        ..Default::default()
    };
    assert!(config.validate().is_err());
}

#[test]
fn performing_grid_splits_at_known_knots_and_exact_maturity() {
    let mut exposure = make_exposure();
    exposure.remaining_maturity_years = 0.75;
    exposure.eir = 0.0;
    exposure.lgd = 0.5;
    exposure.ead_schedule = Some(vec![(0.0, 100.0), (0.4, 60.0), (0.75, 60.0)]);
    assert_eq!(exposure.current_rating.as_deref(), Some("BBB"));
    let curve = PdTermStructure::Curve(
        RawPdCurve::new("BBB", vec![(0.0, 0.0), (0.3, 0.03), (0.75, 0.06)]).unwrap(),
    );
    let config = EclConfig {
        bucket_width_years: 0.5,
        ..Default::default()
    };
    config.validate().unwrap();
    let result = compute_ecl_from_curve(&exposure, Stage::Stage1, &curve, &config).unwrap();
    let ends = result
        .buckets
        .iter()
        .map(|bucket| bucket.t_end)
        .collect::<Vec<_>>();
    assert_eq!(ends, [0.3, 0.4, 0.5, 0.75]);
    // Independent midpoint worksheet. Linear cumulative PD rises by 3%
    // over each leg, EAD drops by 100 per year to 60, and LGD is 50%.
    for (b, (start, ead, pd, loss)) in result.buckets.iter().zip([
        (0.0, 85.0, 0.03, 1.275),
        (0.3, 65.0, 0.006666666666666667, 0.21666666666666667),
        (0.4, 60.0, 0.006666666666666667, 0.2),
        (0.5, 60.0, 0.016666666666666666, 0.5),
    ]) {
        assert_eq!(b.t_start, start);
        assert!((b.ead - ead).abs() < 1e-12);
        assert!((b.marginal_pd - pd).abs() < 1e-15);
        assert!((b.ecl - loss).abs() < 1e-12);
    }
    assert!((result.ecl - 2.191666666666667).abs() < 1e-12);
    exposure.remaining_maturity_years = 0.0;
    let result = compute_ecl_from_curve(&exposure, Stage::Stage1, &curve, &config).unwrap();
    assert!(result.buckets.is_empty());
    assert_eq!(result.ecl, 0.0);
}

#[test]
fn test_ead_schedule_reduces_lifetime_ecl() {
    let curve = make_pd_curve();
    let config = EclConfig::default();

    let constant = make_exposure();
    let mut amortizing = make_exposure();
    // Level amortization from 1,000,000 down to 0 at maturity.
    amortizing.ead_schedule = Some(vec![(0.0, 1_000_000.0), (5.0, 0.0)]);

    let ecl_constant = compute_ecl_from_curve(&constant, Stage::Stage2, &curve, &config).unwrap();
    let ecl_amortizing =
        compute_ecl_from_curve(&amortizing, Stage::Stage2, &curve, &config).unwrap();

    // Independent quarterly worksheet: 0.5% default mass, 45% LGD and
    // 5% annual effective discount at each midpoint. Sub-cent rounding only.
    assert!((ecl_constant.ecl - 39931.25371445115).abs() < 1e-8);
    assert!((ecl_amortizing.ecl - 20774.56524579311).abs() < 1e-8);
    // First bucket midpoint EAD reflects the schedule.
    let first = &ecl_amortizing.buckets[0];
    assert_eq!((first.t_start, first.t_end), (0.0, 0.25));
    assert!((first.ead - 975000.0).abs() < 1e-6);
}

#[test]
fn test_invalid_ead_schedule_rejected() {
    let curve = make_pd_curve();
    let config = EclConfig::default();

    let mut exposure = make_exposure();
    exposure.ead_schedule = Some(vec![(1.0, 100.0), (1.0, 50.0)]);
    assert!(compute_ecl_from_curve(&exposure, Stage::Stage1, &curve, &config).is_err());

    exposure.ead_schedule = Some(vec![(0.0, -1.0)]);
    assert!(compute_ecl_from_curve(&exposure, Stage::Stage1, &curve, &config).is_err());
}

#[test]
fn lgd_type_downturn_without_adjuster_rejected() {
    let config = EclConfig {
        lgd_type: LgdType::Downturn,
        ..Default::default()
    };
    assert!(config.validate().is_err());
}

fn lgd_test_exposure() -> Exposure {
    // eir = 0 so DF = 1 and the bucket sum telescopes exactly to cumPD(1y).
    Exposure {
        ead: 100_000.0,
        eir: 0.0,
        remaining_maturity_years: 1.0,
        lgd: 0.45,
        ..make_exposure()
    }
}

fn one_year_2pct_curve() -> PdTermStructure {
    PdTermStructure::Curve(RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.02)]).unwrap())
}

#[test]
fn ttc_lgd_replaces_exposure_lgd() {
    // PIT: ECL = cumPD(1y) × LGD × EAD = 0.02 × 0.45 × 100,000 = 900.
    // TTC (ttc_lgd = 0.40): ECL = 0.02 × 0.40 × 100,000 = 800.
    let pit = EclConfig::default();
    let pit_ecl = compute_ecl_from_curve(
        &lgd_test_exposure(),
        Stage::Stage1,
        &one_year_2pct_curve(),
        &pit,
    )
    .unwrap()
    .ecl;
    assert!((pit_ecl - 900.0).abs() < 1e-9, "got {pit_ecl}");

    let ttc = EclConfig {
        lgd_type: LgdType::ThroughTheCycle,
        ttc_lgd: Some(0.40),
        ..Default::default()
    };
    ttc.validate().unwrap();
    let ttc_ecl = compute_ecl_from_curve(
        &lgd_test_exposure(),
        Stage::Stage1,
        &one_year_2pct_curve(),
        &ttc,
    )
    .unwrap()
    .ecl;
    assert!((ttc_ecl - 800.0).abs() < 1e-9, "got {ttc_ecl}");
}

#[test]
fn downturn_regulatory_floor_golden() {
    // base LGD 0.45, add_on 0.08, floor 0.25:
    //   LGD_eff = max(0.45 + 0.08, 0.25) = 0.53
    //   ECL = 0.02 × 0.53 × 100,000 = 1,060.
    let adjuster =
        finstack_quant_models::credit::lgd::DownturnLgd::regulatory_floor(0.08, 0.25).unwrap();
    let config = EclConfig {
        lgd_type: LgdType::Downturn,
        downturn_lgd: Some(adjuster),
        ..Default::default()
    };
    config.validate().unwrap();
    let ecl = compute_ecl_from_curve(
        &lgd_test_exposure(),
        Stage::Stage1,
        &one_year_2pct_curve(),
        &config,
    )
    .unwrap()
    .ecl;
    assert!((ecl - 1_060.0).abs() < 1e-9, "got {ecl}");
}

#[test]
fn downturn_stressed_golden() {
    // stressed(rho=0.15, sensitivity=0.4, q=0.999), base 0.45:
    //   Φ⁻¹(0.999) = 3.090232...
    //   add-on = 0.4 × √0.15 × 3.090232 × √(0.45 × 0.55)
    // Python statistics.NormalDist inverse quantile, rounded to binary64.
    let adjuster =
        finstack_quant_models::credit::lgd::DownturnLgd::stressed(0.15, 0.4, 0.999).unwrap();
    assert!((adjuster.adjust(0.45).unwrap() - 0.6881685161689817).abs() < 5e-13);

    let config = EclConfig {
        lgd_type: LgdType::Downturn,
        downturn_lgd: Some(adjuster),
        ..Default::default()
    };
    config.validate().unwrap();
    let ecl = compute_ecl_from_curve(
        &lgd_test_exposure(),
        Stage::Stage1,
        &one_year_2pct_curve(),
        &config,
    )
    .unwrap()
    .ecl;
    let expected = 1376.3370323379634;
    assert!((ecl - expected).abs() < 1e-9, "got {ecl}, want {expected}");
}

#[test]
fn downturn_stress_applies_on_top_of_scenario_lgd_override() {
    // Documented precedence (see LgdType::Downturn docs above): a
    // scenario `lgd_override` sets the *base* LGD, and the Downturn
    // stress is layered on top of that base -- not on top of the
    // exposure's own lgd (0.45, per lgd_test_exposure()).
    //
    // regulatory_floor(add_on=0.08, floor=0.10) with override base 0.30:
    //   LGD_eff = max(0.30 + 0.08, 0.10) = 0.38 (floor not binding)
    //   ECL = cumPD(1y) x LGD_eff x EAD = 0.02 x 0.38 x 100,000 = 760.0
    //
    // If the override were ignored and exposure.lgd (0.45) were used as
    // the base instead, LGD_eff would be max(0.45 + 0.08, 0.10) = 0.53
    // and ECL = 1,060 (see downturn_regulatory_floor_golden) -- a
    // different number, so this assertion also pins the precedence.
    let adjuster =
        finstack_quant_models::credit::lgd::DownturnLgd::regulatory_floor(0.08, 0.10).unwrap();
    let config = EclConfig {
        lgd_type: LgdType::Downturn,
        downturn_lgd: Some(adjuster),
        ..Default::default()
    };
    config.validate().unwrap();
    let scenario = MacroScenario {
        id: "base".to_string(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: Some(0.30),
    };
    let curve = one_year_2pct_curve();
    let pd_sources = vec![(&scenario, &curve)];
    let result =
        compute_ecl_weighted_from_curves(&lgd_test_exposure(), Stage::Stage1, &pd_sources, &config)
            .unwrap();
    assert!(
        (result.ecl.unwrap() - 760.0).abs() < 1e-9,
        "got {:?}",
        result.ecl
    );
}

#[test]
fn lgd_type_validation_matrix() {
    // TTC requires ttc_lgd.
    assert!(
        EclConfig {
            lgd_type: LgdType::ThroughTheCycle,
            ..Default::default()
        }
        .validate()
        .is_err()
    );
    // Downturn requires downturn_lgd.
    assert!(
        EclConfig {
            lgd_type: LgdType::Downturn,
            ..Default::default()
        }
        .validate()
        .is_err()
    );
    // ttc_lgd out of range.
    assert!(
        EclConfig {
            lgd_type: LgdType::ThroughTheCycle,
            ttc_lgd: Some(1.5),
            ..Default::default()
        }
        .validate()
        .is_err()
    );
    // Symmetric inert-config guard: PIT with a set-but-unused knob is rejected.
    assert!(
        EclConfig {
            ttc_lgd: Some(0.4),
            ..Default::default()
        }
        .validate()
        .is_err()
    );
    let adj =
        finstack_quant_models::credit::lgd::DownturnLgd::regulatory_floor(0.05, 0.25).unwrap();
    assert!(
        EclConfig {
            downturn_lgd: Some(adj),
            ..Default::default()
        }
        .validate()
        .is_err()
    );
}

#[test]
fn eclconfig_validate_rejects_bad_downturn_lgd_from_untrusted_json() {
    // `DownturnLgd` derives Deserialize, so it can be embedded in an
    // EclConfig JSON payload with parameters that bypass the
    // `stressed` constructor's checks entirely (e.g. a negative
    // asset_correlation). Deserialization itself must succeed -- the
    // guard is EclConfig::validate, which now delegates to
    // DownturnLgd::validate.
    //
    // Start from a config that serializes/deserializes cleanly (so this
    // test doesn't hand-roll every nested field of StagingConfig), then
    // swap in a malformed `downturn_lgd` payload before re-parsing.
    let base = EclConfig {
        lgd_type: LgdType::Downturn,
        downturn_lgd: Some(
            finstack_quant_models::credit::lgd::DownturnLgd::regulatory_floor(0.08, 0.25).unwrap(),
        ),
        ..Default::default()
    };
    base.validate().unwrap();
    let mut json = serde_json::to_value(&base).expect("serialize");
    json["downturn_lgd"] = serde_json::json!({
        "method": {
            "stressed_approximation": {
                "asset_correlation": -0.5,
                "lgd_sensitivity": 0.4,
                "stress_quantile": 0.999
            }
        }
    });
    let parsed: EclConfig =
        serde_json::from_value(json).expect("malformed downturn_lgd parameters still deserialize");
    let err = parsed
        .validate()
        .expect_err("negative asset_correlation must be rejected by EclConfig::validate");
    let msg = err.to_string();
    assert!(
        msg.contains("downturn_lgd"),
        "expected validation error to name downturn_lgd, got: {msg}"
    );
}

#[test]
fn ttc_conflicts_with_scenario_lgd_override() {
    let config = EclConfig {
        lgd_type: LgdType::ThroughTheCycle,
        ttc_lgd: Some(0.40),
        ..Default::default()
    };
    config.validate().unwrap();
    let scenario = MacroScenario {
        id: "base".to_string(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: Some(0.60),
    };
    let curve = one_year_2pct_curve();
    let pd_sources = vec![(&scenario, &curve)];
    let result =
        compute_ecl_weighted_from_curves(&lgd_test_exposure(), Stage::Stage1, &pd_sources, &config);
    assert!(
        result.is_err(),
        "TTC pins LGD; a scenario override must not be silently ignored"
    );
}

#[test]
fn lgd_config_serde_is_additive() {
    let json = serde_json::to_string(&EclConfig::default()).unwrap();
    assert!(!json.contains("ttc_lgd") && !json.contains("downturn_lgd"));
    let parsed: EclConfig = serde_json::from_str(&json).unwrap();
    assert!(parsed.ttc_lgd.is_none() && parsed.downturn_lgd.is_none());
}

#[test]
fn test_stage1_ecl_less_than_stage2() {
    let exposure = make_exposure();
    let curve = make_pd_curve();
    let config = EclConfig::default();

    let s1 = compute_ecl_from_curve(&exposure, Stage::Stage1, &curve, &config).unwrap();
    let s2 = compute_ecl_from_curve(&exposure, Stage::Stage2, &curve, &config).unwrap();

    // Stage 1 horizon = min(1.0, 5.0) = 1.0
    assert!((s1.horizon - 1.0).abs() < 1e-10);
    assert!((s1.ecl - 8783.91739590859).abs() < 1e-8);
    assert_eq!(s1.buckets.len(), 4); // 1.0 / 0.25 = 4 quarterly buckets

    // Stage 2 horizon = remaining maturity = 5.0
    assert!((s2.horizon - 5.0).abs() < 1e-10);
    assert!((s2.ecl - 39931.25371445115).abs() < 1e-8);
    assert_eq!(s2.buckets.len(), 20); // 5.0 / 0.25 = 20 buckets

    // Stage 1 (12-month) ECL must be less than Stage 2 (lifetime)
    assert!(
        s1.ecl < s2.ecl,
        "Stage 1 ECL ({}) should be < Stage 2 ECL ({})",
        s1.ecl,
        s2.ecl
    );
}

#[test]
fn test_ecl_hand_computed() {
    // Simple 2-bucket test with known marginal PDs.
    // Curve: cumulative PD at t=0 is 0, at t=0.5 is 0.01, at t=1.0 is 0.02
    let curve = PdTermStructure::Curve(
        RawPdCurve::new("TEST", vec![(0.0, 0.0), (0.5, 0.01), (1.0, 0.02)])
            .expect("valid TEST PD curve"),
    );
    let exposure = Exposure {
        id: "HAND".to_string(),
        currency: finstack_quant_core::currency::Currency::USD,
        segments: vec![],
        ead: 100_000.0,
        eir: 0.0, // No discounting for simplicity
        remaining_maturity_years: 1.0,
        lgd: 0.40,
        days_past_due: 0,
        current_rating: Some("TEST".to_string()),
        origination_rating: Some("TEST".to_string()),
        qualitative_flags: QualitativeFlags::default(),
        consecutive_performing_periods: 0,
        previous_stage: None,
        ead_schedule: None,
        undrawn: 0.0,
        ccf: Some(0.75),
    };

    let config = EclConfig {
        bucket_width_years: 0.5,
        ..Default::default()
    };
    config.validate().unwrap();

    let result = compute_ecl_from_curve(&exposure, Stage::Stage1, &curve, &config).unwrap();

    // Bucket 1: [0, 0.5]
    // uncond_mpd = cumPD(0.5) - cumPD(0.0) = 0.01 - 0.00 = 0.01
    // bucket_ecl = 0.01 * 0.40 * 100000 * 1.0 = 400.0
    //
    // Bucket 2: [0.5, 1.0]
    // uncond_mpd = cumPD(1.0) - cumPD(0.5) = 0.02 - 0.01 = 0.01
    // bucket_ecl = 0.01 * 0.40 * 100000 * 1.0 = 400.0
    //
    // Total ECL = 800.0. Using the conditional marginal PD without
    // a survival weight would incorrectly yield ~804, which is the
    // bug fixed by using unconditional PD differences.
    assert_eq!(result.buckets.len(), 2);
    assert!((result.buckets[0].ecl - 400.0).abs() < 1e-10);
    assert!((result.buckets[1].ecl - 400.0).abs() < 1e-10);
    assert!((result.ecl - 800.0).abs() < 1e-10);
}

#[test]
fn test_scenario_weighting() {
    let exposure = make_exposure();
    let curve = make_pd_curve();
    let config = EclConfig::default();

    // Single scenario with weight 1.0 should equal unweighted
    let single = compute_ecl_from_curve(&exposure, Stage::Stage1, &curve, &config).unwrap();

    let scenario = MacroScenario {
        id: "base".into(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: None,
    };
    let pd_sources = vec![(&scenario, &curve)];
    let weighted =
        compute_ecl_weighted_from_curves(&exposure, Stage::Stage1, &pd_sources, &config).unwrap();

    assert!((single.ecl - 8783.91739590859).abs() < 1e-8);
    assert!((weighted.ecl.unwrap() - 8783.91739590859).abs() < 1e-8);
    assert!(
        (single.ecl - weighted.ecl.unwrap()).abs() < 1e-10,
        "Single-scenario weighted ECL should equal unweighted: {} vs {}",
        single.ecl,
        weighted.ecl.unwrap()
    );
}

#[test]
fn test_scenario_weighting_two_scenarios() {
    let exposure = make_exposure();
    let curve = make_pd_curve();
    let base_scenario = MacroScenario {
        id: "base".into(),
        weight: finstack_quant_core::wire::DecimalWire("0.6".parse().unwrap()),
        lgd_override: None,
    };
    let down_scenario = MacroScenario {
        id: "downside".into(),
        weight: finstack_quant_core::wire::DecimalWire("0.4".parse().unwrap()),
        lgd_override: Some(0.60), // Higher LGD in downside
    };
    let config = EclConfig::default();

    let pd_sources = vec![(&base_scenario, &curve), (&down_scenario, &curve)];

    let result =
        compute_ecl_weighted_from_curves(&exposure, Stage::Stage1, &pd_sources, &config).unwrap();

    // Four quarterly defaults of 0.5% on 1m discounted at 5% at each
    // midpoint. The 60/40 mix has 51% effective LGD.
    let measured = |index: usize| match &result.scenario_breakdown[index].measurement {
        EclScenarioMeasurement::Measured { result, .. } => result.ecl,
        other => panic!("expected a measured scenario, got {other:?}"),
    };
    let base_ecl = measured(0);
    let down_ecl = measured(1);
    assert!((base_ecl - 8783.91739590859).abs() < 1e-8);
    assert!((down_ecl - 11711.88986121146).abs() < 1e-8);
    let expected = 9955.10638202974;

    assert!(
        (result.ecl.unwrap() - expected).abs() < 1e-6,
        "Weighted ECL mismatch: {} vs expected {}",
        result.ecl.unwrap(),
        expected
    );

    // Downside ECL should be higher due to higher LGD
    assert!(down_ecl > base_ecl);

    let table = result.to_scenarios_table().unwrap();
    let column = |name: &str| table.column(name).unwrap().data.clone();
    use finstack_quant_core::table::TableColumnData;
    assert_eq!(
        column("scenario"),
        TableColumnData::String(vec!["base".into(), "downside".into()])
    );
    assert_eq!(column("weight"), TableColumnData::Float64(vec![0.6, 0.4]));
    assert_eq!(
        column("lgd_override"),
        TableColumnData::NullableFloat64(vec![None, Some(0.60)])
    );
    assert_eq!(
        column("ecl"),
        TableColumnData::NullableFloat64(vec![Some(base_ecl), Some(down_ecl)])
    );
    assert_eq!(
        column("weighted_allowance"),
        TableColumnData::NullableFloat64(vec![
            result.scenario_breakdown[0].weighted_allowance(),
            result.scenario_breakdown[1].weighted_allowance(),
        ])
    );
}

#[test]
fn test_compute_ecl_weighted_rejects_empty_pd_sources() {
    let exposure = make_exposure();
    let pd_sources: Vec<(&MacroScenario, &PdTermStructure)> = Vec::new();
    let result = compute_ecl_weighted_from_curves(
        &exposure,
        Stage::Stage1,
        &pd_sources,
        &EclConfig::default(),
    );

    assert!(result.is_err());
}

#[test]
fn scenario_source_controls_the_weighted_allowance() {
    let curve = one_year_2pct_curve();
    let exposure = lgd_test_exposure();
    let scenario = MacroScenario {
        id: "downside".into(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: Some(0.90),
    };
    let result = compute_ecl_weighted_from_curves(
        &exposure,
        Stage::Stage1,
        &[(&scenario, &curve)],
        &EclConfig::default(),
    )
    .unwrap();
    let expected = 1800.0;
    assert!((result.ecl.unwrap() - expected).abs() < 1e-9);
    assert_eq!(result.scenario_breakdown[0].id, "downside");
}

#[test]
fn unchanged_rating_uses_origination_risk_snapshot_in_engine() {
    let current = PdTermStructure::Curve(
        RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.04), (5.0, 0.20)]).unwrap(),
    );
    let exposure = Exposure {
        ead: 100.0,
        eir: 0.0,
        lgd: 0.40,
        remaining_maturity_years: 5.0,
        ..make_exposure()
    };
    let result = stage_and_measure(&exposure, &current, 0.20, 0.01);
    assert_eq!(result.stage_result.stage, Stage::Stage2);
    assert!((result.ecl_result.ecl.unwrap() - 8.0).abs() < 1e-12);

    // A second origination cohort with the same rating but unchanged risk
    // must retain its own initial-recognition snapshot on the same engine.
    let unchanged = stage_and_measure(&exposure, &current, 0.20, 0.20);
    assert_eq!(unchanged.stage_result.stage, Stage::Stage1);
    assert!((unchanged.ecl_result.ecl.unwrap() - 1.6).abs() < 1e-12);
}

#[test]
fn aged_exposure_compares_the_conditional_origination_window() {
    let current = PdTermStructure::Curve(
        RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.025), (2.0, 0.05)]).unwrap(),
    );
    let origination = PdTermStructure::Curve(
        RawPdCurve::new(
            "BBB",
            vec![(0.0, 0.0), (2.0, 0.10), (3.0, 0.14), (5.0, 0.16)],
        )
        .unwrap(),
    );
    let exposure = Exposure {
        ead: 100.0,
        eir: 0.0,
        lgd: 0.40,
        remaining_maturity_years: 2.0,
        ..make_exposure()
    };
    // Original remaining-window risk is (16% - 14%) / (1 - 14%),
    // not the original first-two-year PD of 10%.
    let pd = origination.marginal_pd("BBB", 3.0, 5.0).unwrap();
    assert!((pd - 0.023255813953488372).abs() < 1e-15);
    let result = stage_and_measure(&exposure, &current, 0.05, 0.023255813953488372);
    assert_eq!(result.stage_result.stage, Stage::Stage2);
    assert!((result.ecl_result.ecl.unwrap() - 2.0).abs() < 1e-12);
    let expected_delta = 0.026744186046511628;
    assert!(result.stage_result.triggers.iter().any(|trigger| matches!(
        trigger,
        super::super::staging::StagingTrigger::PdDeltaAbsolute { delta, .. }
            if (*delta - expected_delta).abs() < 1e-12
    )));
}
