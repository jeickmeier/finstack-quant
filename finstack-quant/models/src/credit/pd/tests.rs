//! Tests for PD calibration, term structure, and master scale.

#[cfg(test)]
mod calibration_tests {
    use finstack_quant_core::Error;

    use crate::credit::pd::{PdCycleParams, pit_to_ttc, ttc_to_pit};

    /// PiT/TtC round-trip: converting TtC -> PiT -> TtC should recover the original.
    #[test]
    fn round_trip_consistency() {
        let params = PdCycleParams {
            asset_correlation: 0.20,
            cycle_index: -1.5,
        };
        let pd_ttc = 0.02;
        let pd_pit = ttc_to_pit(pd_ttc, &params).unwrap();
        let recovered = pit_to_ttc(pd_pit, &params).unwrap();
        assert!(
            (recovered - pd_ttc).abs() < 1e-10,
            "Round-trip failed: original={}, recovered={}",
            pd_ttc,
            recovered
        );
    }

    /// z = 0 with round-trip: ttc -> pit -> ttc recovers original at z=0.
    ///
    /// Note: z=0 does NOT imply PiT == TtC in the single-factor model
    /// (that only holds when rho=0). But the round-trip property holds
    /// for any z value.
    #[test]
    fn neutral_cycle_round_trip() {
        let params = PdCycleParams {
            asset_correlation: 0.20,
            cycle_index: 0.0,
        };
        let pd_ttc = 0.03;
        let pd_pit = ttc_to_pit(pd_ttc, &params).unwrap();
        let recovered = pit_to_ttc(pd_pit, &params).unwrap();
        assert!(
            (recovered - pd_ttc).abs() < 1e-10,
            "z=0 round-trip failed: original={}, recovered={}",
            pd_ttc,
            recovered
        );
    }

    /// z < 0 (downturn) => PiT > TtC.
    #[test]
    fn downturn_increases_pd() {
        let params = PdCycleParams {
            asset_correlation: 0.20,
            cycle_index: -2.0,
        };
        let pd_ttc = 0.02;
        let pd_pit = ttc_to_pit(pd_ttc, &params).unwrap();
        assert!(
            pd_pit > pd_ttc,
            "Downturn should increase PD: pit={}, ttc={}",
            pd_pit,
            pd_ttc
        );
    }

    /// z > 0 (benign) => PiT < TtC.
    #[test]
    fn benign_decreases_pd() {
        let params = PdCycleParams {
            asset_correlation: 0.20,
            cycle_index: 1.5,
        };
        let pd_ttc = 0.05;
        let pd_pit = ttc_to_pit(pd_ttc, &params).unwrap();
        assert!(
            pd_pit < pd_ttc,
            "Benign conditions should decrease PD: pit={}, ttc={}",
            pd_pit,
            pd_ttc
        );
    }

    #[test]
    fn cycle_conversion_preserves_low_probabilities() {
        let params = PdCycleParams {
            asset_correlation: 0.20,
            cycle_index: 1.5,
        };
        let raw = ttc_to_pit(0.0001, &params).unwrap();

        assert!(raw > 0.0 && raw < 0.0001);
        assert!((pit_to_ttc(raw, &params).unwrap() - 0.0001).abs() < 1e-12);
    }

    /// PD output is always in (0, 1).
    #[test]
    fn output_in_valid_range() {
        let params = PdCycleParams {
            asset_correlation: 0.15,
            cycle_index: -3.0,
        };
        let pd_pit = ttc_to_pit(0.01, &params).unwrap();
        assert!(pd_pit > 0.0 && pd_pit < 1.0, "pd_pit={}", pd_pit);

        let pd_ttc = pit_to_ttc(0.99, &params).unwrap();
        assert!(pd_ttc > 0.0 && pd_ttc < 1.0, "pd_ttc={}", pd_ttc);
    }

    /// Multiple correlation values and round-trips.
    #[test]
    fn various_correlations() {
        for &rho in &[0.05, 0.12, 0.20, 0.24, 0.50, 0.90] {
            let params = PdCycleParams {
                asset_correlation: rho,
                cycle_index: -1.0,
            };
            let pd = 0.05;
            let pit = ttc_to_pit(pd, &params).unwrap();
            let recovered = pit_to_ttc(pit, &params).unwrap();
            assert!(
                (recovered - pd).abs() < 1e-8,
                "rho={}: original={}, recovered={}",
                rho,
                pd,
                recovered
            );
        }
    }

