//! Integration tests for the ECL / IFRS 9 / CECL public API.
//!
//! Exercises the workflows a user replicates end-to-end via public
//! constructors only: Stage 3 (credit-impaired) measurement, CECL engine
//! input validation, and EAD amortization schedules.

use finstack_quant_statements_analytics::analysis::{
    CeclConfig, CeclEngine, CeclMethodology, EclConfig, Exposure, MacroScenario, PdTermStructure,
    QualitativeFlags, RawPdCurve, Stage, compute_ecl_from_curve,
};

fn exposure(id: &str) -> Exposure {
    Exposure {
        id: id.to_string(),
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

fn bbb_curve() -> PdTermStructure {
    PdTermStructure::Curve(
        RawPdCurve::new(
            "BBB",
            vec![(0.0, 0.0), (1.0, 0.02), (2.0, 0.04), (5.0, 0.10)],
        )
        .unwrap(),
    )
}

// Stage 3 measurement (IFRS 9 5.5.33 / B5.5.33)

#[test]
fn annual_effective_midpoint_discount_is_shared_by_ifrs9_and_cecl() {
    let mut loan = exposure("one-year");
    loan.remaining_maturity_years = 1.0;
    let curve = bbb_curve();
    let config = EclConfig {
        bucket_width_years: 1.0,
        ..EclConfig::default()
    };
    let result = compute_ecl_from_curve(&loan, Stage::Stage1, &curve, &config).unwrap();
    // 120-digit Decimal. The one-year 2% loss probability and 45% LGD
    // give USD 9000 undiscounted, discounted by sqrt(1.05) at mid-year.
    assert_eq!(result.buckets.len(), 1);
    assert!((result.buckets[0].discount_factor - 0.9759000729485332).abs() < 3e-16);
    assert!((result.ecl - 8783.100656536799).abs() < 1e-10);
    let scenario = MacroScenario {
        id: "base".to_string(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: None,
    };
    for (discount_expected_losses, expected) in [(true, 8783.100656536799), (false, 9000.0)] {
        let config = CeclConfig {
            bucket_width_years: 1.0,
            discount_expected_losses,
            ..CeclConfig::default()
        };
        let engine = CeclEngine::new(config, vec![(&scenario, &curve)]).unwrap();
        let result = engine.compute_cecl(&loan).unwrap();
        assert!((result.ecl - expected).abs() < 1e-10);
    }
}

#[test]
fn lifetime_ecl_requires_pd_coverage_to_maturity() {
    let curve = bbb_curve();
    let mut loan = exposure("outside-curve");
    loan.remaining_maturity_years = 6.0;
    let error = compute_ecl_from_curve(&loan, Stage::Stage2, &curve, &EclConfig::default())
        .expect_err("the five-year PD curve cannot measure a six-year lifetime");
    assert!(error.to_string().contains("must cover 6 years"));
}

#[test]
fn negative_eir_is_rejected() {
    let mut exp = exposure("negative-eir");
    exp.eir = -0.01;

    let err = compute_ecl_from_curve(&exp, Stage::Stage1, &bbb_curve(), &EclConfig::default())
        .expect_err("negative EIR must be rejected");
    assert!(err.to_string().contains("EIR"));
}

// CECL engine validation

#[test]
fn cecl_engine_rejects_empty_pd_sources() {
    let result = CeclEngine::new(CeclConfig::default(), Vec::new());
    assert!(
        result.is_err(),
        "CeclEngine::new must reject empty pd_sources instead of returning ECL = 0"
    );
}

#[test]
fn cecl_engine_rejects_invalid_pd_source_weights() {
    let curve = bbb_curve();
    let s1 = MacroScenario {
        id: "base".to_string(),
        weight: finstack_quant_core::wire::DecimalWire("0.5".parse().unwrap()),
        lgd_override: None,
    };
    let s2 = MacroScenario {
        id: "downside".to_string(),
        weight: finstack_quant_core::wire::DecimalWire("0.3".parse().unwrap()), // sums to 0.8, not 1.0
        lgd_override: None,
    };
    let pd_sources = vec![(&s1, &curve), (&s2, &curve)];

    let result = CeclEngine::new(CeclConfig::default(), pd_sources);
    assert!(
        result.is_err(),
        "CeclEngine::new must validate pd_sources scenario weights"
    );
}

#[test]
fn cecl_warm_end_to_end() {
    // 0.5% annual loss rate × 1,000,000 EAD × 5y = 25,000 (undiscounted).
    let config = CeclConfig {
        methodology: CeclMethodology::Warm,
        warm_annual_loss_rate: Some(0.005),
        ..CeclConfig::default()
    };
    let engine = CeclEngine::new(config, vec![]).expect("warm engine needs no PD sources");
    let result = engine
        .compute_cecl(&exposure("warm-001"))
        .expect("warm ecl");
    assert!((result.ecl - 25_000.0).abs() < 1e-9);
}

#[test]
fn warm_integrates_an_exposure_knot_between_bucket_edges() {
    // CREDIT-18's worked example: USD 125 exposure-years at 2% is USD 2.50.
    let mut loan = exposure("stepped-amortization");
    loan.ead = 100.0;
    loan.remaining_maturity_years = 3.0;
    loan.ead_schedule = Some(vec![(0.0, 100.0), (1.0, 50.0), (3.0, 0.0)]);
    for bucket_width_years in [0.5, 2.0] {
        let config = CeclConfig {
            methodology: CeclMethodology::Warm,
            warm_annual_loss_rate: Some(0.02),
            bucket_width_years,
            ..CeclConfig::default()
        };
        let engine = CeclEngine::new(config, vec![]).expect("valid WARM config");
        let result = engine.compute_cecl(&loan).expect("valid exposure");
        assert!((result.ecl - 2.50).abs() < 1e-12);
    }
}

#[test]
fn cecl_impaired_dpd_uses_lgd_ead_shortcut() {
    let curve = bbb_curve();
    let scenario = MacroScenario {
        id: "base".to_string(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: None,
    };
    let pd_sources = vec![(&scenario, &curve)];
    let config = CeclConfig {
        impaired_time_to_recovery_years: 1.0,
        ..CeclConfig::default()
    };
    let engine = CeclEngine::new(config, pd_sources).unwrap();

    let mut exp = exposure("cecl-impaired");
    exp.days_past_due = 90;
    let result = engine.compute_cecl(&exp).unwrap();

    // 1m carrying amount less 550,000 recovery due in one year at 5%.
    let expected = 476190.4761904762;
    assert!(
        (result.ecl - expected).abs() < 1e-6,
        "CECL impaired ECL {} != carrying value less PV recovery {}",
        result.ecl,
        expected
    );
    assert_eq!(result.horizon, 1.0);
}

#[test]
fn cecl_discount_toggle_controls_expected_loss_discounting() {
    let curve = bbb_curve();
    let scenario = MacroScenario {
        id: "base".to_string(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: None,
    };
    let discounted_sources = vec![(&scenario, &curve)];
    let undiscounted_sources = vec![(&scenario, &curve)];

    let discounted = CeclEngine::new(CeclConfig::default(), discounted_sources)
        .unwrap()
        .compute_cecl(&exposure("discounted"))
        .unwrap();
    let undiscounted = CeclEngine::new(
        CeclConfig {
            discount_expected_losses: false,
            ..CeclConfig::default()
        },
        undiscounted_sources,
    )
    .unwrap()
    .compute_cecl(&exposure("undiscounted"))
    .unwrap();

    // Quarterly survival worksheet, 0.5% quarterly default mass for
    // 2 years then 98% annual survival for 3 years. 45% LGD, 5% EIR.
    assert!((discounted.ecl - 38601.22562669659).abs() < 1e-8);
    assert!((undiscounted.ecl - 43405.056).abs() < 1e-8);
}

#[test]
fn cecl_linear_reversion_does_not_query_forecast_after_rs_horizon() {
    let base_curve = PdTermStructure::Curve(
        RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.02), (2.0, 0.04)]).unwrap(),
    );
    let shocked_post_horizon_curve = PdTermStructure::Curve(
        RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.02), (2.0, 0.99)]).unwrap(),
    );
    let scenario = MacroScenario {
        id: "base".to_string(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: None,
    };
    let config = CeclConfig {
        forecast_horizon_years: 1.0,
        reversion_method: finstack_quant_statements_analytics::analysis::ReversionMethod::Linear {
            reversion_years: 1.0,
            lookback_years: 0.25,
        },
        historical_annual_pd: 0.03,
        ..CeclConfig::default()
    };

    let mut exp = exposure("linear-reversion");
    exp.remaining_maturity_years = 2.0;
    let base_result = CeclEngine::new(config.clone(), vec![(&scenario, &base_curve)])
        .unwrap()
        .compute_cecl(&exp)
        .unwrap();
    let shocked_result = CeclEngine::new(config, vec![(&scenario, &shocked_post_horizon_curve)])
        .unwrap()
        .compute_cecl(&exp)
        .unwrap();
    // Quarterly midpoint hazard weights 1/8, 3/8, 5/8 and 7/8
    // between last forecast quarter (98/98.5 survival) and 3% annual PD.
    assert!((base_result.ecl - 19053.164324797202).abs() < 1e-8);
    assert!((shocked_result.ecl - 19053.164324797202).abs() < 1e-8);
    assert!((base_result.ecl - shocked_result.ecl).abs() < 1e-12);
}

