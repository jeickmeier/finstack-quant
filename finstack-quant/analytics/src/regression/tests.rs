use super::constrained_least_squares;

#[test]
fn subnormal_identity_retains_exact_zero_intercept() {
    use nalgebra::DMatrix;
    let x = [1e-320, 2e-320, 3e-320, 4e-320];
    let design = DMatrix::from_fn(4, 2, |i, j| if j == 0 { 1.0 } else { x[i] });
    let target = DMatrix::from_column_slice(4, 1, &x);
    let fit = super::normalized_svd_fit(design, &target).unwrap();
    assert_eq!(fit.coefficients[(0, 0)], 0.0);
    assert_eq!(fit.coefficients[(1, 0)], 1.0);
    let exposures: Vec<f64> = x.into_iter().flat_map(|value| [1.0, value]).collect();
    for weights in [[0.0; 4], [1.0; 4]] {
        let constrained = constrained_least_squares(&exposures, 2, &x, &weights).unwrap();
        assert_eq!(constrained, vec![0.0, 1.0]);
    }
}

#[test]
fn genuinely_unrepresentable_coefficient_is_not_silently_zero() {
    use nalgebra::DMatrix;
    assert!(
        super::normalized_svd_fit(
            DMatrix::from_element(1, 1, 1e308),
            &DMatrix::from_element(1, 1, 1e-320)
        )
        .is_err()
    );
}

#[test]
fn overdetermined_noisy_ols_retains_zero_loading_across_extreme_scales() {
    use nalgebra::DMatrix;
    let x = [1e-320, 2e-320, 3e-320, 4e-320];
    let design = DMatrix::from_fn(4, 2, |i, j| if j == 0 { 1.0 } else { x[i] });
    let target = DMatrix::from_column_slice(4, 1, &[2e-320, 1e-320, 2e-320, 5e-320]);
    let fit = super::normalized_svd_fit(design, &target).unwrap();
    assert_eq!(fit.coefficients[(0, 0)], 0.0);
    assert!((fit.coefficients[(1, 0)] - 1.0).abs() < 1e-12);

    let large_design = DMatrix::from_row_slice(3, 2, &[1.0, 1e308, 1.0, -1e308, 1.0, 0.0]);
    let ordinary_target = DMatrix::from_column_slice(3, 1, &[1.1, 1.1, 0.8]);
    let large_fit = super::normalized_svd_fit(large_design, &ordinary_target).unwrap();
    assert!((large_fit.coefficients[(0, 0)] - 1.0).abs() < 1e-12);
    assert_eq!(large_fit.coefficients[(1, 0)], 0.0);
}

#[test]
fn active_constraint_with_zero_loading_preserves_equality() {
    let f_subnormal = constrained_least_squares(
        &[1.0, 1e-320, 1.0, 2e-320, 1.0, 3e-320],
        2,
        &[1e-320, 4e-320, 2e-320],
        &[1.0, 0.0, 0.0],
    )
    .unwrap();
    assert_eq!(f_subnormal[0], 0.0);
    assert!((f_subnormal[1] - 1.0).abs() < 1e-12);

    let f_large = constrained_least_squares(
        &[1e308, 1.0, 1e308, 2.0, 1e308, 3.0],
        2,
        &[0.01, 0.04, 0.02],
        &[1.0, 0.0, 0.0],
    )
    .unwrap();
    assert_eq!(f_large[0], 0.0);
    assert!((f_large[1] - 0.01).abs() < 1e-14);

    let f_unit = constrained_least_squares(
        &[1e308, 1.0, 1e308, 2.0, 1e308, 3.0],
        2,
        &[1.0, 4.0, 2.0],
        &[1.0, 0.0, 0.0],
    )
    .unwrap();
    assert!(f_unit[0].abs() < 1e-320);
    assert!((f_unit[1] - 1.0).abs() < 1e-12);
}

