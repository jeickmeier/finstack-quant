use super::cholesky::*;
use super::errors::*;
use super::factor::*;
use super::*;

mod unit_tests {
    use super::*;

    #[test]
    fn flatten_square_matrix_validates_shape() {
        let flat = flatten_square_matrix(vec![vec![1.0, 2.0], vec![3.0, 4.0]], 2, "cov")
            .expect("valid matrix");
        assert_eq!(flat, vec![1.0, 2.0, 3.0, 4.0]);
        assert!(flatten_square_matrix(vec![vec![1.0, 2.0]], 2, "cov").is_err());
        assert!(
            flatten_square_matrix(vec![vec![1.0, 2.0, 3.0], vec![1.0, 2.0]], 2, "cov").is_err()
        );
    }

    fn assert_close(actual: &[f64], expected: &[f64], tolerance: f64) {
        assert_eq!(actual.len(), expected.len());
        for (i, (value, target)) in actual.iter().zip(expected).enumerate() {
            assert!(
                (value - target).abs() <= tolerance,
                "entry {i}: {value} vs {target}"
            );
        }
    }

    /// A dimension whose square overflows `usize` on this target, so an
    /// unchecked `n * n` wraps (to 0 for `2^(BITS/2)`) and a wrong-length
    /// buffer would pass the size check.
    const WRAPPING_N: [usize; 2] = [1 << (usize::BITS / 2), usize::MAX];

    #[test]
    fn size_checks_reject_a_square_that_overflows() {
        for n in WRAPPING_N {
            assert!(cholesky_decomposition(&[], n).is_err(), "n = {n}");
            assert!(cholesky_psd(&[], n, 1e-10).is_err(), "n = {n}");
            assert!(
                symmetric_eigen(&[], n, f64::EPSILON, 1000).is_err(),
                "n = {n}"
            );
            assert!(apply_lower_triangular(&[], n, &[]).is_err(), "n = {n}");
            assert!(ledoit_wolf_shrinkage(&[], 2, n).is_err(), "n = {n}");
            let size_error = validate_correlation_matrix(&[], n, 1e-10).expect_err("wrapping n");
            assert!(matches!(size_error, CorrelationError::InvalidSize { .. }));
            // Display must not multiply the dimension either.
            assert!(size_error.to_string().contains("entries, got 0"));
        }
    }

    #[test]
    fn cholesky_solve_names_both_lengths() {
        let mut x = [0.0; 3];
        let error = cholesky_solve(&[2.0, 0.0, 1.0, 1.0], &[2.0, 1.0, 0.0], &mut x)
            .expect_err("a 2x2 factor cannot solve a length-3 system");
        assert_eq!(error.kind(), crate::ErrorKind::Validation);
        assert!(
            error
                .to_string()
                .contains("4 entries but a right-hand side of length 3 needs 9"),
            "{error}"
        );
        let mut x = [0.0; 2];
        cholesky_solve(&[2.0, 0.0, 1.0, 1.0], &[2.0, 1.0], &mut x).expect("2x2 solve");
        assert_eq!(x, [0.5, 0.0]);
    }

    #[test]
    fn correlation_error_kind_survives_the_core_fold() {
        use crate::ErrorKind;
        let cases = [
            (
                CorrelationError::DidNotConverge {
                    max_iter: 3,
                    tol: 1e-9,
                    residuals: [None; 3],
                },
                ErrorKind::Computation,
            ),
            (
                CorrelationError::Computation {
                    reason: "eigen".into(),
                },
                ErrorKind::Computation,
            ),
            (
                CorrelationError::InvalidSize {
                    expected: 2,
                    actual: 3,
                },
                ErrorKind::Validation,
            ),
            (
                CorrelationError::DiagonalNotOne {
                    index: 0,
                    value: 2.0,
                },
                ErrorKind::Validation,
            ),
        ];
        for (error, kind) in cases {
            let message = error.to_string();
            let core = crate::Error::from(error);
            assert_eq!(core.kind(), kind);
            assert!(core.to_string().contains(&message), "{core}");
        }
    }

    #[test]
    fn test_cholesky_2x2() {
        // Correlation matrix: [[1.0, 0.5], [0.5, 1.0]]
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let chol = cholesky_decomposition(&corr, 2)
            .expect("Cholesky decomposition should succeed in test");

        // Expected: [[1.0, 0.0], [0.5, 0.866...]]
        assert!((chol[0] - 1.0).abs() < 1e-10);
        assert!((chol[1] - 0.0).abs() < 1e-10);
        assert!((chol[2] - 0.5).abs() < 1e-10);
        assert!((chol[3] - 0.8660254037844387).abs() < 1e-10);
    }

    #[test]
    fn triangular_flag_reflects_pivot_reality() {
        // Equal-pivot tie-breaking selects the smallest index, so identity and
        // equicorrelation matrices preserve index order `[0..n]` and stay lower
        // triangular.
        let n = 8;
        let identity: Vec<f64> = (0..n * n)
            .map(|k| if k / n == k % n { 1.0 } else { 0.0 })
            .collect();
        let id_factor = cholesky_psd(&identity, n, 1e-10).expect("valid");
        assert!(id_factor.is_triangular());
        assert_eq!(id_factor.get_factor(), identity.as_slice());

        let rho = 0.5_f64;
        let corr: Vec<f64> = (0..n * n)
            .map(|k| {
                let (i, j) = (k / n, k % n);
                if i == j { 1.0 } else { rho }
            })
            .collect();
        let factor = cholesky_psd(&corr, n, 1e-10).expect("valid");
        assert!(factor.is_triangular());

        // When Schur-complement diagonals reorder variables (step 1 has
        // `a[1,1] = 0.19 < a[2,2] = 1.0`), the unpermuted factor is NOT lower
        // triangular and the flag must turn off while `apply` stays exact.
        let reordered = vec![
            1.0, 0.9, 0.0, //
            0.9, 1.0, 0.2, //
            0.0, 0.2, 1.0,
        ];
        let reordered_factor = cholesky_psd(&reordered, 3, 1e-10).expect("valid");
        assert!(!reordered_factor.is_triangular());
        let z3 = [0.4, -0.6, 0.2];
        let mut fast3 = vec![0.0; 3];
        reordered_factor.apply(&z3, &mut fast3).expect("matching");
        // Offline Fraction dot product after fused Schur updates with pivots [0,2,1].
        assert_eq!(fast3, [0.4, 0.16762099922755508, 0.2]);

        // A covariance-style input whose diagonals are already in pivot order
        // never swaps; its factor comes out exactly lower triangular and the
        // fast path engages.
        let cov = vec![100.0, 1.0, 1.0, 1.0];
        let factor = cholesky_psd(&cov, 2, 1e-10).expect("valid");
        assert!(factor.is_triangular());
        let z = [0.3, -0.7];
        let mut fast = vec![0.0; 2];
        factor.apply(&z, &mut fast).expect("matching dimensions");
        assert_eq!(fast, [3.0, -0.666491205974634]);
    }

    #[test]
    fn triangular_apply_matches_exact_product_reference() {
        let n = 8usize;
        let l = vec![
            8.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.1,
            7.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.2,
            0.1,
            6.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.30000000000000004,
            0.2,
            0.1,
            5.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.4,
            0.30000000000000004,
            0.2,
            0.1,
            4.0,
            0.0,
            0.0,
            0.0,
            0.5,
            0.4,
            0.30000000000000004,
            0.2,
            0.1,
            3.0,
            0.0,
            0.0,
            0.6000000000000001,
            0.5,
            0.4,
            0.30000000000000004,
            0.2,
            0.1,
            2.0,
            0.0,
            0.7000000000000001,
            0.6000000000000001,
            0.5,
            0.4,
            0.30000000000000004,
            0.2,
            0.1,
            1.0,
        ];
        let factor = PsdFactor::new(l, n).expect("finite square factor");
        assert!(
            factor.is_triangular(),
            "n=8 lower-triangular factor must enter the half-matrix path"
        );

        // Exact Fraction products of binary64 inputs, rounded once per row offline.
        let z = [
            -0.4,
            -0.33,
            -0.26,
            -0.19,
            -0.12,
            -0.04999999999999999,
            0.020000000000000018,
            0.09000000000000002,
        ];
        let expected = [
            -3.2,
            -2.35,
            -1.673,
            -1.1620000000000001,
            -0.81,
            -0.61,
            -0.555,
            -0.638,
        ];
        let mut fast = vec![0.0; n];
        factor.apply(&z, &mut fast).expect("matching dimensions");
        assert_eq!(fast, expected);

        // The same factor reconstructed by pivoted Cholesky of L L^T stays
        // triangular because the diagonals are already in pivot order.
        let cov = [
            64.0,
            0.8,
            1.6,
            2.4000000000000004,
            3.2,
            4.0,
            4.800000000000001,
            5.6000000000000005,
            0.8,
            49.01,
            0.7200000000000001,
            1.4300000000000002,
            2.1400000000000006,
            2.85,
            3.56,
            4.270000000000001,
            1.6,
            0.7200000000000001,
            36.05,
            0.6800000000000002,
            1.3100000000000003,
            1.9400000000000004,
            2.5700000000000003,
            3.2,
            2.4000000000000004,
            1.4300000000000002,
            0.6800000000000002,
            25.14,
            0.7000000000000001,
            1.26,
            1.8200000000000003,
            2.38,
            3.2,
            2.1400000000000006,
            1.3100000000000003,
            0.7000000000000001,
            16.3,
            0.8,
            1.3000000000000003,
            1.8000000000000003,
            4.0,
            2.85,
            1.9400000000000004,
            1.26,
            0.8,
            9.55,
            1.0,
            1.4500000000000002,
            4.800000000000001,
            3.56,
            2.5700000000000003,
            1.8200000000000003,
            1.3000000000000003,
            1.0,
            4.91,
            1.3200000000000003,
            5.6000000000000005,
            4.270000000000001,
            3.2,
            2.38,
            1.8000000000000003,
            1.4500000000000002,
            1.3200000000000003,
            2.4000000000000004,
        ];
        let reconstructed = cholesky_psd(&cov, n, 1e-10).expect("SPD covariance");
        assert!(reconstructed.is_triangular());
        let mut via_chol = vec![0.0; n];
        reconstructed
            .apply(&z, &mut via_chol)
            .expect("matching dimensions");
        let direct = apply_lower_triangular(reconstructed.get_factor(), n, &z).unwrap();
        assert_eq!(via_chol, direct);
        for (value, target) in via_chol.iter().zip(expected) {
            assert!((value - target).abs() < 1e-14);
        }
    }

