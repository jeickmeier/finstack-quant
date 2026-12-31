use finstack_quant_core::math::linalg::{
    CholeskyError, CorrelationError, cholesky_psd, validate_correlation_matrix,
};
use finstack_quant_models::correlation::{
    Error, LatentFactorKind, LatentFactorSpec, LatentMultiFactor, LatentSingleFactor,
    LatentTwoFactor,
};

#[test]
fn checked_constructors_preserve_zero_and_large_factor_inputs() {
    for volatility in [0.0, 0.001, 3.0] {
        let model = LatentSingleFactor::new(volatility).expect("valid factors");
        assert_eq!(model.volatility(), volatility);

        let spec = LatentFactorSpec::single_factor(volatility).expect("valid spec");
        let json = serde_json::to_value(&spec).expect("wire");
        let restored: LatentFactorSpec = serde_json::from_value(json).expect("valid wire");
        assert_eq!(restored, spec);
        let model = LatentMultiFactor::uncorrelated(vec!["A".into()], 1e-10, vec![volatility])
            .expect("valid multi");
        assert_eq!(model.volatilities(), &[volatility]);
    }
    for correlation in [-1.0, 1.0] {
        let model = LatentTwoFactor::new(0.0, 3.0, correlation).expect("perfect correlation");
        assert_eq!(model.correlation(), correlation);
        assert_eq!(model.prepay_vol(), 0.0);
        assert_eq!(model.credit_vol(), 3.0);
        let model = LatentFactorKind::Two(model);
        assert_eq!(
            model.generate_correlated_factors(&[2., 9.]).unwrap(),
            [0., 6.]
        );
        assert!(model.generate_correlated_factors(&[2., f64::NAN]).is_err());
    }
}

#[test]
fn invalid_factor_inputs_fail_constructors_specs_and_wire() {
    for bad in [-0.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(LatentSingleFactor::new(bad).is_err());
        assert!(LatentFactorSpec::single_factor(bad).is_err());
        assert!(LatentTwoFactor::new(bad, 0.2, 0.0).is_err());
        assert!(LatentFactorSpec::two_factor(0.2, bad, 0.0).is_err());
    }
    for bad in [-1.1, 1.1, f64::NAN, f64::INFINITY] {
        assert!(LatentTwoFactor::new(0.2, 0.3, bad).is_err());
        assert!(LatentFactorSpec::two_factor(0.2, 0.3, bad).is_err());
    }
    for wire in [
        serde_json::json!({"type":"single_factor", "volatility":-0.1,"mean_reversion":0.0}),
        serde_json::json!({"type":"single_factor", "volatility":0.1,"mean_reversion":-1.0}),
        serde_json::json!({"type":"two_factor", "prepay_vol":0.1,"credit_vol":0.2,"correlation":1.1}),
        serde_json::json!({"type":"multi_factor", "num_factors":0,"volatilities":[],"correlations":[]}),
    ] {
        assert!(serde_json::from_value::<LatentFactorSpec>(wire).is_err());
    }
    assert!(LatentMultiFactor::uncorrelated(vec![], 1e-10, vec![]).is_err());
    assert!(
        LatentMultiFactor::new(
            vec!["A".into(), "B".into()],
            1e-10,
            vec![0.1, 0.2],
            vec![1.0, 1.0000000001, 1.0000000001, 1.0]
        )
        .is_err()
    );
    assert!(
        LatentFactorSpec::SingleFactor { volatility: -0.1 }
            .build()
            .is_err()
    );
}

#[test]
fn test_single_factor_creation() {
    let model = LatentSingleFactor::new(0.25).expect("valid model inputs");
    let kind = LatentFactorKind::Single(model.clone());
    assert_eq!(kind.num_factors(), 1);
    assert!((model.volatility() - 0.25).abs() < 1e-10);
    assert_eq!(kind.factor_names(), vec!["Market"]);
}

