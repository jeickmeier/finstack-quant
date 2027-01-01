//! Independent analytical SVD boundary cases for FEATURES-020 and FEATURES-021.

use finstack_quant_core::ErrorKind;
use finstack_quant_features::{PanelTransformColumn, neutralize, rolling_regression};
use serde_json::json;
use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

fn close(actual: Option<f64>, expected: f64, absolute: f64) {
    let actual = actual.expect("estimated row");
    assert!(
        (actual - expected).abs() <= absolute,
        "{actual:.17e} vs {expected:.17e}, absolute tolerance {absolute}"
    );
}

#[test]
fn near_collinear_factors_straddle_the_scaled_svd_cutoff() {
    // Through-origin columns have units 2^100 and 2^-100. After max scaling
    // the only nonzero rows are [1,1] and [0,d]. The squared singular values
    // are (2+d² ± sqrt(4+d⁴))/2. Their singular-value ratio d/sigma_max²
    // is respectively half and twice the cutoff ratio 4 eps (kappa about
    // 2^51 and 2^49). The final two rows span the residual space exactly.
    let date = vec!["D".to_string(); 4];
    let order = ["1", "2", "3", "4"].map(String::from);
    let y = [Some(0.0), Some(0.0), Some(2.0), Some(-1.0)];
    let params = json!({"fit_intercept":false});
    let rolling = json!({"window":4, "fit_intercept":false});
    for (small, full_rank) in [
        (7.006492321624085e-46, false),
        (2.802596928649634e-45, true),
    ] {
        // small = 2^-150 and 2^-148 respectively.
        let x = [
            vec![Some(1.2676506002282294e30), Some(0.0), Some(0.0), Some(0.0)],
            vec![
                Some(7.888609052210118e-31),
                Some(small),
                Some(0.0),
                Some(0.0),
            ],
        ];
        let residuals = neutralize(&y, &date, &x, Some(&params), None, None);
        let [a, b] = x;
        let factors = [
            PanelTransformColumn {
                name: "a".into(),
                values: a,
            },
            PanelTransformColumn {
                name: "b".into(),
                values: b,
            },
        ];
        let fit = rolling_regression(&y, &factors, &date, &order, Some(&rolling)).unwrap();
        assert_eq!(fit.get_columns().len(), 4);
        if full_rank {
            // Both slopes are zero by disjoint support. No rounding in the
            // projection, the zero R² or the unchanged current observation.
            assert_eq!(
                residuals.unwrap(),
                [Some(0.0), Some(0.0), Some(2.0), Some(-1.0)]
            );
            for name in ["beta_a", "beta_b", "r_squared"] {
                assert_eq!(fit.get_column(name).unwrap(), [None, None, None, Some(0.0)]);
            }
            assert_eq!(
                fit.get_column("residual").unwrap(),
                [None, None, None, Some(-1.0)]
            );
        } else {
            let err = residuals.unwrap_err();
            assert_eq!(err.kind(), ErrorKind::Validation);
            assert!(err.to_string().contains("time_key 'D'"));
            assert!(err.to_string().contains("4 rows, 2 terms"));
            for column in fit.get_columns() {
                assert_eq!(column.values, [None; 4]);
            }
        }
    }
}

#[test]
fn raw_residuals_survive_on_both_sides_of_the_vector_roundoff_bound() {
    // For y=(-1,3d,1), x=(-1,0,1), the exact least-squares line is x+d.
    // Residual norm sqrt(6)d crosses 8 eps n (||centered y||+||x||)
    // at d ≈ 6.15e-15. Raw residuals never use this bound. The absolute
    // budget is below three binary64 epsilons at unit response scale.
    let keys = vec!["D".to_string(); 3];
    let x = vec![Some(-1.0), Some(0.0), Some(1.0)];
    let factors = [PanelTransformColumn {
        name: "level".into(),
        values: x.clone(),
    }];
    let exposures = [x];
    for (middle, expected) in [
        // d=2^-49, then d=2^-46.
        (
            5.329070518200751e-15,
            [
                -1.7763568394002505e-15,
                3.552713678800501e-15,
                -1.7763568394002505e-15,
            ],
        ),
        (
            4.263256414560601e-14,
            [
                -1.4210854715202004e-14,
                2.842170943040401e-14,
                -1.4210854715202004e-14,
            ],
        ),
    ] {
        let y = [Some(-1.0), Some(middle), Some(1.0)];
        let raw = neutralize(&y, &keys, &exposures, None, None, None).unwrap();
        assert_eq!(raw.len(), 3);
        for (actual, target) in raw.into_iter().zip(expected) {
            close(actual, target, 6e-16);
        }
        let fit =
            rolling_regression(&y, &factors, &keys, &keys, Some(&json!({"window":3}))).unwrap();
        close(fit.get_column("residual").unwrap()[2], expected[2], 6e-16);
    }
}

