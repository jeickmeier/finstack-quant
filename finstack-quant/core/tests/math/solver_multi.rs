//! Levenberg–Marquardt solutions and diagnostics with supplied and numerical Jacobians.

use finstack_quant_core::Error;
use finstack_quant_core::math::solver_multi::{LevenbergMarquardtSolver, LmTerminationReason};

#[test]
fn test_lm_solution_is_invariant_to_uniform_residual_scale() {
    for scale in [1e-12, 1.0, 1e12] {
        let solution = LevenbergMarquardtSolver::new(scale * 1e-10, 1e-12, 100)
            .expect("valid tolerances")
            .solve_least_squares(
                |p, residuals| {
                    residuals[0] = scale * (p[0] - 2.0);
                    Ok(())
                },
                &[0.0],
                1,
            )
            .expect("linear least squares should converge at every residual scale");
        assert_eq!(
            solution.stats.termination_reason,
            LmTerminationReason::ConvergedResidualNorm
        );
        assert!((solution.params[0] - 2.0).abs() < 1e-9, "scale={scale}");
    }
}

#[test]
fn test_lm_stats_reports_convergence_reason() {
    let solver = LevenbergMarquardtSolver::new(1e-12, 1e-12, 100).expect("valid solver config");

    let residuals = |params: &[f64], resid: &mut [f64]| {
        resid[0] = params[0] + params[1] - 5.0;
        resid[1] = params[0] - params[1] - 1.0;
        Ok(())
    };

    let initial = vec![0.0, 0.0];
    let solution = solver
        .solve_least_squares(residuals, &initial, 2)
        .expect("stats solve should succeed");

    assert_eq!(
        solution.stats.termination_reason,
        LmTerminationReason::ConvergedResidualNorm
    );
    assert!(solution.stats.accepted_steps >= 1);
    assert!(solution.stats.residual_evals >= 1);
    assert!(solution.stats.jacobian_evals >= 1);
    assert!(solution.stats.last_step_norm.is_some());
    assert!(solution.stats.last_lambda.is_some());
}

#[test]
fn test_lm_stats_reports_max_iterations_and_validates_config() {
    let solver = LevenbergMarquardtSolver::new(1e-12, 1e-12, 1).expect("valid solver config");

    let residuals = |params: &[f64], resid: &mut [f64]| {
        resid[0] = params[0] * params[0] - 2.0;
        Ok(())
    };

    let initial = vec![10.0];
    let solution = solver
        .solve_least_squares(residuals, &initial, 1)
        .expect("solve_least_squares returns diagnostics at max_iterations");
    assert_eq!(
        solution.stats.termination_reason,
        LmTerminationReason::MaxIterations
    );
    assert_eq!(solution.stats.iterations, 1);
    assert_eq!(solution.stats.accepted_steps, 1);
    assert!(solution.stats.last_step_norm.is_some());
    assert!(solution.stats.last_lambda.is_some());

    assert!(matches!(
        LevenbergMarquardtSolver::new(1e-12, 1e-12, 0),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        LevenbergMarquardtSolver::new(0.0, 1e-12, 10),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        LevenbergMarquardtSolver::new(-1e-8, 1e-12, 10),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        LevenbergMarquardtSolver::new(f64::NAN, 1e-12, 10),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        LevenbergMarquardtSolver::new(1e-12, 0.0, 10),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        LevenbergMarquardtSolver::new(1e-12, f64::INFINITY, 10),
        Err(Error::Validation(_))
    ));
}

#[test]
fn test_jacobian_system() {
    // System: x^2 + y^2 = 4, x - y = 0
    let solver = LevenbergMarquardtSolver::new(1e-10, 1e-12, 100).expect("valid solver config");

    let residuals = |params: &[f64], resid: &mut [f64]| {
        resid[0] = params[0] * params[0] + params[1] * params[1] - 4.0;
        resid[1] = params[0] - params[1];
        Ok(())
    };

    let jacobian = |params: &[f64], jac: &mut [f64]| {
        let x = params[0];
        let y = params[1];
        jac[0] = 2.0 * x; // df1/dx
        jac[1] = 2.0 * y; // df1/dy
        jac[2] = 1.0; // df2/dx
        jac[3] = -1.0; // df2/dy
        Ok(())
    };

    let initial = vec![1.0, 0.0];

    let solution = solver
        .solve_least_squares_with_jacobian(residuals, jacobian, &initial, 2)
        .expect("Minimization should succeed in test");

    assert_eq!(
        solution.stats.termination_reason,
        LmTerminationReason::ConvergedResidualNorm
    );
    let expected = 2.0_f64.sqrt();
    assert!((solution.params[0] - expected).abs() < 1e-8);
    assert!((solution.params[1] - expected).abs() < 1e-8);
}