#[test]
fn test_two_factor_creation() {
    let model = LatentTwoFactor::new(0.20, 0.30, -0.30).expect("valid model inputs");
    assert_eq!(LatentFactorKind::Two(model.clone()).num_factors(), 2);
    assert!((model.prepay_vol() - 0.20).abs() < 1e-10);
    assert!((model.credit_vol() - 0.30).abs() < 1e-10);
    assert!((model.correlation() - (-0.30)).abs() < 1e-10);
}

#[test]
fn test_whole_vector_single_factor() {
    let kind = LatentFactorKind::Single(LatentSingleFactor::new(1.0).expect("valid model inputs"));

    let factor = kind.generate_correlated_factors(&[1.5]).unwrap()[0];
    assert!((factor - 1.5).abs() < 1e-10);
}

#[test]
fn credit_first_pair_preserves_signed_endpoints_and_distinct_scales() {
    for (rho, expected) in [(-1., [-6., 10.]), (1., [6., 10.]), (0., [12., 10.])] {
        let kind = LatentFactorSpec::two_factor(3., 5., rho)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(kind.factor_names(), ["Prepayment", "Credit"]);
        assert_eq!(
            kind.generate_correlated_factors(&[2., 4.]).unwrap(),
            expected
        );
    }
    let kind = LatentFactorSpec::two_factor(1., 1., 0.5)
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(kind.systematic_variance(&[1., 2.]).unwrap(), 7.);
    assert!(kind.generate_correlated_factors(&[2.]).is_err());
}

#[test]
fn authored_factors_preserve_original_innovation_order() {
    // CREDIT-09 fixed pivoted reference, order 1,3,2.
    let model = LatentMultiFactor::new(
        vec!["A".into(), "B".into(), "C".into()],
        1e-10,
        vec![1.; 3],
        vec![1., 0.9, 0.1, 0.9, 1., 0.2, 0.1, 0.2, 1.],
    )
    .unwrap();
    let draw = model.generate_correlated_factors(&[0., 1., 0.]).unwrap();
    assert_eq!(draw[0], 0.);
    assert!((draw[1] - 0.4216370214).abs() < 1e-10);
    assert_eq!(draw[2], 0.);
    assert!(
        LatentMultiFactor::uncorrelated(vec!["A".into(), "A".into()], 1e-10, vec![1., 2.]).is_err()
    );
}

#[test]
fn test_two_factor_correlation_matrix() {
    let kind =
        LatentFactorKind::Two(LatentTwoFactor::new(0.20, 0.30, -0.30).expect("valid model inputs"));
    let corr = kind.correlation_matrix();

    assert!((corr[0] - 1.0).abs() < 1e-10);
    assert!((corr[3] - 1.0).abs() < 1e-10);

    assert!((corr[1] - (-0.30)).abs() < 1e-10);
    assert!((corr[2] - (-0.30)).abs() < 1e-10);
}

#[test]
fn test_factor_spec_build() {
    let spec = LatentFactorSpec::single_factor(0.25).expect("valid model inputs");
    let model = spec.build().expect("single-factor spec should build");
    assert_eq!(model.num_factors(), 1);
    assert!(matches!(model, LatentFactorKind::Single(_)));

    let spec = LatentFactorSpec::two_factor(0.20, 0.30, -0.30).expect("valid model inputs");
    let model = spec.build().expect("two-factor spec should build");
    assert_eq!(model.num_factors(), 2);
    assert!(matches!(model, LatentFactorKind::Two(_)));
}

#[test]
fn authored_matrix_restores_labels_and_rejects_missing_tolerance() {
    let wire = serde_json::json!({"type":"multi_factor","labels":["A","B"],"psd_tolerance":1e-10,"volatilities":[1.0,1.0],"correlations":[1.0,0.0,0.0,1.0]});
    let model = serde_json::from_value::<LatentFactorSpec>(wire.clone())
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(model.factor_names(), ["A", "B"]);
    let mut incomplete = wire;
    incomplete.as_object_mut().unwrap().remove("psd_tolerance");
    assert!(serde_json::from_value::<LatentFactorSpec>(incomplete).is_err());
}

