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