#[test]
fn cecl_impaired_still_validates_pd_curve_rating() {
    let wrong_curve = PdTermStructure::Curve(
        RawPdCurve::new("AAA", vec![(0.0, 0.0), (1.0, 0.005), (5.0, 0.02)]).unwrap(),
    );
    let scenario = MacroScenario {
        id: "base".to_string(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: None,
    };
    let pd_sources = vec![(&scenario, &wrong_curve)];
    let engine = CeclEngine::new(CeclConfig::default(), pd_sources).unwrap();

    let mut exp = exposure("cecl-impaired-rating-mismatch");
    exp.days_past_due = 90;
    let err = engine
        .compute_cecl(&exp)
        .expect_err("CECL impaired shortcut must validate curve/rating mapping");
    assert!(err.to_string().contains("RawPdCurve is for rating"));
}

// EAD schedule

#[test]
fn amortizing_ead_schedule_reduces_lifetime_ecl_in_ifrs9_and_cecl() {
    let curve = bbb_curve();
    let config = EclConfig::default();

    let constant = exposure("constant");
    let mut amortizing = exposure("amortizing");
    amortizing.ead_schedule = Some(vec![(0.0, 1_000_000.0), (5.0, 0.0)]);

    // IFRS 9 lifetime (Stage 2)
    let ifrs9_constant = compute_ecl_from_curve(&constant, Stage::Stage2, &curve, &config).unwrap();
    let ifrs9_amortizing =
        compute_ecl_from_curve(&amortizing, Stage::Stage2, &curve, &config).unwrap();
    // 20 midpoint EADs, constant or declining by 50k per quarter.
    // IFRS 9 uses linear cumulative PD over all five years.
    assert!((ifrs9_constant.ecl - 39931.25371445115).abs() < 1e-8);
    assert!((ifrs9_amortizing.ecl - 20774.56524579311).abs() < 1e-8);

    // CECL (always lifetime)
    let scenario = MacroScenario {
        id: "base".to_string(),
        weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
        lgd_override: None,
    };
    let pd_sources = vec![(&scenario, &curve)];
    let engine = CeclEngine::new(CeclConfig::default(), pd_sources).unwrap();
    let cecl_constant = engine.compute_cecl(&constant).unwrap();
    let cecl_amortizing = engine.compute_cecl(&amortizing).unwrap();
    // CECL switches to 98% annual survival after two years.
    assert!((cecl_constant.ecl - 38601.22562669659).abs() < 1e-8);
    assert!((cecl_amortizing.ecl - 20430.347572452876).abs() < 1e-8);
}

#[test]
fn invalid_ead_schedule_is_rejected() {
    let curve = bbb_curve();
    let config = EclConfig::default();

    let mut exp = exposure("bad-schedule");
    exp.ead_schedule = Some(vec![(2.0, 100.0), (1.0, 50.0)]); // non-increasing times
    assert!(compute_ecl_from_curve(&exp, Stage::Stage1, &curve, &config).is_err());

    exp.ead_schedule = Some(vec![(0.0, f64::NAN)]); // non-finite EAD
    assert!(compute_ecl_from_curve(&exp, Stage::Stage1, &curve, &config).is_err());
}

#[test]
fn undrawn_ccf_scales_stage1_ecl() {
    let mut exp = exposure("revolver");
    exp.ead = 1_000_000.0;
    exp.undrawn = 400_000.0;
    exp.ccf = Some(0.75);
    exp.eir = 0.0;
    exp.remaining_maturity_years = 1.0;
    exp.lgd = 0.45;

    let curve =
        PdTermStructure::Curve(RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.02)]).unwrap());
    let result =
        compute_ecl_from_curve(&exp, Stage::Stage1, &curve, &EclConfig::default()).unwrap();

    let expected = 11700.0;
    assert!(
        (result.ecl - expected).abs() < 1e-9,
        "revolver ECL {} != 0.02 × LGD × 1.3e6 {}",
        result.ecl,
        expected
    );
}