    #[test]
    fn psd_factor_new_validates_in_every_build_profile() {
        for (factor, n) in [
            (vec![], 1),
            (vec![1.0; 3], 2),
            (vec![1.0; 5], 2),
            (vec![], usize::MAX),
            (vec![1.0], 0),
        ] {
            assert!(matches!(
                PsdFactor::new(factor, n),
                Err(CholeskyError::DimensionMismatch { .. })
            ));
        }
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(matches!(
                PsdFactor::new(vec![1.0, value, 0.0, 1.0], 2),
                Err(CholeskyError::NonFiniteInput { row: 0, col: 1, .. })
            ));
        }
        let empty = PsdFactor::new(vec![], 0).expect("empty factor");
        assert!(empty.get_factor().is_empty());
        empty.apply(&[], &mut []).expect("empty application");
        let dense = PsdFactor::new(vec![1.0, 0.5, 0.5, 1.0], 2).expect("dense factor");
        assert!(matches!(
            dense.apply(&[1.0], &mut [0.0; 2]),
            Err(CholeskyError::DimensionMismatch { .. })
        ));
        assert!(matches!(
            dense.apply(&[1.0; 2], &mut [0.0]),
            Err(CholeskyError::DimensionMismatch { .. })
        ));
    }

    #[test]
    fn psd_factor_new_factor_uses_the_dense_path() {
        // Callers may hand a full (non-triangular) matrix to `psd_factor_new`;
        // it must take the dense path.
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let factor = PsdFactor::new(corr, 2).expect("finite dense factor");
        let z = [0.3, -0.7];

        let mut via_apply = vec![0.0; 2];
        factor
            .apply(&z, &mut via_apply)
            .expect("matching dimensions");
        assert!(!factor.is_triangular());
        // Offline binary64 products of the two explicit rows with z.
        assert_eq!(via_apply, [-0.04999999999999999, -0.5499999999999999]);
    }

    #[test]
    fn cholesky_factors_match_triangular_apply_and_independent_products() {
        // 4x4 (n % 4 == 0) and 5x5 block-diagonal (remainder tiling plus
        // zero skipping) lower-triangular factors.
        let a4 = [
            4.0, 1.0, 0.5, 0.2, 1.0, 3.0, 0.4, 0.1, 0.5, 0.4, 2.5, 0.3, 0.2, 0.1, 0.3, 2.0,
        ];
        let blk5 = [
            4.0, 1.0, 0.0, 0.0, 0.0, 1.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 5.0, 1.0, 0.5, 0.0, 0.0,
            1.0, 4.0, 0.2, 0.0, 0.0, 0.5, 0.2, 3.0,
        ];
        let cases: [(&[f64], usize, &[f64]); 2] = [
            (&a4, 4, &[0.5, -1.2, 0.3, 0.8]),
            (&blk5, 5, &[0.4, -1.1, 0.7, -0.3, 1.5]),
        ];
        // NumPy LAPACK Cholesky factors and ordered binary64 products.
        // Check both absolute accuracy and exact parity with the separate
        // production triangular application.
        let controls: [&[f64]; 2] = [
            &[
                1.0,
                -1.7399748742132397,
                0.3917277534664767,
                1.1856644040541655,
            ],
            &[
                0.8,
                -1.62414363469547,
                1.5652475842498528,
                -0.2717581438385672,
                2.7163203089805643,
            ],
        ];
        for ((matrix, n, z), expected) in cases.into_iter().zip(controls) {
            let l = cholesky_decomposition(matrix, n).expect("SPD matrix");
            let factor = PsdFactor::new(l, n).expect("finite square factor");
            assert!(factor.is_triangular());
            let mut fast = vec![0.0; n];
            factor.apply(z, &mut fast).expect("matching dimensions");
            let reference = apply_lower_triangular(factor.get_factor(), n, z).unwrap();
            assert_eq!(fast.len(), expected.len());
            for (value, target) in fast.iter().zip(expected) {
                assert!((value - target).abs() < 1e-14);
            }
            assert!(
                fast.iter()
                    .zip(&reference)
                    .all(|(u, v)| u.to_bits() == v.to_bits()),
                "apply must be bit-identical at n={n}"
            );
        }
    }

    #[test]
    fn equicorrelation_factor_keeps_index_order_and_takes_the_triangular_path() {
        // The correlation_apply bench relies on this to time the half-matrix path.
        for n in [2usize, 8, 32, 64] {
            let matrix: Vec<f64> = (0..n * n)
                .map(|k| if k / n == k % n { 1.0 } else { 0.5 })
                .collect();
            let factor = cholesky_psd(&matrix, n, 1e-10).expect("valid correlation");
            assert!(factor.is_triangular(), "n={n}");
        }
    }

    #[test]
    fn test_cholesky_identity() {
        let identity = vec![1.0, 0.0, 0.0, 1.0];
        let chol = cholesky_decomposition(&identity, 2)
            .expect("Cholesky decomposition should succeed in test");

        // Should equal identity
        assert_eq!(chol, identity);
    }

    #[test]
    fn symmetric_eigen_handles_empty_matrix() {
        let (values, vectors) =
            symmetric_eigen(&[], 0, f64::EPSILON, 1000).expect("empty matrix should succeed");
        assert!(values.is_empty());
        assert!(vectors.is_empty());
    }

    #[test]
    fn symmetric_eigen_rejects_dimension_mismatch() {
        let err = symmetric_eigen(&[1.0, 0.0, 0.0], 2, f64::EPSILON, 1000)
            .expect_err("wrong length should fail");
        assert!(matches!(
            err,
            CholeskyError::DimensionMismatch {
                expected: 2,
                actual: 3
            }
        ));
    }

    #[test]
    fn symmetric_eigen_rejects_non_finite_input() {
        let err = symmetric_eigen(&[1.0, f64::NAN, f64::NAN, 1.0], 2, f64::EPSILON, 1000)
            .expect_err("non-finite input should fail");
        assert!(matches!(
            err,
            CholeskyError::NonFiniteInput {
                value,
                row: 0,
                col: 1,
            } if value.is_nan()
        ));
    }

    #[test]
    fn symmetric_eigen_rejects_eigenvalue_overflow_as_computation_error() {
        let error = symmetric_eigen(&[1e308, 9e307, 9e307, 1e308], 2, f64::EPSILON, 1000)
            .expect_err("the eigenvalue 1.9e308 is not representable");
        assert!(matches!(
            error,
            CholeskyError::EigenDecompositionFailed { .. }
        ));
        assert!(error.to_string().contains("non-finite eigenvalue"));
        assert_eq!(error.kind(), crate::ErrorKind::Computation);
        let core_error: crate::Error = error.into();
        assert_eq!(core_error.kind(), crate::ErrorKind::Computation);
    }

    #[test]
    fn symmetric_eigen_convergence_failure_preserves_computation_kind() {
        let error = CholeskyError::EigenDecompositionFailed {
            reason: "did not converge within 1000 QR iterations".into(),
        };
        assert_eq!(error.kind(), crate::ErrorKind::Computation);
        let core_error: crate::Error = error.into();
        assert_eq!(core_error.kind(), crate::ErrorKind::Computation);
    }

    // A symmetric two-by-two matrix with equal diagonals and positive
    // off-diagonals has difference and sum eigenvectors. Either sign and
    // either column order are legitimate.
    fn assert_equal_diagonal_eigenpairs(
        matrix: [f64; 4],
        expected: [f64; 2],
        value_tol: f64,
        vector_tol: f64,
    ) {
        const C: f64 = std::f64::consts::FRAC_1_SQRT_2;
        let (values, vectors) =
            symmetric_eigen(&matrix, 2, f64::EPSILON, 1000).expect("finite eigenpairs");
        assert_eq!(values.len(), 2);
        assert_eq!(vectors.len(), 4);
        let mut order = [0, 1];
        order.sort_by(|&i, &j| values[i].total_cmp(&values[j]));
        for ((k, value), signs) in order
            .into_iter()
            .zip(expected)
            .zip([[[C, -C], [-C, C]], [[C, C], [-C, -C]]])
        {
            assert!((values[k] - value).abs() < value_tol);
            assert!(
                signs
                    .iter()
                    .any(|candidate| (vectors[k] - candidate[0]).abs() < vector_tol
                        && (vectors[2 + k] - candidate[1]).abs() < vector_tol)
            );
        }
    }

    #[test]
    fn symmetric_eigen_preserves_representable_large_and_small_eigenpairs() {
        for (matrix, expected, tolerance) in [
            ([1e-300, 9e-301, 9e-301, 1e-300], [1e-301, 1.9e-300], 1e-314),
            ([1., 0.9, 0.9, 1.], [0.1, 1.9], 1e-14),
            ([1e307, 9e306, 9e306, 1e307], [1e306, 1.9e307], 1e293),
        ] {
            assert_equal_diagonal_eigenpairs(matrix, expected, tolerance, 1e-14);
        }
    }

    #[test]
    fn symmetric_eigen_diagonal_matrix_returns_diagonal_values() {
        let matrix = vec![4.0, 0.0, 0.0, 0.0, 9.0, 0.0, 0.0, 0.0, 16.0];
        let (mut values, vectors) =
            symmetric_eigen(&matrix, 3, f64::EPSILON, 1000).expect("diagonal matrix");
        values.sort_by(|a, b| a.partial_cmp(b).unwrap());

        assert_eq!(values, vec![4.0, 9.0, 16.0]);
        assert_eq!(vectors.len(), 9);
    }

    #[test]
    fn symmetric_eigen_returns_sum_and_difference_modes() {
        assert_equal_diagonal_eigenpairs([2., 1., 1., 2.], [1., 3.], 1e-10, 1e-10);
    }

    #[test]
    fn test_validate_correlation_matrix() {
        // Valid matrix
        let valid = vec![1.0, 0.5, 0.5, 1.0];
        assert!(validate_correlation_matrix(&valid, 2, 1e-10).is_ok());

        // Invalid: diagonal not 1.0
        let invalid_diag = vec![0.9, 0.5, 0.5, 1.0];
        assert!(validate_correlation_matrix(&invalid_diag, 2, 1e-10).is_err());

        // Invalid: off-diagonal > 1.0
        let invalid_range = vec![1.0, 1.5, 1.5, 1.0];
        assert!(validate_correlation_matrix(&invalid_range, 2, 1e-10).is_err());

        // Invalid: not symmetric
        let invalid_sym = vec![1.0, 0.5, 0.3, 1.0];
        assert!(validate_correlation_matrix(&invalid_sym, 2, 1e-10).is_err());

        // Invalid: not positive definite (correlation > 1 is invalid anyway)
        let invalid_pd = vec![1.0, 1.1, 1.1, 1.0];
        assert!(validate_correlation_matrix(&invalid_pd, 2, 1e-10).is_err());
    }

    #[test]
    fn test_validate_correlation_matrix_dimension_mismatch_returns_error() {
        let wrong_shape = vec![1.0, 0.5, 0.5];
        assert!(
            validate_correlation_matrix(&wrong_shape, 2, 1e-10).is_err(),
            "dimension mismatch should return Err instead of panicking"
        );
    }

    #[test]
    fn correlation_admission_requires_exact_structure() {
        assert!(validate_correlation_matrix(&[1., 0.5, 0.5000000000000001, 1.], 2, 1e-10).is_err());
        assert!(validate_correlation_matrix(&[1.0000000000000002], 1, 1e-10).is_err());
        assert!(validate_correlation_matrix(&[1., -0., 0., 1.], 2, 0.).is_ok());
        assert!(validate_correlation_matrix(&[], 0, 1.).is_err());
    }

    #[test]
    fn positive_small_pivots_and_signed_supplied_factors_are_solvable() {
        // Diagonal system with condition number 1e24, exact solution (1,1).
        let l = cholesky_decomposition(&[1., 0., 0., 1e-24], 2).unwrap();
        assert_eq!(l, [1., 0., 0., 1e-12]);
        let mut x = [0.; 2];
        cholesky_solve(&l, &[1., 1e-24], &mut x).unwrap();
        assert_close(&x, &[1., 1.], 1e-15);
        cholesky_solve(&[-1., f64::NAN, 0., 2.], &[1., 4.], &mut x).unwrap();
        assert_eq!(x, [1., 1.]);
        let raw = PsdFactor::new(vec![1e308, 1., -1e308, 0., 1., 0., 0., 0., 1.], 3).unwrap();
        let mut z = [0.; 3];
        raw.apply(&[2., 1., 2.], &mut z).unwrap();
        assert_eq!(z, [1., 1., 2.]);
    }

    #[test]
    fn bounded_eigen_controls_and_order_match_column_labels() {
        assert!(symmetric_eigen(&[], 0, 0.0, 1).is_err());
        assert!(symmetric_eigen(&[], 0, 1e-15, 0).is_err());
        let (values, vectors) = symmetric_eigen(&[2., 0., 0., -1.], 2, 1e-15, 1000).unwrap();
        assert_eq!(values, [-1., 2.]);
        assert_eq!(vectors[2].abs(), 1.);
        assert_eq!(vectors[1].abs(), 1.);
    }

    #[test]
    fn test_cholesky_fails_on_non_pd() {
        // Not positive definite - use a matrix that fails Cholesky properly
        // Matrix with correlation slightly > 1 (clearly not valid)
        let non_pd = vec![1.0, 1.01, 1.01, 1.0];
        let result = cholesky_decomposition(&non_pd, 2);
        assert!(result.is_err());
        // Verify we get descriptive error
        match result.expect_err("Should fail for non-positive-definite matrix") {
            CholeskyError::NotPositiveDefinite { diag, row } => {
                assert!(diag < 0.0);
                assert!(row < 2);
            }
            _ => panic!("Expected NotPositiveDefinite error"),
        }
    }

    #[test]
    fn test_cholesky_descriptive_errors() {
        // Test dimension mismatch
        let small = vec![1.0, 0.5, 0.5, 1.0];
        match cholesky_decomposition(&small, 3) {
            Err(CholeskyError::DimensionMismatch { expected, actual }) => {
                assert_eq!(expected, 3);
                assert_eq!(actual, 4);
            }
            _ => panic!("Expected DimensionMismatch error"),
        }

        // Test near-singular matrix (correlation ≈ 1)
        let near_singular = vec![1.0, 0.9999, 0.9999, 1.0];
        // This might succeed or fail depending on numerical precision
        let result = cholesky_decomposition(&near_singular, 2);
        // Either way, we should get a descriptive error if it fails
        if let Err(e) = result {
            match e {
                CholeskyError::NotPositiveDefinite { .. } | CholeskyError::Singular { .. } => {}
                _ => panic!("Unexpected error type"),
            }
        }
    }

    // ── Pivoted Cholesky tests ────────────────────────────────────────────────

    // Closed-form factors for the identity and rank-deficient cases.
    // The remaining small factors and shocks were evaluated offline with
    // NumPy 2.5.1 cholesky and matmul, in the stated input order.
    #[test]
    fn pivoted_cholesky_2x2_well_conditioned() {
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let f = cholesky_psd(&corr, 2, 1e-10).expect("should succeed");
        assert_close(f.get_factor(), &[1., 0., 0.5, 0.8660254037844386], 1e-12);
    }

    #[test]
    fn pivoted_cholesky_apply_preserves_correlated_shocks_in_original_order() {
        // Equal-diagonal correlation preserves original order `[0, 1]` -> lower triangular.
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let f_corr = cholesky_psd(&corr, 2, 1e-10).expect("should succeed");
        let mut z_corr = vec![0.0; 2];
        f_corr
            .apply(&[1.0, 0.0], &mut z_corr)
            .expect("dimension match");
        assert!((z_corr[0] - 1.0).abs() < 1e-12, "z_corr[0] = {}", z_corr[0]);
        assert!((z_corr[1] - 0.5).abs() < 1e-12, "z_corr[1] = {}", z_corr[1]);

        // Unequal diagonal `[1.0, 4.0]` pivots variable 1 first, placing `0.5` above the
        // diagonal in original variable order: `factor = [[sqrt(0.75), 0.5], [0.0, 2.0]]`.
        let cov = vec![1.0, 1.0, 1.0, 4.0];
        let f_piv = cholesky_psd(&cov, 2, 1e-10).expect("should succeed");
        f_piv
            .apply(&[0.0, 1.0], &mut z_corr)
            .expect("dimension match");
        assert!((z_corr[0] - 0.5).abs() < 1e-12, "z_corr[0] = {}", z_corr[0]);
        assert!((z_corr[1] - 2.0).abs() < 1e-12, "z_corr[1] = {}", z_corr[1]);
    }

    #[test]
    fn pivoted_cholesky_rejects_nan_diagonal() {
        // NaN must surface as a validation error, not Ok(NaN factor):
        // total_cmp orders NaN above all numbers so it would be picked as the
        // pivot and silently absorbed.
        let corr = vec![f64::NAN, 0.5, 0.5, 1.0];
        match cholesky_psd(&corr, 2, 1e-10) {
            Err(CholeskyError::NonFiniteInput { row, col, .. }) => {
                assert_eq!((row, col), (0, 0));
            }
            other => panic!("expected NonFiniteInput, got {other:?}"),
        }
    }

    #[test]
    fn pivoted_cholesky_rejects_infinite_off_diagonal() {
        let corr = vec![1.0, f64::INFINITY, f64::INFINITY, 1.0];
        assert!(matches!(
            cholesky_psd(&corr, 2, 1e-10),
            Err(CholeskyError::NonFiniteInput { .. })
        ));
    }

    #[test]
    fn pivoted_cholesky_apply_returns_error_on_dimension_mismatch() {
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let f = cholesky_psd(&corr, 2, 1e-10).expect("should succeed");
        let mut z_corr = vec![0.0; 2];

        match f.apply(&[1.0], &mut z_corr) {
            Err(CholeskyError::DimensionMismatch { expected, actual }) => {
                assert_eq!(expected, 2);
                assert_eq!(actual, 1);
            }
            other => panic!("expected DimensionMismatch, got {other:?}"),
        }
    }

    #[test]
    fn pivoted_cholesky_identity_2x2() {
        let identity = vec![1.0, 0.0, 0.0, 1.0];
        let f = cholesky_psd(&identity, 2, 1e-10).expect("should succeed");
        assert_eq!(f.get_factor(), identity);
    }

    #[test]
    fn pivoted_cholesky_identity_3x3() {
        let identity = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
        let f = cholesky_psd(&identity, 3, 1e-10).expect("identity must succeed");
        assert_eq!(f.get_factor(), identity);
    }

    #[test]
    fn pivoted_cholesky_near_singular_accepts() {
        let near_singular = [1., 0.9999999, 0.9999999, 1.];
        let f = cholesky_psd(&near_singular, 2, 1e-10).expect("positive definite");
        assert_close(
            f.get_factor(),
            &[1., 0., 0.9999999, 0.0004472135842019212],
            1e-12,
        );
    }

    #[test]
    fn pivoted_cholesky_rank_deficient_3x3() {
        // Rank two, with the third variable identical to the first.
        let corr = [1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0];
        let f = cholesky_psd(&corr, 3, 1e-10).expect("rank-deficient PSD must succeed");
        assert_close(
            f.get_factor(),
            &[1., 0., 0., 0.5, 0.8660254037844386, 0., 1., 0., 0.],
            1e-10,
        );
    }

    #[test]
    fn pivoted_cholesky_rejects_indefinite() {
        // ρ = 1.01 makes the matrix indefinite.
        let indefinite = vec![1.0, 1.01, 1.01, 1.0];
        let result = cholesky_psd(&indefinite, 2, 1e-10);
        assert!(result.is_err());
        match result.expect_err("should be indefinite") {
            CholeskyError::NotPositiveDefinite { .. } => {}
            e => panic!("expected NotPositiveDefinite, got {e:?}"),
        }
    }

    #[test]
    fn pivoted_cholesky_rejects_coupled_zero_residual_block() {
        let indefinite = [1.0, 1.0, 1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0];
        assert!(matches!(
            cholesky_psd(&indefinite, 3, 1e-10),
            Err(CholeskyError::NotPositiveDefinite { .. })
        ));
        assert!(matches!(
            validate_correlation_matrix(&indefinite, 3, 1e-10),
            Err(CorrelationError::NotPositiveSemiDefinite { .. })
        ));

        let rank_one = [1.0; 9];
        let factor = cholesky_psd(&rank_one, 3, 1e-10).expect("uncoupled zero residual is PSD");
        assert_eq!(factor.get_factor(), &[1., 0., 0., 1., 0., 0., 1., 0., 0.]);
    }

    #[test]
    fn pivoted_cholesky_checks_all_residual_diagonals() {
        let indefinite = [0.0, 0.0, 0.0, -1.0];
        assert!(matches!(
            cholesky_psd(&indefinite, 2, 1e-10),
            Err(CholeskyError::NotPositiveDefinite { row: 1, .. })
        ));
    }

    // ── Pivoted Cholesky in elimination order ─────────────────────────────────

    // The original seeded Gram matrices with unequal diagonals, frozen
    // before the test runs. Independent NumPy 2.5.1 solves on principal
    // submatrices select the largest remaining conditional variance. NumPy
    // cholesky and solve give the factors and all-ones solutions in pivot order.
    #[derive(serde::Deserialize)]
    struct PivotCase {
        n: usize,
        matrix: Vec<f64>,
        order: Vec<usize>,
        pivots: Vec<f64>,
        factor: Vec<f64>,
        solution: Vec<f64>,
    }

    fn pivot_cases() -> [PivotCase; 11] {
        serde_json::from_str(include_str!("../../../tests/data/cholesky_pivoted.json")).unwrap()
    }

    /// The pivoted factor with its rows and columns back in input order.
    fn in_input_order(pivoted: &PivotedCholesky, n: usize) -> Vec<f64> {
        let mut out = vec![0.0; n * n];
        for i in 0..n {
            for j in 0..=i {
                out[pivoted.order[i] * n + pivoted.order[j]] = pivoted.factor[i * n + j];
            }
        }
        out
    }

    fn bits(values: &[f64]) -> Vec<u64> {
        values.iter().map(|value| value.to_bits()).collect()
    }

    #[test]
    fn the_pivoted_factor_in_input_order_is_the_correlation_factor_bit_for_bit() {
        // One elimination serves both: with no cutoff the correlation factor
        // is this factor put back in input order. The cases cover no
        // exchange, exchanges, both branches of the size split at 16, and
        // matrices that stop at a zero pivot.
        let cases = [
            (3, vec![1., 0., 0., 0., 1., 0., 0., 0., 1.], 3),
            (
                4,
                vec![
                    1., 0.3, 0.3, 0.3, 0.3, 1., 0.3, 0.3, 0.3, 0.3, 1., 0.3, 0.3, 0.3, 0.3, 1.,
                ],
                4,
            ),
            (3, vec![1.0, 0.0, 1.8, 0.0, 1.0, 0.0, 1.8, 0.0, 4.0], 3),
            (3, vec![1.0; 9], 1),
            (3, vec![1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0], 2),
        ];
        for (n, matrix, expected_rank) in cases.into_iter().chain(
            pivot_cases()
                .into_iter()
                .map(|case| (case.n, case.matrix, case.n)),
        ) {
            let pivoted = cholesky_pivoted(&matrix, n, 0.0).expect("positive semidefinite");
            let correlation = cholesky_psd(&matrix, n, 0.0).expect("the same matrix");
            assert_eq!(
                bits(&in_input_order(&pivoted, n)),
                bits(correlation.get_factor()),
                "n = {n}, rank {}",
                pivoted.rank
            );
            assert_eq!(pivoted.rank, expected_rank, "n = {n}");
        }
    }

    #[test]
    fn the_pivoted_factor_takes_the_largest_diagonal_and_the_lowest_index_on_a_tie() {
        // Equal diagonals: the input order.
        let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let pivoted = cholesky_pivoted(&identity, 3, 0.0).expect("definite");
        assert_eq!(pivoted.order, vec![0, 1, 2]);
        assert_eq!(pivoted.pivots, vec![1.0, 1.0, 1.0]);
        assert_eq!(pivoted.rank, 3);
        // The largest diagonal first; eliminating it leaves 1 - 0.9^2 for the
        // first variable and 1 for the second, so the second follows.
        let coupled = [1.0, 0.0, 1.8, 0.0, 1.0, 0.0, 1.8, 0.0, 4.0];
        let pivoted = cholesky_pivoted(&coupled, 3, 0.0).expect("definite");
        assert_eq!(pivoted.order, vec![2, 1, 0]);
        assert_eq!(pivoted.rank, 3);
        assert_eq!(pivoted.pivots[..2], [4.0, 1.0]);
        assert!((pivoted.pivots[2] - 0.19).abs() < 1e-15);
        // Two equal columns: once one is eliminated nothing is left of the
        // other, and the factorization stops at the zero that remains.
        let dependent = [1.0, 1.0, 0.5, 1.0, 1.0, 0.5, 0.5, 0.5, 1.0];
        let pivoted = cholesky_pivoted(&dependent, 3, 0.0).expect("semidefinite");
        assert_eq!(pivoted.order, vec![0, 2, 1]);
        assert_eq!(pivoted.rank, 2);
        assert_eq!(pivoted.pivots, vec![1.0, 0.75, 0.0]);
    }

    #[test]
    fn the_pivots_do_not_increase_and_the_factor_matches_the_reordered_reference() {
        for case in pivot_cases() {
            let n = case.n;
            let pivoted = cholesky_pivoted(&case.matrix, n, 0.0).expect("definite");
            assert_eq!(pivoted.rank, n);
            assert_eq!(pivoted.order, case.order);
            assert_eq!(pivoted.pivots.len(), n);
            assert_eq!(case.pivots.len(), n);
            for pair in pivoted.pivots.windows(2) {
                assert!(pair[1] <= pair[0] * (1.0 + 1e-12), "{pair:?}");
            }
            // Relative pivot tolerance covers rounding across up to 40 steps.
            for (actual, expected) in pivoted.pivots.iter().zip(case.pivots) {
                assert!(
                    (actual - expected).abs() <= 1e-14 * expected,
                    "n={n}, pivot {actual} vs {expected}"
                );
            }
            assert_close(&pivoted.factor, &case.factor, 1e-13);
        }
    }

    #[test]
    fn a_pivoted_factor_of_full_rank_is_one_the_solve_accepts() {
        // Positive computed pivots remain eligible regardless of their ratio.
        let below = cholesky_pivoted(&[1.0, 0.0, 0.0, 1e-22], 2, 0.0).expect("semidefinite");
        assert_eq!(below.rank, 2);
        assert_eq!(below.pivots, vec![1.0, 1e-22]);
        assert_close(&below.factor, &[1.0, 0.0, 0.0, 1e-11], 1e-26);
        // The same rule holds after rescaling.
        let scaled = cholesky_pivoted(&[1e12, 0.0, 0.0, 1e-10], 2, 0.0).expect("semidefinite");
        assert_eq!(scaled.rank, 2);
        assert_eq!(scaled.pivots, vec![1e12, 1e-10]);

        // Includes the diagonal [1, 1e-19] just inside the accepted range.
        for case in pivot_cases() {
            let n = case.n;
            let pivoted = cholesky_pivoted(&case.matrix, n, 0.0).expect("definite");
            assert_eq!(pivoted.rank, n, "n = {n}");
            assert_eq!(pivoted.order, case.order);
            let rhs = vec![1.0; n];
            let mut solved = vec![0.0; n];
            cholesky_solve(&pivoted.factor, &rhs, &mut solved).expect("a factor of full rank");
            assert_eq!(case.solution.len(), n);
            for (actual, expected) in solved.iter().zip(case.solution) {
                assert!(
                    (actual - expected).abs() <= 1e-12 * expected.abs().max(1.),
                    "n = {n}, solution {actual} vs {expected}"
                );
            }
        }
    }

    #[test]
    fn exact_final_pivot_resolves_both_sides_of_equicorrelation_boundary() {
        // Eigenvalues of the 3x3 equicorrelation matrix are 1-rho
        // (twice) and 1+2rho. The latter changes sign at exactly -1/2.
        let factor = |r| cholesky_pivoted(&[1., r, r, r, 1., r, r, r, 1.], 3, 0.);
        assert_eq!(factor(-0.5).unwrap().rank, 2);
        assert_eq!(factor((-0.5_f64).next_up()).unwrap().rank, 3);
        assert!(factor((-0.5_f64).next_down()).is_err());
    }

    #[test]
    fn a_pivoted_factor_reports_a_singular_matrix_by_rank_and_an_indefinite_one_by_error() {
        let zero = cholesky_pivoted(&[0.0; 4], 2, 0.0).expect("semidefinite");
        assert_eq!(zero.rank, 0);
        assert_eq!(zero.pivots, vec![0.0]);
        assert_eq!(zero.factor, vec![0.0; 4]);

        let empty = cholesky_pivoted(&[], 0, 0.0).expect("empty");
        assert_eq!(empty.rank, 0);
        assert!(empty.factor.is_empty() && empty.order.is_empty() && empty.pivots.is_empty());

        let rank_one = cholesky_pivoted(&[1.0; 9], 3, 0.0).expect("semidefinite");
        assert_eq!(rank_one.rank, 1);
        assert_eq!(rank_one.pivots, vec![1.0, 0.0]);
        assert_eq!(
            rank_one.factor,
            vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
        );

        for (n, indefinite) in [
            (2, vec![1.0, 1.01, 1.01, 1.0]),
            (3, vec![1.0, 1.0, 1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0]),
            (2, vec![0.0, 0.0, 0.0, -1.0]),
        ] {
            assert!(
                matches!(
                    cholesky_pivoted(&indefinite, n, 0.0),
                    Err(CholeskyError::NotPositiveDefinite { .. })
                ),
                "{indefinite:?}"
            );
        }
    }

    #[test]
    fn a_pivoted_factor_rejects_bad_shapes_non_finite_entries_and_asymmetry() {
        assert!(matches!(
            cholesky_pivoted(&[1.0, 0.0, 0.0], 2, 0.0),
            Err(CholeskyError::DimensionMismatch { .. })
        ));
        assert!(matches!(
            cholesky_pivoted(&[1.0, f64::NAN, f64::NAN, 1.0], 2, 0.0),
            Err(CholeskyError::NonFiniteInput { .. })
        ));
        assert!(matches!(
            cholesky_pivoted(&[1.0, 0.5, 0.25, 1.0], 2, 0.0),
            Err(CholeskyError::NotSymmetric { .. })
        ));
    }

    #[test]
    fn normalized_covariance_preserves_zero_axes_and_tests_joint_psd() {
        // Two measurements with standard deviations two and three, correlation
        // minus one half, and a third measurement known without error.
        let matrix = [4., -3., 0., -3., 9., 0., 0., 0., 0.];
        assert_eq!(
            normalized_covariance(&matrix, 3).unwrap(),
            [1., -0.5, 0., -0.5, 1., 0., 0., 0., 0.]
        );
        // All pairwise correlations are admissible but the joint determinant is negative.
        let indefinite = [1., 0.9, 0.9, 0.9, 1., -0.9, 0.9, -0.9, 1.];
        assert!(normalized_covariance(&indefinite, 3).is_err());
    }

    #[test]
    fn covariance_pivots_respect_explicit_tolerance_and_marginal_units() {
        let covariance = [10_000.0, 0.0, 0.0, 1e-8];
        let strict = cholesky_psd(&covariance, 2, 0.0).expect("two positive variances");
        assert_eq!(strict.get_factor(), &[100.0, 0.0, 0.0, 0.0001]);
        let truncated = cholesky_psd(&covariance, 2, 1e-10).expect("permitted truncation");
        assert_eq!(truncated.get_factor(), &[100.0, 0.0, 0.0, 0.0]);
        for tolerance in [-1.0, 1.0, f64::NAN, f64::INFINITY] {
            assert!(cholesky_psd(&[], 0, tolerance).is_err());
        }

        for (variance, inside, outside) in [
            (9.5367431640625e-15, 4.8828125e-6, 1.953125e-5),
            (1e-8, 0.005, 0.02),
            (0.01048576, 5.12, 20.48),
        ] {
            for (cross, valid) in [(0., true), (inside, true), (outside, false)] {
                for matrix in [
                    [10_000.0, cross, cross, variance],
                    [variance, cross, cross, 10_000.0],
                ] {
                    assert_eq!(validate_covariance_matrix(&matrix, 2).is_ok(), valid);
                }
            }
        }
        assert!(validate_covariance_matrix(&[10_000.0, 0.0, 0.0, -1e-8], 2).is_err());
        assert!(validate_covariance_matrix(&[0.0, 1e-15, 1e-15, 1.0], 2).is_err());
        assert!(validate_covariance_matrix(&[0.0, 0.0, 0.0, 1.0], 2).is_ok());
        assert!(validate_covariance_matrix(&[0.05, -0.05, -0.05, 0.05], 2).is_ok());
        // Pairwise bounds alone do not establish that all three exposures can coexist.
        assert!(
            validate_covariance_matrix(&[1.0, 0.9, 0.9, 0.9, 1.0, -0.9, 0.9, -0.9, 1.0], 3)
                .is_err()
        );
    }

    #[test]
    fn covariance_accepts_exact_cauchy_boundary_after_rounded_normalization() {
        // 36² = 18 × 72, but sqrt(18) × sqrt(72) rounds below 36.
        for (a, b) in [(18.0, 72.0), (72.0, 18.0)] {
            for (boundary, outside) in [(-36., -36.00000000000001), (36., 36.00000000000001)] {
                assert!(validate_covariance_matrix(&[a, boundary, boundary, b], 2).is_ok());
                assert!(validate_covariance_matrix(&[a, outside, outside, b], 2).is_err());
            }
        }
    }

    #[test]
    fn semidefinite_roundoff_and_positive_pivots_use_different_bounds() {
        let equicorrelation = |rho| [1.0, rho, rho, rho, 1.0, rho, rho, rho, 1.0];
        let singular = equicorrelation(-0.5);
        // The strict 3D path resolves det(A) / det(A[0..2,0..2])
        // exactly. The rows are unit vectors at 0, 120 and 240 degrees.
        // The former negative last pivot came solely from rounding sqrt(3)/2.
        for tolerance in [0.0, f64::EPSILON] {
            let factor = cholesky_psd(&singular, 3, tolerance).expect("eigenvalues 0, 1.5, 1.5");
            assert_close(
                factor.get_factor(),
                &[
                    1.,
                    0.,
                    0.,
                    -0.5,
                    0.8660254037844386,
                    0.,
                    -0.5,
                    -0.8660254037844386,
                    0.,
                ],
                f64::EPSILON,
            );
        }
        // Outside the exact three-coordinate path, putting an independent
        // unit axis first leaves the same unresolved binary64 residual.
        let augmented = [
            1., 0., 0., 0., 0., 1., -0.5, -0.5, 0., -0.5, 1., -0.5, 0., -0.5, -0.5, 1.,
        ];
        assert!(cholesky_psd(&augmented, 4, 0.0).is_err());
        assert!(cholesky_psd(&augmented, 4, f64::EPSILON).is_ok());
        let positive = equicorrelation(-0.4999999999999998);
        let factor = cholesky_psd(&positive, 3, 0.0).expect("positive third eigenvalue");
        assert!(factor.get_factor()[8] > 0.);
        assert_eq!(cholesky_pivoted(&positive, 3, 0.0).unwrap().rank, 3);
        let indefinite = equicorrelation(-0.500000000001);
        assert!(validate_covariance_matrix(&indefinite, 3).is_err());
        // These small axes have a materially indefinite direction even in the
        // presence of an unrelated variance which is many orders larger.
        let mixed = [1e20, 0.0, 0.0, 0.0, 1e-20, 2e-20, 0.0, 2e-20, 1e-20];
        assert!(cholesky_psd(&mixed, 3, 0.0).is_err());
    }

    #[test]
    fn normalized_rank_two_gram_remains_admissible_after_a_weak_pivot() {
        // Gram matrix of rows (5,-2), (-5,0), (0,6), (7,-3).
        let mut gram = [
            29., -25., -12., 41., -25., 25., 0., -35., -12., 0., 36., -18., 41., -35., -18., 58.,
        ];
        validate_covariance_matrix(&gram, 4).expect("exact integral Gram matrix");
        gram[15] = 57.999999;
        assert!(validate_covariance_matrix(&gram, 4).is_err());
    }

    #[test]
    fn tied_residual_pivots_use_original_index_after_a_permutation() {
        let matrix = [4.0, 1.0, 0.0, 1.0, 4.0, 0.0, 0.0, 0.0, 9.0];
        let factor = cholesky_psd(&matrix, 3, 0.0).expect("positive definite");
        assert_eq!(
            factor.get_factor(),
            &[2.0, 0.0, 0.0, 0.5, 1.9364916731037085, 0.0, 0.0, 0.0, 3.0],
        );
    }

    #[test]
    fn pivoted_cholesky_is_invariant_to_covariance_scale() {
        for (matrix, expected, tolerance) in [
            (
                [4e-16, 1e-16, 1e-16, 2e-16],
                [2e-8, 0., 5e-9, 1.3228756555322952e-8],
                1e-20,
            ),
            ([4., 1., 1., 2.], [2., 0., 0.5, 1.3228756555322954], 1e-12),
            (
                [4e16, 1e16, 1e16, 2e16],
                [2e8, 0., 5e7, 132287565.55322953],
                1e-4,
            ),
        ] {
            let factor = cholesky_psd(&matrix, 2, 1e-10).expect("scaled SPD covariance");
            assert_close(factor.get_factor(), &expected, tolerance);
        }
    }

    #[test]
    fn linalg_rejects_overflowing_dimensions_without_panicking() {
        let n = usize::MAX;
        assert!(cholesky_psd(&[], n, 1e-10).is_err());
        assert!(cholesky_decomposition(&[], n).is_err());
        assert!(symmetric_eigen(&[], n, f64::EPSILON, 1000).is_err());
        let error = validate_correlation_matrix(&[], n, 1e-10).expect_err("overflowing square");
        assert!(error.to_string().contains("Invalid matrix size"));
        assert!(ledoit_wolf_shrinkage(&[], 2, n).is_err());
    }

    #[test]
    fn pivoted_cholesky_dimension_mismatch() {
        let small = vec![1.0, 0.5, 0.5, 1.0];
        match cholesky_psd(&small, 3, 1e-10) {
            Err(CholeskyError::DimensionMismatch { expected, actual }) => {
                assert_eq!(expected, 3);
                assert_eq!(actual, 4);
            }
            other => panic!("expected DimensionMismatch, got {other:?}"),
        }
    }

    #[test]
    fn pivoted_cholesky_apply_shocks_original_order() {
        // For a 3×3 matrix with a known off-diagonal structure, verify that
        // shocks are generated in the original variable order regardless of which
        // pivot was chosen first.
        let corr = vec![1.0, 0.3, 0.8, 0.3, 1.0, 0.2, 0.8, 0.2, 1.0];
        let f = cholesky_psd(&corr, 3, 1e-10).expect("must succeed");
        assert_close(
            f.get_factor(),
            &[
                1.,
                0.,
                0.,
                0.3,
                0.9539392014169457,
                0.,
                0.8,
                -0.04193139346887672,
                0.5985330051398654,
            ],
            1e-12,
        );
        let mut out = [0.; 3];
        f.apply(&[1., 0., -1.], &mut out).expect("dimension match");
        assert_close(&out, &[1., 0.3, 0.20146699486013464], 1e-12);
    }

    #[test]
    fn pivoted_cholesky_validate_accepts_near_singular() {
        // Demonstrate that validate_correlation_matrix now accepts matrices that
        // the old absolute-threshold path would have rejected as singular.
        // rho = 0.9999 gives second diagonal ≈ 2e-4, well above relative tolerance.
        let rho = 0.9999_f64;
        let corr = vec![1.0, rho, rho, 1.0];
        assert!(
            validate_correlation_matrix(&corr, 2, 1e-10).is_ok(),
            "near-singular but valid PSD matrix should pass validation"
        );
    }

    /// Regression: unpivoted solver path is unchanged.
    #[test]
    fn solver_path_unchanged() {
        // This exercises cholesky_decomposition + cholesky_solve as used by
        // solver_multi LM normal equations. Behavior must not change.
        // Solve [[4, 2], [2, 3]] x = [8, 7] → x = [1.25, 1.5] exactly.
        let a = vec![4.0_f64, 2.0, 2.0, 3.0];
        let l = cholesky_decomposition(&a, 2).expect("positive definite");
        let b = vec![8.0_f64, 7.0];
        let mut x = vec![0.0; 2];
        cholesky_solve(&l, &b, &mut x).expect("solve should succeed");
        assert_close(&x, &[1.25, 1.5], 1e-12);
    }

    #[test]
    fn cholesky_decomposition_rejects_non_positive_definite() {
        let indefinite = vec![1.0_f64, 2.0, 2.0, 1.0];

        assert!(matches!(
            cholesky_decomposition(&indefinite, 2),
            Err(CholeskyError::NotPositiveDefinite { .. })
        ));
    }

    #[test]
    fn cholesky_decomposition_rejects_non_finite_entries() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(matches!(
                cholesky_decomposition(&[bad], 1),
                Err(CholeskyError::NonFiniteInput { .. })
            ));
        }
    }

    #[test]
    fn cholesky_solve_rejects_dimension_mismatch_and_singular_diagonal() {
        let mut x = vec![0.0_f64; 2];
        assert!(cholesky_solve(&[1.0, 0.0, 0.0, 1.0], &[1.0], &mut x).is_err());

        let singular_chol = vec![1.0_f64, 0.0, 0.0, 0.0];
        let mut x = vec![0.0_f64; 2];
        assert!(cholesky_solve(&singular_chol, &[1.0, 1.0], &mut x).is_err());
    }

    #[test]
    fn cholesky_solve_accepts_small_nonzero_diagonals() {
        let chol = vec![1.0e-12_f64];
        let b = vec![2.0e-24_f64];
        let mut x = vec![0.0_f64];

        cholesky_solve(&chol, &b, &mut x).expect("scaled one-dimensional solve should succeed");

        assert!((x[0] - 2.0).abs() < 1e-12, "x={}", x[0]);
    }

    #[test]
    fn cholesky_factorization_and_solve_are_invariant_to_system_scale() {
        // Independent exact solution: [[4, 1], [1, 2]] * [2, -1] = [7, 0].
        // Factor tolerances retain 1e-12 in the base system's units.
        for (matrix, b, expected, tolerance) in [
            (
                [4e-300, 1e-300, 1e-300, 2e-300],
                7e-300,
                [2e-150, 0., 5e-151, 1.3228756555322952e-150],
                1e-162,
            ),
            (
                [4e-24, 1e-24, 1e-24, 2e-24],
                7e-24,
                [2e-12, 0., 5e-13, 1.3228756555322952e-12],
                1e-24,
            ),
            (
                [4., 1., 1., 2.],
                7.,
                [2., 0., 0.5, 1.3228756555322954],
                1e-12,
            ),
            (
                [4e24, 1e24, 1e24, 2e24],
                7e24,
                [2e12, 0., 5e11, 1322875655532.2952],
                1.,
            ),
            (
                [4e300, 1e300, 1e300, 2e300],
                7e300,
                [2e150, 0., 5e149, 1.3228756555322954e150],
                1e138,
            ),
        ] {
            let factor = cholesky_decomposition(&matrix, 2).expect("scaled SPD matrix");
            assert_close(&factor, &expected, tolerance);
            let mut solution = [0.; 2];
            cholesky_solve(&factor, &[b, 0.0], &mut solution).expect("factored scaled system");
            assert_close(&solution, &[2., -1.], 1e-12);
        }
    }

    #[test]
    fn cholesky_factorization_rejects_singular_systems_at_every_scale() {
        for (scale, small) in [(1e-300, 1e-322), (1., 1e-22), (1e300, 1e278)] {
            let positive = cholesky_decomposition(&[scale, 0., 0., small], 2)
                .expect("both diagonal entries are positive");
            assert!(positive[0] > 0.0 && positive[3] > 0.0);
            for matrix in [
                [0.0; 4],
                [scale, 0.0, 0.0, 0.0],
                [scale, scale, scale, scale],
            ] {
                assert!(matches!(
                    cholesky_decomposition(&matrix, 2),
                    Err(CholeskyError::Singular { .. })
                ));
            }
        }
    }

    #[test]
    fn cholesky_solve_rejects_nonfinite_inputs_before_writing_output() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for factor in [[bad, 0.0, 0.0, 1.0], [1.0, 0.0, bad, 1.0]] {
                let mut x = [7.0, 8.0];
                assert!(cholesky_solve(&factor, &[1.0, 1.0], &mut x).is_err());
                assert_eq!(x, [7.0, 8.0]);
            }
            let mut x = [7.0];
            assert!(cholesky_solve(&[1.0], &[bad], &mut x).is_err());
            assert_eq!(x, [7.0]);
        }
    }

    #[test]
    fn cholesky_solve_ignores_unused_upper_triangle() {
        let mut x = [0.0, 0.0];
        cholesky_solve(&[1.0, f64::NAN, 0.0, 2.0], &[2.0, 12.0], &mut x)
            .expect("only the lower triangle is consumed");
        assert_eq!(x, [2.0, 3.0]);
    }

    #[test]
    fn cholesky_solve_rejects_overflow_from_finite_inputs() {
        let mut x = [0.0];
        assert!(cholesky_solve(&[1.0e-160], &[1.0], &mut x).is_err());
    }

    #[test]
    fn the_two_triangular_solves_compose_to_the_cholesky_solve_bit_for_bit() {
        let a = vec![4.0_f64, 2.0, 0.6, 2.0, 3.0, 0.4, 0.6, 0.4, 1.5];
        let l = cholesky_decomposition(&a, 3).expect("positive definite");
        let b = [8.0_f64, 7.0, -0.3];
        let mut whole = [0.0; 3];
        cholesky_solve(&l, &b, &mut whole).expect("whole solve");

        let mut y = [0.0; 3];
        solve_lower_triangular(&l, &b, &mut y).expect("forward half");
        let mut x = [0.0; 3];
        solve_lower_triangular_transpose(&l, &y, &mut x).expect("backward half");
        assert_eq!(x, whole);

        // NumPy 2.5.1 solve on the lower factor and original matrix.
        assert_close(&y, &[4., 2.1213203435596424, -1.3920209840116728], 1e-12);
        assert_close(
            &x,
            &[1.396797153024911, 1.5587188612099645, -1.1743772241992885],
            1e-12,
        );
    }

    #[test]
    fn triangular_solves_reject_bad_shapes_singular_diagonals_and_non_finite_input() {
        let identity = [1.0, 0.0, 0.0, 1.0];
        let singular = [1.0_f64, 0.0, 0.0, 0.0];
        type Solve = fn(&[f64], &[f64], &mut [f64]) -> crate::Result<()>;
        for solve in [
            solve_lower_triangular as Solve,
            solve_lower_triangular_transpose as Solve,
        ] {
            let mut x = [0.0; 2];
            assert!(solve(&identity, &[1.0], &mut x).is_err());
            assert!(solve(&identity, &[1.0, 1.0], &mut x[..1]).is_err());
            assert!(solve(&singular, &[1.0, 1.0], &mut x).is_err());
            for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                assert!(solve(&identity, &[1.0, bad], &mut x).is_err());
                assert!(solve(&[1.0, 0.0, bad, 1.0], &[1.0, 1.0], &mut x).is_err());
            }
            // An overflow from finite inputs is an error, not an infinity.
            let mut one = [0.0];
            assert!(solve(&[1.0e-160], &[1.0e160], &mut one).is_err());
        }
    }

    #[test]
    fn triangular_solves_ignore_the_upper_triangle() {
        let l = [1.0, f64::NAN, 3.0, 2.0];
        let mut y = [0.0; 2];
        solve_lower_triangular(&l, &[2.0, 12.0], &mut y).expect("forward half");
        assert_eq!(y, [2.0, 3.0]);
        let mut x = [0.0; 2];
        solve_lower_triangular_transpose(&l, &[11.0, 6.0], &mut x).expect("backward half");
        assert_eq!(x, [2.0, 3.0]);
    }

    #[test]
    fn cholesky_solve_many_agrees_with_one_solve_per_column() {
        // NumPy 2.5.1 solve on the original decaying kernels and mixed-sign
        // right-hand sides. All three matrices use row-major order.
        #[derive(serde::Deserialize)]
        struct Case {
            n: usize,
            m: usize,
            matrix: Vec<f64>,
            rhs: Vec<f64>,
            solution: Vec<f64>,
        }
        let cases: [Case; 6] =
            serde_json::from_str(include_str!("../../../tests/data/cholesky_many.json")).unwrap();
        for Case {
            n,
            m,
            matrix,
            rhs,
            solution,
        } in cases
        {
            let l = cholesky_decomposition(&matrix, n).expect("positive definite");
            let x = cholesky_solve_many(&l, n, &rhs).expect("solve");
            assert_eq!(x.len(), n * m);
            assert_close(&x, &solution, 1e-13);
            let mut solved = vec![0.; n];
            for j in 0..m {
                let column: Vec<_> = rhs.chunks_exact(m).map(|row| row[j]).collect();
                cholesky_solve(&l, &column, &mut solved).expect("solve");
                for (actual, expected) in solved.iter().zip(solution.chunks_exact(m)) {
                    assert!((actual - expected[j]).abs() <= 1e-13);
                }
            }
        }
    }

    #[test]
    fn cholesky_solve_many_solves_a_matrix_of_separate_blocks() {
        // Two blocks that share nothing and a last variable tied to both:
        // the factor holds exact zeros between the blocks.
        let n = 7;
        let a = [
            2.0,
            0.25,
            0.16666666666666666,
            0.0,
            0.0,
            0.0,
            0.1,
            0.25,
            2.0,
            0.25,
            0.0,
            0.0,
            0.0,
            0.2,
            0.16666666666666666,
            0.25,
            2.0,
            0.0,
            0.0,
            0.0,
            0.30000000000000004,
            0.0,
            0.0,
            0.0,
            3.0,
            0.25,
            0.16666666666666666,
            0.4,
            0.0,
            0.0,
            0.0,
            0.25,
            3.0,
            0.25,
            0.5,
            0.0,
            0.0,
            0.0,
            0.16666666666666666,
            0.25,
            3.0,
            0.6000000000000001,
            0.1,
            0.2,
            0.30000000000000004,
            0.4,
            0.5,
            0.6000000000000001,
            3.0,
        ];
        let l = cholesky_decomposition(&a, n).expect("positive definite");
        assert!((3..6).all(|i| (0..3).all(|k| l[i * n + k] == 0.0)));
        let x = cholesky_solve_many(&l, n, &a).expect("solve");
        // A solved against its own columns is the identity.
        assert_close(
            &x,
            &[
                1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                1.0,
            ],
            1e-14,
        );
    }

    #[test]
    fn cholesky_solve_many_reads_right_hand_sides_as_columns() {
        // L = [[2, 0], [1, 1]], so A = [[4, 2], [2, 2]]; the columns (8, 6)
        // and (4, 2) solve to (1, 2) and (1, 0).
        let l = [2.0, 0.0, 1.0, 1.0];
        let x = cholesky_solve_many(&l, 2, &[8.0, 4.0, 6.0, 2.0]).expect("solve");
        assert_eq!(x, [1.0, 1.0, 2.0, 0.0]);
        // One column is the single solve's vector.
        assert_eq!(
            cholesky_solve_many(&l, 2, &[8.0, 6.0]).expect("solve"),
            [1.0, 2.0]
        );
    }

    #[test]
    fn cholesky_solve_many_of_nothing_is_empty() {
        assert!(cholesky_solve_many(&[], 0, &[]).expect("empty").is_empty());
        assert!(
            cholesky_solve_many(&[1.0, 0.0, 0.0, 1.0], 2, &[])
                .expect("no right-hand side")
                .is_empty()
        );
    }

    #[test]
    fn cholesky_solve_many_ignores_the_upper_triangle() {
        let x = cholesky_solve_many(&[2.0, f64::NAN, 1.0, 1.0], 2, &[8.0, 6.0]).expect("solve");
        assert_eq!(x, [1.0, 2.0]);
    }

    #[test]
    fn cholesky_solve_many_rejects_bad_shapes_singular_diagonals_and_non_finite_input() {
        let identity = [1.0, 0.0, 0.0, 1.0];
        assert!(cholesky_solve_many(&identity, 3, &[1.0; 3]).is_err());
        assert!(cholesky_solve_many(&identity, 2, &[1.0; 3]).is_err());
        assert!(cholesky_solve_many(&[], 0, &[1.0]).is_err());
        assert!(cholesky_solve_many(&[1.0, 0.0, 0.0, 0.0], 2, &[1.0; 2]).is_err());
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(cholesky_solve_many(&identity, 2, &[1.0, bad]).is_err());
            assert!(cholesky_solve_many(&[1.0, 0.0, bad, 1.0], 2, &[1.0; 2]).is_err());
        }
        // An overflow from finite inputs is an error, not an infinity.
        assert!(cholesky_solve_many(&[1.0e-160], 1, &[1.0e160]).is_err());
    }
    #[test]
    fn apply_lower_triangular_preserves_both_factor_columns() {
        let corr = [1.0, 0.5, 0.5, 1.0];
        let l = cholesky_decomposition(&corr, 2).expect("positive definite");
        assert_close(&l, &[1., 0., 0.5, 0.8660254037844386], 1e-12);
        let e0 = apply_lower_triangular(&l, 2, &[1.0, 0.0]).expect("dimensions match");
        let e1 = apply_lower_triangular(&l, 2, &[0.0, 1.0]).expect("dimensions match");
        assert_close(&e0, &[1., 0.5], 1e-12);
        assert_close(&e1, &[0., 0.8660254037844386], 1e-12);
    }

    #[test]
    fn apply_lower_triangular_many_keeps_consecutive_observation_rows() {
        let factor = [2.0, f64::NAN, 1.0, 3.0];
        let rows = [1.0, 2.0, -1.0, 1.0, 0.5, 0.0];
        assert_eq!(
            apply_lower_triangular_many(&factor, 2, &rows).expect("three valid draws"),
            [2.0, 7.0, -2.0, 2.0, 1.0, 0.5],
        );
        assert!(apply_lower_triangular_many(&factor, 2, &rows[..5]).is_err());
        assert!(apply_lower_triangular_many(&factor, 2, &[1.0, f64::INFINITY]).is_err());
    }

    #[test]
    fn apply_lower_triangular_rejects_dimension_mismatch() {
        let l = vec![1.0, 0.0, 0.5, 0.866];
        assert!(apply_lower_triangular(&l, 3, &[1.0, 0.0, 0.0]).is_err());
        assert!(apply_lower_triangular(&l, 2, &[1.0]).is_err());
    }

    #[test]
    fn apply_lower_triangular_handles_empty_input() {
        let out = apply_lower_triangular(&[], 0, &[]).expect("empty dimensions are consistent");
        assert!(out.is_empty());
    }
}

