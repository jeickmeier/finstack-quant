use super::*;

#[test]
fn test_lm_core_numerics_06_boundary_cases() {
    // 1. Initial residual already below residual_tolerance -> no step taken, Option fields None.
    let solver = LevenbergMarquardtSolver::new(1e-3, 1e-12, 20).expect("valid solver config");
    let sol0 = solver
        .solve_least_squares(
            |p, r| {
                r[0] = p[0] - 1.0;
                Ok(())
            },
            &[1.00001],
            1,
        )
        .expect("initial satisfied residual succeeds");
    assert_eq!(
        sol0.stats.termination_reason,
        LmTerminationReason::ConvergedResidualNorm
    );
    assert_eq!(sol0.stats.iterations, 0);
    assert_eq!(sol0.stats.accepted_steps, 0);
    assert_eq!(sol0.stats.residual_evals, 1);
    assert_eq!(sol0.stats.jacobian_evals, 0);
    assert_eq!(sol0.stats.last_step_norm, None);
    assert_eq!(sol0.stats.last_lambda, None);
    assert_eq!(sol0.params, [1.00001]);

    // 2. Poisoned unwritten slots are rejected (callbacks that omit writing fail validation).
    let err_unwritten_res = solver
        .solve_least_squares(|_p, _r| Ok(()), &[0.0], 1)
        .expect_err("unwritten residual buffer must fail NaN poisoning check");
    assert!(matches!(err_unwritten_res, crate::Error::Validation(_)));

    let err_unwritten_jac = solver
        .solve_least_squares_with_jacobian(
            |p, r| {
                r[0] = p[0] - 1.0;
                Ok(())
            },
            |_p, _j| Ok(()),
            &[0.0],
            1,
        )
        .expect_err("unwritten jacobian buffer must fail NaN poisoning check");
    assert!(matches!(err_unwritten_jac, crate::Error::Validation(_)));

    // 3. Finite-difference plus-probe error aborts immediately without evaluating minus probe.
    let mut minus_called = false;
    let err_probe = solver
        .solve_least_squares(
            |p, r| {
                if (p[0] - 0.0).abs() < 1e-15 {
                    r[0] = 1.0;
                    Ok(())
                } else if p[0] > 0.0 {
                    Err(crate::Error::Internal("probe sentinel".to_string()))
                } else {
                    minus_called = true;
                    r[0] = 1.0;
                    Ok(())
                }
            },
            &[0.0],
            1,
        )
        .expect_err("plus-probe failure must propagate");
    assert!(matches!(
        err_probe,
        crate::Error::Internal(ref msg) if msg == "probe sentinel"
    ));
    assert!(
        !minus_called,
        "minus probe must not execute after plus-probe Err"
    );

    // 4. Rounded FD probes at p = 1.0001 use the 3-point Lagrange slope on p^2 - 1
    // and uses cached r0 (4 evals total in 1 iteration: init r0, plus, minus, trial).
    let mut evals = 0usize;
    let sol_fd = LevenbergMarquardtSolver::new(1e-12, 1e-15, 1)
        .expect("valid solver")
        .solve_least_squares(
            |p, r| {
                evals += 1;
                r[0] = p[0] * p[0] - 1.0;
                Ok(())
            },
            &[1.0001],
            1,
        )
        .expect("quadratic 1-step FD succeeds");
    assert_eq!(evals, 4);
    assert_eq!(sol_fd.stats.residual_evals, 4);
    // The one-step controls solve the damped normal equations at lambda
    // 0.001 in 75-digit arithmetic. Allow for finite differences and QR.
    assert!((sol_fd.params[0] - 1.0000001048946054).abs() < 1e-12);

    // 5. Extreme scale r ~ 1e200 and J = [1e200], r = [-2e200] takes damped step ~ 2 / 1.001.
    let sol_extreme = LevenbergMarquardtSolver::new(1.0, 1e-12, 1)
        .expect("valid solver")
        .solve_least_squares_with_jacobian(
            |p, r| {
                r[0] = 1e200 * (p[0] - 2.0);
                Ok(())
            },
            |_p, j| {
                j[0] = 1e200;
                Ok(())
            },
            &[0.0],
            1,
        )
        .expect("extreme residual/jacobian scale must not overflow");
    assert!((sol_extreme.params[0] - 1.998001998001998).abs() < 1e-10);

    // 6. Underdetermined rank-deficient J = [1, 1], r = [-2] uses damped minimum-norm step.
    let sol_underdet = LevenbergMarquardtSolver::new(1e-12, 1e-12, 1)
        .expect("valid solver")
        .solve_least_squares_with_jacobian(
            |p, r| {
                r[0] = (p[0] + p[1]) - 2.0;
                Ok(())
            },
            |_p, j| {
                j[0] = 1.0;
                j[1] = 1.0;
                Ok(())
            },
            &[0.0, 0.0],
            1,
        )
        .expect("underdetermined step must succeed");
    let expected_step = 0.9995002498750625;
    assert_eq!(sol_underdet.params.len(), 2);
    assert!(
        (sol_underdet.params[0] - expected_step).abs() < 1e-10
            && (sol_underdet.params[1] - expected_step).abs() < 1e-10,
        "expected [{expected_step}, {expected_step}], got {:?}",
        sol_underdet.params
    );

    // 7. Inconsistent descent direction hits DampingLimit without extra saturated trial.
    let sol_damping = LevenbergMarquardtSolver::new(1e-12, 1e-15, 200)
        .expect("valid solver")
        .solve_least_squares_with_jacobian(
            |p, r| {
                r[0] = 1e6 + p[0];
                Ok(())
            },
            |_p, j| {
                j[0] = -1.0;
                Ok(())
            },
            &[0.0],
            1,
        )
        .expect("damping limit returns diagnostics");
    assert_eq!(
        sol_damping.stats.termination_reason,
        LmTerminationReason::DampingLimit
    );
    // Every decade from 1e-3 to 1e15 is attempted exactly once.
    assert_eq!(sol_damping.stats.iterations, 19);
    assert_eq!(sol_damping.stats.accepted_steps, 0);
    let last_step = sol_damping.stats.last_step_norm.expect("last trial");
    assert!((last_step - 9.99999999999999e-10).abs() < 1e-15);
    assert_eq!(sol_damping.stats.last_lambda, Some(1e15));
}