#[test]
fn test_solve_least_squares_overdetermined() {
    // Overdetermined system: 5 equations, 2 parameters
    // The least-squares solution for x + y = 5, x - y = 1 should still be (3, 2)
    // even with redundant constraints
    let solver = LevenbergMarquardtSolver::new(1e-8, 1e-12, 200).expect("valid solver config");

    let residuals = |params: &[f64], resid: &mut [f64]| {
        let x = params[0];
        let y = params[1];
        resid[0] = x + y - 5.0; // x + y = 5
        resid[1] = x - y - 1.0; // x - y = 1
        resid[2] = 2.0 * x - 6.0; // 2x = 6  (consistent: x=3)
        resid[3] = 2.0 * y - 4.0; // 2y = 4  (consistent: y=2)
        resid[4] = x + 2.0 * y - 7.0; // x + 2y = 7 (consistent)
        Ok(())
    };

    let initial = vec![0.0, 0.0];
    let solution = solver
        .solve_least_squares(residuals, &initial, 5)
        .expect("solve_least_squares should succeed");

    assert_eq!(
        solution.stats.termination_reason,
        LmTerminationReason::ConvergedResidualNorm
    );
    let result = &solution.params;
    assert!(
        (result[0] - 3.0).abs() < 1e-4,
        "x = {}, expected 3.0",
        result[0]
    );
    assert!(
        (result[1] - 2.0).abs() < 1e-4,
        "y = {}, expected 2.0",
        result[1]
    );
}

#[test]
fn test_solve_least_squares_highly_overdetermined() {
    // Highly overdetermined: 20 residuals, 2 parameters
    // This tests that we don't panic even with n_residuals >> n_params
    let solver = LevenbergMarquardtSolver::new(1e-6, 1e-12, 200).expect("valid solver config");

    let residuals = |params: &[f64], resid: &mut [f64]| {
        let x = params[0];
        let y = params[1];
        // Generate 20 residuals all consistent with x=3, y=2
        for (i, r) in resid.iter_mut().enumerate().take(20) {
            let a = (i as f64) * 0.1;
            let b = 1.0 - a;
            // a*x + b*y = 3a + 2b = 3a + 2(1-a) = a + 2
            *r = a * x + b * y - (a + 2.0);
        }
        Ok(())
    };

    let initial = vec![0.0, 0.0];
    let solution = solver
        .solve_least_squares(residuals, &initial, 20)
        .expect("solve_least_squares should not panic with 20 residuals");

    assert_eq!(
        solution.stats.termination_reason,
        LmTerminationReason::ConvergedResidualNorm
    );
    let result = &solution.params;
    assert!(
        (result[0] - 3.0).abs() < 0.1,
        "x = {}, expected ~3.0",
        result[0]
    );
    assert!(
        (result[1] - 2.0).abs() < 0.1,
        "y = {}, expected ~2.0",
        result[1]
    );
}

#[test]
fn test_solve_least_squares_returns_correct_length() {
    let solver = LevenbergMarquardtSolver::new(1e-8, 1e-12, 100).expect("valid solver config");

    let residuals = |params: &[f64], resid: &mut [f64]| {
        resid[0] = params[0] - 1.0;
        resid[1] = params[1] - 2.0;
        resid[2] = params[2] - 3.0;
        Ok(())
    };

    let initial = vec![0.0, 0.0, 0.0];
    let result = solver
        .solve_least_squares(residuals, &initial, 3)
        .expect("solve should succeed")
        .params;

    assert_eq!(result.len(), 3, "Result should have same length as initial");
}