#[test]
fn standardization_suppresses_whole_vectors_only_and_preserves_neutrality() {
    // Same independent line as above. The larger residual vector has
    // population SD sqrt(2)d. All three scores constrain both the intercept
    // and exposure orthogonality, to 64 eps absolute for two projections
    // and population scoring of a three-vector with a single residual degree.
    let keys = vec!["D".to_string(); 3];
    let x = [vec![Some(-1.0), Some(0.0), Some(1.0)]];
    let params = json!({"output":"zscore"});
    let tiny = [Some(-1.0), Some(5.329070518200751e-15), Some(1.0)];
    let larger = [Some(-1.0), Some(4.263256414560601e-14), Some(1.0)];
    assert_eq!(
        neutralize(&tiny, &keys, &x, Some(&params), None, None).unwrap(),
        [Some(0.0); 3]
    );
    let scores = neutralize(&larger, &keys, &x, Some(&params), None, None).unwrap();
    assert_eq!(scores.len(), 3);
    for (actual, expected) in scores
        .into_iter()
        .zip([-FRAC_1_SQRT_2, SQRT_2, -FRAC_1_SQRT_2])
    {
        close(actual, expected, 1.42e-14);
    }
}

#[test]
fn saturated_window_retains_coefficients_at_incomplete_rows() {
    // Two observations identify the exact line y = 2x - 1. Both a missing
    // target and a missing exposure leave this window fit available. A
    // 16-epsilon absolute allowance covers the two-term scaled solve.
    let y = [Some(1.0), Some(3.0), None, Some(8.0)];
    let keys = vec!["A".to_string(); 4];
    let factors = [PanelTransformColumn {
        name: "x".into(),
        values: vec![Some(1.0), Some(2.0), Some(3.0), None],
    }];
    let fit = rolling_regression(
        &y,
        &factors,
        &keys,
        &keys,
        Some(&json!({"window":4, "min_periods":2})),
    )
    .unwrap();
    for (name, expected) in [("intercept", -1.0), ("beta_x", 2.0), ("r_squared", 1.0)] {
        let values = fit.get_column(name).unwrap();
        assert_eq!(values.len(), 4);
        assert_eq!(values[0], None);
        for &value in &values[1..] {
            close(value, expected, 3.55e-15);
        }
    }
    assert_eq!(
        fit.get_column("residual").unwrap(),
        [None, Some(0.0), None, None]
    );
}

#[test]
fn a_nonzero_residual_below_the_binary64_range_fails_the_call() {
    // The intercept is 2^-1075, so each residual magnitude is half the
    // smallest subnormal. Neither value can be published as a finite nonzero.
    let y = [Some(0.0), Some(f64::from_bits(1))];
    let keys = vec!["D".to_string(); 2];
    let err = neutralize(&y, &keys, &[], None, None, None).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 0"));
    let err = rolling_regression(&y, &[], &keys, &keys, Some(&json!({"window":2}))).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 1"));
}

#[test]
fn grouped_design_over_the_workspace_limit_is_not_rank_deficient() {
    // One observation per group gives a full-rank saturated fit. 4001²
    // entries exceed the shared 16,000,000-element SVD limit even though
    // the original response and group labels are small.
    let groups = (0..4001).map(|i| i.to_string()).collect::<Vec<_>>();
    let keys = vec!["D".to_string(); 4001];
    let y = vec![Some(1.0); 4001];
    let err = neutralize(&y, &keys, &[], None, Some(&groups), None).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    let message = err.to_string();
    for context in ["time_key 'D'", "workspace bound", "4001 rows, 4001 terms"] {
        assert!(message.contains(context), "{message}");
    }
}

#[test]
fn population_scores_keep_the_common_scale_until_standardization() {
    // Intercept-only fits. The two-point deviations are ±2^-1075. For the
    // three-point fit they are (-4,2,2) * MAX/3. Neither raw vector is
    // representable but the population scores are. Allow 16 eps absolute
    // for the scaled mean, projection and square root.
    let keys = vec!["D".to_string(); 3];
    let params = json!({"output":"zscore"});
    let tiny = [Some(0.0), Some(f64::from_bits(1))];
    let scores = neutralize(&tiny, &keys[..2], &[], Some(&params), None, None).unwrap();
    assert_eq!(scores, [Some(-1.0), Some(1.0)]);
    let large = [Some(-f64::MAX), Some(f64::MAX), Some(f64::MAX)];
    let scores = neutralize(&large, &keys, &[], Some(&params), None, None).unwrap();
    assert_eq!(scores.len(), 3);
    for (actual, expected) in scores
        .into_iter()
        .zip([-SQRT_2, FRAC_1_SQRT_2, FRAC_1_SQRT_2])
    {
        close(actual, expected, 3.55e-15);
    }
}

