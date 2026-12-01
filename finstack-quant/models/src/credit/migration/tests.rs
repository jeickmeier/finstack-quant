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
    fn custom_scale_default_is_last() {
        let scale = RatingScale::custom(
            vec!["A".to_string(), "B".to_string(), "D".to_string()],
            None,
        )
        .unwrap();
        assert_eq!(scale.default_state(), Some(2));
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

    #[test]
    fn warf_standard_scale() {
        let scale = RatingScale::standard();
        assert_eq!(scale.warf("AAA").unwrap(), 1.0);
        assert_eq!(scale.warf("BBB").unwrap(), 360.0);
        assert_eq!(scale.warf("B").unwrap(), 2720.0);
        assert_eq!(scale.warf("D").unwrap(), 10000.0);
    }

    #[test]
    fn warf_notched_scale() {
        let scale = RatingScale::notched();
        assert_eq!(scale.warf("AA+").unwrap(), 10.0);
        assert_eq!(scale.warf("BBB-").unwrap(), 610.0);
        assert_eq!(scale.warf("B+").unwrap(), 2220.0);
        assert_eq!(scale.warf("CCC-").unwrap(), 8070.0);
    }

    #[test]
    fn warf_unknown_label() {
        let scale = RatingScale::standard();
        let err = scale.warf("XYZ").expect_err("unknown label");
        assert_eq!(err.kind(), ErrorKind::NotFound);
        assert!(err.to_string().contains("XYZ"));
    }

    #[test]
    fn warf_unparseable_label() {
        let scale = RatingScale::custom(
            vec!["IG".to_string(), "HY".to_string(), "D".to_string()],
            None,
        )
        .unwrap();
        let err = scale.warf("IG").expect_err("no WARF factor");
        assert_eq!(err.kind(), ErrorKind::NotFound);
        assert!(err.to_string().contains("WARF"));
        assert_eq!(scale.warf("D").unwrap(), 10000.0);
    }

    #[test]
    fn rating_from_warf_exact() {
        let scale = RatingScale::standard();
        assert_eq!(scale.rating_from_warf(1.0).unwrap(), "AAA");
        assert_eq!(scale.rating_from_warf(360.0).unwrap(), "BBB");
        assert_eq!(scale.rating_from_warf(2720.0).unwrap(), "B");
    }

    #[test]
    fn rating_from_warf_nearest() {
        let scale = RatingScale::standard();
        // 400 is between BBB (360) and BB (1350) — closer to BBB
        assert_eq!(scale.rating_from_warf(400.0).unwrap(), "BBB");
        // 1000 is between BBB (360) and BB (1350) — closer to BB
        assert_eq!(scale.rating_from_warf(1000.0).unwrap(), "BB");
    }

    #[test]
    fn rating_from_warf_notched() {
        let scale = RatingScale::notched();
        assert_eq!(scale.rating_from_warf(260.0).unwrap(), "BBB+");
        assert_eq!(scale.rating_from_warf(500.0).unwrap(), "BBB-");
    }

    #[test]
    fn rating_from_warf_no_valid_labels() {
        let scale = RatingScale::custom(vec!["IG".to_string(), "HY".to_string()], None).unwrap();
        let err = scale
            .rating_from_warf(100.0)
            .expect_err("no known WARF factors");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("WARF"));
    }

    #[test]
    fn rating_from_warf_rejects_non_finite_values() {
        let scale = RatingScale::standard();
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(scale.rating_from_warf(invalid).is_err());
        }
    }
}

#[cfg(test)]
mod matrix_tests {
    use crate::credit::migration::{RatingScale, TransitionMatrix};
    use finstack_quant_core::ErrorKind;