    #[test]
    fn validate_before_identity_and_preserve_declared_endpoints() {
        let mut params = PdCycleParams {
            asset_correlation: 0.2,
            cycle_index: 100.0,
        };
        for convert in [ttc_to_pit, pit_to_ttc] {
            assert_eq!(convert(0.0, &params).unwrap(), 0.0);
            assert_eq!(convert(1.0, &params).unwrap(), 1.0);
            assert!(matches!(convert(0.5, &params), Err(Error::Computation(_))));
            for bad in [-0.5, 1.5, f64::NAN] {
                assert!(matches!(convert(bad, &params), Err(Error::Validation(_))));
            }
            params.asset_correlation = 0.0;
            assert_eq!(convert(0.125, &params).unwrap(), 0.125);
            for bad in [-0.01, 1.0, f64::NAN] {
                params.asset_correlation = bad;
                assert!(matches!(convert(0.0, &params), Err(Error::Validation(_))));
            }
            params.asset_correlation = 0.2;
        }
    }

    #[test]
    fn factor_zero_is_the_conditional_median() {
        // Gaussian CDF worksheet, 2% TTC and 15% variance share at z=0.
        let params = PdCycleParams {
            asset_correlation: 0.15,
            cycle_index: 0.0,
        };
        let actual = ttc_to_pit(0.02, &params).unwrap();
        assert!((actual - 0.012953484965745471).abs() < 1e-12);
    }

    #[test]
    fn reject_non_finite_cycle_index() {
        for cycle_index in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let params = PdCycleParams {
                asset_correlation: 0.20,
                cycle_index,
            };
            assert!(matches!(
                ttc_to_pit(0.05, &params),
                Err(Error::Validation(ref msg)) if msg.contains("non-finite")
            ));
            assert!(matches!(
                pit_to_ttc(0.05, &params),
                Err(Error::Validation(ref msg)) if msg.contains("non-finite")
            ));
        }
    }
}

#[cfg(test)]
mod central_tendency_tests {
    use finstack_quant_core::Error;

    use crate::credit::pd::central_tendency;

    #[test]
    fn single_year() {
        let result = central_tendency(&[0.03]).unwrap();
        assert!((result - 0.03).abs() < 1e-12);
    }

    #[test]
    fn arithmetic_mean() {
        // Arithmetic mean per Basel IRB / EBA GL/2017/16 (long-run average
        // default rate); previously pinned the geometric mean 0.02
        // (see  Major — credit).
        let result = central_tendency(&[0.01, 0.04]).unwrap();
        assert!(
            (result - 0.025).abs() < 1e-12,
            "expected=0.025, got={}",
            result
        );
    }

    #[test]
    fn zero_rate_years_are_included() {
        // Zero-default years are valid observations in the arithmetic
        // long-run average (previously rejected under the geometric mean;
        // see ).
        let result = central_tendency(&[0.0, 0.0, 0.0]).unwrap();
        assert!(result.abs() < 1e-15);

        let result = central_tendency(&[0.0, 0.02, 0.04]).unwrap();
        assert!((result - 0.02).abs() < 1e-12, "got={}", result);
    }

    #[test]
    fn interior_mean_cannot_collapse_to_an_endpoint() {
        for rates in [[0.0, f64::from_bits(1)], [1.0, 0.9999999999999999]] {
            assert!(matches!(
                central_tendency(&rates),
                Err(Error::Computation(_))
            ));
        }
    }

    #[test]
    fn empty_input() {
        assert!(matches!(
            central_tendency(&[]),
            Err(Error::Validation(ref msg)) if msg.contains("empty input")
        ));
    }

    #[test]
    fn out_of_range() {
        assert!(matches!(
            central_tendency(&[0.5, 1.5]),
            Err(Error::Validation(ref msg)) if msg.contains("outside [0, 1]")
        ));
        assert!(matches!(
            central_tendency(&[-0.1, 0.5]),
            Err(Error::Validation(ref msg)) if msg.contains("outside [0, 1]")
        ));
    }
}

#[cfg(test)]
mod master_scale_tests {
    use finstack_quant_core::Error;

    use crate::credit::pd::{MasterScale, MasterScaleGrade};