mod ledoit_wolf_tests {
    use super::{ledoit_wolf_shrinkage, ledoit_wolf_shrinkage_with_multiplier};

    /// For one variable with two symmetric observations ±2^600, the
    /// population variance 2^1200 is outside binary64. Converting units
    /// by 2^-600 gives exactly 2^600 without changing the zero intensity.
    #[test]
    fn ledoit_wolf_converts_units_before_restoring_covariance() {
        let large = f64::from_bits(0x6570_0000_0000_0000);
        let data = [large, -large];
        let multiplier = f64::from_bits(0x1a70_0000_0000_0000);
        let result = ledoit_wolf_shrinkage_with_multiplier(&data, 2, 1, multiplier)
            .expect("finite converted variance");
        assert_eq!(result.covariance, [large]);
        assert_eq!(result.shrinkage, 0.0);
        assert!(ledoit_wolf_shrinkage(&data, 2, 1).is_err());
        for invalid in [0.0, -1.0, f64::INFINITY, f64::NAN] {
            assert!(ledoit_wolf_shrinkage_with_multiplier(&[1.0, -1.0], 2, 1, invalid).is_err());
        }
    }

    /// Hand-worked example (arithmetic reproduced in the rustdoc).
    ///
    /// T = 4 observations of N = 2 zero-mean factors, row-major:
    /// X = [(1, 1), (−1, −1), (2, −2), (−2, 2)]
    ///
    /// S = XᵀX/T = [[2.5, −1.5], [−1.5, 2.5]]
    /// μ = tr(S)/N = 2.5
    /// d² = ‖S − μI‖² = (0² + 1.5² + 1.5² + 0²)/2 = 2.25
    /// per-observation norms ‖x_t x_tᵀ − S‖²:
    /// t1/t2: outer = [[1,1],[1,1]], diff = [[−1.5,2.5],[2.5,−1.5]],
    /// Σ(entries²)/2 = (2·2.25 + 2·6.25)/2 = 8.5
    /// t3/t4: outer = [[4,−4],[−4,4]], diff = [[1.5,−2.5],[−2.5,1.5]],
    /// Σ(entries²)/2 = 8.5
    /// b̄² = (1/T²)·Σ_t ‖x_t x_tᵀ − S‖² = (4 · 8.5)/16 = 2.125
    /// b² = min(b̄², d²) = 2.125 ⇒ δ* = b²/d² = 2.125/2.25 = 17/18
    /// Σ* = δ*·μ·I + (1 − δ*)·S
    /// = [[2.5, −1.5/18], [−1.5/18, 2.5]] = [[2.5, −1/12], [−1/12, 2.5]]
    #[test]
    fn ledoit_wolf_matches_hand_worked_two_factor_example() {
        let observations = [1.0, 1.0, -1.0, -1.0, 2.0, -2.0, -2.0, 2.0];
        let result = ledoit_wolf_shrinkage(&observations, 4, 2).unwrap();
        assert!(
            (result.shrinkage - 0.9444444444444444).abs() < 1e-14,
            "delta* must be 17/18, got {}",
            result.shrinkage
        );
        let expected = [2.5, -0.08333333333333333, -0.08333333333333333, 2.5];
        for (idx, (got, want)) in result.covariance.iter().zip(expected.iter()).enumerate() {
            assert!(
                (got - want).abs() < 1e-13,
                "covariance[{idx}]: expected {want}, got {got}"
            );
        }
    }

