//! Cross-module credit workflow integration tests.

use finstack_quant_models::credit::lgd::{
    CollateralPiece, CreditConversionFactor, DownturnLgd, EadCalculator, WorkoutCollateralType,
    WorkoutCosts, WorkoutLgd,
};
use finstack_quant_models::credit::migration::{
    GeneratorMatrix, MigrationSimulator, RatingScale, TransitionMatrix, project,
};
use finstack_quant_models::credit::pd::MasterScale;

fn reference_transition_matrix() -> TransitionMatrix {
    let labels = vec!["AAA", "AA", "A", "BBB", "BB", "B", "D"]
        .into_iter()
        .map(String::from)
        .collect();
    let scale = RatingScale::custom(labels, None).unwrap();

    #[rustfmt::skip]
    let data: Vec<f64> = vec![
        0.9081, 0.0833, 0.0068, 0.0006, 0.0012, 0.0000, 0.0000,
        0.0070, 0.9065, 0.0779, 0.0064, 0.0006, 0.0014, 0.0002,
        0.0009, 0.0227, 0.9105, 0.0552, 0.0074, 0.0026, 0.0007,
        0.0002, 0.0033, 0.0595, 0.8693, 0.0530, 0.0117, 0.0030,
        0.0003, 0.0014, 0.0067, 0.0773, 0.8053, 0.0884, 0.0206,
        0.0000, 0.0011, 0.0024, 0.0043, 0.0648, 0.8346, 0.0928,
        0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000, 1.0000,
    ];

    TransitionMatrix::new(scale, &data, 1.0).unwrap()
}

#[test]
fn credit_workflow_maps_migration_and_loss_modules_together() {
    let annual = reference_transition_matrix();
    let generator = GeneratorMatrix::from_transition_matrix(&annual, None).unwrap();
    let half_year = project(&generator, 0.5).unwrap();

    // Propagate all surviving rating states across both half-year periods.
    let pd_half = half_year.probability("BBB", "D").unwrap();
    let pd_1y = half_year
        .compose(&half_year)
        .unwrap()
        .probability("BBB", "D")
        .unwrap();
    let direct_pd = project(&generator, 1.0)
        .unwrap()
        .probability("BBB", "D")
        .unwrap();
    assert!((pd_1y - direct_pd).abs() < 1e-12);
    // Independent spectral matrix log, negative off-diagonal clipping with
    // zero row sums, then spectral exponentiation at 0.5 and 1 year.
    assert!((pd_half - 0.001_266_114_028_679_595_4).abs() < 1e-10);
    assert!((pd_1y - 0.002_999_998_502_420_716).abs() < 1e-10);
    assert!(pd_1y > pd_half, "one-year PD must exceed the half-year PD");

    let mapped = MasterScale::default_calibration()
        .unwrap()
        .map_pd(pd_1y)
        .unwrap();
    assert_eq!(mapped.grade, "BBB");
    assert_eq!(mapped.central_pd, 0.002);

    let ead = EadCalculator::new(60.0, 40.0, CreditConversionFactor::new(0.75).unwrap())
        .unwrap()
        .ead()
        .expect("exposure");
    let workout = WorkoutLgd::builder()
        .collateral(CollateralPiece::new(WorkoutCollateralType::RealEstate, 75.0, 0.30).unwrap())
        .workout_years(2.0)
        .discount_rate(0.06)
        .costs(WorkoutCosts::new(0.04, 0.03).unwrap())
        .build()
        .unwrap();
    let base_lgd = workout.evaluate(ead).unwrap().lgd;
    let downturn_lgd = DownturnLgd::regulatory_floor(0.08, 0.25)
        .unwrap()
        .adjust(base_lgd)
        .unwrap();
    // 75% undrawn conversion. Net recovery of 46.20 at two years,
    // discounted annually at 6%, with an eight-point regulatory add-on.
    assert_eq!(ead, 90.0);
    assert!((base_lgd - 0.543_135_160_792_690_2).abs() < 1e-12);
    assert!((downturn_lgd - 0.623_135_160_792_690_3).abs() < 1e-12);
}