    #[test]
    fn sp_assumptions_mapping() {
        let scale =
            serde_json::from_str::<MasterScale>(include_str!("../../../tests/data/pd_scale.json"))
                .expect("explicit scale");
        assert_eq!(scale.n_grades(), 8);

        // AAA: PD <= 0.0001
        let aaa = scale.map_pd(0.00005, "corporate_1y_default_ttc").unwrap();
        assert_eq!(aaa.grade, "AAA");
        assert_eq!(aaa.grade_index, 0);

        // BBB: PD <= 0.005
        let bbb = scale.map_pd(0.0015, "corporate_1y_default_ttc").unwrap();
        assert_eq!(bbb.grade, "BBB");
        assert_eq!(bbb.grade_index, 3);

        // B: PD <= 0.07
        let b = scale.map_pd(0.05, "corporate_1y_default_ttc").unwrap();
        assert_eq!(b.grade, "B");
        assert_eq!(b.grade_index, 5);

        // CC/C: PD > 0.25
        let ccc_plus = scale.map_pd(0.30, "corporate_1y_default_ttc").unwrap();
        assert_eq!(ccc_plus.grade, "CC/C");
        assert_eq!(ccc_plus.grade_index, 7);
    }

    #[test]
    fn moodys_assumptions_mapping() {
        let scale = serde_json::from_str::<MasterScale>(include_str!(
            "../../../tests/data/pd_scale_b.json"
        ))
        .expect("explicit scale");
        assert_eq!(scale.n_grades(), 8);

        let baa = scale.map_pd(0.003, "corporate_1y_default_ttc").unwrap();
        assert_eq!(baa.grade, "Baa");
    }

    #[test]
    fn pd_at_unit_maps_to_worst_grade() {
        let scale =
            serde_json::from_str::<MasterScale>(include_str!("../../../tests/data/pd_scale.json"))
                .expect("explicit scale");
        let result = scale.map_pd(1.0, "corporate_1y_default_ttc").unwrap();
        assert_eq!(result.grade, "CC/C");
        assert_eq!(result.grade_index, 7);
    }

    #[test]
    fn pd_outside_unit_interval_is_rejected() {
        let scale =
            serde_json::from_str::<MasterScale>(include_str!("../../../tests/data/pd_scale.json"))
                .expect("explicit scale");
        for bad in [-0.1, 1.5, 5.0] {
            assert!(matches!(
                scale.map_pd(bad,"corporate_1y_default_ttc"),
                Err(Error::Validation(ref msg))
                    if msg.contains("outside [0, 1]") && msg.contains(&bad.to_string())
            ));
        }
    }

    #[test]
    fn pd_at_boundary() {
        let scale =
            serde_json::from_str::<MasterScale>(include_str!("../../../tests/data/pd_scale.json"))
                .expect("explicit scale");
        // Exactly at AAA upper boundary (0.0001)
        let result = scale.map_pd(0.0001, "corporate_1y_default_ttc").unwrap();
        assert_eq!(result.grade, "AAA");

        // Just above AAA boundary
        let result = scale.map_pd(0.00011, "corporate_1y_default_ttc").unwrap();
        assert_eq!(result.grade, "AA");
    }

    #[test]
    fn custom_scale() {
        let grades = vec![
            MasterScaleGrade {
                label: "Good".to_owned(),
                upper_pd: 0.01,
                central_pd: 0.005,
            },
            MasterScaleGrade {
                label: "Medium".to_owned(),
                upper_pd: 0.10,
                central_pd: 0.05,
            },
            MasterScaleGrade {
                label: "Bad".to_owned(),
                upper_pd: 1.0,
                central_pd: 0.50,
            },
        ];
        let scale =
            MasterScale::new(super::snapshot(), "corporate_1y_default_ttc".into(), grades).unwrap();
        assert_eq!(scale.n_grades(), 3);
        assert_eq!(
            scale
                .map_pd(0.005, "corporate_1y_default_ttc")
                .unwrap()
                .grade,
            "Good"
        );
        assert_eq!(
            scale
                .map_pd(0.05, "corporate_1y_default_ttc")
                .unwrap()
                .grade,
            "Medium"
        );
        assert_eq!(
            scale
                .map_pd(0.80, "corporate_1y_default_ttc")
                .unwrap()
                .grade,
            "Bad"
        );
    }

    #[test]
    fn empty_grades_fails() {
        assert!(matches!(
            MasterScale::new(super::snapshot(),"corporate_1y_default_ttc".into(),vec![]),
            Err(Error::Validation(ref msg)) if msg.contains("empty input")
        ));
    }

