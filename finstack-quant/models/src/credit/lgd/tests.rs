use super::*;

#[test]
fn seniority_recovery_stats_accepts_binding_strings() {
    let stats = seniority_recovery_stats("senior_secured", "illustrative_recovery_b_v1").unwrap();
    assert!((stats.mean() - 0.53).abs() < 1e-12);
}

#[test]
fn seniority_calibration_ids_are_explicit_and_each_resolves() {
    let ids = seniority_calibration_ids().unwrap();
    assert_eq!(
        ids,
        ["illustrative_recovery_a_v1", "illustrative_recovery_b_v1"]
    );
    for id in &ids {
        assert!(seniority_recovery_stats("senior_secured", id).is_ok());
    }
}

#[test]
fn beta_recovery_sample_is_seeded() {
    let first = BetaRecovery::new(0.4, 0.2)
        .unwrap()
        .sample_seeded(4, 42, 0)
        .unwrap();
    let second = BetaRecovery::new(0.4, 0.2)
        .unwrap()
        .sample_seeded(4, 42, 0)
        .unwrap();
    assert_eq!(first, second);
}

#[test]
fn workout_lgd_returns_net_recovery_and_lgd() {
    let WorkoutLgdResult {
        signed_proceeds,
        net_recovery,
        lgd,
        recovery_rate,
    } = WorkoutLgd::builder()
        .collateral(CollateralPiece::new(1, WorkoutCollateralType::RealEstate, 80.0, 0.30).unwrap())
        .workout_years(2.0)
        .discount_rate(0.05)
        .costs(WorkoutCosts::new(0.05, 0.03).unwrap())
        .build()
        .unwrap()
        .evaluate(100.0)
        .unwrap();

    // Gross 56 less costs of 8, settled in two years at 5% annual discount.
    assert!((signed_proceeds - 43.537_414_965_986_39).abs() < 1e-12);
    assert!((net_recovery - 43.537_414_965_986_39).abs() < 1e-12);
    assert!((lgd - 0.564_625_850_340_136).abs() < 1e-12);
    assert!((recovery_rate - 0.435_374_149_659_863_93).abs() < 1e-12);
}

#[test]
fn workout_lgd_rejects_noncanonical_collateral_type() {
    let json = serde_json::json!({
        "collateral": [{"id": 1, "collateral_type": "real-estate", "book_value": 80.0, "haircut": 0.30}],
        "workout_years": 2.0,
        "discount_rate": 0.05,
        "costs": {"direct_cost_rate": 0.05, "indirect_cost_rate": 0.03},
    });
    assert!(serde_json::from_value::<WorkoutLgd>(json).is_err());
}