    #[test]
    fn ledoit_wolf_preserves_hand_worked_estimate_under_extreme_rescaling() {
        // Offline decimal rescaling of the hand-worked 17/18 example.
        // Absolute bounds in covariance units retain the same 1e-13
        // allowance in unit-scale coordinates.
        for (observations, reference, tol) in [
            (
                [
                    1e-150, 1e-150, -1e-150, -1e-150, 2e-150, -2e-150, -2e-150, 2e-150,
                ],
                [
                    2.5e-300,
                    -8.333333333333334e-302,
                    -8.333333333333334e-302,
                    2.5e-300,
                ],
                1e-313,
            ),
            (
                [
                    1e-100, 1e-100, -1e-100, -1e-100, 2e-100, -2e-100, -2e-100, 2e-100,
                ],
                [
                    2.5e-200,
                    -8.333333333333334e-202,
                    -8.333333333333334e-202,
                    2.5e-200,
                ],
                1e-213,
            ),
            (
                [1.0, 1.0, -1.0, -1.0, 2.0, -2.0, -2.0, 2.0],
                [2.5, -0.08333333333333333, -0.08333333333333333, 2.5],
                1e-13,
            ),
            (
                [
                    1e+100, 1e+100, -1e+100, -1e+100, 2e+100, -2e+100, -2e+100, 2e+100,
                ],
                [
                    2.5e+200,
                    -8.333333333333333e+198,
                    -8.333333333333333e+198,
                    2.5e+200,
                ],
                1e+187,
            ),
            (
                [
                    1e+150, 1e+150, -1e+150, -1e+150, 2e+150, -2e+150, -2e+150, 2e+150,
                ],
                [
                    2.5e+300,
                    -8.333333333333334e+298,
                    -8.333333333333334e+298,
                    2.5e+300,
                ],
                1e+287,
            ),
        ] {
            let result = ledoit_wolf_shrinkage(&observations, 4, 2).expect("finite covariance");
            assert!((result.shrinkage - 0.9444444444444444).abs() < 1e-14);
            assert_eq!(result.covariance.len(), 4);
            for (actual, target) in result.covariance.iter().zip(reference) {
                assert!((actual - target).abs() < tol);
            }
        }
    }

