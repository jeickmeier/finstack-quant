//! Tests for the credit migration module.
//!
//! Covers: RatingScale, TransitionMatrix, GeneratorMatrix extraction,
//! matrix exponentiation, Gillespie simulation, and the 7×7 reference matrix.

#[cfg(test)]
mod scale_tests {
    use crate::credit::migration::RatingScale;
    use finstack_quant_core::ErrorKind;

    #[test]
    fn standard_scale_dimensions() {
        let scale = RatingScale::standard();
        assert_eq!(scale.n_states(), 10);
        assert_eq!(scale.default_state(), Some(9));
        assert_eq!(scale.index_of("AAA"), Some(0));
        assert_eq!(scale.index_of("BBB"), Some(3));
        assert_eq!(scale.index_of("D"), Some(9));
        assert_eq!(scale.index_of("XYZ"), None);
        assert_eq!(scale.label_of(0), Some("AAA"));
        assert_eq!(scale.label_of(9), Some("D"));
        assert_eq!(scale.label_of(10), None);
    }

    #[test]
    fn standard_with_nr_scale() {
        let scale = RatingScale::standard_with_nr();
        assert_eq!(scale.n_states(), 11);
        assert_eq!(scale.default_state(), Some(10));
        assert_eq!(scale.index_of("NR"), Some(9));
    }

    #[test]
    fn notched_scale() {
        let scale = RatingScale::notched();
        assert_eq!(scale.n_states(), 22);
        assert_eq!(scale.default_state(), Some(21));
        assert_eq!(scale.index_of("AA+"), Some(1));
    }

    #[test]
    fn custom_scale_without_default_leaves_last_state_unclassified() {
        let scale = RatingScale::custom(
            vec!["A".to_string(), "B".to_string(), "D".to_string()],
            None,
        )
        .unwrap();
        assert_eq!(scale.default_state(), None);
        assert_eq!(scale.index_of("D"), Some(2));
    }

    #[test]
    fn custom_with_explicit_default() {
        let scale = RatingScale::custom(
            vec!["IG".to_string(), "HY".to_string(), "D".to_string()],
            Some("HY"),
        )
        .unwrap();
        assert_eq!(scale.default_state(), Some(1));
    }

    #[test]
    fn insufficient_states_error() {
        let err = RatingScale::custom(vec!["A".to_string()], None).expect_err("too few states");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("at least 2 states"));
    }

    #[test]
    fn duplicate_label_error() {
        let err = RatingScale::custom(vec!["A".to_string(), "A".to_string()], None)
            .expect_err("duplicate label");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("duplicate state label"));
    }

    #[test]
    fn unknown_default_error() {
        let err = RatingScale::custom(vec!["A".to_string(), "B".to_string()], Some("DEFAULT"))
            .expect_err("unknown default");
        assert_eq!(err.kind(), ErrorKind::NotFound);
        assert!(err.to_string().contains("DEFAULT"));
    }
}

#[cfg(test)]
mod matrix_tests {
    use crate::credit::migration::{RatingScale, TransitionMatrix};
    use finstack_quant_core::ErrorKind;

    fn two_state_scale() -> RatingScale {
        RatingScale::custom(vec!["IG".to_string(), "D".to_string()], Some("D")).unwrap()
    }

    #[test]
    fn identity_matrix() {
        let scale = two_state_scale();
        let p = TransitionMatrix::new(scale, &[1.0, 0.0, 0.0, 1.0], 1.0).unwrap();
        assert_eq!(p.probability("IG", "D").unwrap(), 0.0);
        assert_eq!(p.probability("IG", "IG").unwrap(), 1.0);
    }

    #[test]
    fn rejects_negative_entry() {
        let scale = two_state_scale();
        let err =
            TransitionMatrix::new(scale, &[1.1, -0.1, 0.0, 1.0], 1.0).expect_err("negative entry");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("outside"));
    }

    #[test]
    fn rejects_bad_row_sum() {
        let scale = two_state_scale();
        let err =
            TransitionMatrix::new(scale, &[0.9, 0.0, 0.0, 1.0], 1.0).expect_err("bad row sum");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("sums to"));
    }

    #[test]
    fn rejects_non_absorbing_default() {
        let scale = two_state_scale();
        // Default state (D, index 1) row is [0.1, 0.9] — not absorbing.
        let err = TransitionMatrix::new(scale, &[0.9, 0.1, 0.1, 0.9], 1.0)
            .expect_err("non-absorbing default");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("absorbing"));
    }

    #[test]
    fn rejects_invalid_horizon() {
        let scale = two_state_scale();
        let err = TransitionMatrix::new(scale, &[0.9, 0.1, 0.0, 1.0], 0.0)
            .expect_err("zero horizon needs identity");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("horizon"));
        for horizon in [f64::NAN, f64::INFINITY] {
            let err = TransitionMatrix::new(two_state_scale(), &[1.0, 0.0, 0.0, 1.0], horizon)
                .expect_err("non-finite horizon");
            assert_eq!(err.kind(), ErrorKind::Validation);
            assert!(err.to_string().contains("horizon"));
        }
        let err = TransitionMatrix::new(two_state_scale(), &[f64::NAN, 0.0, 0.0, 1.0], 1.0)
            .expect_err("NaN entry");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("outside"));
    }

    #[test]
    fn compose_identity() {
        let scale = two_state_scale();
        let p = TransitionMatrix::new(scale.clone(), &[0.9, 0.1, 0.0, 1.0], 1.0).unwrap();
        let id = TransitionMatrix::new(scale, &[1.0, 0.0, 0.0, 1.0], 1.0).unwrap();
        let composed = p.compose(&id).unwrap();
        assert_eq!(composed.horizon(), 2.0);
        assert!((composed.probability("IG", "IG").unwrap() - 0.9).abs() < 1e-12);
    }

    #[test]
    fn compose_scale_mismatch() {
        let scale_a =
            RatingScale::custom(vec!["A".to_string(), "D".to_string()], Some("D")).unwrap();
        let scale_b =
            RatingScale::custom(vec!["B".to_string(), "D".to_string()], Some("D")).unwrap();
        let p1 = TransitionMatrix::new(scale_a, &[0.9, 0.1, 0.0, 1.0], 1.0).unwrap();
        let p2 = TransitionMatrix::new(scale_b, &[0.9, 0.1, 0.0, 1.0], 1.0).unwrap();
        let err = p1.compose(&p2).expect_err("scale mismatch");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("scale mismatch"));
    }

    #[test]
    fn default_probabilities() {
        let scale = two_state_scale();
        let p = TransitionMatrix::new(scale, &[0.9, 0.1, 0.0, 1.0], 1.0).unwrap();
        assert_eq!(p.row("IG").unwrap(), vec![0.9, 0.1]);
        let dps = p.default_probabilities().unwrap();
        assert!((dps[0] - 0.1).abs() < 1e-12);
        assert!((dps[1] - 1.0).abs() < 1e-12);
    }
}