#[test]
fn projection_failure_identifies_a_complete_row() {
    // After excluding the missing exposure, the intercept and slope for
    // x=(0,-1,1) are MAX/3 and zero. The first residual is -4 MAX/3.
    let keys = vec!["D".to_string(); 4];
    let values = [Some(1.0), Some(-f64::MAX), Some(f64::MAX), Some(f64::MAX)];
    let x = [vec![None, Some(0.0), Some(-1.0), Some(1.0)]];
    let err = neutralize(&values, &keys, &x, None, None, None).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 1"), "{err}");
}

#[test]
fn tiny_common_weight_scale_preserves_the_weighted_projection() {
    // Weights in the smallest binary64 unit are (1,1,2). The weighted
    // normal equations [[4,5],[5,9]] b = [11,18] give b=(9,17)/11,
    // residuals (2,-4,1)/11. Allow 16 eps at response scale 4 for the
    // square roots, projection and reversal of the weight scaling.
    let keys = vec!["D".to_string(); 3];
    let values = [Some(1.0), Some(2.0), Some(4.0)];
    let x = [vec![Some(0.0), Some(1.0), Some(2.0)]];
    let weights = [
        Some(f64::from_bits(1)),
        Some(f64::from_bits(1)),
        Some(f64::from_bits(2)),
    ];
    let raw = neutralize(&values, &keys, &x, None, None, Some(&weights)).unwrap();
    assert_eq!(raw.len(), 3);
    for (actual, expected) in raw.into_iter().zip([
        0.18181818181818182,
        -0.36363636363636365,
        0.09090909090909091,
    ]) {
        close(actual, expected, 1.42e-14);
    }
}

#[test]
fn a_small_response_on_a_zero_design_row_stays_in_the_projection() {
    // Through the origin, one row identifies the slope 1e300. Every other
    // fitted value is exactly zero. The last residual must keep all digits
    // even though 1e-100 / 1e300 is below the smallest subnormal.
    let keys = vec!["A".to_string(); 3];
    let y = [Some(1e300), Some(0.0), Some(1e-100)];
    let x = vec![Some(1.0), Some(0.0), Some(0.0)];
    let raw = neutralize(
        &y,
        &keys,
        std::slice::from_ref(&x),
        Some(&json!({"fit_intercept":false})),
        None,
        None,
    )
    .unwrap();
    assert_eq!(raw, [Some(0.0), Some(0.0), Some(1e-100)]);
    let factors = [PanelTransformColumn {
        name: "x".into(),
        values: x,
    }];
    let fit = rolling_regression(
        &y,
        &factors,
        &keys,
        &keys,
        Some(&json!({"window":3, "fit_intercept":false})),
    )
    .unwrap();
    assert_eq!(
        fit.get_column("residual").unwrap(),
        [None, None, Some(1e-100)]
    );
    assert_eq!(fit.get_column("beta_x").unwrap(), [None, None, Some(1e300)]);
    // The unexplained fraction is about 1e-800. R² rounds to exactly one.
    assert_eq!(
        fit.get_column("r_squared").unwrap(),
        [None, None, Some(1.0)]
    );
}

#[test]
fn a_larger_residual_cannot_hide_beta_or_r_squared_underflow() {
    // The first observation alone identifies the slope. In the first fit
    // beta is about 1e-400, and in the second beta is representable at
    // 1e-200 but uncentered R² is about 1e-400. Neither may become zero.
    let keys = vec!["A".to_string(); 2];
    for (x, first, second) in [(1e300, 1e-100, 1e300), (1.0, 1e-200, 1.0)] {
        let y = [Some(first), Some(second)];
        let factors = [PanelTransformColumn {
            name: "x".into(),
            values: vec![Some(x), Some(0.0)],
        }];
        let err = rolling_regression(
            &y,
            &factors,
            &keys,
            &keys,
            Some(&json!({"window":2,"fit_intercept":false})),
        )
        .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::Validation);
        assert!(err.to_string().contains("row 1"), "{err}");
    }
}