    #[test]
    fn ledoit_wolf_centers_large_constants_without_erasing_other_columns() {
        let observations = [1e308, 1.0, 1e308, -1.0, 1e308, 2.0, 1e308, -2.0];
        let result = ledoit_wolf_shrinkage(&observations, 4, 2).expect("finite centered data");
        // S = diag(0, 2.5), mu = 1.25, d² = 25/16, b² = 9/32.
        assert!((result.shrinkage - 0.18).abs() < 1e-14);
        for (actual, expected) in result.covariance.iter().zip([0.225, 0.0, 0.0, 2.275]) {
            assert!((actual - expected).abs() < 1e-13);
        }
        let constant = ledoit_wolf_shrinkage(&[1e308; 8], 4, 2).expect("zero covariance");
        assert_eq!(constant.shrinkage, 0.0);
        assert_eq!(constant.covariance, [0.0; 4]);
    }

    #[test]
    fn ledoit_wolf_rejects_unrepresentable_covariance() {
        let result = ledoit_wolf_shrinkage(&[1e308, -1e308], 2, 1);
        assert!(matches!(result, Err(crate::Error::Internal(_))));
    }

    #[test]
    fn ledoit_wolf_restores_finite_covariance_when_scale_squared_overflows() {
        // E[X²] = (2 * (1.4e154)²) / 4 = 9.8e307 is finite, although
        // directly squaring the largest centered observation overflows.
        let result = ledoit_wolf_shrinkage(&[1.4e154, -1.4e154, 0.0, 0.0], 4, 1)
            .expect("representable variance");
        assert_eq!(result.shrinkage, 0.0);
        assert!((result.covariance[0] / 9.8e307 - 1.0).abs() < 1e-14);
    }