#[test]
fn test_jacobian_system_nonzero_residual_minimum() {
    let solver = LevenbergMarquardtSolver::new(1e-8, 1e-12, 50).expect("valid solver config");
    let residuals = |params: &[f64], resid: &mut [f64]| {
        for (i, out) in resid.iter_mut().enumerate() {
            *out = params[0] - (i as f64 + 1.0);
        }
        Ok(())
    };
    let jacobian = |_params: &[f64], jac: &mut [f64]| {
        jac.fill(1.0);
        Ok(())
    };
    let initial = vec![0.0];

    let solution = solver
        .solve_least_squares_with_jacobian(residuals, jacobian, &initial, 5)
        .expect("nonzero-residual optimum should return diagnostics");

    assert_eq!(solution.params.len(), 1);
    assert!((solution.params[0] - 3.0).abs() < 1e-8);
    assert_eq!(
        solution.stats.termination_reason,
        LmTerminationReason::StepTooSmall
    );
    assert!(solution.stats.final_residual_norm > 1.0);
}

#[test]
fn test_lm_rejects_nan_and_inf_residuals_and_jacobian() {
    let solver = LevenbergMarquardtSolver::new(1e-8, 1e-12, 100).expect("valid solver config");
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let err = solver
            .solve_least_squares(
                |_p, r| {
                    r[0] = bad;
                    Ok(())
                },
                &[0.0],
                1,
            )
            .expect_err("non-finite initial residual must fail");
        assert!(matches!(err, Error::Validation(_)));

        let err_probe = solver
            .solve_least_squares(
                |p, r| {
                    r[0] = if p[0] == 0.0 { 1.0 } else { bad };
                    Ok(())
                },
                &[0.0],
                1,
            )
            .expect_err("non-finite Jacobian probe must fail");
        assert!(matches!(err_probe, Error::Validation(_)));
    }

    let err_jac = solver
        .solve_least_squares_with_jacobian(
            |p, r| {
                r[0] = p[0] - 1.0;
                Ok(())
            },
            |_p, j| {
                j[0] = f64::NAN;
                Ok(())
            },
            &[0.0],
            1,
        )
        .expect_err("NaN analytical Jacobian must fail");
    assert!(matches!(err_jac, Error::Validation(_)));
}

#[test]
fn test_lm_qr_solves_ill_conditioned_and_asymmetric_column_system() {
    // J = [[1, 100], [1e-7, 0]]: κ(J) ≈ 1e9 so JᵀJ loses double precision
    // (κ(J)² ≈ 1e18 >> 1/eps), whereas augmented Householder ColPivQR solves it cleanly.
    let eps = 1e-7_f64;
    let residuals = |params: &[f64], resid: &mut [f64]| {
        let x = params[0];
        let y = params[1];
        resid[0] = (x - 1.0) + 100.0 * (y - 2.0);
        resid[1] = eps * (x - 1.0);
        Ok(())
    };
    let solution = LevenbergMarquardtSolver::new(1e-14, 1e-14, 100)
        .expect("valid solver config")
        .solve_least_squares(residuals, &[0.0, 0.0], 2)
        .expect("augmented QR must solve ill-conditioned asymmetric system");
    assert_eq!(
        solution.stats.termination_reason,
        LmTerminationReason::ConvergedResidualNorm
    );
    assert!(
        (solution.params[0] - 1.0).abs() < 1e-6,
        "x={}",
        solution.params[0]
    );
    assert!(
        (solution.params[1] - 2.0).abs() < 1e-8,
        "y={}",
        solution.params[1]
    );
}

#[test]
fn test_lm_converges_on_final_accepted_step() {
    let solver = LevenbergMarquardtSolver::new(1e-2, 1e-12, 1).expect("valid solver config");
    let residuals = |params: &[f64], resid: &mut [f64]| {
        resid[0] = params[0] - 2.0;
        Ok(())
    };
    let solution = solver
        .solve_least_squares(residuals, &[0.0], 1)
        .expect("one damped linear step should reach 1e-2 tolerance");
    assert_eq!(
        solution.stats.termination_reason,
        LmTerminationReason::ConvergedResidualNorm
    );
    assert!((solution.params[0] - 2.0).abs() < 1e-2);
}