#[cfg(test)]
mod generator_tests {
    use crate::credit::migration::{GeneratorMatrix, RatingScale, TransitionMatrix, project};

    fn two_state_scale() -> RatingScale {
        RatingScale::custom(vec!["IG".to_string(), "D".to_string()], Some("D")).unwrap()
    }

    #[test]
    fn known_2x2_round_trip() {
        // P = [[0.9, 0.1], [0.0, 1.0]]
        // Q = [[ln(0.9), -ln(0.9)], [0, 0]]
        let scale = two_state_scale();
        let p = TransitionMatrix::new(scale, &[0.9, 0.1, 0.0, 1.0], 1.0).unwrap();
        let r#gen = GeneratorMatrix::from_transition_matrix(
            &p,
            crate::credit::migration::FitMode::DiagonalAdjustment,
            1e-2,
            1e-2,
        )
        .expect("generator extraction should succeed");
        let q_00 = r#gen.intensity("IG", "IG").unwrap();
        let q_01 = r#gen.intensity("IG", "D").unwrap();
        assert!((q_00 - (-0.105_360_515_657_826_28)).abs() < 1e-12);
        assert!((q_01 - 0.105_360_515_657_826_28).abs() < 1e-12);
        assert!(r#gen.intensity("D", "IG").unwrap().abs() < 1e-10);
    }

    #[test]
    fn extraction_annualizes_non_unit_horizons() {
        // Offline exponential survival at 20% annual intensity.
        for (horizon, survival, pd) in [
            (0.5, 0.9048374180359596, 0.09516258196404043),
            (2.0, 0.6703200460356393, 0.32967995396436073),
        ] {
            let annual_lambda = 0.2;
            let scale = two_state_scale();
            let p = TransitionMatrix::new(scale, &[survival, pd, 0.0, 1.0], horizon).unwrap();

            let generator = GeneratorMatrix::from_transition_matrix(
                &p,
                crate::credit::migration::FitMode::DiagonalAdjustment,
                1e-2,
                1e-2,
            )
            .unwrap();
            assert!(
                (generator.exit_rate("IG").unwrap() - annual_lambda).abs() < 1e-10,
                "horizon={horizon}"
            );

            let reconstructed = crate::credit::migration::project(&generator, horizon).unwrap();
            assert!(
                (reconstructed.probability("IG", "D").unwrap() - pd).abs() < 1e-10,
                "horizon={horizon}"
            );
        }
    }