#[test]
fn finite_diff_stencil_plans_represented_steps_and_boundaries() {
    // 1. Interior point gets central stencil with positive represented spans.
    let central = plan_finite_diff_stencil(1.0, 1e-6, Some(0.0), Some(2.0)).expect("central");
    match central {
        FiniteDiffStencil::Central {
            x_minus,
            x_plus,
            span_minus,
            span_plus,
        } => {
            assert_eq!(span_minus, 1.0 - x_minus);
            assert_eq!(span_plus, x_plus - 1.0);
            assert!(span_minus > 0.0 && span_plus > 0.0);
        }
        other => panic!("expected central stencil, got {other:?}"),
    }

    // 2. Declared lower boundary pre-qualifies forward stencil; declared upper pre-qualifies backward.
    let fwd = plan_finite_diff_stencil(0.0, 1e-6, Some(0.0), Some(1.0)).expect("forward");
    assert!(matches!(fwd, FiniteDiffStencil::Forward { .. }));
    let bwd = plan_finite_diff_stencil(1.0, 1e-6, Some(0.0), Some(1.0)).expect("backward");
    assert!(matches!(bwd, FiniteDiffStencil::Backward { .. }));

    // 3. Fixed bound (lower == upper) collapses.
    assert_eq!(
        plan_finite_diff_stencil(0.5, 1e-6, Some(0.5), Some(0.5)),
        Err(FiniteDiffError::CollapsedStep)
    );

    // 4. Tiny step at huge coordinate collapses in binary64 rather than computing 0 span.
    assert_eq!(
        plan_finite_diff_stencil(1.0e16, 1.0e-18, None, None),
        Err(FiniteDiffError::CollapsedStep)
    );

    // 5. Inverted bounds or out-of-bounds base coordinate return NonFiniteInput.
    assert_eq!(
        plan_finite_diff_stencil(0.5, 1e-6, Some(1.0), Some(0.0)),
        Err(FiniteDiffError::NonFiniteInput)
    );
    assert_eq!(
        plan_finite_diff_stencil(-0.1, 1e-6, Some(0.0), None),
        Err(FiniteDiffError::NonFiniteInput)
    );

    // 6. Fornberg 3-point recovers exact derivative for any quadratic polynomial on unequal grids.
    let x0 = 2.0_f64;
    let span_m = 0.001_f64;
    let span_p = 0.003_f64;
    let f = |x: f64| 3.5 * x * x - 4.0 * x + 7.0;
    let deriv =
        fornberg_three_point_derivative(f(x0 - span_m), f(x0), f(x0 + span_p), span_m, span_p)
            .expect("quadratic derivative");
    assert!((deriv - 10.0).abs() < 1e-11, "got {deriv}");

    let fwd_d = one_sided_derivative(1.0, 4.0, 1.5).expect("forward quotient");
    assert!((fwd_d - 2.0).abs() < 1e-15);
    let bwd_d = one_sided_derivative(1.0, 4.0, -1.5).expect("backward quotient");
    assert!((bwd_d + 2.0).abs() < 1e-15);
}

#[test]
fn finite_diff_column_reports_failures_per_element_and_per_probe() {
    // Interior: f(x) = [x^2, 3x] at x = 2 has derivatives [4, 3].
    let quadratic = |x: f64, out: &mut [f64]| {
        out.copy_from_slice(&[x * x, 3.0 * x]);
        Ok(())
    };
    let column =
        finite_diff_column(2.0, 1e-6, None, None, &[4.0, 6.0], quadratic).expect("interior column");
    assert!((column[0].expect("quadratic") - 4.0).abs() < 1e-8);
    assert!((column[1].expect("linear") - 3.0).abs() < 1e-8);

    // On a declared bound only the inward coordinate is evaluated, with a signed slope.
    for (lower, upper) in [(Some(2.0), None), (None, Some(2.0))] {
        let mut visited = Vec::new();
        let column = finite_diff_column(2.0, 1e-6, lower, upper, &[6.0], |x, out| {
            visited.push(x);
            out[0] = 3.0 * x;
            Ok(())
        })
        .expect("boundary column");
        assert_eq!(visited.len(), 1);
        assert_eq!(visited[0] > 2.0, lower.is_some());
        assert!((column[0].expect("linear") - 3.0).abs() < 1e-8);
    }

    // One non-finite element does not discard its valid neighbour.
    let column = finite_diff_column(2.0, 1e-6, None, None, &[6.0, 0.0], |x, out| {
        out.copy_from_slice(&[3.0 * x, f64::NAN]);
        Ok(())
    })
    .expect("column with one bad element");
    assert!(column[0].is_ok());
    assert_eq!(column[1], Err(FiniteDiffError::NonFiniteInput));

    // Up then down, and the downward coordinate is still evaluated after a failure.
    let mut visited = Vec::new();
    let failed = finite_diff_column(2.0, 1e-6, None, None, &[6.0], |x, _| {
        visited.push(x);
        Err(crate::Error::Validation("infeasible".into()))
    });
    assert_eq!(failed, Err(FiniteDiffError::ProbeFailed));
    assert!(visited.len() == 2 && visited[0] > 2.0 && visited[1] < 2.0);
}