    /// Demeaning: adding a constant to a column must not change the estimate.
    #[test]
    fn ledoit_wolf_is_invariant_to_column_shifts() {
        let base = [1.0, 1.0, -1.0, -1.0, 2.0, -2.0, -2.0, 2.0];
        // Column 0 shifted by +10; column 1 unchanged.
        let shifted = [11.0, 1.0, 9.0, -1.0, 12.0, -2.0, 8.0, 2.0];
        let a = ledoit_wolf_shrinkage(&base, 4, 2).unwrap();
        let b = ledoit_wolf_shrinkage(&shifted, 4, 2).unwrap();
        assert!((a.shrinkage - b.shrinkage).abs() < 1e-12);
        for (x, y) in a.covariance.iter().zip(b.covariance.iter()) {
            assert!((x - y).abs() < 1e-12);
        }
    }

    /// Degenerate case d² = 0 (S is already a multiple of the identity):
    /// return S unchanged with shrinkage 0.
    ///
    /// X = [(1, 1), (1, −1), (−1, 1), (−1, −1)] → S = I, μ = 1, d² = 0.
    #[test]
    fn ledoit_wolf_degenerate_identity_sample_returns_s() {
        let observations = [1.0, 1.0, 1.0, -1.0, -1.0, 1.0, -1.0, -1.0];
        let result = ledoit_wolf_shrinkage(&observations, 4, 2).unwrap();
        assert!(result.shrinkage.abs() < 1e-14);
        let expected = [1.0, 0.0, 0.0, 1.0];
        for (got, want) in result.covariance.iter().zip(expected.iter()) {
            assert!((got - want).abs() < 1e-14);
        }
    }

    #[test]
    fn ledoit_wolf_retains_local_offsets_and_mixed_units() {
        let adjacent = ledoit_wolf_shrinkage(&[1e16, 1e16 + 2.0], 2, 1).unwrap();
        assert_eq!(adjacent.covariance, [1.0]);
        let (huge, tiny) = (3.273390607896142e150, 3.054936363499605e-151);
        let mixed = ledoit_wolf_shrinkage(&[huge, tiny, -huge, -tiny], 2, 2).unwrap();
        assert_eq!(mixed.shrinkage, 0.0);
        assert_eq!(
            mixed.covariance,
            [1.0715086071862673e301, 1.0, 1.0, 9.332636185032189e-302]
        );
    }

    #[test]
    fn ledoit_wolf_retains_small_positive_target_distance() {
        let e = 2.409919865102884e-181;
        let got = ledoit_wolf_shrinkage(&[1.0, 0.0, -1.0, 0.0, e, 1.0, -e, -1.0], 4, 2).unwrap();
        assert_eq!(got.shrinkage, 1.0);
        assert_eq!(got.covariance, [0.5, 0.0, 0.0, 0.5]);
    }