#[test]
fn test_volatilities() {
    let kind =
        LatentFactorKind::Two(LatentTwoFactor::new(0.20, 0.30, -0.30).expect("valid model inputs"));
    let vols = kind.volatilities();
    assert_eq!(vols.len(), 2);
    assert!((vols[0] - 0.20).abs() < 1e-10);
    assert!((vols[1] - 0.30).abs() < 1e-10);
}

// ========== Correlation Matrix Validation Tests ==========

#[test]
fn test_validate_identity_matrix() {
    let identity = vec![1.0, 0.0, 0.0, 1.0];
    assert!(validate_correlation_matrix(&identity, 2, 1e-10).is_ok());
}

#[test]
fn test_validate_valid_correlation_matrix() {
    // Valid 3x3 correlation matrix
    let corr = vec![1.0, 0.5, 0.3, 0.5, 1.0, 0.4, 0.3, 0.4, 1.0];
    assert!(validate_correlation_matrix(&corr, 3, 1e-10).is_ok());
}

#[test]
fn test_validate_invalid_size() {
    let corr = vec![1.0, 0.5, 0.5, 1.0];
    let result = validate_correlation_matrix(&corr, 3, 1e-10);
    assert!(matches!(result, Err(CorrelationError::InvalidSize { .. })));
}

#[test]
fn test_validate_diagonal_not_one() {
    let corr = vec![0.9, 0.5, 0.5, 1.0];
    let result = validate_correlation_matrix(&corr, 2, 1e-10);
    assert!(matches!(
        result,
        Err(CorrelationError::DiagonalNotOne { index: 0, .. })
    ));
}

#[test]
fn test_validate_not_symmetric() {
    let corr = vec![1.0, 0.5, 0.3, 1.0]; // Off-diagonals don't match
    let result = validate_correlation_matrix(&corr, 2, 1e-10);
    assert!(matches!(result, Err(CorrelationError::NotSymmetric { .. })));
}

#[test]
fn test_validate_not_psd_reports_cholesky_failure_row() {
    let corr = vec![1.0, 0.9, 0.9, 0.9, 1.0, -0.5, 0.9, -0.5, 1.0];
    let result = validate_correlation_matrix(&corr, 3, 1e-10);
    let cholesky_result = cholesky_psd(&corr, 3, 0.0);

    match (result, cholesky_result) {
        (
            Err(CorrelationError::NotPositiveSemiDefinite { row: validate_row }),
            Err(CholeskyError::NotPositiveDefinite {
                row: cholesky_row, ..
            }),
        ) => assert_eq!(validate_row, cholesky_row),
        other => panic!("expected matching PSD errors, got {:?}", other),
    }
}

#[test]
fn test_validate_out_of_bounds() {
    let corr = vec![1.0, 1.5, 1.5, 1.0];
    let result = validate_correlation_matrix(&corr, 2, 1e-10);
    assert!(matches!(result, Err(CorrelationError::OutOfBounds { .. })));
}

// ========== Cholesky Decomposition Tests ==========

#[test]
fn test_cholesky_dimension_mismatch_preserves_expected_and_actual() {
    let err = cholesky_psd(&[1.0, 0.0, 0.0], 2, 0.0)
        .expect_err("non-square flattened input should be rejected");

    assert!(matches!(
        err,
        CholeskyError::DimensionMismatch {
            expected: 2,
            actual: 3,
        }
    ));
}

#[test]
fn test_cholesky_indefinite_matrix_preserves_failure_row_and_diagonal() {
    let err = cholesky_psd(&[1.0, 0.9, 0.0, 0.9, 1.0, 0.9, 0.0, 0.9, 1.0], 3, 0.0)
        .expect_err("indefinite matrix should be rejected");

    match err {
        CholeskyError::NotPositiveDefinite { diag, row } => {
            assert_eq!(row, 1);
            assert!(
                (diag + 0.62).abs() < 1e-12,
                "expected failing diagonal -0.62 at row 1, got {diag}"
            );
        }
        other => panic!("expected positive-definiteness error, got {other:?}"),
    }
}