#[test]
fn migration_empirical_matrix_is_reproducible_for_same_seed() {
    let scale = RatingScale::custom(vec!["IG".to_string(), "D".to_string()], None).unwrap();
    let generator = GeneratorMatrix::new(scale, &[-0.1, 0.1, 0.0, 0.0]).unwrap();
    let simulator = MigrationSimulator::new(generator, 1.0).unwrap();
    let first = simulator.empirical_matrix(1_000, 12345).unwrap();
    let second = simulator.empirical_matrix(1_000, 12345).unwrap();

    for i in 0..first.n_states() {
        for j in 0..first.n_states() {
            assert_eq!(
                first.probability_by_index(i, j).unwrap(),
                second.probability_by_index(i, j).unwrap()
            );
        }
    }
}

#[test]
fn merton_model_json_rejects_unknown_fields() {
    use finstack_quant_models::credit::MertonModel;

    let valid = serde_json::json!({
        "asset_value": 100.0,
        "asset_vol": 0.25,
        "debt_barrier": 80.0,
        "risk_free_rate": 0.03,
        "payout_rate": 0.0,
        "barrier_type": "terminal",
        "dynamics": "geometric_brownian"
    });
    serde_json::from_value::<MertonModel>(valid.clone()).expect("valid Merton model JSON");

    let mut nested = valid.clone();
    nested["dynamics"] = serde_json::json!({
        "jump_diffusion": {"jump_intensity": 1.0, "jump_mean": 0.0, "jump_vol": 0.1, "typo": 5.0}
    });
    let error = serde_json::from_value::<MertonModel>(nested)
        .expect_err("an unknown dynamics field must not be silently ignored");
    assert!(
        error.to_string().contains("unknown field `typo`"),
        "{error}"
    );
    let mut barrier = valid.clone();
    barrier["barrier_type"] = serde_json::json!({
        "first_passage": {"barrier_growth_rate": 0.0, "typo": 1.0}
    });
    let error = serde_json::from_value::<MertonModel>(barrier)
        .expect_err("an unknown barrier field must not be silently ignored");
    assert!(
        error.to_string().contains("unknown field `typo`"),
        "{error}"
    );

    let mut misspelled = valid;
    misspelled["asset_volatility"] = serde_json::json!(0.4);
    let error = serde_json::from_value::<MertonModel>(misspelled)
        .expect_err("an unknown field must not be silently ignored");
    assert!(
        error
            .to_string()
            .contains("unknown field `asset_volatility`"),
        "{error}"
    );
}

#[test]
fn nonfinite_credit_inputs_cannot_be_serialized_as_missing_values() {
    use finstack_quant_models::correlation::{CopulaSpec, CreditExposure, PortfolioLossConfig};
    use finstack_quant_models::credit::pd::MasterScaleGrade;
    use finstack_quant_models::credit::recovery_waterfall::RecoveryClaim;
    use finstack_quant_models::credit::scoring::ZmijewskiInput;
    use serde::Serialize;

    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let claim = RecoveryClaim {
            id: "A".into(),
            seniority: "senior".into(),
            priority: 1,
            principal: 100.0,
            accrued: 2.0,
            penalties: 0.0,
            collateral_value: Some(bad),
            collateral_haircut: 0.1,
        };
        assert!(serde_json::to_string(&claim).is_err());
        assert!(RecoveryClaim::serialize(&claim, serde_json::value::Serializer).is_err());
        let unpledged = RecoveryClaim {
            collateral_value: None,
            ..claim
        };
        let wire = serde_json::to_string(&unpledged).unwrap();
        assert_eq!(
            serde_json::from_str::<RecoveryClaim>(&wire).unwrap(),
            unpledged
        );
        let credit = CreditExposure {
            id: "loan".into(),
            notional: 10.0,
            default_probability: 0.5,
            lgd: 0.5,
            factor_loadings: vec![0.1, bad],
        };
        assert!(serde_json::to_string(&credit).is_err());
        let config = PortfolioLossConfig {
            num_paths: 1,
            seed: 1,
            confidence: bad,
            copula: CopulaSpec::gaussian(),
            recovery_factor_index: None,
        };
        assert!(serde_json::to_string(&config).is_err());
        let grade = MasterScaleGrade {
            label: "A".into(),
            upper_pd: 0.01,
            central_pd: bad,
        };
        assert!(serde_json::to_string(&grade).is_err());
        let ratios = ZmijewskiInput {
            net_income_to_total_assets: bad,
            total_liabilities_to_total_assets: 0.5,
            current_assets_to_current_liabilities: 1.0,
        };
        assert!(serde_json::to_string(&ratios).is_err());
        assert!(ZmijewskiInput::serialize(&ratios, serde_json::value::Serializer).is_err());
    }
}