    #[test]
    fn rounded_unit_intensity_preserves_the_small_sample_contribution() {
        let b = 1.9318516525781366;
        let near_cap = ledoit_wolf_shrinkage(&[1.0, 1.0, -1.0, -1.0, b, -b, -b, b], 4, 2).unwrap();
        assert_eq!(near_cap.shrinkage, 1.0);
        assert!((near_cap.covariance[1] / -6.23737371524e-17 - 1.0).abs() < 1e-10);
    }

    #[test]
    fn ledoit_wolf_near_cap_and_mixed_scale_controls() {
        // Exact rational evaluation of CORE-NUMERICS-11 for four opposing
        // rows. Adjacent b values straddle the cap at a common 2^500 scale.
        let a = 3.273390607896142e150;
        for (b, delta, off_diagonal) in [
            (6.323705055397912e150, 1.0, 0.0),
            (6.323705055397913e150, 1.0, -6.683399622116866e284),
            (
                6.323705055397914e150,
                0.9999999999999998,
                -3.5822860939408717e285,
            ),
        ] {
            let result = ledoit_wolf_shrinkage(&[a, a, -a, -a, b, -b, -b, b], 4, 2).unwrap();
            assert!((result.shrinkage - delta).abs() <= f64::EPSILON);
            assert!((result.covariance[1] - off_diagonal).abs() <= 1e271);
            assert_eq!(result.covariance[1], result.covariance[2]);
            assert!((result.covariance[0] - 2.53521658497639e301).abs() <= 1e286);
        }
        // ±(2^500,2^-500), then two zero rows. The target fills the small
        // axis while retaining half the off-diagonal population covariance.
        let t = 3.054936363499605e-151;
        let result = ledoit_wolf_shrinkage(&[a, t, -a, -t, 0., 0., 0., 0.], 4, 2).unwrap();
        assert_eq!(result.shrinkage, 0.5);
        assert_eq!(
            result.covariance,
            [4.0181572769485025e300, 0.25, 0.25, 1.3393857589828342e300]
        );
    }

    #[test]
    fn ledoit_wolf_rejects_bad_input() {
        // t < 2
        assert!(ledoit_wolf_shrinkage(&[1.0, 2.0], 1, 2).is_err());
        // n == 0
        assert!(ledoit_wolf_shrinkage(&[], 2, 0).is_err());
        // len mismatch
        assert!(ledoit_wolf_shrinkage(&[1.0, 2.0, 3.0], 2, 2).is_err());
        // non-finite
        assert!(ledoit_wolf_shrinkage(&[1.0, f64::NAN, 2.0, 3.0], 2, 2).is_err());
    }

    #[test]
    fn asymmetric_matrices_are_rejected_across_factorizations() {
        use crate::math::linalg::{
            CholeskyError, cholesky_decomposition, cholesky_psd, symmetric_eigen,
        };
        let asym = vec![1.0, 0.5, 0.4, 1.0];
        assert!(matches!(
            cholesky_decomposition(&asym, 2),
            Err(CholeskyError::NotSymmetric { row: 0, col: 1, .. })
        ));
        assert!(matches!(
            cholesky_psd(&asym, 2, 1e-10),
            Err(CholeskyError::NotSymmetric { row: 0, col: 1, .. })
        ));
        assert!(matches!(
            symmetric_eigen(&asym, 2, f64::EPSILON, 1000),
            Err(CholeskyError::NotSymmetric { row: 0, col: 1, .. })
        ));

        // Up-front negative diagonal check reports the exact offending row.
        let neg_diag = vec![1.0, 0.0, 0.0, -0.25];
        assert!(matches!(
            cholesky_psd(&neg_diag, 2, 1e-10),
            Err(CholeskyError::NotPositiveDefinite { row: 1, diag }) if (diag - -0.25).abs() < 1e-15
        ));
    }

    #[test]
    fn cholesky_error_kind_separates_validation_and_computation() {
        use crate::ErrorKind;
        use crate::math::linalg::CholeskyError;

        assert_eq!(
            CholeskyError::DimensionMismatch {
                expected: 2,
                actual: 3
            }
            .kind(),
            ErrorKind::Validation
        );
        assert_eq!(
            CholeskyError::NonFiniteInput {
                value: f64::NAN,
                row: 0,
                col: 0
            }
            .kind(),
            ErrorKind::Validation
        );
        assert_eq!(
            CholeskyError::NotSymmetric {
                row: 0,
                col: 1,
                diff: 0.1,
                tolerance: 1e-12
            }
            .kind(),
            ErrorKind::Validation
        );
        assert_eq!(
            CholeskyError::NotPositiveDefinite { diag: -0.1, row: 1 }.kind(),
            ErrorKind::Computation
        );
        assert_eq!(
            CholeskyError::Singular {
                value: 0.0,
                row: 1,
                col: 1,
                threshold: 1e-12
            }
            .kind(),
            ErrorKind::Computation
        );
        assert_eq!(
            CholeskyError::NonFiniteOutput {
                value: f64::INFINITY,
                row: 0,
            }
            .kind(),
            ErrorKind::Computation
        );
    }

    #[test]
    fn correlation_factor_apply_rejects_non_finite_input_without_mutating_output() {
        use crate::math::linalg::{CholeskyError, cholesky_psd};

        let matrix = [1.0, 0.5, 0.5, 1.0];
        let factor = cholesky_psd(&matrix, 2, 1e-10).expect("valid factor");
        let mut correlated = [42.0, -7.0];
        let err = factor
            .apply(&[1.0, f64::NAN], &mut correlated)
            .expect_err("non-finite independent sample must fail");
        assert!(matches!(err, CholeskyError::NonFiniteInput { .. }));
        assert_eq!(correlated, [42.0, -7.0]);
    }

    #[test]
    fn correlation_factor_apply_rejects_non_finite_output() {
        use crate::math::linalg::{CholeskyError, cholesky_psd};

        let matrix = [1.0, 0.5, 0.5, 1.0];
        let factor = cholesky_psd(&matrix, 2, 1e-10).expect("valid factor");
        let mut correlated = [0.0; 2];
        let err = factor
            .apply(&[f64::MAX, f64::MAX], &mut correlated)
            .expect_err("overflowing product must fail");
        assert!(matches!(err, CholeskyError::Computation { .. }));
    }

    #[test]
    fn apply_lower_triangular_rejects_non_finite_inputs_and_overflow() {
        use crate::math::linalg::apply_lower_triangular;

        let valid_l = [1.0, 0.0, 0.5, 1.0];
        assert!(matches!(
            apply_lower_triangular(&valid_l, 2, &[1.0, f64::INFINITY]),
            Err(crate::Error::Input(
                crate::error::InputError::NonFiniteValue { .. }
            ))
        ));
        assert!(matches!(
            apply_lower_triangular(&[1.0, 0.0, f64::NAN, 1.0], 2, &[1.0, 1.0]),
            Err(crate::Error::Input(
                crate::error::InputError::NonFiniteValue { .. }
            ))
        ));
        assert!(matches!(
            apply_lower_triangular(&valid_l, 2, &[f64::MAX, f64::MAX]),
            Err(crate::Error::Internal(_))
        ));
    }

    #[test]
    fn validate_correlation_matrix_enforces_exact_unit_bounds() {
        use crate::math::linalg::{CorrelationError, validate_correlation_matrix};

        let over = [1.0, 1.0 + 1e-13, 1.0 + 1e-13, 1.0];
        assert!(matches!(
            validate_correlation_matrix(&over, 2, 1e-10),
            Err(CorrelationError::OutOfBounds { i: 0, j: 1, .. })
        ));
        let under = [1.0, -1.0 - 1e-13, -1.0 - 1e-13, 1.0];
        assert!(matches!(
            validate_correlation_matrix(&under, 2, 1e-10),
            Err(CorrelationError::OutOfBounds { i: 0, j: 1, .. })
        ));
    }

    #[test]
    fn sample_covariance_and_shared_ledoit_wolf_match_and_preserve_offset_scale() {
        use crate::math::linalg::{ledoit_wolf_shrinkage, sample_and_ledoit_wolf_covariance};
        let obs = [
            1.0e15 + 1.0,
            1.0e15 - 2.0,
            1.0e15 - 1.0,
            1.0e15 + 2.0,
            1.0e15 + 2.0,
            1.0e15 + 1.0,
            1.0e15 - 2.0,
            1.0e15 - 1.0,
        ];
        let (sample, lw) = sample_and_ledoit_wolf_covariance(&obs, 4, 2).expect("shared");
        let solo_lw = ledoit_wolf_shrinkage(&obs, 4, 2).expect("solo lw");

        assert_eq!(lw, solo_lw);
        // Zero-centered columns: [1, -1, 2, -2] and [-2, 2, 1, -1]
        // sum of squares = 10 -> population diag 2.5, cross product = 0.
        assert!((sample[0] - 2.5).abs() < 1e-10);
        assert!((sample[3] - 2.5).abs() < 1e-10);
        assert!(sample[1].abs() < 1e-10);
    }

    /// The upper binary64 neighbor of √2 squares to more than 2.
    /// Dividing it by the rounded √2 would nevertheless return exactly 1.
    #[test]
    fn covariance_pair_rejects_excess_hidden_by_unit_quotient() {
        use super::{covariance_from_correlation, covariance_pair_correlation};
        let upper = f64::from_bits(0x3ff6_a09e_667f_3bcd);
        let lower = f64::from_bits(0x3ff6_a09e_667f_3bcc);
        for invalid in [upper, -upper] {
            assert!(covariance_pair_correlation(invalid, 1.0, 2.0).is_err());
        }
        assert_eq!(covariance_from_correlation(-1.0, 1.0, 2.0).unwrap(), -lower);
        assert!(covariance_pair_correlation(-lower, 1.0, 2.0).is_ok());
        assert_eq!(
            covariance_from_correlation(-1.0, 300.0, 300.0).unwrap(),
            -300.0
        );
        assert!(covariance_pair_correlation(-300.00000000000006, 300.0, 300.0).is_err());
        assert!(covariance_from_correlation(1.0000000000000002, 300.0, 300.0).is_err());
        // At the subnormal floor √3 units rounds to two, but only one fits.
        let u = f64::from_bits(1);
        let three = f64::from_bits(3);
        assert_eq!(covariance_from_correlation(1.0, u, three).unwrap(), u);
        assert!(covariance_pair_correlation(f64::from_bits(2), u, three).is_err());
    }

    #[test]
    fn covariance_construction_rounds_only_after_scaling() -> crate::Result<()> {
        use crate::math::linalg::covariance_from_correlation;
        // Round 3√6/4 and -3√2/4 once from 70-digit decimal arithmetic.
        // Rounding the root first misses by one ulp in opposite directions.
        assert_eq!(
            covariance_from_correlation(0.75, 2., 3.)?,
            1.8371173070873836
        );
        assert_eq!(
            covariance_from_correlation(-0.75, 2., 1.)?,
            -1.0606601717798212
        );

        // u = 2^-53. With variance product 1-u and rho = (1-u)/2,
        // the exact squared covariance (1-u)^3/4 exceeds the lower
        // midpoint squared (1-1.5u)^2/4 by u²(3-4u)/16.
        let v = f64::from_bits(0x3fef_ffff_ffff_ffff);
        let rho = f64::from_bits(0x3fdf_ffff_ffff_ffff);
        assert_eq!(
            covariance_from_correlation(rho, 1., v)?,
            f64::from_bits(0x3fdf_ffff_ffff_ffff)
        );
        // Binary64 0.1 exceeds 1/10. Five subnormal units times that
        // correlation lie strictly above the midpoint between zero and one.
        let tiny = f64::from_bits(5);
        assert_eq!(
            covariance_from_correlation(0.1, tiny, tiny)?,
            f64::from_bits(1)
        );
        Ok(())
    }

    #[test]
    fn covariance_normalization_resolves_a_near_tie_on_a_normal_binade() -> crate::Result<()> {
        use crate::math::linalg::covariance_pair_correlation;
        // u = 2^-52, cov = (1 + 2u)/2, v = 1 + 3u. The square of
        // cov/√v exceeds the lower midpoint squared, (1 + u/2)²/4,
        // by just 3u²(1-u)/(16v). A compensated quotient alone ties
        // and rounds down. The nearest value is (1 + u)/2.
        let cov = f64::from_bits(0x3fe0_0000_0000_0002);
        let v = f64::from_bits(0x3ff0_0000_0000_0003);
        let nearest = f64::from_bits(0x3fe0_0000_0000_0001);
        assert_eq!(covariance_pair_correlation(cov, 1., v)?, Some(nearest));
        assert_eq!(covariance_pair_correlation(-cov, v, 1.)?, Some(-nearest));
        // For cov = 3/4 + u and v = 1 + 2u the excess over (3/4 + u/4)²
        // is u²(3-2u)/(16v). Both dividing by the rounded root and using
        // only the compensated quotient return 3/4.
        let cov = f64::from_bits(0x3fe8_0000_0000_0002);
        let v = f64::from_bits(0x3ff0_0000_0000_0002);
        let nearest = f64::from_bits(0x3fe8_0000_0000_0001);
        assert_eq!(covariance_pair_correlation(cov, 1., v)?, Some(nearest));
        Ok(())
    }