#[test]
fn decoupled_and_cancelled_genuine_underflow_still_fail_closed() {
    use nalgebra::DMatrix;
    let err_decoupled = super::normalized_svd_fit(
        DMatrix::from_row_slice(2, 2, &[1.0, 0.0, 0.0, 1e308]),
        &DMatrix::from_column_slice(2, 1, &[1.0, 1e-320]),
    )
    .err()
    .expect("decoupled subnormal loading on 1e308 column must fail closed");
    assert!(
        err_decoupled.to_string().contains("underflowed"),
        "{err_decoupled}"
    );

    let err_cancelled = super::normalized_svd_fit(
        DMatrix::from_element(3, 1, 1e308),
        &DMatrix::from_column_slice(3, 1, &[1.0, -1.0, 1e-320]),
    )
    .err()
    .expect("residual surviving 1e308 cancellation must fail closed");
    assert!(
        err_cancelled.to_string().contains("underflowed"),
        "{err_cancelled}"
    );

    let err_cls = constrained_least_squares(
        &[1e-305, 0.0, 1e-305, 0.0, 0.0, 1e308],
        2,
        &[1e-305, 3e-305, 1e-320],
        &[1.0, 0.0, 0.0],
    )
    .unwrap_err();
    assert!(err_cls.to_string().contains("underflowed"), "{err_cls}");
}

#[test]
fn lower_exponent_terms_survive_large_cancellation() {
    use finstack_quant_core::math::scaled::{ScaledFloat, scaled_float_sum};
    let value = scaled_float_sum([1e308, -1e308, 1e-320].into_iter().map(ScaledFloat::new))
        .unwrap()
        .to_f64()
        .unwrap();
    assert_eq!(value, 1e-320);
}

#[test]
fn original_design_retains_tiny_held_exposure_after_column_scaling() {
    let fit = constrained_least_squares(&[1e308, 1e-308], 1, &[0.0, 1.0], &[0.0, 1.0]).unwrap();
    assert!((fit[0] - 1e308).abs() < 1e296);
}

#[test]
fn unheld_asset_cannot_loosen_weighted_gross_equality() {
    let coefficients = constrained_least_squares(&[1e-14, 1.0], 1, &[2e-14, 1.0], &[1.0, 0.0])
        .expect("tiny but resolved held exposure defines a feasible equality");
    assert!((coefficients[0] - 2.0).abs() < 1e-12);
}

#[test]
fn zero_return_avoids_unrequested_auxiliary_overflow() {
    assert_eq!(
        constrained_least_squares(&[1e-320], 1, &[0.0], &[1.0]).unwrap(),
        vec![0.0]
    );
}

#[test]
fn subnormal_design_and_response_recover_finite_coefficients() {
    let fit = constrained_least_squares(&[1e-320], 1, &[1e-320], &[1.0]).unwrap();
    assert!((fit[0] - 1.0).abs() < 1e-12);
}

#[test]
fn roundoff_rank_gate_keeps_resolvable_near_collinearity() {
    use nalgebra::DMatrix;
    let design = DMatrix::from_row_slice(3, 2, &[1.0, 1.0, 0.0, 1e-12, 0.0, 0.0]);
    let target = DMatrix::from_column_slice(3, 1, &[2.0, 1e-12, 0.0]);
    let fit = super::normalized_svd_fit(design, &target)
        .unwrap()
        .coefficients;
    assert!((fit[(0, 0)] - 1.0).abs() < 1e-3, "{}", fit[(0, 0)]);
    assert!((fit[(1, 0)] - 1.0).abs() < 1e-3);
}

#[test]
fn shared_solve_rejects_nonfinite_entries_and_underdetermined_models() {
    use nalgebra::DMatrix;
    let finite = DMatrix::from_element(1, 1, 1.0);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(super::normalized_svd_fit(DMatrix::from_element(1, 1, bad), &finite).is_err());
        assert!(
            super::normalized_svd_fit(finite.clone(), &DMatrix::from_element(1, 1, bad)).is_err()
        );
    }
    assert!(super::normalized_svd_fit(DMatrix::from_element(1, 2, 1.0), &finite).is_err());
}