#[test]
fn exact_subnormal_line_has_zero_residuals() {
    // The through-origin line y = 2^-1074 x passes through both points.
    // An underflowed solver rounding error is not an unrepresentable fit.
    let keys = vec!["A".to_string(); 2];
    let y = [Some(f64::from_bits(1)); 2];
    let x = vec![Some(1.0); 2];
    let raw = neutralize(
        &y,
        &keys,
        std::slice::from_ref(&x),
        Some(&json!({"fit_intercept":false})),
        None,
        None,
    )
    .unwrap();
    assert_eq!(raw, [Some(0.0); 2]);
    let factors = [PanelTransformColumn {
        name: "x".into(),
        values: x,
    }];
    let fit = rolling_regression(
        &y,
        &factors,
        &keys,
        &keys,
        Some(&json!({"window":2,"fit_intercept":false})),
    )
    .unwrap();
    assert_eq!(fit.get_column("residual").unwrap(), [None, Some(0.0)]);
    assert_eq!(
        fit.get_column("beta_x").unwrap(),
        [None, Some(f64::from_bits(1))]
    );
    assert_eq!(fit.get_column("r_squared").unwrap(), [None, Some(1.0)]);
}

#[test]
fn a_positive_weight_cannot_erase_a_tiny_response() {
    // Whitened y_2 would round to zero in the original units. The row has
    // zero exposure, so its fitted value is exactly zero at every weight.
    let keys = vec!["D".to_string(); 3];
    let values = [Some(1.0), Some(0.0), Some(f64::from_bits(1))];
    let weights = [Some(1.0), Some(1.0), Some(0.25)];
    let x = [vec![Some(1.0), Some(0.0), Some(0.0)]];
    let params = json!({"fit_intercept":false});
    let raw = neutralize(&values, &keys, &x, Some(&params), None, Some(&weights)).unwrap();
    assert_eq!(raw, [Some(0.0), Some(0.0), Some(f64::from_bits(1))]);
}

#[test]
fn a_projection_need_not_restore_an_unrepresentable_slope() {
    // Exact through-origin line, slope 2^-1074/3. The rolling API must
    // return the slope too, so only the raw residual API can succeed.
    let keys = vec!["D".to_string(); 2];
    let values = [Some(f64::from_bits(1)), Some(f64::from_bits(2))];
    let x = vec![Some(3.0), Some(6.0)];
    let params = json!({"fit_intercept":false});
    let raw = neutralize(
        &values,
        &keys,
        std::slice::from_ref(&x),
        Some(&params),
        None,
        None,
    )
    .unwrap();
    assert_eq!(raw, [Some(0.0), Some(0.0)]);
    let factors = [PanelTransformColumn {
        name: "x".into(),
        values: x,
    }];
    let err = rolling_regression(
        &values,
        &factors,
        &keys,
        &keys,
        Some(&json!({"window":2,"fit_intercept":false})),
    )
    .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Validation);
    assert!(err.to_string().contains("row 1"), "{err}");
}

#[test]
fn exact_fit_uses_original_predictors_before_max_deviation_scaling() {
    // For u=2^-1074, y=u*x exactly. Dividing the first predictor by the
    // maximum produces a rounded 1/3, whose exact product with 3 differs
    // from 1 by 2^-54. That rounding must not invalidate the original line.
    let keys = vec!["A".to_string(); 2];
    let y = [Some(f64::from_bits(1)), Some(f64::from_bits(3))];
    let x = vec![Some(1.0), Some(3.0)];
    let raw = neutralize(
        &y,
        &keys,
        std::slice::from_ref(&x),
        Some(&json!({"fit_intercept":false})),
        None,
        None,
    )
    .unwrap();
    assert_eq!(raw, [Some(0.0); 2]);
    let factors = [PanelTransformColumn {
        name: "x".into(),
        values: x,
    }];
    let fit = rolling_regression(
        &y,
        &factors,
        &keys,
        &keys,
        Some(&json!({"window":2,"fit_intercept":false})),
    )
    .unwrap();
    assert_eq!(fit.get_column("residual").unwrap(), [None, Some(0.0)]);
    assert_eq!(
        fit.get_column("beta_x").unwrap(),
        [None, Some(f64::from_bits(1))]
    );
    assert_eq!(fit.get_column("r_squared").unwrap(), [None, Some(1.0)]);
}

