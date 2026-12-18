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
    assert!((1e308 * f_large[0] + f_large[1] - 0.01).abs() < 1e-14);

    let f_unit = constrained_least_squares(
        &[1e308, 1.0, 1e308, 2.0, 1e308, 3.0],
        2,
        &[1.0, 4.0, 2.0],
        &[1.0, 0.0, 0.0],
    )
    .unwrap();
    assert!((1e308 * f_unit[0]).abs() < 1e-12);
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
    use finstack_quant_core::math::linalg::{ScaledFloat, scaled_float_sum};
    let value = scaled_float_sum([1e308, -1e308, 1e-320].into_iter().map(ScaledFloat::new))
        .unwrap()
        .to_f64()
        .unwrap();
    assert_eq!(value, 1e-320);
}

#[test]
fn original_design_retains_tiny_held_exposure_after_column_scaling() {
    let fit = constrained_least_squares(&[1e308, 1e-308], 1, &[0.0, 1.0], &[0.0, 1.0]).unwrap();
    assert!((fit[0] / 1e308 - 1.0).abs() < 1e-12);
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
    // Hand-derived (this plan, NOT the paper's unreproducible Exhibit 8):
    // f ≈ (0.04695653, 0.01130477).
    let x = [1.2, -0.8, 0.5, 1.2, -0.7, 0.7];
    let r = [0.05, 0.02, 0.01];
    let w = [0.6, 0.3, 0.1];
    let f = constrained_least_squares(&x, 2, &r, &w).unwrap();
    assert!((f[0] - 0.04695653).abs() < 1e-6);
    assert!((f[1] - 0.01130477).abs() < 1e-6);
    // Exact identity: w'Xf == w'r
    let wxf = w[0] * (x[0] * f[0] + x[1] * f[1])
        + w[1] * (x[2] * f[0] + x[3] * f[1])
        + w[2] * (x[4] * f[0] + x[5] * f[1]);
    let wr = 0.6 * 0.05 + 0.3 * 0.02 + 0.1 * 0.01;
    assert!((wxf - wr).abs() < 1e-12);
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
    assert!((coefficients[0] / 1.0e200 - 1.0).abs() < 1.0e-12);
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
    for scale in [1.0e-200, 1.0e200] {
        let coefficients = constrained_least_squares(&[scale, 0.0], 1, &[0.0, 1.0], &[1.0, 1.0])
            .expect("a representable coefficient must not fail because its column norm overflows");
        assert!((coefficients[0] * scale - 1.0).abs() < 1.0e-12);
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

    let classify = |delta: f64, c: f64| -> bool {
        let w = [c * 0.5, c * (0.5 + delta)];
        constrained_least_squares(&x, 1, &r, &w).is_err()
    };

    // Both directions are nonzero and resolved. There is no separate
    // magnitude/cosine floor on feasible constraints.
    assert!(!classify(1e-12, 1.0));
    assert!(!classify(1e-12, 100.0));
    assert!(!classify(1e-8, 1.0), "delta=1e-8, c=1 should NOT error");
    assert!(!classify(1e-8, 100.0), "delta=1e-8, c=100 should NOT error");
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