#[test]
fn binary_factor_case_matches_hand_closed_form() {
    // Paper Exhibit 1 data. X binary: A=(0,1), B=(1,0), C=(0,1); r=(0.05,0.02,0.01);
    // w = benchmark holdings (0.6,0.3,0.1).
    // f̂=(0.02,0.03); g=(0.3,0.35)/… hand: g=(0.003,0.0035)·100 — in decimals g=(0.3,0.35)
    // scaled: X'y=(0.3,0.7), X'X=diag(1,2) ⇒ g=(0.3,0.35); λ=(w'ε̂)/(w'Xg)=0.01/0.335·…
    // In decimals: w'ε̂=0.010, w'Xg=0.335 ⇒ λ=0.0298507463.
    // f = (0.02 + 0.3λ, 0.03 + 0.35λ) = (0.0289552239, 0.0404477612).
    let x = [0.0, 1.0, 1.0, 0.0, 0.0, 1.0];
    let f = constrained_least_squares(&x, 2, &[0.05, 0.02, 0.01], &[0.6, 0.3, 0.1]).unwrap();
    assert!((f[0] - 0.0289552239).abs() < 1e-9);
    assert!((f[1] - 0.0404477612).abs() < 1e-9);
}

#[test]
fn continuous_case_satisfies_constraint_and_matches_hand_derivation() {
    // Paper Exhibit 6 exposures; returns/holdings in decimals.
    // Equality-constrained normal equations, independently solved in NumPy.
    let x = [1.2, -0.8, 0.5, 1.2, -0.7, 0.7];
    let r = [0.05, 0.02, 0.01];
    let w = [0.6, 0.3, 0.1];
    let f = constrained_least_squares(&x, 2, &r, &w).unwrap();
    assert!((f[0] - 0.04695654921788592).abs() < 1e-12);
    assert!((f[1] - 0.011304787486174746).abs() < 1e-12);
}

#[test]
fn orthogonal_weights_fail_closed() {
    // X = [1, −1] (2 assets × 1 factor), w = (0.5, 0.5) ⇒ w'Xg = 0 ⇒ error.
    let err = constrained_least_squares(&[1.0, -1.0], 1, &[0.02, 0.01], &[0.5, 0.5]).unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("constraint"),
        "{err}"
    );
}

#[test]
fn orthogonal_weights_return_ols_when_constraint_is_already_met() {
    let f = constrained_least_squares(&[1.0, -1.0], 1, &[0.02, -0.02], &[0.5, 0.5]).unwrap();
    assert!((f[0] - 0.02).abs() < 1e-15);
}

#[test]
fn extreme_returns_do_not_overflow_satisfaction_tolerance() {
    let err =
        constrained_least_squares(&[1.0, -1.0], 1, &[1.0e308, 1.0e308], &[0.5, 0.5]).unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("constraint"),
        "{err}"
    );
}

#[test]
fn coefficient_rescaling_overflow_fails_closed() {
    let err = constrained_least_squares(&[1.0e-154, 2.0e-154], 1, &[1.0e308, 1.0e308], &[1.0, 1.0])
        .expect_err("finite inputs must not produce an infinite rescaled coefficient");
    assert!(err.to_string().to_lowercase().contains("finite"), "{err}");
}

#[test]
fn normalized_weights_avoid_spurious_lagrange_multiplier_overflow() {
    let coefficients =
        constrained_least_squares(&[1.0, 0.0], 1, &[0.0, 1.0e200], &[1.0e-150, 1.0e-150])
            .expect("the constrained coefficient is finite despite tiny holdings");
    assert!((coefficients[0] - 1e200).abs() < 1e188);
}

#[test]
fn uniform_weight_scaling_preserves_reachable_and_unreachable_constraints() {
    for scale in [
        -1.0e308, -1.0, -1.0e-320, 1.0e-320, 1.0e-200, 1.0, 100.0, 1.0e200, 1.0e308,
    ] {
        let weights = [scale, scale];
        let coefficients = constrained_least_squares(&[1.0, 0.0], 1, &[0.0, 1.0], &weights)
            .unwrap_or_else(|e| panic!("uniform scale {scale}: {e}"));
        assert!((coefficients[0] - 1.0).abs() < 1.0e-12);
        assert!(constrained_least_squares(&[1.0, -1.0], 1, &[0.02, 0.01], &weights).is_err());
    }
}

#[test]
fn exposure_normalization_supports_extreme_finite_column_scales() {
    for (scale, expected, tol) in [(1e-200, 1e200, 1e188), (1e200, 1e-200, 1e-212)] {
        let coefficients = constrained_least_squares(&[scale, 0.0], 1, &[0.0, 1.0], &[1.0, 1.0])
            .expect("a representable coefficient must not fail because its column norm overflows");
        assert!((coefficients[0] - expected).abs() < tol);
    }
}