    #[test]
    fn covariance_normalization_resolves_the_subnormal_midpoint() -> crate::Result<()> {
        use crate::math::linalg::covariance_pair_correlation;
        // u is the least positive subnormal. For variance product 4, u/2
        // ties to zero. The preceding product puts the exact quotient
        // strictly above u/2 even though the normalized mantissa can tie.
        let u = f64::from_bits(1);
        let below_four = f64::from_bits(0x400f_ffff_ffff_ffff);
        assert!(covariance_pair_correlation(u, 1., 4.).is_err());
        assert_eq!(covariance_pair_correlation(u, 1., below_four)?, Some(u));
        assert_eq!(covariance_pair_correlation(-u, below_four, 1.)?, Some(-u));
        // With cov = 1.25 × 2^-1022 and v = 1.5625 + 2^-51, cov²/v lies
        // strictly between (2^52 − 1.5)²u² and (2^52 − 0.5)²u².
        // Double rounding would report the first normal instead.
        let cov = f64::from_bits(0x0014_0000_0000_0000);
        let v = f64::from_bits(0x3ff9_0000_0000_0002);
        assert_eq!(
            covariance_pair_correlation(cov, 1., v)?,
            Some(f64::from_bits(0x000f_ffff_ffff_ffff))
        );
        Ok(())
    }

    #[test]
    fn covariance_to_correlation_handles_scales_and_zero_axes() {
        use crate::math::linalg::covariance_to_correlation;
        // Tiny & huge diagonal scales keep exact unit correlation and reject coupling to zero axes.
        let tiny = [1.0e-200, 0.5e-200, 0.5e-200, 1.0e-200];
        let huge = [1.0e200, -0.5e200, -0.5e200, 1.0e200];
        let rho_tiny = covariance_to_correlation(&tiny, 2).expect("tiny corr");
        let rho_huge = covariance_to_correlation(&huge, 2).expect("huge corr");
        assert_eq!(rho_tiny[0], Some(1.0));
        assert!((rho_tiny[1].expect("pos") - 0.5).abs() < 1e-14);
        assert!((rho_huge[1].expect("neg") + 0.5).abs() < 1e-14);

        let with_zero = [4.0, 0.0, 0.0, 0.0];
        assert_eq!(
            covariance_to_correlation(&with_zero, 2).expect("zero axis"),
            vec![Some(1.0), None, None, None]
        );

        let coupled_zero = [4.0, 1.0e-12, 1.0e-12, 0.0];
        assert!(covariance_to_correlation(&coupled_zero, 2).is_err());
    }

    #[test]
    fn pearson_correlation_matrix_handles_extreme_scale_and_rejects_constant() {
        use crate::math::linalg::pearson_correlation_matrix;
        let a = [-1.0e308, 1.0e308, -1.0e308, 1.0e308];
        let b = [-2.0e200, 2.0e200, 2.0e200, -2.0e200];
        let c = [1.0e-200, -1.0e-200, 1.0e-200, -1.0e-200];
        let mat = pearson_correlation_matrix(&[&a, &b, &c]).expect("extreme pearson");
        assert_eq!(mat[0], 1.0);
        assert_eq!(mat[4], 1.0);
        assert_eq!(mat[8], 1.0);
        assert!(mat[1].abs() < 1e-14);
        assert!((mat[2] + 1.0).abs() < 1e-14);

        let constant = [3.0, 3.0, 3.0, 3.0];
        assert!(pearson_correlation_matrix(&[&a, &constant]).is_err());
    }
}

mod quadratic_form_tests {
    use crate::math::linalg::exact_risk_shares;
    use crate::math::linalg::quad::{symmetric_quadratic_form_scaled, validate_quadratic_shape};
    use crate::math::scaled::ScaledFloat;
    use num_rational::BigRational;

    #[test]
    fn quadratic_form_workspace_validates_before_allocation() {
        // Largest whole square and first excessive square at 512 MB
        // for binary64 matrix storage plus 64 KiB of scratch per axis.
        assert!(validate_quadratic_shape(23_921_881, 4_891).is_ok());
        assert!(validate_quadratic_shape(23_931_664, 4_892).is_err());
        assert!(validate_quadratic_shape(0, usize::MAX).is_err());
        assert!(validate_quadratic_shape(5, 2).is_err());
    }

    #[test]
    fn scaled_quadratic_form_preserves_effective_scores_and_exact_signed_shares() {
        // Unit variance and a 2:1 exposure give 4:1 contributions. The
        // common scale is 2^1500, so no physical score fits in binary64.
        let scores = [
            ScaledFloat::normalize(0.5, 1502),
            ScaledFloat::normalize(0.5, 1501),
        ];
        let identity = [1.0, 0.0, 0.0, 1.0];
        let form = symmetric_quadratic_form_scaled(&identity, &scores).expect("scaled scores");
        assert_eq!(form.relative_share(0).unwrap(), Some(0.8));
        assert_eq!(form.relative_share(1).unwrap(), Some(0.2));
        assert!(form.variance_f64().is_err());
        let expected: Vec<BigRational> = vec!["4/5".parse().unwrap(), "1/5".parse().unwrap()];
        let (shares, _) = exact_risk_shares(&identity, &scores).unwrap().unwrap();
        assert_eq!(shares, expected);
        let ordinary = [ScaledFloat::new(2.0), ScaledFloat::new(1.0)];
        let (shares, variance) = exact_risk_shares(&identity, &ordinary).unwrap().unwrap();
        assert_eq!(shares, expected);
        assert_eq!(variance, BigRational::from_integer(5.into()));
        // sqrt(5) times 2^1500 in normalized binary representation.
        assert_eq!(
            form.volatility_scaled().unwrap(),
            ScaledFloat {
                significand: 0.559_016_994_374_947_5,
                exponent: 1502
            }
        );

        // Ordered hedge: q = (-1/2, 5/2) before applying the common scale,
        // total variance 2. Individual contributions can be negative.
        let hedge = [1.0, -1.5, -1.5, 4.0];
        let tiny = [
            ScaledFloat::normalize(0.5, -1499),
            ScaledFloat::normalize(0.5, -1499),
        ];
        let expected: Vec<BigRational> = vec!["-1/4".parse().unwrap(), "5/4".parse().unwrap()];
        let (shares, _) = exact_risk_shares(&hedge, &tiny).unwrap().unwrap();
        assert_eq!(shares, expected);
        let form = symmetric_quadratic_form_scaled(&hedge, &tiny).expect("tiny scores");
        assert_eq!(
            form.volatility_scaled().unwrap(),
            ScaledFloat {
                significand: std::f64::consts::FRAC_1_SQRT_2,
                exponent: -1499
            }
        );
        assert_eq!(form.relative_share(0).unwrap(), Some(-0.25));
        assert_eq!(form.relative_share(1).unwrap(), Some(1.25));
    }

    #[test]
    fn exact_quadratic_form_preserves_a_representable_root_beyond_variance_range() {
        use crate::math::stats::exact::rational_sqrt;

        // A unit diagonal and one score give volatility |score|. Its
        // square is outside binary64 for either 2^600 or 2^-600.
        for (exponent, expected) in [
            (601, f64::from_bits(0x6570_0000_0000_0000)),
            (-599, f64::from_bits(0x1a70_0000_0000_0000)),
        ] {
            let scores = [ScaledFloat::normalize(0.5, exponent)];
            let (shares, variance) = exact_risk_shares(&[1.0], &scores).unwrap().unwrap();
            assert_eq!(shares, [BigRational::from_integer(1.into())]);
            assert_eq!(rational_sqrt(&variance).unwrap(), expected);
        }
    }

    #[test]
    fn scaled_quadratic_form_retains_low_terms_and_rejects_unsafe_shifts() {
        // For an all-ones matrix the first two scores cancel, leaving
        // variance 2^-4000 and the entire net risk on the third coordinate.
        let hedge = [
            ScaledFloat::normalize(0.5, 2001),
            ScaledFloat::normalize(-0.5, 2001),
            ScaledFloat::normalize(0.5, -1999),
        ];
        let form = symmetric_quadratic_form_scaled(&[1.0; 9], &hedge).expect("low terms");
        assert_eq!(
            form.volatility_scaled().unwrap(),
            ScaledFloat {
                significand: 0.5,
                exponent: -1999
            }
        );
        assert_eq!(form.relative_share(2).unwrap(), Some(1.0));
        assert_eq!(exact_risk_shares(&[1.0; 4], &hedge[..2]).unwrap(), None);
        assert_eq!(exact_risk_shares(&[], &[]).unwrap(), None);
        assert!(exact_risk_shares(&[1.0; 4], &hedge).is_err());
        assert!(exact_risk_shares(&[-1.0], &hedge[..1]).is_err());
        assert!(exact_risk_shares(&[f64::NAN], &hedge[..1]).is_err());
        for invalid in [
            ScaledFloat {
                significand: 0.5,
                exponent: i32::MIN,
            },
            ScaledFloat {
                significand: 0.5,
                exponent: 4097,
            },
            ScaledFloat {
                significand: f64::INFINITY,
                exponent: 0,
            },
            ScaledFloat {
                significand: 1.0,
                exponent: 0,
            },
        ] {
            assert!(invalid.to_rational().is_err());
            assert!(symmetric_quadratic_form_scaled(&[1.0], &[invalid]).is_err());
            assert!(exact_risk_shares(&[1.0], &[invalid]).is_err());
        }
    }

    #[test]
    fn symmetric_quadratic_form_preserves_cancellation_extreme_scales_and_zeros() {
        use crate::math::linalg::{symmetric_quadratic_form, symmetric_quadratic_form_excluding};

        let all_ones = vec![1.0; 9];
        let base = [1.0e16, 1.0, -1.0e16];
        let perms = [
            [base[0], base[1], base[2]],
            [base[0], base[2], base[1]],
            [base[1], base[0], base[2]],
            [base[1], base[2], base[0]],
            [base[2], base[0], base[1]],
            [base[2], base[1], base[0]],
        ];
        for w in perms {
            let quad = symmetric_quadratic_form(&all_ones, &w).expect("cancellation survives");
            assert_eq!(quad.variance_f64().expect("var"), 1.0);
            assert_eq!(quad.scaled_total(1.0).expect("vol"), 1.0);
        }

        // Tiny exposure: variance underflows binary64, volatility stays exact.
        let tiny = symmetric_quadratic_form(&[1.0], &[1.0e-200]).expect("tiny scale");
        assert_eq!(tiny.scaled_total(1.0).expect("tiny vol"), 1.0e-200);
        assert!(tiny.variance_f64().is_err());
        assert_eq!(tiny.relative_share(0).expect("share"), Some(1.0));

        // Mixed-scale diagonal matrix: variance = 2.0, volatility = sqrt(2).
        let mixed_cov = [1.0e200, 0.0, 0.0, 1.0e-200];
        let mixed = symmetric_quadratic_form(&mixed_cov, &[1.0e-100, 1.0e100]).expect("mixed");
        assert!((mixed.variance_f64().expect("var") - 2.0).abs() < 1e-12);
        assert!((mixed.scaled_total(1.0).expect("vol") - std::f64::consts::SQRT_2).abs() < 1e-12);

        // Verified zero on fully hedged rank-one pair, and excluding one position recovers 1.0.
        let rank_one = [1.0, 1.0, 1.0, 1.0];
        let hedged = symmetric_quadratic_form(&rank_one, &[1.0, -1.0]).expect("hedged");
        assert!(hedged.is_zero());
        assert_eq!(hedged.relative_share(0).expect("none share"), None);
        assert_eq!(hedged.scaled_marginal(0, 1.0).expect("none marg"), None);
        assert_eq!(hedged.variance_marginal(0).expect("var marg"), 0.0);
        let removed = symmetric_quadratic_form_excluding(&rank_one, &[1.0, -1.0], 0)
            .expect("reduced portfolio");
        assert_eq!(removed.variance_f64().expect("var after removal"), 1.0);

        // Strictly negative variance must fail rather than clamping to zero.
        let indefinite = [1.0, 2.0, 2.0, 1.0];
        assert!(symmetric_quadratic_form(&indefinite, &[1.0, -1.0]).is_err());
    }
}