#[test]
fn test_cholesky_non_finite_input_preserves_location_and_value() {
    let err = cholesky_psd(&[1.0, 0.0, f64::INFINITY, 1.0], 2, 0.0)
        .expect_err("non-finite matrix entry should be rejected");

    assert!(matches!(
        err,
        CholeskyError::NonFiniteInput {
            value,
            row: 1,
            col: 0,
        } if value == f64::INFINITY
    ));
}

#[test]
fn test_cholesky_identity() {
    let identity = vec![1.0, 0.0, 0.0, 1.0];
    let f = cholesky_psd(&identity, 2, 0.0).expect("identity matrix should decompose");
    let l = f.get_factor();

    // Identity is its own Cholesky factor
    assert!((l[0] - 1.0).abs() < 1e-10);
    assert!(l[1].abs() < 1e-10);
    assert!(l[2].abs() < 1e-10);
    assert!((l[3] - 1.0).abs() < 1e-10);
}

#[test]
fn test_cholesky_2x2() {
    // [[1, 0.6], [0.6, 1]]
    let corr = vec![1.0, 0.6, 0.6, 1.0];
    let f = cholesky_psd(&corr, 2, 0.0).expect("2x2 correlation matrix should decompose");

    // Exact 3-4-5 triangle, with variable 0 winning the diagonal tie.
    assert_eq!(f.get_factor().len(), 4);
    for (&factor, expected) in f.get_factor().iter().zip([1.0, 0.0, 0.6, 0.8]) {
        assert!((factor - expected).abs() < 1e-12);
    }
}

#[test]
fn test_cholesky_pivoted_factor_in_original_order() {
    let corr = vec![1.0, 0.5, 0.3, 0.5, 1.0, 0.4, 0.3, 0.4, 1.0];
    let f = cholesky_psd(&corr, 3, 0.0).expect("3x3 correlation matrix should decompose");
    let l = f.get_factor();

    // Independent NumPy Cholesky on pivot order [0,2,1], then restore
    // original row and column order. Entry (1,2) must be nonzero.
    let expected = [
        1.0,
        0.0,
        0.0,
        0.5,
        0.825420305855557,
        0.26207120918047955,
        0.3,
        0.0,
        0.9539392014169457,
    ];
    assert_eq!(l.len(), expected.len());
    for (&actual, reference) in l.iter().zip(expected) {
        assert!(
            (actual - reference).abs() < 1e-12,
            "{actual} vs {reference}"
        );
    }
}

// ========== LatentMultiFactor Tests ==========

#[test]
fn latent_draws_fail_on_bad_input_and_on_each_overflow_stage() {
    let independent =
        LatentMultiFactor::uncorrelated(vec!["A".into(), "B".into()], 1e-10, vec![0.0, 2.0])
            .unwrap();
    assert_eq!(
        independent
            .generate_correlated_factors(&[1.0, 1.0])
            .unwrap(),
        [0.0, 2.0]
    );
    for bad in [f64::NAN, f64::INFINITY] {
        assert!(
            independent
                .generate_correlated_factors(&[1.0, bad])
                .is_err()
        );
    }
    assert!(
        independent
            .generate_correlated_factors(&[1.0, f64::MAX])
            .is_err()
    );
    let joint = LatentMultiFactor::new(
        vec!["A".into(), "B".into()],
        1e-10,
        vec![1.0, 0.0],
        vec![1.0, 0.5, 0.5, 1.0],
    )
    .unwrap();
    assert!(joint.generate_correlated_factors(&[f64::MAX; 2]).is_err());
}