    #[test]
    fn direct_construction_and_accessors() {
        let scale = two_state_scale();
        let lambda = 0.05;
        let r#gen = GeneratorMatrix::new(scale, &[-lambda, lambda, 0.0, 0.0]).unwrap();
        assert!((r#gen.exit_rate("IG").unwrap() - lambda).abs() < 1e-12);
        assert!(r#gen.exit_rate("D").unwrap().abs() < 1e-12);
    }

    #[test]
    fn erlang_chain_recovers_repeated_eigenvalues_without_spurious_migrations() {
        // Independent 50-digit decimal matrix exponential series at 1y and 5y.
        for (rate, q, p, exact_pd) in [
            (
                0.1,
                [
                    -0.1, 0.1, 0.0, 0.0, 0.0, -0.1, 0.1, 0.0, 0.0, 0.0, -0.1, 0.1, 0.0, 0.0, 0.0,
                    0.0,
                ],
                [
                    0.9048374180359596,
                    0.09048374180359596,
                    0.0045241870901797975,
                    0.00015465307026467164,
                    0.0,
                    0.9048374180359596,
                    0.09048374180359596,
                    0.004678840160444469,
                    0.0,
                    0.0,
                    0.9048374180359596,
                    0.09516258196404043,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                ],
                0.014387677966970687,
            ),
            (
                2.0,
                [
                    -2.0, 2.0, 0.0, 0.0, 0.0, -2.0, 2.0, 0.0, 0.0, 0.0, -2.0, 2.0, 0.0, 0.0, 0.0,
                    0.0,
                ],
                [
                    0.1353352832366127,
                    0.2706705664732254,
                    0.2706705664732254,
                    0.32332358381693654,
                    0.0,
                    0.1353352832366127,
                    0.2706705664732254,
                    0.5939941502901619,
                    0.0,
                    0.0,
                    0.1353352832366127,
                    0.8646647167633873,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                ],
                0.9972306042844884,
            ),
            (
                8.0,
                [
                    -8.0, 8.0, 0.0, 0.0, 0.0, -8.0, 8.0, 0.0, 0.0, 0.0, -8.0, 8.0, 0.0, 0.0, 0.0,
                    0.0,
                ],
                [
                    0.00033546262790251185,
                    0.002683701023220095,
                    0.01073480409288038,
                    0.986246032255997,
                    0.0,
                    0.00033546262790251185,
                    0.002683701023220095,
                    0.9969808363488774,
                    0.0,
                    0.0,
                    0.00033546262790251185,
                    0.9996645373720975,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                ],
                0.9999999999999964,
            ),
        ] {
            let scale = RatingScale::custom(
                ["A", "B", "C", "D"].into_iter().map(String::from).collect(),
                None,
            )
            .unwrap();
            let annual = TransitionMatrix::new(scale, &p, 1.0).unwrap();
            let generator = GeneratorMatrix::from_transition_matrix(
                &annual,
                crate::credit::migration::FitMode::DiagonalAdjustment,
                1e-11,
                1e-11,
            )
            .expect("an exact embeddable chain needs no economic regularization");
            for i in 0..4 {
                for j in 0..4 {
                    let expected = q[4 * i + j];
                    assert!(
                        (generator.as_matrix()[(i, j)] - expected).abs() < 1e-10,
                        "rate={rate}, entry=({i},{j})"
                    );
                }
            }
            assert!(generator.fit().unwrap().removed_mass < 1e-10);
            let projected = project(&generator, 5.0).unwrap();
            assert!((projected.probability("A", "D").unwrap() - exact_pd).abs() < 1e-11);
        }
    }

    #[test]
    fn clustered_eigenvalues_preserve_the_source_generator() {
        // Same independent decimal matrix series with clustered exit rates.
        for (rate, gap, q, expected) in [
            (
                0.1,
                1e-13,
                [
                    -0.1,
                    0.1,
                    0.0,
                    0.0,
                    0.0,
                    -0.1000000000001,
                    0.1000000000001,
                    0.0,
                    0.0,
                    0.0,
                    -0.1000000000002,
                    0.1000000000002,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ],
                0.014387677967008594,
            ),
            (
                0.1,
                1e-11,
                [
                    -0.1,
                    0.1,
                    0.0,
                    0.0,
                    0.0,
                    -0.10000000001,
                    0.10000000001,
                    0.0,
                    0.0,
                    0.0,
                    -0.10000000002,
                    0.10000000002,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ],
                0.014387677970761504,
            ),
            (
                0.1,
                1e-08,
                [
                    -0.1,
                    0.1,
                    0.0,
                    0.0,
                    0.0,
                    -0.10000001,
                    0.10000001,
                    0.0,
                    0.0,
                    0.0,
                    -0.10000002,
                    0.10000002,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ],
                0.014387681757787452,
            ),
            (
                2.0,
                1e-13,
                [
                    -2.0,
                    2.0,
                    0.0,
                    0.0,
                    0.0,
                    -2.0000000000001,
                    2.0000000000001,
                    0.0,
                    0.0,
                    0.0,
                    -2.0000000000002,
                    2.0000000000002,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ],
                0.9972306042844895,
            ),
            (
                2.0,
                1e-11,
                [
                    -2.0,
                    2.0,
                    0.0,
                    0.0,
                    0.0,
                    -2.00000000001,
                    2.00000000001,
                    0.0,
                    0.0,
                    0.0,
                    -2.00000000002,
                    2.00000000002,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ],
                0.997230604284602,
            ),
            (
                2.0,
                1e-08,
                [
                    -2.0,
                    2.0,
                    0.0,
                    0.0,
                    0.0,
                    -2.00000001,
                    2.00000001,
                    0.0,
                    0.0,
                    0.0,
                    -2.00000002,
                    2.00000002,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ],
                0.9972306043979883,
            ),
        ] {
            let scale = RatingScale::custom(
                ["A", "B", "C", "D"].into_iter().map(String::from).collect(),
                None,
            )
            .unwrap();
            let source = GeneratorMatrix::new(scale, &q).unwrap();
            let annual = project(&source, 1.0).unwrap();
            let recovered = GeneratorMatrix::from_transition_matrix(
                &annual,
                crate::credit::migration::FitMode::DiagonalAdjustment,
                1e-11,
                1e-11,
            )
            .expect("clustered positive eigenvalues must remain accurate");
            for i in 0..4 {
                for j in 0..4 {
                    assert!(
                        (recovered.as_matrix()[(i, j)] - source.as_matrix()[(i, j)]).abs() < 1e-10,
                        "rate={rate}, gap={gap}, entry=({i},{j})"
                    );
                }
            }
            let actual = project(&recovered, 5.0).unwrap();
            assert!((actual.probability("A", "D").unwrap() - expected).abs() < 1e-11);
        }
    }

    #[test]
    fn extraction_rejects_invalid_tolerances() {
        let matrix = TransitionMatrix::new(two_state_scale(), &[0.9, 0.1, 0.0, 1.0], 1.0).unwrap();
        for tolerance in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1] {
            let err = GeneratorMatrix::from_transition_matrix(
                &matrix,
                crate::credit::migration::FitMode::DiagonalAdjustment,
                tolerance,
                tolerance,
            )
            .expect_err("invalid tolerance");
            assert_eq!(err.kind(), finstack_quant_core::ErrorKind::Validation);
            assert!(err.to_string().contains("tolerance"));
        }
    }

    #[test]
    fn direct_construction_rejects_non_finite_entries() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let err = GeneratorMatrix::new(two_state_scale(), &[value, 0.1, 0.0, 0.0])
                .expect_err("non-finite entry");
            assert_eq!(err.kind(), finstack_quant_core::ErrorKind::Validation);
            assert!(err.to_string().contains("outside"));
        }
    }

    #[test]
    fn rejects_positive_diagonal() {
        // Diagonal must be ≤ 0
        let scale = two_state_scale();
        let err =
            GeneratorMatrix::new(scale, &[0.05, 0.0, 0.0, -0.05]).expect_err("positive diagonal");
        assert_eq!(err.kind(), finstack_quant_core::ErrorKind::Validation);
        assert!(err.to_string().contains("outside"));
    }

    #[test]
    fn rejects_bad_row_sum() {
        let scale = two_state_scale();
        let err = GeneratorMatrix::new(scale, &[-0.1, 0.05, 0.0, 0.0]).expect_err("bad row sum");
        assert_eq!(err.kind(), finstack_quant_core::ErrorKind::Validation);
        assert!(err.to_string().contains("sums to"));
    }