    fn two_state_scale() -> RatingScale {
        RatingScale::custom(vec!["IG".to_string(), "D".to_string()], None).unwrap()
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
        let err =
            TransitionMatrix::new(scale, &[1.0, 0.0, 0.0, 1.0], 0.0).expect_err("zero horizon");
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
        let _p = TransitionMatrix::new(scale, &[1.0, 0.0, 0.0, 1.0], 0.0);
        // identity has invalid horizon 0 so build it manually
        let id = TransitionMatrix {
            data: nalgebra::DMatrix::identity(2, 2),
            horizon: 0.0,
            scale: p.scale().clone(),
        };
        let composed = p.compose(&id).unwrap();
        assert!((composed.probability("IG", "IG").unwrap() - 0.9).abs() < 1e-12);
    }

    #[test]
    fn compose_scale_mismatch() {
        let scale_a = RatingScale::custom(vec!["A".to_string(), "D".to_string()], None).unwrap();
        let scale_b = RatingScale::custom(vec!["B".to_string(), "D".to_string()], None).unwrap();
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
        let dps = p.default_probabilities().unwrap();
        assert!((dps[0] - 0.1).abs() < 1e-12);
        assert!((dps[1] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn row_accessor() {
        let scale = two_state_scale();
        let p = TransitionMatrix::new(scale, &[0.9, 0.1, 0.0, 1.0], 1.0).unwrap();
        let row = p.row("IG").unwrap();
        assert_eq!(row, vec![0.9, 0.1]);
    }
}

#[cfg(test)]
mod generator_tests {
    use crate::credit::migration::{GeneratorMatrix, RatingScale, TransitionMatrix, project};

    fn two_state_scale() -> RatingScale {
        RatingScale::custom(vec!["IG".to_string(), "D".to_string()], None).unwrap()
    }

    #[test]
    fn known_2x2_round_trip() {
        // P = [[0.9, 0.1], [0.0, 1.0]]
        // Q = [[ln(0.9), -ln(0.9)], [0, 0]]
        let scale = two_state_scale();
        let p = TransitionMatrix::new(scale, &[0.9, 0.1, 0.0, 1.0], 1.0).unwrap();
        let r#gen = GeneratorMatrix::from_transition_matrix(&p, None)
            .expect("generator extraction should succeed");
        let q_00 = r#gen.intensity("IG", "IG").unwrap();
        let q_01 = r#gen.intensity("IG", "D").unwrap();
        let expected = 0.9_f64.ln();
        assert!(
            (q_00 - expected).abs() < 1e-8,
            "q_00 = {q_00}, expected {expected}"
        );
        assert!(
            (q_01 + expected).abs() < 1e-8,
            "q_01 = {q_01}, expected {}",
            -expected
        );
        assert!(r#gen.intensity("D", "IG").unwrap().abs() < 1e-10);
    }

    #[test]
    fn extraction_annualizes_non_unit_horizons() {
        for horizon in [0.5_f64, 2.0] {
            let annual_lambda = 0.20_f64;
            let survival = (-annual_lambda * horizon).exp();
            let scale = two_state_scale();
            let p = TransitionMatrix::new(scale, &[survival, 1.0 - survival, 0.0, 1.0], horizon)
                .unwrap();

            let generator = GeneratorMatrix::from_transition_matrix(&p, None).unwrap();
            assert!(
                (generator.exit_rate("IG").unwrap() - annual_lambda).abs() < 1e-10,
                "horizon={horizon}"
            );

            let reconstructed = crate::credit::migration::project(&generator, horizon).unwrap();
            assert!(
                (reconstructed.probability("IG", "D").unwrap() - (1.0 - survival)).abs() < 1e-10,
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
        for rate in [0.1_f64, 2.0, 8.0] {
            let scale = RatingScale::custom(
                ["A", "B", "C", "D"].into_iter().map(String::from).collect(),
                None,
            )
            .unwrap();
            let survival = (-rate).exp();
            // Exact annual P for A -> B -> C -> D with identical exit rates.
            let annual = TransitionMatrix::new(
                scale,
                &[
                    survival,
                    survival * rate,
                    survival * rate * rate / 2.0,
                    1.0 - survival * (1.0 + rate + rate * rate / 2.0),
                    0.0,
                    survival,
                    survival * rate,
                    1.0 - survival * (1.0 + rate),
                    0.0,
                    0.0,
                    survival,
                    1.0 - survival,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                ],
                1.0,
            )
            .unwrap();
            let generator = GeneratorMatrix::from_transition_matrix(&annual, Some(1e-11))
                .expect("an exact embeddable chain needs no economic regularization");
            for i in 0..4 {
                for j in 0..4 {
                    let expected = if i == 3 {
                        0.0
                    } else if i == j {
                        -rate
                    } else if j == i + 1 {
                        rate
                    } else {
                        0.0
                    };
                    assert!(
                        (generator.as_matrix()[(i, j)] - expected).abs() < 1e-10,
                        "rate={rate}, entry=({i},{j})"
                    );
                }
            }
            assert!(generator.regularization_l1() < 1e-10);
            let projected = project(&generator, 5.0).unwrap();
            let rt = rate * 5.0;
            let exact_pd = 1.0 - (-rt).exp() * (1.0 + rt + rt * rt / 2.0);
            assert!((projected.probability("A", "D").unwrap() - exact_pd).abs() < 1e-11);
        }
    }

    #[test]
    fn clustered_eigenvalues_preserve_the_source_generator() {
        for gap in [1e-13_f64, 1e-11, 1e-8] {
            for rate in [0.1_f64, 2.0] {
                let scale = RatingScale::custom(
                    ["A", "B", "C", "D"].into_iter().map(String::from).collect(),
                    None,
                )
                .unwrap();
                let second_rate = rate + gap;
                let third_rate = rate + 2.0 * gap;
                let source = GeneratorMatrix::new(
                    scale,
                    &[
                        -rate,
                        rate,
                        0.0,
                        0.0,
                        0.0,
                        -second_rate,
                        second_rate,
                        0.0,
                        0.0,
                        0.0,
                        -third_rate,
                        third_rate,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                    ],
                )
                .unwrap();
                let annual = project(&source, 1.0).unwrap();
                let recovered = GeneratorMatrix::from_transition_matrix(&annual, Some(1e-11))
                    .expect("clustered positive eigenvalues must remain accurate");
                for i in 0..4 {
                    for j in 0..4 {
                        assert!(
                            (recovered.as_matrix()[(i, j)] - source.as_matrix()[(i, j)]).abs()
                                < 1e-10,
                            "rate={rate}, gap={gap}, entry=({i},{j})"
                        );
                    }
                }
                let expected = project(&source, 5.0).unwrap();
                let actual = project(&recovered, 5.0).unwrap();
                assert!(
                    (actual.probability("A", "D").unwrap()
                        - expected.probability("A", "D").unwrap())
                    .abs()
                        < 1e-11
                );
            }
        }
    }

    #[test]
    fn extraction_rejects_invalid_tolerances() {
        let matrix = TransitionMatrix::new(two_state_scale(), &[0.9, 0.1, 0.0, 1.0], 1.0).unwrap();
        for tolerance in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1] {
            let err = GeneratorMatrix::from_transition_matrix(&matrix, Some(tolerance))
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
    fn rejects_positive_off_diagonal() {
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
    fn kreinin_sidenius_correction() {
        // The correction should clamp small negative off-diagonals and produce
        // a valid generator.
        let scale = two_state_scale();
        let p = TransitionMatrix::new(scale, &[0.9, 0.1, 0.0, 1.0], 1.0).unwrap();
        // Should succeed even if raw log has a tiny negative off-diagonal.
        GeneratorMatrix::from_transition_matrix(&p, None)
            .expect("Kreinin-Sidenius should produce valid generator");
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

        let err = GeneratorMatrix::from_transition_matrix(&p, None)
            .expect_err("negative eigenvalue has no real generator");
        assert_eq!(err.kind(), finstack_quant_core::ErrorKind::Computation);
        assert!(err.to_string().contains("non-positive"));
    }

    /// Policy-visibility stamping : a matrix
    /// whose log requires Kreinin-Sidenius clamping must report non-zero
    /// `regularization_l1`, and the round-trip error must be stamped.
    #[test]
    fn regularization_and_round_trip_error_are_stamped() {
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
        // K-S clamping perturbs the generator enough that the round-trip
        // error (~0.022) exceeds the default 1e-2 tolerance — exactly the
        // distortion the stamps make visible. Use a loosened tolerance to
        // obtain the regularized generator and inspect the stamps.
        let r#gen = GeneratorMatrix::from_transition_matrix(&p, Some(5e-2))
            .expect("generator extraction should succeed");

        assert!(
            r#gen.regularization_l1() > 0.0,
            "K-S clamping occurred but regularization_l1 = {}",
            r#gen.regularization_l1()
        );
        assert!(
            r#gen.round_trip_error() > 0.0 && r#gen.round_trip_error() <= 5e-2,
            "round-trip error must be stamped and within the requested \
             tolerance: {}",
            r#gen.round_trip_error()
        );
    }

    /// Directly constructed generators are unregularized: both stamps are zero.
    #[test]
    fn direct_construction_stamps_zero_regularization() {
        let scale = two_state_scale();
        let r#gen = GeneratorMatrix::new(scale, &[-0.05, 0.05, 0.0, 0.0]).unwrap();
        assert_eq!(r#gen.regularization_l1(), 0.0);
        assert_eq!(r#gen.round_trip_error(), 0.0);
    }
}

#[cfg(test)]
mod projection_tests {
    use crate::credit::migration::{GeneratorMatrix, RatingScale, project};

    fn two_state_gen() -> (RatingScale, GeneratorMatrix) {
        let scale = RatingScale::custom(vec!["IG".to_string(), "D".to_string()], None).unwrap();
        let r#gen = GeneratorMatrix::new(scale.clone(), &[-0.05, 0.05, 0.0, 0.0]).unwrap();
        (scale, r#gen)
    }

    #[test]
    fn exp_at_zero_approaches_identity() {
        // Use a very small t instead of 0 (which is invalid).
        let (_, r#gen) = two_state_gen();
        let p = project(&r#gen, 1e-10).unwrap();
        assert!((p.probability_by_index(0, 0).unwrap() - 1.0).abs() < 1e-6);
        assert!(p.probability_by_index(0, 1).unwrap() < 1e-6);
    }

    #[test]
    fn semi_group_property() {
        // P(s+t) ≈ P(s) · P(t)
        let (_, r#gen) = two_state_gen();
        let ps = project(&r#gen, 1.0).unwrap();
        let pt = project(&r#gen, 2.0).unwrap();
        let p3 = project(&r#gen, 3.0).unwrap();
        let composed = ps.compose(&pt).unwrap();
        for i in 0..2 {
            for j in 0..2 {
                let diff = (composed.probability_by_index(i, j).unwrap()
                    - p3.probability_by_index(i, j).unwrap())
                .abs();
                assert!(
                    diff < 1e-8,
                    "semi-group property failed at ({i},{j}): diff={diff}"
                );
            }
        }
    }

    #[test]
    fn row_stochastic_output() {
        let (_, r#gen) = two_state_gen();
        let p = project(&r#gen, 5.0).unwrap();
        for i in 0..2 {
            let sum: f64 = (0..2).map(|j| p.probability_by_index(i, j).unwrap()).sum();
            assert!((sum - 1.0).abs() < 1e-10);
        }
    }

    #[test]
    fn all_entries_non_negative() {
        let (_, r#gen) = two_state_gen();
        let p = project(&r#gen, 10.0).unwrap();
        for i in 0..2 {
            for j in 0..2 {
                assert!(p.probability_by_index(i, j).unwrap() >= 0.0);
            }
        }
    }
}

#[cfg(test)]
mod simulation_tests {
    use crate::credit::migration::{GeneratorMatrix, MigrationSimulator, RatingScale};

    fn two_state_gen() -> GeneratorMatrix {
        let scale = RatingScale::custom(vec!["IG".to_string(), "D".to_string()], None).unwrap();
        GeneratorMatrix::new(scale, &[-0.1, 0.1, 0.0, 0.0]).unwrap()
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
        let paths = sim.simulate(1, 100, 42).unwrap();
        for path in &paths {
            assert_eq!(path.n_transitions(), 0);
            assert_eq!(path.state_at(10.0), 1);
        }
    }

    #[test]
    fn deterministic_seed_reproducible() {
        let r#gen = two_state_gen();
        let sim = MigrationSimulator::new(r#gen, 5.0).unwrap();
        let paths1 = sim.simulate(0, 10, 99).unwrap();
        let paths2 = sim.simulate(0, 10, 99).unwrap();
        for (p1, p2) in paths1.iter().zip(paths2.iter()) {
            assert_eq!(p1.transitions(), p2.transitions());
        }
    }

    /// FNV-1a over 64-bit words: an exact fingerprint of a simulated stream.
    fn fingerprint(words: impl IntoIterator<Item = u64>) -> u64 {
        words.into_iter().fold(0xcbf2_9ce4_8422_2325, |hash, word| {
            (hash ^ word).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }

    /// Independent two-state reference uses the integer PCG XSL-RR recurrence,
    /// an exponential waiting time, and a destination draw only for realized jumps.
    #[test]
    fn seeded_migration_matches_pcg_event_sequence() {
        let sim = MigrationSimulator::new(two_state_gen(), 20.0).unwrap();
        let paths = sim.simulate(0, 64, 7).unwrap();
        // Round event times to 1e-10 year for portability across libm builds.
        let events = fingerprint(paths.iter().flat_map(|path| {
            path.transitions()
                .iter()
                .flat_map(|&(time, state)| [(time * 1e10).round() as u64, state as u64])
        }));
        assert_eq!(events, 0xfce15ee4ba5815f5);
        let empirical = sim.empirical_matrix(200, 7).unwrap();
        assert_eq!(
            empirical.to_rows(),
            vec![vec![33.0 / 200.0, 167.0 / 200.0], vec![0.0, 1.0]]
        );
    }

    #[test]
    fn simulator_rejects_invalid_state_and_zero_empirical_paths() {
        let sim = MigrationSimulator::new(two_state_gen(), 1.0).unwrap();
        assert!(sim.simulate(2, 1, 7).is_err());
        assert!(sim.empirical_matrix(0, 7).is_err());
    }

    #[test]
    fn convergence_to_analytical() {
        // P(1) for lambda=0.1: P(IG→D) = 1 - exp(-0.1) ≈ 0.09516
        let r#gen = two_state_gen();
        let sim = MigrationSimulator::new(r#gen, 1.0).unwrap();
        let emp = sim.empirical_matrix(100_000, 12345).unwrap();
        let empirical_pd = emp.probability_by_index(0, 1).unwrap();
        let analytical_pd = 1.0 - (-0.1_f64).exp();
        assert!(
            (empirical_pd - analytical_pd).abs() < 0.005,
            "empirical PD {empirical_pd:.4} too far from analytical {analytical_pd:.4}"
        );
    }

    #[test]
    fn default_time_recorded() {
        let r#gen = two_state_gen();
        let sim = MigrationSimulator::new(r#gen, 20.0).unwrap();
        let paths = sim.simulate(0, 1000, 7).unwrap();
        let defaults: usize = paths.iter().filter(|p| p.defaulted()).count();
        // With lambda=0.1, P(default within 20y) = 1 - exp(-2) ≈ 0.865
        assert!(
            defaults > 700,
            "expected >700/1000 defaults, got {defaults}"
        );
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
        let p = TransitionMatrix::new(scale.clone(), &data, 1.0).unwrap();
        (scale, p)
    }

    #[test]
    fn reference_matrix_constructs() {
        let (_scale, p) = reference_matrix();
        assert_eq!(p.n_states(), 7);
    }

    #[test]
    fn generator_extraction_succeeds() {
        let (_scale, p) = reference_matrix();
        let r#gen = GeneratorMatrix::from_transition_matrix(&p, None)
            .expect("generator extraction of reference matrix should succeed");
        // All diagonal entries should be ≤ 0 and off-diagonal ≥ 0.
        for i in 0..7 {
            assert!(
                r#gen.as_matrix()[(i, i)] <= 0.0,
                "diagonal ({i},{i}) must be ≤ 0"
            );
            for j in 0..7 {
                if j != i {
                    assert!(
                        r#gen.as_matrix()[(i, j)] >= -1e-10,
                        "off-diagonal ({i},{j}) = {} must be ≥ 0",
                        r#gen.as_matrix()[(i, j)]
                    );
                }
            }
        }
    }

    #[test]
    fn six_month_projection() {
        let (_scale, p) = reference_matrix();
        let r#gen = GeneratorMatrix::from_transition_matrix(&p, None).unwrap();
        let p_half = project(&r#gen, 0.5).unwrap();
        // Row sums = 1, all entries ≥ 0.
        for i in 0..7 {
            let sum: f64 = (0..7)
                .map(|j| p_half.probability_by_index(i, j).unwrap())
                .sum();
            assert!((sum - 1.0).abs() < 1e-8, "row {i} sum = {sum}");
            for j in 0..7 {
                assert!(p_half.probability_by_index(i, j).unwrap() >= 0.0);
            }
        }
        // Default state is still absorbing.
        assert!((p_half.probability_by_index(6, 6).unwrap() - 1.0).abs() < 1e-10);
    }

    #[test]
    fn five_year_projection() {
        let (_scale, p) = reference_matrix();
        let r#gen = GeneratorMatrix::from_transition_matrix(&p, None).unwrap();
        let p5 = project(&r#gen, 5.0).unwrap();
        // Cumulative default PD for BBB (index 3) over 5y should be material.
        let pd_bbb = p5.probability_by_index(3, 6).unwrap();
        assert!(pd_bbb > 0.01, "5y BBB PD = {pd_bbb:.4} is too low");
        assert!(
            pd_bbb < 0.20,
            "5y BBB PD = {pd_bbb:.4} is surprisingly high"
        );
    }

    #[test]
    fn semi_group_7x7() {
        let (_scale, p) = reference_matrix();
        let r#gen = GeneratorMatrix::from_transition_matrix(&p, None).unwrap();
        let p1 = project(&r#gen, 1.0).unwrap();
        let p2 = project(&r#gen, 2.0).unwrap();
        let p3 = project(&r#gen, 3.0).unwrap();
        let composed = p1.compose(&p2).unwrap();
        for i in 0..7 {
            for j in 0..7 {
                let diff = (composed.probability_by_index(i, j).unwrap()
                    - p3.probability_by_index(i, j).unwrap())
                .abs();
                assert!(diff < 1e-6, "semi-group ({i},{j}): diff={diff}");
            }
        }
    }
}

#[cfg(test)]
mod serde_invariant_tests {
    use crate::credit::migration::{GeneratorMatrix, RatingPath, RatingScale, TransitionMatrix};

    fn scale() -> RatingScale {
        RatingScale::custom(vec!["A".to_string(), "D".to_string()], None).expect("scale")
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
        non_stochastic_json["data"] = serde_json::to_value(nalgebra::DMatrix::from_row_slice(
            2,
            2,
            &[0.8, 0.1, 0.0, 1.0],
        ))
        .expect("serialize invalid matrix");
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
        invalid_generator_json["data"] = serde_json::to_value(nalgebra::DMatrix::from_row_slice(
            2,
            2,
            &[-0.1, 0.1, -0.1, 0.1],
        ))
        .expect("serialize invalid generator");
        assert!(serde_json::from_value::<GeneratorMatrix>(invalid_generator_json).is_err());
    }

    #[test]
    fn generator_round_trip_retains_diagnostics() {
        let matrix = TransitionMatrix::new(scale(), &[0.9, 0.1, 0.0, 1.0], 1.0).expect("matrix");
        let generator =
            GeneratorMatrix::from_transition_matrix(&matrix, Some(0.1)).expect("generator");
        let json = serde_json::to_string(&generator).expect("serialize");
        let restored: GeneratorMatrix = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(
            restored.regularization_l1().to_bits(),
            generator.regularization_l1().to_bits()
        );
        assert!(
            (restored.round_trip_error() - generator.round_trip_error()).abs() < 1e-15,
            "round-trip diagnostic changed during serde"
        );
    }

    #[test]
    fn serialized_paths_reject_invalid_time_and_state_sequences() {
        let valid = serde_json::json!({
            "transitions": [[0.0, 0], [0.5, 1]],
            "horizon": 1.0,
            "scale": scale(),
        });
        let path: RatingPath = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(path.state_at(0.25), 0);
        assert_eq!(path.state_at(0.5), 1);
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
    fn labeled_matrix_preserves_probabilities_and_infers_last_absorbing_state() {
        let labels = vec!["IG".into(), "HY".into(), "Loss".into()];
        let data = [0.90, 0.08, 0.02, 0.10, 0.80, 0.10, 0.0, 0.0, 1.0];
        let matrix = TransitionMatrix::from_labeled(&labels, &labels, &data, 1.0, None)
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
        let explicit = TransitionMatrix::from_labeled(
            &labels,
            &labels,
            &data,
            1.0,
            Some(matrix.scale().clone()),
        )
        .expect("matching scale");
        assert_eq!(explicit.to_rows(), matrix.to_rows());
    }

    #[test]
    fn labeled_matrix_rejects_every_label_order_mismatch() {
        let labels = vec!["A".into(), "B".into(), "D".into()];
        let permuted = vec!["B".into(), "A".into(), "D".into()];
        let data = [0.90, 0.08, 0.02, 0.10, 0.80, 0.10, 0.0, 0.0, 1.0];
        let err = TransitionMatrix::from_labeled(&labels, &permuted, &data, 1.0, None)
            .expect_err("permuted columns");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("scale mismatch"));
        let scale = RatingScale::custom(labels.clone(), None).expect("scale");
        let err = TransitionMatrix::from_labeled(&permuted, &permuted, &data, 1.0, Some(scale))
            .expect_err("permuted scale");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("scale mismatch"));
        let short = vec!["A".into(), "D".into()];
        let scale = RatingScale::custom(labels.clone(), None).expect("full scale");
        let err =
            TransitionMatrix::from_labeled(&short, &short, &[0.9, 0.1, 0.0, 1.0], 1.0, Some(scale))
                .expect_err("short scale");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("scale mismatch"));
        let duplicate = vec!["A".into(), "A".into(), "D".into()];
        let err = TransitionMatrix::from_labeled(&duplicate, &duplicate, &data, 1.0, None)
            .expect_err("duplicate labels");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("duplicate state label"));
        assert!(TransitionMatrix::from_labeled(&labels, &labels, &data[..8], 1.0, None).is_err());
        assert!(TransitionMatrix::from_labeled(&labels, &labels, &data, f64::NAN, None).is_err());
        let mut nonabsorbing = data;
        nonabsorbing[6] = 0.1;
        nonabsorbing[8] = 0.9;
        let err = TransitionMatrix::from_labeled(&labels, &labels, &nonabsorbing, 1.0, None)
            .expect_err("non-absorbing default");
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("absorbing"));
    }
}