#[test]
fn final_coefficient_overflow_fails_closed() {
    let err = constrained_least_squares(&[1.0e-100, 0.0], 1, &[0.0, 1.0e308], &[1.0, 1.0])
        .expect_err("finite inputs must not produce an infinite corrected coefficient");
    assert!(err.to_string().to_lowercase().contains("finite"), "{err}");
}

#[test]
fn valid_extreme_scale_coefficients_remain_supported() {
    let coefficients = constrained_least_squares(&[1.0e-100, 0.0], 1, &[0.0, 1.0], &[1.0, 1.0])
        .expect("a large but finite constrained coefficient remains valid");
    assert!(coefficients[0].is_finite());
    assert!((coefficients[0] - 1.0e100).abs() / 1.0e100 < 1.0e-12);
}

#[test]
fn overflowing_exposure_dimensions_fail_closed() {
    let err = constrained_least_squares(&[], usize::MAX, &[0.02, 0.01], &[0.5, 0.5]).unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("dimension"),
        "{err}"
    );
}

#[test]
fn dimension_mismatch_on_exposures_fails_closed() {
    // exposures has 5 entries but n_assets(3) * n_factors(2) = 6.
    let err = constrained_least_squares(
        &[0.0, 1.0, 1.0, 0.0, 0.0],
        2,
        &[0.05, 0.02, 0.01],
        &[0.6, 0.3, 0.1],
    )
    .unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("dimension"),
        "{err}"
    );
}

#[test]
fn dimension_mismatch_on_weights_fails_closed() {
    let x = [0.0, 1.0, 1.0, 0.0, 0.0, 1.0];
    let err = constrained_least_squares(&x, 2, &[0.05, 0.02, 0.01], &[0.6, 0.4]).unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("dimension"),
        "{err}"
    );
}

#[test]
fn empty_assets_fails_closed() {
    // n_assets = returns.len() = 0 with n_factors = 2: exposures.len()
    // (0) and weights.len() (0) both match n_assets * n_factors / n_assets
    // trivially, so this trips the dedicated `n_assets == 0` guard, not a
    // dimension-mismatch check.
    let err = constrained_least_squares(&[], 2, &[], &[]).unwrap_err();
    assert!(
        err.to_string()
            .contains("at least one asset and one factor"),
        "{err}"
    );
}

#[test]
fn zero_factors_fail_closed() {
    let err = constrained_least_squares(&[], 0, &[0.02], &[1.0]).unwrap_err();
    assert!(
        err.to_string()
            .contains("at least one asset and one factor"),
        "{err}"
    );
}

/// Two factor columns in an exact `2x` proportion (perfectly collinear)
/// make the 3-asset x 2-factor design matrix rank-deficient: after
/// column normalization both columns are numerically identical, so the
/// underlying normalized SVD solve sees only one
/// non-negligible singular value for two factor columns and must fail
/// closed rather than silently returning an arbitrary least-norm split
/// between the two collinear factors.
#[test]
fn rank_deficient_exposures_fail_closed() {
    let x = [1.0, 2.0, 2.0, 4.0, 3.0, 6.0]; // factor 2 = 2 * factor 1
    let r = [0.05, 0.02, 0.01];
    let w = [0.6, 0.3, 0.1];
    let err = constrained_least_squares(&x, 2, &r, &w).unwrap_err();
    assert!(err.to_string().contains("rank deficient"), "{err}");
}

#[test]
fn non_finite_return_fails_closed() {
    let x = [0.0, 1.0, 1.0, 0.0, 0.0, 1.0];
    let err =
        constrained_least_squares(&x, 2, &[f64::NAN, 0.02, 0.01], &[0.6, 0.3, 0.1]).unwrap_err();
    assert!(err.to_string().to_lowercase().contains("finite"), "{err}");
}