    #[test]
    fn from_transition_matrix_rejects_negative_eigenvalue() {
        let scale = RatingScale::custom(
            vec!["A".to_string(), "B".to_string(), "D".to_string()],
            None,
        )
        .unwrap();
        #[rustfmt::skip]
        let p = TransitionMatrix::new(
            scale,
            &[
                0.0, 1.0, 0.0,
                1.0, 0.0, 0.0,
                0.0, 0.0, 1.0,
            ],
            1.0,
        )
        .expect("valid stochastic matrix with absorbing default");

        let err = GeneratorMatrix::from_transition_matrix(
            &p,
            crate::credit::migration::FitMode::DiagonalAdjustment,
            1e-2,
            1e-2,
        )
        .expect_err("negative eigenvalue has no real generator");
        assert_eq!(err.kind(), finstack_quant_core::ErrorKind::Computation);
        assert!(err.to_string().contains("non-positive"));
    }

    #[test]
    fn kreinin_sidenius_clamps_negative_intensity_and_reports_its_magnitude() {
        // 3-state downgrade chain with distinct eigenvalues (0.90, 0.85, 1):
        // A can only reach D through B over one period, so log(P) has a
        // negative (A, D) entry (≈ −0.009), forcing K-S clamping.
        let scale = RatingScale::custom(
            vec!["A".to_string(), "B".to_string(), "D".to_string()],
            None,
        )
        .unwrap();
        #[rustfmt::skip]
        let data = &[
            0.90, 0.10, 0.00,
            0.00, 0.85, 0.15,
            0.00, 0.00, 1.00,
        ];
        let p = TransitionMatrix::new(scale, data, 1.0).unwrap();
        // The principal log has a negative A-to-D intensity. Independent
        // budgets below bind on the correction and projection respectively.
        use crate::credit::migration::FitMode;
        assert!(
            GeneratorMatrix::from_transition_matrix(&p, FitMode::StrictPrincipal, 0.05, 0.05)
                .is_err()
        );
        assert!(
            GeneratorMatrix::from_transition_matrix(&p, FitMode::DiagonalAdjustment, 0.01, 0.05)
                .is_err()
        );
        assert!(
            GeneratorMatrix::from_transition_matrix(&p, FitMode::DiagonalAdjustment, 0.05, 0.01)
                .is_err()
        );
        let error = GeneratorMatrix::from_transition_matrix(
            &p,
            crate::credit::migration::FitMode::DiagonalAdjustment,
            1e-2,
            1e-2,
        )
        .expect_err("1% tolerance rejects the regularization error");
        assert!(error.to_string().contains("exceeds tolerance"));
        let r#gen = GeneratorMatrix::from_transition_matrix(
            &p,
            crate::credit::migration::FitMode::DiagonalAdjustment,
            5e-2,
            5e-2,
        )
        .expect("generator extraction should succeed");