#[test]
fn test_multi_factor_valid_matrix() {
    let corr = vec![1.0, 0.5, 0.5, 1.0];
    let vols = vec![0.2, 0.3];
    let model = LatentMultiFactor::new(vec!["A".into(), "B".into()], 1e-10, vols, corr)
        .expect("valid 2x2 correlation matrix should create model");

    assert_eq!(LatentFactorKind::Multi(model.clone()).num_factors(), 2);
    assert!(model.cholesky_factor().get_factor().len() == 4);
}

#[test]
fn multi_factor_generates_rank_deficient_draws() {
    let rho = -0.5;
    let matrix = vec![1.0, rho, rho, rho, 1.0, rho, rho, rho, 1.0];
    let model = LatentMultiFactor::new(
        vec!["A".into(), "B".into(), "C".into()],
        1e-10,
        vec![1.0; 3],
        matrix,
    )
    .unwrap();
    let draws = model
        .generate_correlated_factors(&[1.0, -0.5, 2.0])
        .unwrap();
    // The two active directions form a 120-degree basis. Decimal(60)
    // projection gives these signed samples, with no third shock loading.
    assert_eq!(draws.len(), 3);
    for (&actual, reference) in draws
        .iter()
        .zip([1.0, -0.9330127018922193, -0.06698729810778067])
    {
        assert!((actual - reference).abs() < 1e-12);
    }
}

#[test]
fn test_multi_factor_invalid_matrix_returns_error() {
    // Invalid matrix (not symmetric)
    let corr = vec![1.0, 0.5, 0.3, 1.0];
    let vols = vec![0.2, 0.3];
    let err = LatentMultiFactor::new(vec!["A".into(), "B".into()], 1e-10, vols, corr)
        .expect_err("invalid matrices should no longer silently fall back");

    assert!(matches!(
        err,
        Error::Matrix(CorrelationError::NotSymmetric { .. })
    ));
}

#[test]
fn test_multi_factor_volatility_length_mismatch_returns_error() {
    // Regression: previously the caller's vols were silently replaced with
    // unit volatilities. Now it surfaces as an explicit error variant so
    // config-driven workflows can fail loudly.
    let corr = vec![1.0, 0.5, 0.5, 1.0];
    let wrong_vols = vec![0.2, 0.3, 0.4]; // len 3, but num_factors = 2
    let err = LatentMultiFactor::new(vec!["A".into(), "B".into()], 1e-10, wrong_vols, corr)
        .expect_err("mismatched vol length should be reported");

    assert!(matches!(
        err,
        Error::VolatilityLengthMismatch {
            expected: 2,
            actual: 3,
        }
    ));
}

#[test]
fn test_multi_factor_uncorrelated() {
    let model = LatentFactorKind::Multi(
        LatentMultiFactor::uncorrelated(
            vec!["A".into(), "B".into(), "C".into()],
            1e-10,
            vec![0.1, 0.2, 0.3],
        )
        .expect("valid factors"),
    );

    assert_eq!(model.num_factors(), 3);

    assert_eq!(
        model.correlation_matrix(),
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
    );
}

#[test]
fn test_generate_correlated_factors() {
    let corr = vec![1.0, 0.6, 0.6, 1.0];
    let vols = vec![1.0, 1.0]; // Unit volatilities for easy verification
    let model = LatentMultiFactor::new(vec!["A".into(), "B".into()], 1e-10, vols, corr)
        .expect("correlated model should create successfully");

    let factors = model.cholesky_factor().get_factor();
    assert_eq!(factors.len(), 4);
    for (&actual, expected) in factors.iter().zip([1.0, 0.0, 0.6, 0.8]) {
        assert!((actual - expected).abs() < 1e-12);
    }
    // The basis draws exercise each column through the actual transform.
    for (input, expected) in [
        ([1.0, 0.0], [1.0, 0.6]),
        ([0.0, 1.0], [0.0, 0.8]),
        ([1.0, -0.5], [1.0, 0.2]),
    ] {
        let draws = model.generate_correlated_factors(&input).unwrap();
        assert_eq!(draws.len(), 2);
        for (&value, reference) in draws.iter().zip(expected) {
            assert!((value - reference).abs() < 1e-12);
        }
    }

    // generate_correlated_factors with z=[0,0] must return zeros.
    let zeros = model
        .generate_correlated_factors(&[0.0, 0.0])
        .expect("valid draws");
    assert!(zeros[0].abs() < 1e-15);
    assert!(zeros[1].abs() < 1e-15);
}

