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

    /// Numerical rank of a pivoted factor: the retained pivots are exactly
    /// the columns holding a non-zero entry.
    fn rank(factor: &CorrelationFactor) -> usize {
        let n = factor.n;
        (0..n)
            .filter(|&j| (0..n).any(|i| factor.factor[i * n + j] != 0.0))
            .count()
    }

    /// A dimension whose square overflows `usize` on this target, so an
    /// unchecked `n * n` wraps (to 0 for `2^(BITS/2)`) and a wrong-length
    /// buffer would pass the size check.
    const WRAPPING_N: [usize; 2] = [1 << (usize::BITS / 2), usize::MAX];

    #[test]
    fn size_checks_reject_a_square_that_overflows() {
        for n in WRAPPING_N {
            assert!(cholesky_decomposition(&[], n).is_err(), "n = {n}");
            assert!(cholesky_correlation(&[], n, 1e-10).is_err(), "n = {n}");
            assert!(symmetric_eigen(&[], n).is_err(), "n = {n}");
            assert!(apply_lower_triangular(&[], n, &[]).is_err(), "n = {n}");
            assert!(ledoit_wolf_shrinkage(&[], 2, n).is_err(), "n = {n}");
            let size_error = validate_correlation_matrix(&[], n).expect_err("wrapping n");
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
                },
                ErrorKind::Computation,
            ),
            (
                CorrelationError::EigenDecompositionFailed,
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

    /// Reference dense multiply — the pre-optimization `apply` loop.
    fn dense_apply(factor: &CorrelationFactor, independent: &[f64], correlated: &mut [f64]) {
        let n = factor.n;
        for (i, out) in correlated.iter_mut().enumerate() {
            let mut sum = 0.0;
            for (j, &z_j) in independent.iter().enumerate() {
                sum += factor.factor_matrix()[i * n + j] * z_j;
            }
            *out = sum;
        }
    }

    /// Strictly lower-triangular factor with decreasing diagonals.
    fn lower_triangular_factor(n: usize) -> Vec<f64> {
        let mut factor = vec![0.0; n * n];
        for i in 0..n {
            for j in 0..=i {
                factor[i * n + j] = if i == j {
                    (n - i) as f64
                } else {
                    0.1 * ((i - j) as f64)
                };
            }
        }
        factor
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
        let id_factor = cholesky_correlation(&identity, n, 1e-10).expect("valid");
        assert!(id_factor.is_triangular());
        assert_eq!(id_factor.factor_matrix(), identity.as_slice());

        let rho = 0.5_f64;
        let corr: Vec<f64> = (0..n * n)
            .map(|k| {
                let (i, j) = (k / n, k % n);
                if i == j { 1.0 } else { rho }
            })
            .collect();
        let factor = cholesky_correlation(&corr, n, 1e-10).expect("valid");
        assert!(factor.is_triangular());

        // When Schur-complement diagonals reorder variables (step 1 has
        // `a[1,1] = 0.19 < a[2,2] = 1.0`), the unpermuted factor is NOT lower
        // triangular and the flag must turn off while `apply` stays exact.
        let reordered = vec![
            1.0, 0.9, 0.0, //
            0.9, 1.0, 0.2, //
            0.0, 0.2, 1.0,
        ];
        let reordered_factor = cholesky_correlation(&reordered, 3, 1e-10).expect("valid");
        assert!(!reordered_factor.is_triangular());
        let z3 = [0.4, -0.6, 0.2];
        let mut fast3 = vec![0.0; 3];
        reordered_factor.apply(&z3, &mut fast3).expect("matching");
        let mut ref3 = vec![0.0; 3];
        dense_apply(&reordered_factor, &z3, &mut ref3);
        assert_eq!(fast3, ref3);

        // A covariance-style input whose diagonals are already in pivot order
        // never swaps; its factor comes out exactly lower triangular and the
        // fast path engages.
        let cov = vec![100.0, 1.0, 1.0, 1.0];
        let factor = cholesky_correlation(&cov, 2, 1e-10).expect("valid");
        assert!(factor.is_triangular());
        let z = [0.3, -0.7];
        let mut fast = vec![0.0; 2];
        factor.apply(&z, &mut fast).expect("matching dimensions");
        let mut reference = vec![0.0; 2];
        dense_apply(&factor, &z, &mut reference);
        assert_eq!(fast, reference);
    }

    #[test]
    fn triangular_fast_path_matches_dense_multiply_bit_for_bit() {
        let n = 8usize;
        let l = lower_triangular_factor(n);
        let factor = CorrelationFactor::from_parts(l, n).expect("finite square factor");
        assert!(
            factor.is_triangular(),
            "n=8 lower-triangular factor must enter the half-matrix path"
        );

        let z: Vec<f64> = (0..n).map(|i| ((i % 13) as f64 * 0.07) - 0.4).collect();
        let mut fast = vec![0.0; n];
        factor.apply(&z, &mut fast).expect("matching dimensions");
        let mut reference = vec![0.0; n];
        dense_apply(&factor, &z, &mut reference);
        assert_eq!(fast, reference, "apply must be bit-identical at n={n}");

        // The same factor reconstructed by pivoted Cholesky of L L^T stays
        // triangular because the diagonals are already in pivot order.
        let cov = mat_mul_lt(factor.factor_matrix(), n);
        let reconstructed = cholesky_correlation(&cov, n, 1e-10).expect("SPD covariance");
        assert!(reconstructed.is_triangular());
        let mut via_chol = vec![0.0; n];
        reconstructed
            .apply(&z, &mut via_chol)
            .expect("matching dimensions");
        dense_apply(&reconstructed, &z, &mut reference);
        assert_eq!(via_chol, reference);
    }

    #[test]
    fn from_parts_validates_in_every_build_profile() {
        for (factor, n) in [
            (vec![], 1),
            (vec![1.0; 3], 2),
            (vec![1.0; 5], 2),
            (vec![], usize::MAX),
            (vec![1.0], 0),
        ] {
            assert!(matches!(
                CorrelationFactor::from_parts(factor, n),
                Err(CholeskyError::DimensionMismatch { .. })
            ));
        }
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(matches!(
                CorrelationFactor::from_parts(vec![1.0, value, 0.0, 1.0], 2),
                Err(CholeskyError::NonFiniteInput { row: 0, col: 1, .. })
            ));
        }
        let empty = CorrelationFactor::from_parts(vec![], 0).expect("empty factor");
        assert!(empty.factor_matrix().is_empty());
        empty.apply(&[], &mut []).expect("empty application");
        let dense =
            CorrelationFactor::from_parts(vec![1.0, 0.5, 0.5, 1.0], 2).expect("dense factor");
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
    fn from_parts_factor_uses_the_dense_path() {
        // Callers may hand a full (non-triangular) matrix to `from_parts`;
        // it must take the dense path.
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let factor = CorrelationFactor::from_parts(corr.clone(), 2).expect("finite dense factor");
        let z = [0.3, -0.7];

        let mut via_apply = vec![0.0; 2];
        factor
            .apply(&z, &mut via_apply)
            .expect("matching dimensions");
        assert!(!factor.is_triangular());
        // Dense multiply of the raw matrix, computed inline.
        assert_eq!(via_apply[0], corr[0] * z[0] + corr[1] * z[1]);
        assert_eq!(via_apply[1], corr[2] * z[0] + corr[3] * z[1]);
    }

    #[test]
    fn cholesky_factors_on_the_triangular_path_match_dense_multiply_bit_for_bit() {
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
        for (matrix, n, z) in cases {
            let l = cholesky_decomposition(matrix, n).expect("SPD matrix");
            let factor = CorrelationFactor::from_parts(l, n).expect("finite square factor");
            assert!(factor.is_triangular());
            let mut fast = vec![0.0; n];
            factor.apply(z, &mut fast).expect("matching dimensions");
            let mut reference = vec![0.0; n];
            dense_apply(&factor, z, &mut reference);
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
            let factor = cholesky_correlation(&matrix, n, 1e-10).expect("valid correlation");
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
        let (values, vectors) = symmetric_eigen(&[], 0).expect("empty matrix should succeed");
        assert!(values.is_empty());
        assert!(vectors.is_empty());
    }

    #[test]
    fn symmetric_eigen_rejects_dimension_mismatch() {
        let err = symmetric_eigen(&[1.0, 0.0, 0.0], 2).expect_err("wrong length should fail");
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
        let err = symmetric_eigen(&[1.0, f64::NAN, f64::NAN, 1.0], 2)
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
        let error = symmetric_eigen(&[1e308, 9e307, 9e307, 1e308], 2)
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

    #[test]
    fn symmetric_eigen_preserves_representable_large_and_small_eigenpairs() {
        for scale in [1e-300, 1.0, 1e307] {
            let matrix = [scale, 0.9 * scale, 0.9 * scale, scale];
            let (values, vectors) = symmetric_eigen(&matrix, 2).expect("finite eigenpairs");
            assert!(values.iter().chain(&vectors).all(|v| v.is_finite()));
            let mut normalized = values.iter().map(|value| value / scale).collect::<Vec<_>>();
            normalized.sort_by(f64::total_cmp);
            assert!((normalized[0] - 0.1).abs() < 1e-14);
            assert!((normalized[1] - 1.9).abs() < 1e-14);
            for (k, &value) in values.iter().enumerate() {
                let v = [vectors[k], vectors[2 + k]];
                for i in 0..2 {
                    let av = (matrix[2 * i] / scale) * v[0] + (matrix[2 * i + 1] / scale) * v[1];
                    assert!((av - (value / scale) * v[i]).abs() < 1e-14);
                }
            }
        }
    }

    #[test]
    fn symmetric_eigen_diagonal_matrix_returns_diagonal_values() {
        let matrix = vec![4.0, 0.0, 0.0, 0.0, 9.0, 0.0, 0.0, 0.0, 16.0];
        let (mut values, vectors) = symmetric_eigen(&matrix, 3).expect("diagonal matrix");
        values.sort_by(|a, b| a.partial_cmp(b).unwrap());

        assert_eq!(values, vec![4.0, 9.0, 16.0]);
        assert_eq!(vectors.len(), 9);
    }

    #[test]
    fn symmetric_eigen_vectors_satisfy_av_equals_lambda_v() {
        let matrix = vec![2.0, 1.0, 1.0, 2.0];
        let (values, vectors) = symmetric_eigen(&matrix, 2).expect("symmetric matrix");

        for (k, &lambda) in values.iter().enumerate() {
            let v = [vectors[k], vectors[2 + k]];
            let av = [
                matrix[0] * v[0] + matrix[1] * v[1],
                matrix[2] * v[0] + matrix[3] * v[1],
            ];

            assert!((av[0] - lambda * v[0]).abs() < 1e-10);
            assert!((av[1] - lambda * v[1]).abs() < 1e-10);
        }
    }
    #[test]
    fn test_validate_correlation_matrix() {
        // Valid matrix
        let valid = vec![1.0, 0.5, 0.5, 1.0];
        assert!(validate_correlation_matrix(&valid, 2).is_ok());

        // Invalid: diagonal not 1.0
        let invalid_diag = vec![0.9, 0.5, 0.5, 1.0];
        assert!(validate_correlation_matrix(&invalid_diag, 2).is_err());

        // Invalid: off-diagonal > 1.0
        let invalid_range = vec![1.0, 1.5, 1.5, 1.0];
        assert!(validate_correlation_matrix(&invalid_range, 2).is_err());

        // Invalid: not symmetric
        let invalid_sym = vec![1.0, 0.5, 0.3, 1.0];
        assert!(validate_correlation_matrix(&invalid_sym, 2).is_err());

        // Invalid: not positive definite (correlation > 1 is invalid anyway)
        let invalid_pd = vec![1.0, 1.1, 1.1, 1.0];
        assert!(validate_correlation_matrix(&invalid_pd, 2).is_err());
    }

    #[test]
    fn test_validate_correlation_matrix_dimension_mismatch_returns_error() {
        let wrong_shape = vec![1.0, 0.5, 0.5];
        assert!(
            validate_correlation_matrix(&wrong_shape, 2).is_err(),
            "dimension mismatch should return Err instead of panicking"
        );
    }

    // ── H6 documentation tests: symmetry tolerance semantics ──
    //
    // The reviewer suggested switching to relative tolerance.
    // This was rejected because correlation entries are naturally bounded in
    // [-1, 1], making absolute tolerance scale-appropriate for this domain.
    // A pure relative tolerance would behave erratically near zero correlation.
    // These tests document the expected boundary behaviour.
    #[test]
    fn test_validate_correlation_matrix_symmetry_tolerance_boundary() {
        // Asymmetry below SYMMETRY_TOLERANCE (1e-10) is accepted: at that
        // scale it is rounding from forming the matrix, not a real defect.
        let almost_sym = vec![1.0, 0.5, 0.5 + 5.0e-11, 1.0];
        assert!(
            validate_correlation_matrix(&almost_sym, 2).is_ok(),
            "Near-symmetric matrix below tolerance should be accepted"
        );

        // Asymmetry just above SYMMETRY_TOLERANCE is rejected.
        let barely_asym = vec![1.0, 0.5, 0.5 + 2.0e-10, 1.0];
        assert!(
            validate_correlation_matrix(&barely_asym, 2).is_err(),
            "Asymmetry above tolerance should be rejected"
        );

        // Asymmetry that the previous 1e-6 tolerance admitted is now caught:
        // a 1e-7 discrepancy is orders of magnitude above rounding and
        // indicates a transposition or indexing bug upstream.
        let formerly_accepted = vec![1.0, 0.5, 0.5 + 1.0e-7, 1.0];
        assert!(
            validate_correlation_matrix(&formerly_accepted, 2).is_err(),
            "Asymmetry at 1e-7 should be rejected under the tightened tolerance"
        );

        // Near-zero correlation: absolute tolerance still applies correctly.
        let near_zero_sym = vec![1.0, 1.0e-8, 1.0e-8, 1.0];
        assert!(
            validate_correlation_matrix(&near_zero_sym, 2).is_ok(),
            "Near-zero symmetric correlation should be accepted"
        );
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

    /// Helper: multiply two n×n lower-triangular row-major matrices; returns L * L^T.
    fn mat_mul_lt(l: &[f64], n: usize) -> Vec<f64> {
        let mut out = vec![0.0; n * n];
        for i in 0..n {
            for j in 0..n {
                let mut s = 0.0;
                // L * L^T: sum_k L[i,k] * L[j,k]
                for k in 0..n {
                    s += l[i * n + k] * l[j * n + k];
                }
                out[i * n + j] = s;
            }
        }
        out
    }

    #[test]
    fn pivoted_cholesky_2x2_well_conditioned() {
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let f = cholesky_correlation(&corr, 2, 1e-10).expect("should succeed");
        assert_eq!(rank(&f), f.n);
        assert_eq!(rank(&f), 2);

        // Reconstruction: L * L^T should recover original matrix.
        let recon = mat_mul_lt(f.factor_matrix(), 2);
        for i in 0..4 {
            assert!(
                (recon[i] - corr[i]).abs() < 1e-12,
                "recon[{i}] = {}",
                recon[i]
            );
        }
    }

    #[test]
    fn pivoted_cholesky_apply_preserves_correlated_shocks_in_original_order() {
        // Equal-diagonal correlation preserves original order `[0, 1]` -> lower triangular.
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let f_corr = cholesky_correlation(&corr, 2, 1e-10).expect("should succeed");
        let mut z_corr = vec![0.0; 2];
        f_corr
            .apply(&[1.0, 0.0], &mut z_corr)
            .expect("dimension match");
        assert!((z_corr[0] - 1.0).abs() < 1e-12, "z_corr[0] = {}", z_corr[0]);
        assert!((z_corr[1] - 0.5).abs() < 1e-12, "z_corr[1] = {}", z_corr[1]);

        // Unequal diagonal `[1.0, 4.0]` pivots variable 1 first, placing `0.5` above the
        // diagonal in original variable order: `factor = [[sqrt(0.75), 0.5], [0.0, 2.0]]`.
        let cov = vec![1.0, 1.0, 1.0, 4.0];
        let f_piv = cholesky_correlation(&cov, 2, 1e-10).expect("should succeed");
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
        match cholesky_correlation(&corr, 2, 1e-10) {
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
            cholesky_correlation(&corr, 2, 1e-10),
            Err(CholeskyError::NonFiniteInput { .. })
        ));
    }

    #[test]
    fn pivoted_cholesky_apply_returns_error_on_dimension_mismatch() {
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let f = cholesky_correlation(&corr, 2, 1e-10).expect("should succeed");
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
        let f = cholesky_correlation(&identity, 2, 1e-10).expect("should succeed");
        assert_eq!(rank(&f), f.n);
        let recon = mat_mul_lt(f.factor_matrix(), 2);
        for i in 0..4 {
            assert!((recon[i] - identity[i]).abs() < 1e-12);
        }
    }

    #[test]
    fn pivoted_cholesky_identity_3x3() {
        let n = 3usize;
        let mut m = vec![0.0; n * n];
        for i in 0..n {
            m[i * n + i] = 1.0;
        }
        let f = cholesky_correlation(&m, n, 1e-10).expect("identity must succeed");
        assert_eq!(rank(&f), 3);
        let recon = mat_mul_lt(f.factor_matrix(), n);
        for i in 0..n * n {
            assert!((recon[i] - m[i]).abs() < 1e-12);
        }
    }

    #[test]
    fn pivoted_cholesky_near_singular_accepts() {
        // Old unpivoted path with absolute 1e-10 threshold would fail on this
        // because the second diagonal after elimination is ~(1 - 0.9999^2) ≈ 2e-4
        // but with rho=0.9999999 it approaches 1e-6, below the old threshold.
        // Pivoted path must accept and return effective_rank <= 2.
        let rho = 0.9999999_f64;
        let near_singular = vec![1.0, rho, rho, 1.0];
        let f = cholesky_correlation(&near_singular, 2, 1e-10)
            .expect("pivoted must not reject near-PSD");
        // Effective rank may be 1 or 2 depending on exact arithmetic.
        assert!(rank(&f) <= 2);
        // L * L^T should approximate original (within numerical tolerance for
        // near-singular matrix).
        let recon = mat_mul_lt(f.factor_matrix(), 2);
        // Off-diagonals should be approximately rho.
        assert!(
            (recon[1] - rho).abs() < 1e-4,
            "off-diagonal reconstruction error: {}",
            recon[1]
        );
    }

    #[test]
    fn pivoted_cholesky_rank_deficient_3x3() {
        // Perfect linear dependence: third variable = first variable (rho_13 = 1).
        // This is a valid PSD matrix of rank 2.
        let corr = vec![1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0];
        let f = cholesky_correlation(&corr, 3, 1e-10).expect("rank-deficient PSD must succeed");
        // Matrix is rank 2 so effective_rank should be 2.
        assert_eq!(
            rank(&f),
            2,
            "expected rank 2 for perfectly linearly dependent matrix"
        );
        // Reconstruction should match original.
        let recon = mat_mul_lt(f.factor_matrix(), 3);
        for (i, (&orig, &rec)) in corr.iter().zip(recon.iter()).enumerate() {
            assert!(
                (orig - rec).abs() < 1e-10,
                "reconstruction mismatch at [{},{}]: orig={orig}, recon={rec}",
                i / 3,
                i % 3,
            );
        }
    }

    #[test]
    fn pivoted_cholesky_rejects_indefinite() {
        // ρ = 1.01 makes the matrix indefinite.
        let indefinite = vec![1.0, 1.01, 1.01, 1.0];
        let result = cholesky_correlation(&indefinite, 2, 1e-10);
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
            cholesky_correlation(&indefinite, 3, 1e-10),
            Err(CholeskyError::NotPositiveDefinite { .. })
        ));
        assert!(matches!(
            validate_correlation_matrix(&indefinite, 3),
            Err(CorrelationError::NotPositiveSemiDefinite { .. })
        ));

        let rank_one = [1.0; 9];
        let factor =
            cholesky_correlation(&rank_one, 3, 1e-10).expect("uncoupled zero residual is PSD");
        assert_eq!(rank(&factor), 1);
        assert_eq!(mat_mul_lt(factor.factor_matrix(), 3), rank_one);
    }

    #[test]
    fn pivoted_cholesky_checks_all_residual_diagonals() {
        let indefinite = [0.0, 0.0, 0.0, -1.0];
        assert!(matches!(
            cholesky_correlation(&indefinite, 2, 1e-10),
            Err(CholeskyError::NotPositiveDefinite { row: 1, .. })
        ));
    }

    // ── Pivoted Cholesky in elimination order ─────────────────────────────────

    /// A symmetric positive definite matrix with unequal diagonals, from a
    /// fixed sequence: `B Bᵀ` plus a growing diagonal.
    fn definite_matrix(n: usize) -> Vec<f64> {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1_u64 << 53) as f64 - 0.5
        };
        let b: Vec<f64> = (0..n * n).map(|_| next()).collect();
        let mut matrix = vec![0.0; n * n];
        for i in 0..n {
            for j in 0..=i {
                let dot: f64 = (0..n).map(|k| b[i * n + k] * b[j * n + k]).sum();
                matrix[i * n + j] = dot;
                matrix[j * n + i] = dot;
            }
            matrix[i * n + i] += 0.25 * (i % 5) as f64;
        }
        matrix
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
        let equal = {
            let n = 4;
            let mut m = vec![0.3; n * n];
            for i in 0..n {
                m[i * n + i] = 1.0;
            }
            m
        };
        let cases: Vec<(usize, Vec<f64>)> = vec![
            (3, vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
            (4, equal),
            (3, vec![1.0, 0.0, 1.8, 0.0, 1.0, 0.0, 1.8, 0.0, 4.0]),
            (6, definite_matrix(6)),
            (16, definite_matrix(16)),
            (17, definite_matrix(17)),
            (40, definite_matrix(40)),
            (3, vec![1.0; 9]),
            (3, vec![1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0, 0.5, 1.0]),
        ];
        for (n, matrix) in cases {
            let pivoted = cholesky_pivoted(&matrix, n).expect("positive semidefinite");
            let correlation = cholesky_correlation(&matrix, n, 0.0).expect("the same matrix");
            assert_eq!(
                bits(&in_input_order(&pivoted, n)),
                bits(correlation.factor_matrix()),
                "n = {n}, rank {}",
                pivoted.rank
            );
            assert_eq!(pivoted.rank, rank(&correlation), "n = {n}");
        }
    }

    #[test]
    fn the_pivoted_factor_takes_the_largest_diagonal_and_the_lowest_index_on_a_tie() {
        // Equal diagonals: the input order.
        let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let pivoted = cholesky_pivoted(&identity, 3).expect("definite");
        assert_eq!(pivoted.order, vec![0, 1, 2]);
        assert_eq!(pivoted.pivots, vec![1.0, 1.0, 1.0]);
        assert_eq!(pivoted.rank, 3);
        // The largest diagonal first; eliminating it leaves 1 - 0.9^2 for the
        // first variable and 1 for the second, so the second follows.
        let coupled = [1.0, 0.0, 1.8, 0.0, 1.0, 0.0, 1.8, 0.0, 4.0];
        let pivoted = cholesky_pivoted(&coupled, 3).expect("definite");
        assert_eq!(pivoted.order, vec![2, 1, 0]);
        assert_eq!(pivoted.rank, 3);
        assert_eq!(pivoted.pivots[..2], [4.0, 1.0]);
        assert!((pivoted.pivots[2] - 0.19).abs() < 1e-15);
        // Two equal columns: once one is eliminated nothing is left of the
        // other, and the factorization stops at the zero that remains.
        let dependent = [1.0, 1.0, 0.5, 1.0, 1.0, 0.5, 0.5, 0.5, 1.0];
        let pivoted = cholesky_pivoted(&dependent, 3).expect("semidefinite");
        assert_eq!(pivoted.order, vec![0, 2, 1]);
        assert_eq!(pivoted.rank, 2);
        assert_eq!(pivoted.pivots, vec![1.0, 0.75, 0.0]);
    }

    #[test]
    fn the_pivots_do_not_increase_and_the_factor_reconstructs_the_reordered_matrix() {
        for n in [5, 12, 33] {
            let matrix = definite_matrix(n);
            let pivoted = cholesky_pivoted(&matrix, n).expect("definite");
            assert_eq!(pivoted.rank, n);
            assert_eq!(pivoted.pivots.len(), n);
            let mut order = pivoted.order.clone();
            order.sort_unstable();
            assert_eq!(order, (0..n).collect::<Vec<_>>());
            for pair in pivoted.pivots.windows(2) {
                assert!(pair[1] <= pair[0] * (1.0 + 1e-12), "{pair:?}");
            }
            for (step, pivot) in pivoted.pivots.iter().enumerate() {
                let root = pivoted.factor[step * n + step];
                assert!((root * root - pivot).abs() <= 1e-14 * pivot, "step {step}");
            }
            let product = mat_mul_lt(&pivoted.factor, n);
            let scale = matrix
                .iter()
                .fold(0.0_f64, |acc, value| acc.max(value.abs()));
            for i in 0..n {
                for j in 0..n {
                    let entry = matrix[pivoted.order[i] * n + pivoted.order[j]];
                    assert!(
                        (product[i * n + j] - entry).abs() <= 1e-13 * scale,
                        "n = {n} at ({i}, {j})"
                    );
                }
            }
        }
    }

    #[test]
    fn a_pivoted_factor_of_full_rank_is_one_the_solve_accepts() {
        // A root below 1e-10 of the largest ends the factor, which is where
        // the substitution would reject it.
        let below = cholesky_pivoted(&[1.0, 0.0, 0.0, 1e-22], 2).expect("semidefinite");
        assert_eq!(below.rank, 1);
        assert_eq!(below.pivots, vec![1.0, 1e-22]);
        assert_eq!(below.factor, vec![1.0, 0.0, 0.0, 0.0]);
        // The same rule in other units: the threshold is relative.
        let scaled = cholesky_pivoted(&[1e12, 0.0, 0.0, 1e-10], 2).expect("semidefinite");
        assert_eq!(scaled.rank, 1);
        assert_eq!(scaled.pivots, vec![1e12, 1e-10]);

        let mut cases = vec![(2, vec![1.0, 0.0, 0.0, 1e-19])];
        for n in [1, 3, 16, 17, 30] {
            cases.push((n, definite_matrix(n)));
        }
        for (n, matrix) in cases {
            let pivoted = cholesky_pivoted(&matrix, n).expect("definite");
            assert_eq!(pivoted.rank, n, "n = {n}");
            let rhs = vec![1.0; n];
            let mut solved = vec![0.0; n];
            cholesky_solve(&pivoted.factor, &rhs, &mut solved).expect("a factor of full rank");
            // The solution, back in input order, satisfies the system.
            let mut x = vec![0.0; n];
            for (value, to) in solved.iter().zip(&pivoted.order) {
                x[*to] = *value;
            }
            for row in 0..n {
                let product: f64 = (0..n).map(|col| matrix[row * n + col] * x[col]).sum();
                let size: f64 = (0..n)
                    .map(|col| (matrix[row * n + col] * x[col]).abs())
                    .sum();
                assert!(
                    (product - 1.0).abs() <= 1e-9 * size.max(1.0),
                    "n = {n}, row {row}"
                );
            }
        }
    }

    #[test]
    fn a_pivoted_factor_reports_a_singular_matrix_by_rank_and_an_indefinite_one_by_error() {
        let zero = cholesky_pivoted(&[0.0; 4], 2).expect("semidefinite");
        assert_eq!(zero.rank, 0);
        assert_eq!(zero.pivots, vec![0.0]);
        assert_eq!(zero.factor, vec![0.0; 4]);

        let empty = cholesky_pivoted(&[], 0).expect("empty");
        assert_eq!(empty.rank, 0);
        assert!(empty.factor.is_empty() && empty.order.is_empty() && empty.pivots.is_empty());

        let rank_one = cholesky_pivoted(&[1.0; 9], 3).expect("semidefinite");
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
                    cholesky_pivoted(&indefinite, n),
                    Err(CholeskyError::NotPositiveDefinite { .. })
                ),
                "{indefinite:?}"
            );
        }
    }

    #[test]
    fn a_pivoted_factor_rejects_bad_shapes_non_finite_entries_and_asymmetry() {
        assert!(matches!(
            cholesky_pivoted(&[1.0, 0.0, 0.0], 2),
            Err(CholeskyError::DimensionMismatch { .. })
        ));
        assert!(matches!(
            cholesky_pivoted(&[1.0, f64::NAN, f64::NAN, 1.0], 2),
            Err(CholeskyError::NonFiniteInput { .. })
        ));
        assert!(matches!(
            cholesky_pivoted(&[1.0, 0.5, 0.25, 1.0], 2),
            Err(CholeskyError::NotSymmetric { .. })
        ));
    }

    #[test]
    fn covariance_pivots_respect_explicit_tolerance_and_marginal_units() {
        let covariance = [10_000.0, 0.0, 0.0, 1e-8];
        let strict = cholesky_correlation(&covariance, 2, 0.0).expect("two positive variances");
        assert_eq!(strict.factor_matrix(), &[100.0, 0.0, 0.0, 0.0001]);
        let truncated = cholesky_correlation(&covariance, 2, 1e-10).expect("permitted truncation");
        assert_eq!(truncated.factor_matrix(), &[100.0, 0.0, 0.0, 0.0]);
        for tolerance in [-1.0, 1.0, f64::NAN, f64::INFINITY] {
            assert!(cholesky_correlation(&[], 0, tolerance).is_err());
        }

        for scale in [1.0 / 1024.0, 1.0, 1024.0] {
            let variance = 1e-8 * scale * scale;
            for (cross, valid) in [(0.0, true), (0.005 * scale, true), (0.02 * scale, false)] {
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
            for sign in [-1.0, 1.0] {
                let boundary = sign * 36.0;
                assert!(validate_covariance_matrix(&[a, boundary, boundary, b], 2).is_ok());
                let outside = sign * 36.0_f64.next_up();
                assert!(validate_covariance_matrix(&[a, outside, outside, b], 2).is_err());
            }
        }
    }

    #[test]
    fn semidefinite_roundoff_and_positive_pivots_use_different_bounds() {
        let equicorrelation = |rho| [1.0, rho, rho, rho, 1.0, rho, rho, rho, 1.0];
        let singular = equicorrelation(-0.5);
        let factor = cholesky_correlation(&singular, 3, 0.0).expect("eigenvalues 0, 1.5, 1.5");
        assert_eq!(rank(&factor), 2);
        for (actual, expected) in mat_mul_lt(factor.factor_matrix(), 3).iter().zip(singular) {
            assert!((actual - expected).abs() <= f64::EPSILON);
        }
        let positive = equicorrelation(-0.5 + f64::EPSILON);
        let factor = cholesky_correlation(&positive, 3, 0.0).expect("positive third eigenvalue");
        assert_eq!(rank(&factor), 3);
        let indefinite = equicorrelation(-0.5 - 1e-12);
        assert!(validate_covariance_matrix(&indefinite, 3).is_err());
        // These small axes have a materially indefinite direction even in the
        // presence of an unrelated variance which is many orders larger.
        let mixed = [1e20, 0.0, 0.0, 0.0, 1e-20, 2e-20, 0.0, 2e-20, 1e-20];
        assert!(cholesky_correlation(&mixed, 3, 0.0).is_err());
    }

    #[test]
    fn normalized_rank_two_gram_remains_admissible_after_a_weak_pivot() {
        let loadings = [[5.0, -2.0], [-5.0, 0.0], [0.0, 6.0], [7.0, -3.0]];
        let mut gram = Vec::new();
        for a in &loadings {
            for b in &loadings {
                gram.push(a[0] * b[0] + a[1] * b[1]);
            }
        }
        validate_covariance_matrix(&gram, 4).expect("exact integral Gram matrix");
        gram[15] -= 1e-6;
        assert!(validate_covariance_matrix(&gram, 4).is_err());
    }

    #[test]
    fn tied_residual_pivots_use_original_index_after_a_permutation() {
        let matrix = [4.0, 1.0, 0.0, 1.0, 4.0, 0.0, 0.0, 0.0, 9.0];
        let factor = cholesky_correlation(&matrix, 3, 0.0).expect("positive definite");
        assert_eq!(
            factor.factor_matrix(),
            &[2.0, 0.0, 0.0, 0.5, 3.75_f64.sqrt(), 0.0, 0.0, 0.0, 3.0],
        );
    }

    #[test]
    fn pivoted_cholesky_is_invariant_to_covariance_scale() {
        let covariance = [4.0, 1.0, 1.0, 2.0];
        for scale in [1e-16, 1.0, 1e16] {
            let scaled = covariance.map(|value| value * scale);
            let factor = cholesky_correlation(&scaled, 2, 1e-10).expect("scaled SPD covariance");
            assert_eq!(rank(&factor), 2);
            for (actual, expected) in mat_mul_lt(factor.factor_matrix(), 2).iter().zip(covariance) {
                assert!((actual / scale - expected).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn linalg_rejects_overflowing_dimensions_without_panicking() {
        let n = usize::MAX;
        assert!(cholesky_correlation(&[], n, 1e-10).is_err());
        assert!(cholesky_decomposition(&[], n).is_err());
        assert!(symmetric_eigen(&[], n).is_err());
        let error = validate_correlation_matrix(&[], n).expect_err("overflowing square");
        assert!(error.to_string().contains("Invalid matrix size"));
        assert!(ledoit_wolf_shrinkage(&[], 2, n).is_err());
    }

    #[test]
    fn pivoted_cholesky_dimension_mismatch() {
        let small = vec![1.0, 0.5, 0.5, 1.0];
        match cholesky_correlation(&small, 3, 1e-10) {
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
        let f = cholesky_correlation(&corr, 3, 1e-10).expect("must succeed");
        assert_eq!(rank(&f), f.n);

        // Reconstruction confirms ordering.
        let recon = mat_mul_lt(f.factor_matrix(), 3);
        for (i, (&orig, &rec)) in corr.iter().zip(recon.iter()).enumerate() {
            assert!(
                (orig - rec).abs() < 1e-12,
                "ordering violation at [{},{}]: orig={orig} recon={rec}",
                i / 3,
                i % 3,
            );
        }

        // apply() produces finite shocks of correct length.
        let z = vec![1.0, 0.0, -1.0];
        let mut out = vec![0.0; 3];
        f.apply(&z, &mut out).expect("dimension match");
        assert!(out.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn pivoted_cholesky_validate_accepts_near_singular() {
        // Demonstrate that validate_correlation_matrix now accepts matrices that
        // the old absolute-threshold path would have rejected as singular.
        // rho = 0.9999 gives second diagonal ≈ 2e-4, well above relative tolerance.
        let rho = 0.9999_f64;
        let corr = vec![1.0, rho, rho, 1.0];
        assert!(
            validate_correlation_matrix(&corr, 2).is_ok(),
            "near-singular but valid PSD matrix should pass validation"
        );
    }

    /// Regression: unpivoted solver path is unchanged.
    #[test]
    fn solver_path_unchanged() {
        // This exercises cholesky_decomposition + cholesky_solve as used by
        // solver_multi LM normal equations. Behavior must not change.
        // Solve [[4, 2], [2, 3]] x = [8, 7] → x = [1.4, 2.2] (approx).
        let a = vec![4.0_f64, 2.0, 2.0, 3.0];
        let l = cholesky_decomposition(&a, 2).expect("positive definite");
        let b = vec![8.0_f64, 7.0];
        let mut x = vec![0.0; 2];
        cholesky_solve(&l, &b, &mut x).expect("solve should succeed");
        // A x = b: check residual A*x - b ≈ 0
        let res0 = a[0] * x[0] + a[1] * x[1] - b[0];
        let res1 = a[2] * x[0] + a[3] * x[1] - b[1];
        assert!(res0.abs() < 1e-12, "residual[0] = {res0}");
        assert!(res1.abs() < 1e-12, "residual[1] = {res1}");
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
    fn cholesky_solve_uses_relative_diagonal_threshold_for_scaled_systems() {
        let chol = vec![1.0e-12_f64];
        let b = vec![2.0e-24_f64];
        let mut x = vec![0.0_f64];

        cholesky_solve(&chol, &b, &mut x).expect("scaled one-dimensional solve should succeed");

        assert!((x[0] - 2.0).abs() < 1e-12, "x={}", x[0]);
    }

    #[test]
    fn cholesky_factorization_and_solve_are_invariant_to_system_scale() {
        // Independent exact solution: [[4, 1], [1, 2]] * [2, -1] = [7, 0].
        let matrix = [4.0, 1.0, 1.0, 2.0];
        for scale in [1e-300, 1e-24, 1.0, 1e24, 1e300] {
            let scaled = matrix.map(|value| scale * value);
            let factor = cholesky_decomposition(&scaled, 2).expect("scaled SPD matrix");

            for (actual, expected) in mat_mul_lt(&factor, 2).iter().zip(matrix) {
                assert!((actual / scale - expected).abs() < 1e-12);
            }
            let mut solution = [0.0; 2];
            cholesky_solve(&factor, &[7.0 * scale, 0.0], &mut solution)
                .expect("factored scaled system");
            assert!((solution[0] - 2.0).abs() < 1e-12, "scale={scale}");
            assert!((solution[1] + 1.0).abs() < 1e-12, "scale={scale}");
        }
    }

    #[test]
    fn cholesky_factorization_rejects_singular_systems_at_every_scale() {
        for scale in [1e-300, 1.0, 1e300] {
            for matrix in [
                [0.0; 4],
                [scale, 0.0, 0.0, 0.0],
                [scale, scale, scale, scale],
                [scale, 0.0, 0.0, scale * 1e-22],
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

        // L y = b and L^T x = y, entry by entry.
        for i in 0..3 {
            let forward: f64 = (0..=i).map(|j| l[i * 3 + j] * y[j]).sum();
            let backward: f64 = (i..3).map(|j| l[j * 3 + i] * x[j]).sum();
            assert!((forward - b[i]).abs() < 1e-12, "row {i}: {forward}");
            assert!((backward - y[i]).abs() < 1e-12, "row {i}: {backward}");
        }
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
    /// A symmetric positive-definite matrix of dimension `n`: a kernel of
    /// decaying off-diagonal entries with an uneven, dominant diagonal.
    fn decaying_matrix(n: usize) -> Vec<f64> {
        let mut a = vec![0.0; n * n];
        for i in 0..n {
            for j in 0..n {
                let gap = i.abs_diff(j) as f64;
                a[i * n + j] = 1.0 / (1.0 + gap * gap);
            }
            a[i * n + i] += 1.0 + 0.25 * (i % 5) as f64;
        }
        a
    }

    #[test]
    fn cholesky_solve_many_agrees_with_one_solve_per_column() {
        for (n, m) in [
            (1_usize, 1_usize),
            (2, 3),
            (3, 3),
            (7, 2),
            (24, 24),
            (24, 5),
        ] {
            let a = decaying_matrix(n);
            let l = cholesky_decomposition(&a, n).expect("positive definite");
            // Right-hand sides of mixed sign and size, as columns.
            let b: Vec<f64> = (0..n * m)
                .map(|index| {
                    let (i, j) = (index / m, index % m);
                    (1.0 + i as f64) / (2.0 + j as f64) - 0.3 * ((i * j) % 4) as f64
                })
                .collect();
            let x = cholesky_solve_many(&l, n, &b).expect("solve");
            assert_eq!(x.len(), n * m);
            let mut column = vec![0.0; n];
            let mut solved = vec![0.0; n];
            for j in 0..m {
                for (i, value) in column.iter_mut().enumerate() {
                    *value = b[i * m + j];
                }
                cholesky_solve(&l, &column, &mut solved).expect("solve");
                for i in 0..n {
                    let (ours, theirs) = (x[i * m + j], solved[i]);
                    assert!(
                        (ours - theirs).abs() <= 1e-13 * theirs.abs().max(1.0),
                        "n {n}, entry ({i}, {j}): {ours} against {theirs}"
                    );
                }
                // A times the solution is the right-hand side.
                for i in 0..n {
                    let product: f64 = (0..n).map(|k| a[i * n + k] * x[k * m + j]).sum();
                    assert!(
                        (product - column[i]).abs() <= 1e-12 * column[i].abs().max(1.0),
                        "n {n}, residual ({i}, {j})"
                    );
                }
            }
        }
    }

    #[test]
    fn cholesky_solve_many_solves_a_matrix_of_separate_blocks() {
        // Two blocks that share nothing and a last variable tied to both:
        // the factor holds exact zeros between the blocks.
        let n = 7;
        let mut a = vec![0.0; n * n];
        for (block, range) in [(0_usize, 0..3_usize), (1, 3..6)] {
            for i in range.clone() {
                for j in range.clone() {
                    a[i * n + j] = if i == j {
                        2.0 + block as f64
                    } else {
                        0.5 / (1.0 + i.abs_diff(j) as f64)
                    };
                }
            }
        }
        for i in 0..6 {
            a[i * n + 6] = 0.1 * (1.0 + i as f64);
            a[6 * n + i] = a[i * n + 6];
        }
        a[6 * n + 6] = 3.0;
        let l = cholesky_decomposition(&a, n).expect("positive definite");
        assert!((3..6).all(|i| (0..3).all(|k| l[i * n + k] == 0.0)));
        let x = cholesky_solve_many(&l, n, &a).expect("solve");
        // A solved against its own columns is the identity.
        for i in 0..n {
            for j in 0..n {
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!((x[i * n + j] - expected).abs() < 1e-14, "({i}, {j})");
            }
        }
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
    fn apply_lower_triangular_reproduces_target_covariance() {
        // L L^T must equal the input matrix, i.e. applying L to each unit
        // vector and taking inner products recovers the correlations.
        let corr = vec![1.0, 0.5, 0.5, 1.0];
        let l = cholesky_decomposition(&corr, 2)
            .expect("Cholesky decomposition should succeed in test");

        let e0 = apply_lower_triangular(&l, 2, &[1.0, 0.0]).expect("dimensions match in test");
        let e1 = apply_lower_triangular(&l, 2, &[0.0, 1.0]).expect("dimensions match in test");

        // Cov(x_i, x_j) = sum_k L[i,k] L[j,k] = row_i . row_j.
        let cov_01 = l[0] * l[2] + l[1] * l[3];
        assert!((cov_01 - 0.5).abs() < 1e-12);
        // Upper triangle is ignored: the first output depends only on z[0].
        assert!((e0[0] - 1.0).abs() < 1e-12);
        assert!((e1[0] - 0.0).abs() < 1e-12);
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
    use super::ledoit_wolf_shrinkage;

    /// Hand-worked golden example (arithmetic reproduced in the rustdoc).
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
            (result.shrinkage - 17.0 / 18.0).abs() < 1e-14,
            "delta* must be 17/18, got {}",
            result.shrinkage
        );
        let expected = [2.5, -1.0 / 12.0, -1.0 / 12.0, 2.5];
        for (idx, (got, want)) in result.covariance.iter().zip(expected.iter()).enumerate() {
            assert!(
                (got - want).abs() < 1e-13,
                "covariance[{idx}]: expected {want}, got {got}"
            );
        }
    }

    #[test]
    fn ledoit_wolf_preserves_golden_estimate_under_extreme_rescaling() {
        let observations = [1.0, 1.0, -1.0, -1.0, 2.0, -2.0, -2.0, 2.0];
        for scale in [1e-150, 1e-100, 1.0, 1e100, 1e150] {
            let scaled = observations.map(|value| value * scale);
            let result = ledoit_wolf_shrinkage(&scaled, 4, 2).expect("finite covariance");
            assert!((result.shrinkage - 17.0 / 18.0).abs() < 1e-14);
            for (actual, expected) in
                result
                    .covariance
                    .iter()
                    .zip([2.5, -1.0 / 12.0, -1.0 / 12.0, 2.5])
            {
                assert!((actual / scale / scale - expected).abs() < 1e-13);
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
        let (huge, tiny) = (2.0_f64.powi(500), 2.0_f64.powi(-500));
        let mixed = ledoit_wolf_shrinkage(&[huge, tiny, -huge, -tiny], 2, 2).unwrap();
        assert_eq!(mixed.shrinkage, 0.0);
        assert_eq!(mixed.covariance, [huge * huge, 1.0, 1.0, tiny * tiny]);
    }

    #[test]
    fn ledoit_wolf_retains_small_positive_target_distance() {
        let e = 2.0_f64.powi(-600);
        let got = ledoit_wolf_shrinkage(&[1.0, 0.0, -1.0, 0.0, e, 1.0, -e, -1.0], 4, 2).unwrap();
        assert_eq!(got.shrinkage, 1.0);
        assert_eq!(got.covariance, [0.5, 0.0, 0.0, 0.5]);
    }

    #[test]
    fn rounded_unit_intensity_preserves_the_small_sample_contribution() {
        let b = 8_700_286_382_685_973.0 / 2.0_f64.powi(52);
        let near_cap = ledoit_wolf_shrinkage(&[1.0, 1.0, -1.0, -1.0, b, -b, -b, b], 4, 2).unwrap();
        assert_eq!(near_cap.shrinkage, 1.0);
        assert!((near_cap.covariance[1] / -6.23737371524e-17 - 1.0).abs() < 1e-10);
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
            CholeskyError, cholesky_correlation, cholesky_decomposition, symmetric_eigen,
        };
        let asym = vec![1.0, 0.5, 0.4, 1.0];
        assert!(matches!(
            cholesky_decomposition(&asym, 2),
            Err(CholeskyError::NotSymmetric { row: 0, col: 1, .. })
        ));
        assert!(matches!(
            cholesky_correlation(&asym, 2, 1e-10),
            Err(CholeskyError::NotSymmetric { row: 0, col: 1, .. })
        ));
        assert!(matches!(
            symmetric_eigen(&asym, 2),
            Err(CholeskyError::NotSymmetric { row: 0, col: 1, .. })
        ));

        // Up-front negative diagonal check reports the exact offending row.
        let neg_diag = vec![1.0, 0.0, 0.0, -0.25];
        assert!(matches!(
            cholesky_correlation(&neg_diag, 2, 1e-10),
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
        use crate::math::linalg::{CholeskyError, cholesky_correlation};

        let matrix = [1.0, 0.5, 0.5, 1.0];
        let factor = cholesky_correlation(&matrix, 2, 1e-10).expect("valid factor");
        let mut correlated = [42.0, -7.0];
        let err = factor
            .apply(&[1.0, f64::NAN], &mut correlated)
            .expect_err("non-finite independent sample must fail");
        assert!(matches!(err, CholeskyError::NonFiniteInput { .. }));
        assert_eq!(correlated, [42.0, -7.0]);
    }

    #[test]
    fn correlation_factor_apply_rejects_non_finite_output() {
        use crate::math::linalg::{CholeskyError, cholesky_correlation};

        let matrix = [1.0, 0.5, 0.5, 1.0];
        let factor = cholesky_correlation(&matrix, 2, 1e-10).expect("valid factor");
        let mut correlated = [0.0; 2];
        let err = factor
            .apply(&[f64::MAX, f64::MAX], &mut correlated)
            .expect_err("overflowing product must fail");
        assert!(matches!(err, CholeskyError::NonFiniteOutput { .. }));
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
            validate_correlation_matrix(&over, 2),
            Err(CorrelationError::OutOfBounds { i: 0, j: 1, .. })
        ));
        let under = [1.0, -1.0 - 1e-13, -1.0 - 1e-13, 1.0];
        assert!(matches!(
            validate_correlation_matrix(&under, 2),
            Err(CorrelationError::OutOfBounds { i: 0, j: 1, .. })
        ));
    }

    #[test]
    fn sample_covariance_and_shared_ledoit_wolf_match_and_preserve_offset_scale() {
        use crate::math::linalg::{
            ledoit_wolf_shrinkage, sample_and_ledoit_wolf_covariance, sample_covariance_matrix,
        };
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
        let cov_mle = sample_covariance_matrix(&obs, 4, 2, 0).expect("mle cov");
        let cov_unbiased = sample_covariance_matrix(&obs, 4, 2, 1).expect("unbiased cov");
        let (shared_mle, lw) = sample_and_ledoit_wolf_covariance(&obs, 4, 2).expect("shared");
        let solo_lw = ledoit_wolf_shrinkage(&obs, 4, 2).expect("solo lw");

        assert_eq!(shared_mle, cov_mle);
        assert_eq!(lw, solo_lw);
        // Zero-centered columns: [1, -1, 2, -2] and [-2, 2, 1, -1]
        // sum of squares = 10 -> MLE diag 2.5, unbiased diag 10/3, cross product = 0.
        assert!((cov_mle[0] - 2.5).abs() < 1e-10);
        assert!((cov_mle[3] - 2.5).abs() < 1e-10);
        assert!(cov_mle[1].abs() < 1e-10);
        assert!((cov_unbiased[0] - 10.0 / 3.0).abs() < 1e-10);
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
            assert_eq!(quad.volatility_f64().expect("vol"), 1.0);
        }

        // Tiny exposure: variance underflows binary64, volatility stays exact.
        let tiny = symmetric_quadratic_form(&[1.0], &[1.0e-200]).expect("tiny scale");
        assert_eq!(tiny.volatility_f64().expect("tiny vol"), 1.0e-200);
        assert!(tiny.variance_f64().is_err());
        assert_eq!(tiny.relative_share(0).expect("share"), Some(1.0));

        // Mixed-scale diagonal matrix: variance = 2.0, volatility = sqrt(2).
        let mixed_cov = [1.0e200, 0.0, 0.0, 1.0e-200];
        let mixed = symmetric_quadratic_form(&mixed_cov, &[1.0e-100, 1.0e100]).expect("mixed");
        assert!((mixed.variance_f64().expect("var") - 2.0).abs() < 1e-12);
        assert!((mixed.volatility_f64().expect("vol") - std::f64::consts::SQRT_2).abs() < 1e-12);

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