        // The divided difference of log gives Q_AB. Row sums of the
        // uncorrected log vanish, so −Q_AD = Q_AB + log(P_AA).
        let q_ab = 0.11431682767989725;
        let removed = 0.008956312022070964;
        assert_eq!(r#gen.intensity("A", "D").unwrap(), 0.0);
        assert!((r#gen.intensity("A", "B").unwrap() - q_ab).abs() < 1e-12);
        assert!((r#gen.fit().unwrap().correction - 0.017_912_624_044_141_928).abs() < 1e-12);
        assert!((r#gen.fit().unwrap().removed_mass - removed).abs() < 1e-12);
        // 60-digit Decimal matrix exponential of the regularized chain.
        assert!((r#gen.fit().unwrap().residual - 0.016_950_839_546_071_63).abs() < 1e-12);
    }

    /// A supplied generator makes no in-sample fit claims.
    #[test]
    fn direct_construction_has_no_fit_claims() {
        let scale = two_state_scale();
        let r#gen = GeneratorMatrix::new(scale, &[-0.05, 0.05, 0.0, 0.0]).unwrap();
        assert!(r#gen.fit().is_none());
    }
}

#[cfg(test)]
mod projection_tests {
    use crate::credit::migration::{GeneratorMatrix, RatingScale, TransitionMatrix, project};

    fn two_state_gen() -> (RatingScale, GeneratorMatrix) {
        let scale =
            RatingScale::custom(vec!["IG".to_string(), "D".to_string()], Some("D")).unwrap();
        let r#gen = GeneratorMatrix::new(scale.clone(), &[-0.05, 0.05, 0.0, 0.0]).unwrap();
        (scale, r#gen)
    }

    // Decimal exponential survival for 5% annual intensity. Matrix
    // exponentiation and composition should agree to binary64 roundoff.
    fn assert_probabilities(p: &TransitionMatrix, expected: [[f64; 2]; 2]) {
        assert_eq!(p.n_states(), 2);
        for (i, row) in expected.into_iter().enumerate() {
            for (j, target) in row.into_iter().enumerate() {
                let value = p.probability_by_index(i, j).unwrap();
                assert!(
                    value >= 0.0 && (value - target).abs() < 1e-12,
                    "({i}, {j}): {value} vs {target}"
                );
            }
        }
    }

    #[test]
    fn supplied_rows_are_never_tolerance_repaired() {
        let (scale, generator) = two_state_gen();
        assert!(TransitionMatrix::new(scale.clone(), &[1.0, 1e-14, 0.0, 1.0], 1.0).is_err());
        assert!(TransitionMatrix::new(scale.clone(), &[1.0, 0.0, 1e-30, 1.0], 1.0).is_err());
        assert!(
            GeneratorMatrix::new(scale.clone(), &[-0.1, 0.10000000000000002, 0.0, 0.0]).is_err()
        );
        assert!(GeneratorMatrix::new(scale.clone(), &[-0.1, 0.1, 1e-30, -1e-30]).is_err());
        let identity = TransitionMatrix::new(scale, &[1.0, 0.0, 0.0, 1.0], 0.0).unwrap();
        assert!(
            GeneratorMatrix::from_transition_matrix(
                &identity,
                crate::credit::migration::FitMode::StrictPrincipal,
                0.0,
                0.0
            )
            .is_err()
        );
        assert!(project(&generator, 1e30).is_err());
    }

    #[test]
    fn exp_at_zero_returns_identity() {
        let (_, r#gen) = two_state_gen();
        assert_eq!(
            project(&r#gen, 0.0).unwrap().to_rows(),
            vec![vec![1.0, 0.0], vec![0.0, 1.0]]
        );
        let p = project(&r#gen, 1e-10).unwrap();
        assert_probabilities(&p, [[0.999_999_999_995, 4.9999999999875e-12], [0.0, 1.0]]);
    }

    #[test]
    fn semi_group_property() {
        let (_, r#gen) = two_state_gen();
        let ps = project(&r#gen, 1.0).unwrap();
        let pt = project(&r#gen, 2.0).unwrap();
        let p3 = project(&r#gen, 3.0).unwrap();
        let composed = ps.compose(&pt).unwrap();
        assert_probabilities(
            &ps,
            [
                [0.951_229_424_500_714, 0.048_770_575_499_285_99],
                [0.0, 1.0],
            ],
        );
        assert_probabilities(
            &pt,
            [
                [0.904_837_418_035_959_6, 0.095_162_581_964_040_43],
                [0.0, 1.0],
            ],
        );
        let expected = [
            [0.860_707_976_425_057_8, 0.139_292_023_574_942_2],
            [0.0, 1.0],
        ];
        assert_probabilities(&p3, expected);
        assert_probabilities(&composed, expected);
    }

    #[test]
    fn row_stochastic_output() {
        let (_, r#gen) = two_state_gen();
        let p = project(&r#gen, 5.0).unwrap();
        assert_probabilities(
            &p,
            [
                [0.778_800_783_071_404_9, 0.221_199_216_928_595_12],
                [0.0, 1.0],
            ],
        );
    }

    #[test]
    fn all_entries_non_negative() {
        let (_, r#gen) = two_state_gen();
        let p = project(&r#gen, 10.0).unwrap();
        assert_probabilities(
            &p,
            [
                [0.606_530_659_712_633_4, 0.393_469_340_287_366_6],
                [0.0, 1.0],
            ],
        );
    }
}

#[cfg(test)]
mod simulation_tests {
    use crate::credit::migration::{GeneratorMatrix, MigrationSimulator, RatingScale};

    fn two_state_gen() -> GeneratorMatrix {
        let scale =
            RatingScale::custom(vec!["IG".to_string(), "D".to_string()], Some("D")).unwrap();
        GeneratorMatrix::new(scale, &[-0.1, 0.1, 0.0, 0.0]).unwrap()
    }

    #[test]
    fn a_positive_exit_has_no_floor_and_censored_holds_consume_work() {
        let scale = RatingScale::custom(vec!["A".into(), "B".into()], None).unwrap();
        let q = GeneratorMatrix::new(scale, &[-1e-20, 1e-20, 0.0, 0.0]).unwrap();
        let sim = MigrationSimulator::new(q, 1.0).unwrap();
        assert!(sim.simulate(0, 1, 7, 0, 1).is_err());
        let paths = sim.simulate(0, 1, 7, 0, 2).unwrap();
        assert_eq!(paths.default_frequency(), None);
        assert_eq!(paths[0].transitions(), &[(0.0, 0)]);
        assert!(paths[0].state_at(-0.01).is_err());
        assert!(paths[0].label_at(f64::NAN).is_err());
        assert!(paths[0].state_at(1.01).is_err());
        let other = sim.simulate(1, 1, 7, 0, 1).unwrap();
        assert!(
            crate::credit::migration::default_frequency(&[paths[0].clone(), other[0].clone()])
                .is_err()
        );
    }

    // NumPy PCG64 seed 7, stream 0 gives k = 926431355615560. A
    // 100-digit Decimal log at that midpoint rounds to 0.23030549233130096.
    // At 9% the binary64 holding time is exactly this horizon. Multiplying
    // it back by the rate rounds down and would incorrectly censor the jump.
    #[test]
    fn a_represented_jump_at_the_horizon_is_included() {
        let scale = RatingScale::custom(vec!["IG".into(), "D".into()], Some("D")).unwrap();
        let q = GeneratorMatrix::new(scale, &[-0.09, 0.09, 0.0, 0.0]).unwrap();
        let sim = MigrationSimulator::new(q, 2.5589499147922328).unwrap();
        let paths = sim.simulate(0, 1, 7, 0, 2).unwrap();
        assert_eq!(paths[0].default_time(), Some(2.5589499147922328));
        assert_eq!(paths[0].state_at(2.5589499147922328).unwrap(), 1);
        let matrix = sim.simulated_transition_matrix(1, 7, 0, 3).unwrap();
        assert_eq!(
            matrix.sample().unwrap().terminal_counts,
            vec![vec![0, 1], vec![0, 1]]
        );
    }

    #[test]
    fn zero_duration_and_initial_default_consume_no_draws() {
        let sim = MigrationSimulator::new(two_state_gen(), 0.0).unwrap();
        let paths = sim.simulate(1, 1, 7, 42, 1).unwrap();
        assert_eq!(paths[0].default_time(), Some(0.0));
        assert_eq!(paths.default_frequency(), Some(1.0));
        let matrix = sim.simulated_transition_matrix(2, 7, 42, 4).unwrap();
        assert_eq!(
            matrix.sample().unwrap().terminal_counts,
            vec![vec![2, 0], vec![0, 2]]
        );
        assert_eq!(matrix.row_correction(), Some(0.0));
        assert!(sim.simulate(0, 0, 7, 42, 1).is_err());
        assert!(sim.simulated_transition_matrix(2, 7, 42, 3).is_err());
    }

    #[test]
    fn simulator_rejects_non_finite_horizons() {
        for horizon in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(MigrationSimulator::new(two_state_gen(), horizon).is_err());
        }
    }

    #[test]
    fn absorbing_state_stays_put() {
        let r#gen = two_state_gen();
        let sim = MigrationSimulator::new(r#gen, 10.0).unwrap();
        // Start from D (index 1), which is absorbing.
        let paths = sim.simulate(1, 100, 42, 0, 1000000).unwrap();
        for path in &paths {
            assert_eq!(path.n_transitions(), 0);
            assert_eq!(path.state_at(10.0).unwrap(), 1);
        }
    }

    #[test]
    fn deterministic_seed_reproducible() {
        let r#gen = two_state_gen();
        let sim = MigrationSimulator::new(r#gen, 5.0).unwrap();
        let paths1 = sim.simulate(0, 10, 99, 0, 1000000).unwrap();
        let paths2 = sim.simulate(0, 10, 99, 0, 1000000).unwrap();
        for (p1, p2) in paths1.iter().zip(paths2.iter()) {
            assert_eq!(p1.transitions(), p2.transitions());
        }
    }

    // NumPy PCG64, raw seed 7 and stream 0, with open 52-bit midpoint inverse-CDF waiting
    // times and one destination draw per realized jump. None means that
    // the path survives 20 years. Allow only libm log rounding in years.
    #[test]
    fn seeded_migration_matches_pcg_event_sequence() {
        let sim = MigrationSimulator::new(two_state_gen(), 20.0).unwrap();
        let paths = sim.simulate(0, 64, 7, 0, 1000000).unwrap();
        let expected = [
            Some(2.3030549233130095),
            Some(0.19463932037245038),
            Some(17.754036431409165),
            Some(17.417391819847296),
            Some(7.217803495950042),
            Some(1.4456676454803723),
            Some(5.234810353556292),
            Some(8.562499911425075),
            Some(10.531569026746856),
            Some(1.8336168234228793),
            Some(8.277375342832682),
            Some(4.004875191164108),
            Some(8.764606239606895),
            Some(14.432162444735308),
            Some(16.763463263268424),
            None,
            Some(9.687101701108553),
            None,
            Some(2.726415594653185),
            Some(12.739346401799036),
            None,
            None,
            Some(0.4558198462655115),
            None,
            Some(4.397760726665612),
            Some(3.584164753539996),
            Some(4.025121728157839),
            Some(4.326544227944397),
            Some(10.263766670493647),
            Some(15.958594347652241),
            Some(8.76219368939634),
            None,
            Some(2.1292511113620924),
            Some(2.557279791004659),
            Some(6.9025881304604075),
            Some(1.8136889017626983),
            None,
            Some(19.082357942036676),
            Some(0.1894116241933153),
            Some(13.556838921224914),
            Some(9.604154152860946),
            Some(3.637147981285889),
            Some(14.229373512313181),
            Some(8.808149173978489),
            Some(12.233990563051904),
            Some(7.9487968238108415),
            Some(11.90226550173159),
            Some(15.079378991782486),
            Some(3.2749411897330836),
            Some(5.290162485527878),
            Some(19.98978579432711),
            Some(5.232667255792075),
            Some(1.4231302375734463),
            Some(0.07179547685442844),
            Some(7.624925149506061),
            Some(7.895640441804083),
            Some(6.74505882459638),
            None,
            None,
            None,
            Some(3.0191984149555804),
            Some(1.0957205624350141),
            Some(1.011815684347851),
            Some(11.940523003450158),
        ];
        assert_eq!(paths.len(), expected.len());
        for (index, (path, reference)) in paths.iter().zip(expected).enumerate() {
            match reference {
                Some(time) => {
                    let events = path.transitions();
                    assert_eq!(events.len(), 2);
                    assert_eq!(events[0], (0.0, 0));
                    let (actual, state) = events[1];
                    assert_eq!(state, 1);
                    assert!(
                        (actual - time).abs() < 1e-12,
                        "path {index}: {actual} vs {time}"
                    );
                    assert!((path.default_time().expect("observed default") - time).abs() < 1e-12);
                }
                None => {
                    assert_eq!(path.transitions(), &[(0.0, 0)]);
                    assert_eq!(path.default_time(), None);
                }
            }
        }
        assert_eq!(paths.default_frequency(), Some(0.84375));
        let empirical = sim.simulated_transition_matrix(200, 7, 0, 1000000).unwrap();
        assert_eq!(
            empirical.to_rows(),
            vec![vec![0.115, 0.885], vec![0.0, 1.0]]
        );
    }

    #[test]
    fn simulator_rejects_invalid_state_and_zero_empirical_paths() {
        let sim = MigrationSimulator::new(two_state_gen(), 1.0).unwrap();
        assert!(sim.simulate(2, 1, 7, 0, 1000000).is_err());
        assert!(sim.simulated_transition_matrix(0, 7, 0, 1000000).is_err());
    }

    #[test]
    fn convergence_to_analytical() {
        // P(1) for lambda=0.1: P(IG→D) = 1 - exp(-0.1) ≈ 0.09516
        let r#gen = two_state_gen();
        let sim = MigrationSimulator::new(r#gen, 1.0).unwrap();
        let emp = sim
            .simulated_transition_matrix(100_000, 12345, 0, 1000000)
            .unwrap();
        let empirical_pd = emp.probability_by_index(0, 1).unwrap();
        let analytical_pd = 0.09516258196404043;
        assert!(
            (empirical_pd - analytical_pd).abs() < 0.005,
            "empirical PD {empirical_pd:.4} too far from analytical {analytical_pd:.4}"
        );
    }

    #[test]
    fn default_time_recorded() {
        let r#gen = two_state_gen();
        let sim = MigrationSimulator::new(r#gen, 20.0).unwrap();
        let paths = sim.simulate(0, 1000, 7, 0, 1000000).unwrap();
        // Offline PCG64 reference for the same 20-year generator.
        assert_eq!(paths.default_frequency(), Some(0.855));
    }
}

#[cfg(test)]
mod reference_matrix_tests {
    use crate::credit::migration::{GeneratorMatrix, RatingScale, TransitionMatrix, project};

    /// 7×7 annual transition matrix from the design spec.
    fn reference_matrix() -> (RatingScale, TransitionMatrix) {
        let labels = vec!["AAA", "AA", "A", "BBB", "BB", "B", "D"]
            .into_iter()
            .map(String::from)
            .collect();
        let scale = RatingScale::custom(labels, Some("D")).unwrap();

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
        let p = TransitionMatrix::new(scale.clone(), &data, 1.0).unwrap();
        (scale, p)
    }

    #[test]
    fn reference_matrix_constructs() {
        let (_scale, p) = reference_matrix();
        assert_eq!(p.n_states(), 7);
    }

    // Independent 60-digit Decimal log(I + X) series, Kreinin–Sidenius
    // regularization and exponential power series. Allow for binary64
    // matrix decomposition and exponentiation in production.
    fn assert_reference(matrix: &nalgebra::DMatrix<f64>, csv: &str) {
        assert_eq!(matrix.shape(), (7, 7));
        assert_eq!(csv.lines().count(), 7);
        for (i, row) in csv.lines().enumerate() {
            assert_eq!(row.split(',').count(), 7);
            for (j, field) in row.split(',').enumerate() {
                let target = field.parse::<f64>().expect("reference matrix entry");
                let value = matrix[(i, j)];
                assert!(
                    (value - target).abs() < 1e-11,
                    "({i}, {j}): {value} vs {target}"
                );
            }
        }
    }

    #[test]
    fn generator_extraction_succeeds() {
        let (_scale, p) = reference_matrix();
        let r#gen = GeneratorMatrix::from_transition_matrix(
            &p,
            crate::credit::migration::FitMode::DiagonalAdjustment,
            1e-2,
            1e-2,
        )
        .expect("generator extraction of reference matrix should succeed");
        assert_reference(r#gen.as_matrix(), include_str!("fixtures/generator.csv"));
    }

    #[test]
    fn six_month_projection() {
        let (_scale, p) = reference_matrix();
        let r#gen = GeneratorMatrix::from_transition_matrix(
            &p,
            crate::credit::migration::FitMode::DiagonalAdjustment,
            1e-2,
            1e-2,
        )
        .unwrap();
        let p_half = project(&r#gen, 0.5).unwrap();
        assert_reference(p_half.as_matrix(), include_str!("fixtures/six_month.csv"));
        assert!(p_half.as_matrix().iter().all(|value| *value >= 0.0));
    }

    #[test]
    fn five_year_projection() {
        let (_scale, p) = reference_matrix();
        let r#gen = GeneratorMatrix::from_transition_matrix(
            &p,
            crate::credit::migration::FitMode::DiagonalAdjustment,
            1e-2,
            1e-2,
        )
        .unwrap();
        let p5 = project(&r#gen, 5.0).unwrap();
        let pd_bbb = p5.probability_by_index(3, 6).unwrap();
        assert!((pd_bbb - 0.031_675_708_546_385_545).abs() < 1e-11);
    }

    #[test]
    fn semi_group_7x7() {
        let (_scale, p) = reference_matrix();
        let r#gen = GeneratorMatrix::from_transition_matrix(
            &p,
            crate::credit::migration::FitMode::DiagonalAdjustment,
            1e-2,
            1e-2,
        )
        .unwrap();
        let p1 = project(&r#gen, 1.0).unwrap();
        let p2 = project(&r#gen, 2.0).unwrap();
        let p3 = project(&r#gen, 3.0).unwrap();
        let composed = p1.compose(&p2).unwrap();
        let expected = include_str!("fixtures/three_year.csv");
        assert_reference(p3.as_matrix(), expected);
        assert_reference(composed.as_matrix(), expected);
    }
}

#[cfg(test)]
mod serde_invariant_tests {
    use crate::credit::migration::{GeneratorMatrix, RatingPath, RatingScale, TransitionMatrix};

    fn scale() -> RatingScale {
        RatingScale::custom(vec!["A".to_string(), "D".to_string()], Some("D")).expect("scale")
    }

    #[test]
    fn malformed_migration_types_fail_deserialization() {
        let scale = scale();
        let matrix =
            TransitionMatrix::new(scale.clone(), &[0.9, 0.1, 0.0, 1.0], 1.0).expect("matrix");
        let mut matrix_json = serde_json::to_value(&matrix).expect("serialize matrix");
        matrix_json["horizon"] = serde_json::json!(0.0);
        assert!(serde_json::from_value::<TransitionMatrix>(matrix_json).is_err());
        let mut non_stochastic_json = serde_json::to_value(&matrix).expect("serialize matrix");
        non_stochastic_json["rows"] = serde_json::json!([[0.8, 0.1], [0.0, 1.0]]);
        assert!(serde_json::from_value::<TransitionMatrix>(non_stochastic_json).is_err());

        let mut scale_json = serde_json::to_value(&scale).expect("serialize scale");
        scale_json["labels"] = serde_json::json!(["A", "A"]);
        assert!(serde_json::from_value::<RatingScale>(scale_json).is_err());

        let generator = GeneratorMatrix::new(scale, &[-0.1, 0.1, 0.0, 0.0]).expect("generator");
        let mut generator_json = serde_json::to_value(&generator).expect("serialize generator");
        generator_json["regularization_l1"] = serde_json::json!(-1.0);
        assert!(serde_json::from_value::<GeneratorMatrix>(generator_json).is_err());
        let mut invalid_generator_json =
            serde_json::to_value(&generator).expect("serialize generator");
        invalid_generator_json["rows"] = serde_json::json!([[-0.1, 0.1], [-0.1, 0.1]]);
        assert!(serde_json::from_value::<GeneratorMatrix>(invalid_generator_json).is_err());
    }

    #[test]
    fn generator_round_trip_retains_only_verified_matrix_state() {
        let matrix = TransitionMatrix::new(scale(), &[0.9, 0.1, 0.0, 1.0], 1.0).expect("matrix");
        let generator = GeneratorMatrix::from_transition_matrix(
            &matrix,
            crate::credit::migration::FitMode::DiagonalAdjustment,
            0.1,
            0.1,
        )
        .expect("generator");
        let json = serde_json::to_string(&generator).expect("serialize");
        let restored: GeneratorMatrix = serde_json::from_str(&json).expect("deserialize");
        assert!(generator.fit().is_some());
        assert!(restored.fit().is_none());
        assert_eq!(restored.to_rows(), generator.to_rows());
    }

    #[test]
    fn serialized_paths_reject_invalid_time_and_state_sequences() {
        let valid = serde_json::json!({
            "transitions": [[0.0, 0], [0.5, 1]],
            "horizon": 1.0,
            "scale": scale(),
        });
        let path: RatingPath = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(path.state_at(0.25).unwrap(), 0);
        assert_eq!(path.state_at(0.5).unwrap(), 1);
        assert_eq!(path.default_time(), Some(0.5));
        let restored: RatingPath =
            serde_json::from_str(&serde_json::to_string(&path).unwrap()).unwrap();
        assert_eq!(restored.transitions(), path.transitions());

        for events in [
            serde_json::json!([]),
            serde_json::json!([[0.1, 0]]),
            serde_json::json!([[0.0, 0], [2.0, 1]]),
            serde_json::json!([[0.0, 0], [-0.1, 1]]),
            serde_json::json!([[0.0, 0], [0.0, 1]]),
            serde_json::json!([[0.0, 0], [0.5, 0]]),
            serde_json::json!([[0.0, 0], [0.5, 0], [0.25, 1]]),
            serde_json::json!([[0.0, 2]]),
            serde_json::json!([[0.0, 0], [0.5, 2]]),
            serde_json::json!([[0.0, 1], [0.5, 0]]),
            serde_json::json!([[0.0, 0], [0.25, 1], [0.5, 0]]),
        ] {
            let mut malformed = valid.clone();
            malformed["transitions"] = events;
            assert!(
                serde_json::from_value::<RatingPath>(malformed.clone()).is_err(),
                "accepted malformed path: {malformed}"
            );
        }
        for horizon in [0.0, -1.0] {
            let mut malformed = valid.clone();
            malformed["horizon"] = serde_json::json!(horizon);
            assert!(serde_json::from_value::<RatingPath>(malformed).is_err());
        }
    }
}

#[cfg(test)]
mod labeled_matrix_tests {
    use crate::credit::migration::{RatingScale, TransitionMatrix};
    use finstack_quant_core::ErrorKind;

    #[test]
    fn labeled_matrix_preserves_probabilities_and_designated_default() {
        let labels = vec!["IG".into(), "HY".into(), "Loss".into()];
        let data = [0.90, 0.08, 0.02, 0.10, 0.80, 0.10, 0.0, 0.0, 1.0];
        let scale = RatingScale::custom(labels.clone(), Some("Loss")).unwrap();
        let matrix = TransitionMatrix::from_labeled(&labels, &labels, &data, 1.0, scale)
            .expect("valid labels");
        assert_eq!(matrix.scale().labels(), labels);
        assert_eq!(matrix.scale().default_state(), Some(2));
        assert_eq!(matrix.probability("IG", "HY").expect("known labels"), 0.08);
        assert_eq!(
            matrix.to_rows(),
            vec![
                vec![0.90, 0.08, 0.02],
                vec![0.10, 0.80, 0.10],
                vec![0.0, 0.0, 1.0]
            ]
        );
        let explicit =
            TransitionMatrix::from_labeled(&labels, &labels, &data, 1.0, matrix.scale().clone())
                .expect("matching scale");
        assert_eq!(explicit.to_rows(), matrix.to_rows());
    }

    #[test]
    fn labeled_matrix_rejects_every_label_order_mismatch() {
        let labels = vec!["A".into(), "B".into(), "D".into()];
        let scale = RatingScale::custom(labels.clone(), Some("D")).unwrap();
        let permuted = vec!["B".into(), "A".into(), "D".into()];
        let data = [0.90, 0.08, 0.02, 0.10, 0.80, 0.10, 0.0, 0.0, 1.0];
        let err = TransitionMatrix::from_labeled(&labels, &permuted, &data, 1.0, scale.clone())
            .expect_err("permuted columns");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("scale mismatch"));
        let err = TransitionMatrix::from_labeled(&permuted, &permuted, &data, 1.0, scale.clone())
            .expect_err("permuted scale");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("scale mismatch"));
        let short = vec!["A".into(), "D".into()];
        let err = TransitionMatrix::from_labeled(
            &short,
            &short,
            &[0.9, 0.1, 0.0, 1.0],
            1.0,
            scale.clone(),
        )
        .expect_err("short scale");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("scale mismatch"));
        let duplicate = vec!["A".into(), "A".into(), "D".into()];
        let err = TransitionMatrix::from_labeled(&duplicate, &duplicate, &data, 1.0, scale.clone())
            .expect_err("duplicate labels");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("scale mismatch"));
        assert!(
            TransitionMatrix::from_labeled(&labels, &labels, &data[..8], 1.0, scale.clone())
                .is_err()
        );
        assert!(
            TransitionMatrix::from_labeled(&labels, &labels, &data, f64::NAN, scale.clone())
                .is_err()
        );
        let mut nonabsorbing = data;
        nonabsorbing[6] = 0.1;
        nonabsorbing[8] = 0.9;
        let err = TransitionMatrix::from_labeled(&labels, &labels, &nonabsorbing, 1.0, scale)
            .expect_err("non-absorbing default");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("absorbing"));
    }
}