#[test]
fn non_finite_exposures_and_weights_fail_closed_with_finite_value_error() {
    // Parametrized over {exposures, weights} x {NaN, +Inf, -Inf}. Each
    // combination must be rejected by `ensure_finite` itself (message
    // mentions "finite"), not merely by some downstream guard that
    // happens to also reject it under a different, less specific error
    // (e.g. "Invalid input data" or "constraint ... degenerate").
    let good_x = [0.0, 1.0, 1.0, 0.0, 0.0, 1.0];
    let good_r = [0.05, 0.02, 0.01];
    let good_w = [0.6, 0.3, 0.1];

    for &bad in &[f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut x = good_x;
        x[0] = bad;
        let err = constrained_least_squares(&x, 2, &good_r, &good_w).unwrap_err();
        assert!(
            err.to_string().to_lowercase().contains("finite"),
            "exposures[0] = {bad}: {err}"
        );

        let mut w = good_w;
        w[0] = bad;
        let err = constrained_least_squares(&good_x, 2, &good_r, &w).unwrap_err();
        assert!(
            err.to_string().to_lowercase().contains("finite"),
            "weights[0] = {bad}: {err}"
        );
    }
}

#[test]
fn near_degenerate_boundary_is_scale_invariant() {
    // X = [1, -1] (2 assets x 1 factor); w = c * (0.5, 0.5 + delta).
    // The Cauchy-Schwarz ratio |w'Xg| / (||w|| ||Xg||) that the
    // degeneracy guard tests depends only on `delta`, not on the
    // overall scale `c` (both the numerator and denominator scale as
    // c^2 under w -> c*w, so c cancels exactly). A caller supplying
    // weights as percent (c = 100) rather than decimal (c = 1) must
    // therefore see the same accept/reject outcome for the same delta.
    let x = [1.0, -1.0];
    let r = [0.02, 0.01];

    // Independent solution of the single equality in binary64 input units.
    // The 1e-12 separation amplifies unit roundoff by up to 1e12.
    for (weights, expected, tol) in [
        ([0.5, 0.500000000001], -15000331833.152542, 10000000.0),
        ([50.0, 50.000000000099995], -15000798161.950737, 10000000.0),
        ([0.5, 0.50000001], -1500000.0024628611, 0.1),
        ([50.0, 50.000001000000005], -1500000.003128995, 0.1),
    ] {
        let result = constrained_least_squares(&x, 1, &r, &weights).unwrap();
        assert!((result[0] - expected).abs() < tol);
    }
}

#[test]
fn shifted_solve_coordinates_resolve_exact_offset_intercept_fit() {
    use nalgebra::DMatrix;
    let delta = 2.0_f64.powi(-18);
    let x = [1.0 - delta, 1.0, 1.0 + delta];
    let y = [-0.01, 0.0, 0.01];
    let design = DMatrix::from_fn(3, 2, |i, j| if j == 0 { 1.0 } else { x[i] });
    let target = DMatrix::from_column_slice(3, 1, &y);
    let fit = super::normalized_svd_fit(design, &target).unwrap();
    assert!((fit.coefficients[(1, 0)] - 2621.44).abs() < 1e-10);
    assert!((fit.coefficients[(0, 0)] + 2621.44).abs() < 1e-10);

    let exposures: Vec<f64> = x.iter().flat_map(|&v| [1.0, v]).collect();
    let cls = constrained_least_squares(&exposures, 2, &y, &[0.2, 0.5, 0.3]).unwrap();
    assert!((cls[1] - 2621.44).abs() < 1e-8);
    assert!((cls[0] + 2621.44).abs() < 1e-8);
}

/// Two factors that differ by about one part in 1e6 and in 1e8. Exact rational
/// solutions of the normal equations (Python `fractions`), rounded once.
struct NearCollinear {
    first: [f64; 12],
    second: [f64; 12],
    response: [f64; 12],
    ols: [f64; 3],
    constrained: [f64; 3],
    tolerance: f64,
}