    #[test]
    fn unsorted_grades_fails() {
        let grades = vec![
            MasterScaleGrade {
                label: "B".to_owned(),
                upper_pd: 0.10,
                central_pd: 0.05,
            },
            MasterScaleGrade {
                label: "A".to_owned(),
                upper_pd: 0.01,
                central_pd: 0.005,
            },
        ];
        assert!(matches!(
            MasterScale::new(super::snapshot(),"corporate_1y_default_ttc".into(),grades),
            Err(Error::Validation(ref msg)) if msg.contains("ascending upper_pd")
        ));
    }

    #[test]
    fn grades_accessor() {
        let scale =
            serde_json::from_str::<MasterScale>(include_str!("../../../tests/data/pd_scale.json"))
                .expect("explicit scale");
        let grades = scale.grades();
        assert_eq!(grades.len(), 8);
        assert_eq!(grades[0].label, "AAA");
        assert_eq!(grades[7].label, "CC/C");
    }

    /// A NaN PD previously fell through
    /// every comparison and silently mapped to the worst grade; it must now
    /// be a validation error.
    #[test]
    fn map_pd_rejects_non_finite() {
        let scale =
            serde_json::from_str::<MasterScale>(include_str!("../../../tests/data/pd_scale.json"))
                .expect("explicit scale");
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(matches!(
                scale.map_pd(bad,"corporate_1y_default_ttc"),
                Err(Error::Validation(ref msg)) if msg.contains("non-finite")
            ));
        }
    }
}

#[cfg(test)]
mod serde_invariant_tests {
    use crate::credit::pd::{MasterScale, MasterScaleGrade};

    #[test]
    fn bands_are_complete_and_representatives_classify_in_their_own_rows() {
        let grade = |label: &str, upper_pd, central_pd| MasterScaleGrade {
            label: label.into(),
            upper_pd,
            central_pd,
        };
        let first = grade(" A ", 0.25, 0.0);
        for invalid in [
            grade("B", 0.99, 0.5),
            grade("B", 1.0, 0.25),
            grade("a", 1.0, 0.5),
            grade(" NR ", 1.0, 0.5),
        ] {
            assert!(
                MasterScale::new(
                    super::snapshot(),
                    "corporate_1y_default_ttc".into(),
                    vec![first.clone(), invalid]
                )
                .is_err()
            );
        }
        let scale = MasterScale::new(
            super::snapshot(),
            "corporate_1y_default_ttc".into(),
            vec![first, grade("B", 1.0, 1.0)],
        )
        .unwrap();
        assert_eq!(
            scale
                .map_pd(0.25, "corporate_1y_default_ttc")
                .unwrap()
                .grade,
            "A"
        );
        assert_eq!(
            scale
                .map_pd(0.25000000000000006, "corporate_1y_default_ttc")
                .unwrap()
                .grade,
            "B"
        );
    }

    #[test]
    fn malformed_pd_types_fail_deserialization() {
        let scale = MasterScale::new(
            super::snapshot(),
            "corporate_1y_default_ttc".into(),
            vec![
                MasterScaleGrade {
                    label: "A".to_string(),
                    upper_pd: 0.01,
                    central_pd: 0.005,
                },
                MasterScaleGrade {
                    label: "B".to_string(),
                    upper_pd: 1.0,
                    central_pd: 0.05,
                },
            ],
        )
        .expect("master scale");
        let mut scale_json = serde_json::to_value(&scale).expect("serialize");
        scale_json["grades"][1]["upper_pd"] = serde_json::json!(0.001);
        assert!(serde_json::from_value::<MasterScale>(scale_json).is_err());
    }
}

fn snapshot() -> crate::credit::CalibrationSnapshot {
    crate::credit::CalibrationSnapshot {
        id: "test".into(),
        source: "Illustrative inputs".into(),
        version: "1".into(),
        effective_date: time::macros::date!(2026 - 11 - 11),
        applicability: "Synthetic corporate credits".into(),
    }
}

#[test]
fn basis_mismatch_and_forged_assignment_are_rejected() {
    let scale: super::MasterScale =
        serde_json::from_str(include_str!("../../../tests/data/pd_scale.json")).unwrap();
    assert!(scale.map_pd(0.0015, "different").is_err());
    let mapped = scale.map_pd(0.0015, "corporate_1y_default_ttc").unwrap();
    let mut json = serde_json::to_value(mapped).unwrap();
    json["grade_index"] = 0.into();
    assert!(serde_json::from_value::<super::MasterScaleResult>(json).is_err());
}