#[test]
fn exact_multifactor_projection_is_independent_of_slope_representability() {
    // The two columns have disjoint support. For u=2^-1074 the exact
    // through-origin fit has slopes u/3 and 0, and three zero residuals.
    // Neither 1/3 in the normalized design nor u/3 in the raw coefficient
    // vector is representable. The residual-only API still has an exact fit.
    let keys = vec!["D".to_string(); 3];
    let y = [Some(f64::from_bits(1)), Some(f64::from_bits(3)), Some(0.0)];
    let x = [
        vec![Some(3.0), Some(9.0), Some(0.0)],
        vec![Some(0.0), Some(0.0), Some(1.0)],
    ];
    let raw = neutralize(
        &y,
        &keys,
        &x,
        Some(&json!({"fit_intercept":false})),
        None,
        None,
    )
    .unwrap();
    assert_eq!(raw, [Some(0.0); 3]);
}

#[test]
fn an_unrepresentable_response_norm_does_not_erase_a_tiny_residual() {
    // Through the origin only the first row loads on the factor. For
    // M=1.5e308, u=2^-1074, beta=M and residuals (0,M,u) are exact.
    // ||y|| exceeds MAX, but M²/(2M²+u²) rounds to 1/2. Four epsilons
    // allow the two norms, division and final square in the R² ratio.
    let keys = vec!["A".to_string(); 3];
    let values = [Some(1.5e308), Some(1.5e308), Some(f64::from_bits(1))];
    let x = vec![Some(1.0), Some(0.0), Some(0.0)];
    let raw = neutralize(
        &values,
        &keys,
        std::slice::from_ref(&x),
        Some(&json!({"fit_intercept":false})),
        None,
        None,
    )
    .unwrap();
    assert_eq!(raw, [Some(0.0), Some(1.5e308), Some(f64::from_bits(1))]);
    let factors = [PanelTransformColumn {
        name: "x".into(),
        values: x,
    }];
    let fit = rolling_regression(
        &values,
        &factors,
        &keys,
        &keys,
        Some(&json!({"window":3,"fit_intercept":false})),
    )
    .unwrap();
    assert_eq!(
        fit.get_column("beta_x").unwrap(),
        [None, None, Some(1.5e308)]
    );
    assert_eq!(
        fit.get_column("residual").unwrap(),
        [None, None, Some(f64::from_bits(1))]
    );
    close(fit.get_column("r_squared").unwrap()[2], 0.5, 8.88e-16);
}

#[test]
fn the_singular_coordinate_may_exceed_the_largest_finite_response() {
    // For x=(1,1,0), y=(M,M,u) the unit left singular vector has first
    // entries 1/sqrt(2). Uᵀy=M sqrt(2) overflows, but dividing by sqrt(2)
    // gives beta=M. The residual is (0,0,u), so R² rounds to one. Allow
    // four eps at scale M for beta and 64 eps² M for the two projections
    // of the exactly explained observations. The zero-loading row is exact.
    let keys = vec!["A".to_string(); 3];
    let values = [Some(1.5e308), Some(1.5e308), Some(f64::from_bits(1))];
    let x = vec![Some(1.0), Some(1.0), Some(0.0)];
    let raw = neutralize(
        &values,
        &keys,
        std::slice::from_ref(&x),
        Some(&json!({"fit_intercept":false})),
        None,
        None,
    )
    .unwrap();
    assert_eq!(raw.len(), 3);
    close(raw[0], 0.0, 4.73e278);
    close(raw[1], 0.0, 4.73e278);
    assert_eq!(raw[2], Some(f64::from_bits(1)));
    let factors = [PanelTransformColumn {
        name: "x".into(),
        values: x,
    }];
    let fit = rolling_regression(
        &values,
        &factors,
        &keys,
        &keys,
        Some(&json!({"window":3,"fit_intercept":false})),
    )
    .unwrap();
    close(fit.get_column("beta_x").unwrap()[2], 1.5e308, 1.332e293);
    assert_eq!(
        fit.get_column("residual").unwrap(),
        [None, None, Some(f64::from_bits(1))]
    );
    assert_eq!(
        fit.get_column("r_squared").unwrap(),
        [None, None, Some(1.0)]
    );
}

#[test]
fn weighted_intercept_can_fit_even_when_the_weighted_sum_overflows() {
    // The two large rows carry half the mass in each fit. The tiny
    // observation moves the mean by less than one subnormal step.
    let values = [1.5e308, 1.5e308, 5e-324, 0.0].map(Some);
    let keys = vec!["D".to_owned(); 4];
    for weights in [[1.0; 4], [1.0, 0.5, 1.0, 0.5]] {
        let raw = neutralize(&values, &keys, &[], None, None, Some(&weights.map(Some))).unwrap();
        assert_eq!(raw, [7.5e307, 7.5e307, -7.5e307, -7.5e307].map(Some));
    }
}