const NEAR_COLLINEAR: [NearCollinear; 2] = [
    NearCollinear {
        first: [
            0.0009, 0.0125, -0.0093, 0.0099, -0.0026, -0.0026, 0.019, 0.0016, -0.0004, 0.0073,
            0.0113, -0.0003,
        ],
        second: [
            0.0009000058999999999,
            0.012499990300000001,
            -0.0093000037,
            0.009899995600000001,
            -0.0026000133,
            -0.0026000151,
            0.0189999837,
            0.0015999976000000001,
            -0.0004000017,
            0.0072999968,
            0.0113000007,
            -0.0003000134,
        ],
        response: [
            0.0001, 0.0072, -0.0016, 0.0016, -0.0029, -0.0094, 0.0075, -0.008, -0.0059, 0.0081,
            -0.0032, 0.003,
        ],
        ols: [-0.0025160193975761404, 75696.85671539832, -75696.414984164],
        constrained: [0.0016142868001076385, -78060.43491223146, 78060.90391827645],
        tolerance: 1e-14,
    },
    NearCollinear {
        first: [
            0.0033, -0.0031, 0.0046, 0.0053, 0.0105, -0.0023, -0.0059, -0.006, -0.0099, -0.0004,
            -0.0079, 0.0107,
        ],
        second: [
            0.003299999813,
            -0.003100000109,
            0.004599999905,
            0.005299999791,
            0.01050000019,
            -0.002300000241,
            -0.005900000028,
            -0.006000000053,
            -0.009899999834,
            -0.00040000019900000004,
            -0.007899999893000002,
            0.010699999927,
        ],
        response: [
            0.001, -0.0042, 0.0049, -0.0019, 0.0049, 0.0003, 0.0044, -0.0126, 0.0012, 0.0036,
            -0.0059, 0.0066,
        ],
        ols: [0.0005038422154438392, -4437784.368265138, 4437784.824706843],
        constrained: [-5.753814422582982e-06, -6507785.07996565, 6507785.536970372],
        tolerance: 1e-14,
    },
];

#[test]
fn near_collinear_factors_return_the_least_squares_solution() {
    use nalgebra::DMatrix;
    // The intercept is in return units and may be near zero. It inherits one
    // unit in the last place of each loading times that column's mean, here at
    // most 1e-9 * 5e-4 for two columns, or 1e-12.
    let close = |actual: &[f64], expected: &[f64], tolerance: f64| {
        assert_eq!(actual.len(), expected.len());
        assert!((actual[0] - expected[0]).abs() <= 1e-12, "{actual:?}");
        for (a, e) in actual.iter().zip(expected).skip(1) {
            assert!((a - e).abs() <= tolerance * e.abs(), "{a} vs {e}");
        }
    };
    for case in NEAR_COLLINEAR {
        let rows: Vec<f64> = case
            .first
            .iter()
            .zip(&case.second)
            .flat_map(|(&a, &b)| [1.0, a, b])
            .collect();
        let design = DMatrix::from_row_slice(12, 3, &rows);
        let target = DMatrix::from_column_slice(12, 1, &case.response);
        let fit = super::normalized_svd_fit(design, &target).unwrap();
        close(fit.coefficients.as_slice(), &case.ols, case.tolerance);
        let mut weights = [0.0; 12];
        weights[..3].copy_from_slice(&[0.25, 0.5, 0.25]);
        let fit = constrained_least_squares(&rows, 3, &case.response, &weights).unwrap();
        close(&fit, &case.constrained, case.tolerance);
    }
}

#[test]
fn last_place_allowance_still_rejects_a_wrong_fit() {
    use super::svd::{Acceptance, NormalizedSvd};
    use finstack_quant_core::math::scaled::ScaledFloat;
    use nalgebra::DMatrix;
    for case in NEAR_COLLINEAR {
        let design = DMatrix::from_fn(12, 3, |i, j| [1.0, case.first[i], case.second[i]][j]);
        let model = NormalizedSvd::new(design).unwrap();
        let target: Vec<_> = case.response.into_iter().map(ScaledFloat::new).collect();
        let stationary = |coefficients: &[f64]| {
            let fitted = model.fitted(coefficients).unwrap();
            model
                .stationarity(&target, coefficients, &fitted, None)
                .unwrap()
        };
        // The exact solution, rounded, needs only the last-place allowance.
        assert_eq!(stationary(&case.ols), Acceptance::RoundingOnly);
        // The first factor alone, a dropped intercept and a relative error of
        // 1e-9 in one of the offsetting loadings all miss the optimum.
        let [alpha, first, second] = case.ols;
        assert!(matches!(
            stationary(&[alpha, first + second, 0.0]),
            Acceptance::Failed(_)
        ));
        assert!(matches!(
            stationary(&[0.0, first, second]),
            Acceptance::Failed(_)
        ));
        assert!(matches!(
            stationary(&[alpha, first * (1.0 + 1e-9), second]),
            Acceptance::Failed(_)
        ));
    }
}