#[test]
fn test_generate_correlated_factors_with_volatility() {
    let corr = vec![1.0, 0.0, 0.0, 1.0]; // Identity
    let vols = vec![0.2, 0.3];
    let model = LatentMultiFactor::new(vec!["A".into(), "B".into()], 1e-10, vols, corr)
        .expect("identity correlation model should create successfully");

    let factors = model
        .generate_correlated_factors(&[1.0, 1.0])
        .expect("valid draws");

    // With identity correlation: factors = z * vol
    assert!((factors[0] - 0.2).abs() < 1e-10);
    assert!((factors[1] - 0.3).abs() < 1e-10);
}

#[test]
fn checked_multi_factor_inputs() {
    assert!(
        LatentMultiFactor::uncorrelated(vec!["A".into(), "B".into()], 1e-10, vec![0.2]).is_err()
    );
    for bad in [-0.1, f64::NAN, f64::INFINITY] {
        assert!(
            LatentMultiFactor::uncorrelated(vec!["A".into(), "B".into()], 1e-10, vec![0.2, bad])
                .is_err()
        );
    }
    let model =
        LatentMultiFactor::uncorrelated(vec!["A".into(), "B".into()], 1e-10, vec![0.2, 0.3])
            .expect("valid factors");
    assert!(model.generate_correlated_factors(&[1.0]).is_err());
    assert_eq!(
        model
            .generate_correlated_factors(&[1.0, -1.0])
            .expect("valid draws"),
        vec![0.2, -0.3]
    );
}

#[test]
fn test_whole_vector_multi_factor_uses_cholesky_diagonal() {
    let corr = vec![1.0, 0.6, 0.6, 1.0];
    let model = LatentMultiFactor::new(vec!["A".into(), "B".into()], 1e-10, vec![0.2, 0.3], corr)
        .expect("correlated model should create successfully");

    assert!((model.cholesky_factor().get_factor()[3] - 0.8).abs() < 1e-12);
    let factor = LatentFactorKind::Multi(model)
        .generate_correlated_factors(&[0., 2.])
        .unwrap()[1];
    let expected = 0.48;
    assert!((factor - expected).abs() < 1e-10);
}

#[test]
fn credit_loadings_use_the_first_innovation() {
    let clo = LatentTwoFactor::new(0.15, 0.3, -0.2).unwrap();
    // At 25% correlation the first, credit, innovation has loading one half.
    assert_eq!(clo.credit_loadings(0.25).unwrap(), [0.5, 0.]);
    assert_eq!(
        clo.credit_loadings(0.0).expect("zero correlation"),
        [0.0, 0.0]
    );
    for invalid in [-0.01, 1.01, f64::NAN] {
        assert!(clo.credit_loadings(invalid).is_err(), "{invalid} accepted");
    }
}

#[test]
fn second_row_is_the_prepayment_projection_on_the_two_innovations() {
    // With correlation -0.2, half-unit axis probes give -0.1 and
    // sqrt(0.96)/2 = 0.48989794855663561963945681494118 on the standardized
    // second Cholesky row. The row belongs to prepayment in credit-first order.
    let law = LatentFactorSpec::two_factor(1., 1., -0.2)
        .unwrap()
        .build()
        .unwrap();
    let first = law.generate_correlated_factors(&[0.5, 0.]).unwrap();
    let second = law.generate_correlated_factors(&[0., 0.5]).unwrap();
    assert!((first[0] - (-0.1)).abs() <= 1e-15);
    assert!((second[0] - 0.489_897_948_556_635_6).abs() <= 1e-15);
}