#[test]
fn unchanged_rating_still_compares_distinct_pd_snapshots() {
    use finstack_quant_statements_analytics::analysis::{StagingConfig, classify_stage};
    let exp = exposure("same-rating");
    assert_eq!(
        classify_stage(&exp, 0.20, 0.01, &StagingConfig::default())
            .unwrap()
            .stage,
        Stage::Stage2
    );
    for invalid in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
        assert!(classify_stage(&exp, invalid, 0.01, &StagingConfig::default()).is_err());
        assert!(classify_stage(&exp, 0.01, invalid, &StagingConfig::default()).is_err());
    }
}

#[test]
fn performing_measure_rejects_impaired_stage() {
    let exposure = exposure("recovery");
    let config = EclConfig::default();
    assert!(compute_ecl_from_curve(&exposure, Stage::Stage3, &bbb_curve(), &config).is_err());
}

#[test]
fn ecl_rejects_non_finite_curves_and_configs() {
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(RawPdCurve::new("BBB", vec![(0.0, 0.0), (invalid, 0.1)]).is_err());
        assert!(
            EclConfig {
                bucket_width_years: invalid,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            CeclConfig {
                bucket_width_years: invalid,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            CeclConfig {
                forecast_horizon_years: invalid,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        let scenario = MacroScenario {
            id: "base".into(),
            weight: finstack_quant_core::wire::DecimalWire("1.0".parse().unwrap()),
            lgd_override: Some(invalid),
        };
        assert!(CeclEngine::new(CeclConfig::default(), vec![(&scenario, &bbb_curve())]).is_err());
    }
}
