//! Brent bracketing, boundary roots, convergence and objective errors.

use finstack_quant_core::math::solver::{BrentSolver, opposite_signs};
use finstack_quant_core::{Error, InputError};

#[test]
fn test_brent_solver() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();

    // Solve x^3 - x - 1 = 0 (has root around 1.32)
    let f = |x: f64| x * x * x - x - 1.0;
    let root = solver
        .solve(|x| Ok(f(x)), 1.0, -1e6, 1e6, 0.01, 20)
        .expect("Root finding should succeed in test");

    assert!(f(root).abs() < 1e-10);
    assert!((root - 1.3247179572447).abs() < 1e-6);
}

#[test]
fn test_brent_solver_bracket_width() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();

    // Solve x - 100 = 0 (root at x = 100)
    let f = |x: f64| x - 100.0;
    let root = solver
        .solve(|x| Ok(f(x)), 95.0, -1e6, 1e6, 0.95, 20)
        .expect("Root finding should succeed in test");

    assert!(f(root).abs() < 1e-10);
    assert!((root - 100.0).abs() < 1e-6);

    let root2 = solver
        .solve(|x| Ok(f(x)), 95.0, -1e6, 1e6, 5.0, 20)
        .expect("Root finding should succeed in test");
    assert!(f(root2).abs() < 1e-10);
}

#[test]
fn test_brent_solve_in_bracket_reorders_and_accepts_endpoint_roots() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    let f = |x: f64| Ok(x - 2.0);

    let reversed = solver
        .solve_in_bracket(f, 3.0, 1.0)
        .expect("reversed bracket should be accepted");
    assert!((reversed - 2.0).abs() < 1e-12);

    assert_eq!(
        solver
            .solve_in_bracket(f, 2.0, 5.0)
            .expect("left endpoint root"),
        2.0
    );
    assert_eq!(
        solver
            .solve_in_bracket(f, 0.0, 2.0)
            .expect("right endpoint root"),
        2.0
    );
    // Lower computed-zero wins when both vanish.
    assert_eq!(
        solver
            .solve_in_bracket(|_| Ok(0.0), 3.0, 1.0)
            .expect("lower zero priority"),
        1.0
    );
}

#[test]
fn solve_in_bracket_propagates_objective_errors() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    let at_endpoint = solver
        .solve_in_bracket(|_| Err(Error::Validation("endpoint".into())), 0.0, 1.0)
        .expect_err("endpoint error propagates");
    assert_eq!(at_endpoint, Error::Validation("endpoint".into()));
    let interior = solver
        .solve_in_bracket(
            |x| {
                if x == 0.0 || x == 2.0 {
                    Ok(x - 1.0)
                } else {
                    Err(Error::Validation("interior".into()))
                }
            },
            0.0,
            2.0,
        )
        .expect_err("interior error propagates");
    assert_eq!(interior, Error::Validation("interior".into()));
}

#[test]
fn test_brent_solve_in_bracket_rejects_same_sign_endpoints() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    let err = solver
        .solve_in_bracket(|x| Ok(x * x + 1.0), -1.0, 1.0)
        .expect_err("same-sign endpoints are not a valid bracket");

    assert!(
        err.to_string().contains("same sign"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_brent_solve_returns_first_objective_error() {
    // Fails in initial pair: the probe at lower endpoint 0.45 errors before 0.55.
    let evaluations = std::cell::Cell::new(0);
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    let err = solver
        .solve(
            |x| {
                evaluations.set(evaluations.get() + 1);
                if x < 0.5 {
                    Err(Error::Validation(format!("bad input {x}")))
                } else {
                    Ok(x - 10.0)
                }
            },
            0.5,
            0.0,
            100.0,
            0.05,
            20,
        )
        .expect_err("objective error must abort the solve");
    assert!(
        matches!(&err, Error::Validation(msg) if msg.starts_with("bad input")),
        "unexpected error: {err}"
    );
    assert_eq!(evaluations.get(), 1, "no evaluation after the first error");

    // Fails inside Brent iteration: only [0, 2] endpoints evaluate before interior fails.
    let err = solver
        .solve(
            |x| {
                if x == 0.0 {
                    Ok(-1.0)
                } else if x == 2.0 {
                    Ok(1.0)
                } else {
                    Err(Error::Validation("interior".into()))
                }
            },
            1.0,
            0.0,
            2.0,
            1.0,
            0,
        )
        .expect_err("interior error must abort the solve");
    assert!(matches!(&err, Error::Validation(msg) if msg == "interior"));
}

#[test]
fn test_brent_overflow_protection() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    let f = |x: f64| Ok(x * x + 1.0);
    let result = solver.solve(f, 0.0, -1e6, 1e6, 0.01, 20);
    assert!(result.is_err(), "Should fail to find root of x^2 + 1");
}

#[test]
fn test_brent_pathological_functions() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();

    let flat = |_x: f64| Ok(1.0);
    assert!(
        solver.solve(flat, 0.0, -1e6, 1e6, 0.01, 20).is_err(),
        "Should reject flat function"
    );

    let step = |x: f64| Ok(if x >= 0.0 { 1.0 } else { -1.0 });
    let root = solver
        .solve(step, 0.5, -1e6, 1e6, 0.01, 20)
        .expect("Should find root at discontinuity");
    assert!(root.abs() < 1e-6, "Root: {}", root);
}

#[test]
fn test_brent_max_iterations_returns_error() {
    let solver = BrentSolver::new(1e-15, 2).unwrap();
    let f = |x: f64| Ok(x * x * x - x - 1.0);
    let result = solver.solve(f, 1.0, -10.0, 10.0, 0.5, 20);

    match result {
        Err(Error::Input(InputError::SolverConvergenceFailed {
            iterations, reason, ..
        })) => {
            assert_eq!(iterations, 2, "Should report correct iteration count");
            assert!(
                reason.contains("max iterations"),
                "Error message should mention max iterations: {}",
                reason
            );
        }
        other => panic!("Expected SolverConvergenceFailed error, got {:?}", other),
    }
}

#[test]
fn test_brent_configurable_bracket_bounds() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    let f = |x: f64| Ok(x - 2.0);
    let root = solver
        .solve(f, 5.0, 0.0, 10.0, 0.5, 20)
        .expect("Should find root within custom bounds");
    assert!((root - 2.0).abs() < 1e-10);

    let result = solver.solve(f, 7.0, 5.0, 10.0, 0.5, 20);
    assert!(
        result.is_err(),
        "Should fail when root is outside bracket bounds"
    );
}

#[test]
fn test_brent_rejects_out_of_domain_guess_without_clamping() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    for bad_guess in [-1.0, 2.5] {
        let calls = std::cell::Cell::new(0);
        let err = solver
            .solve(
                |x| {
                    calls.set(calls.get() + 1);
                    Ok(x - 1.0)
                },
                bad_guess,
                0.0,
                2.0,
                0.25,
                10,
            )
            .expect_err("out-of-domain guess must be rejected");
        assert!(matches!(err, Error::Validation(_)));
        assert_eq!(calls.get(), 0);
    }
}

#[test]
fn test_brent_reuses_bracket_endpoint_evaluations() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    for (lo, hi, guess, root) in [
        (0.0, 2.0, 0.0, 1.0),
        (0.0, 2.0, 2.0, 1.0),
        (0.0, 2.0, 0.0, 2.0),
        (0.0, 2.0, 2.0, 0.0),
        (0.0, 2.0, 0.0, 3.0),
        (0.0, 2.0, 2.0, -1.0),
        (0.0, 0.005, 0.0, 1.0),
    ] {
        let evaluations = std::cell::RefCell::new(Vec::new());
        let result = solver.solve(
            |x| {
                let mut evaluated = evaluations.borrow_mut();
                assert!(!evaluated.contains(&x), "duplicate evaluation at {x}");
                evaluated.push(x);
                Ok(x - root)
            },
            guess,
            lo,
            hi,
            0.01,
            20,
        );
        if (lo..=hi).contains(&root) {
            assert!((result.unwrap() - root).abs() < 1e-12);
        } else {
            assert!(result.is_err());
        }
    }
}

#[test]
fn test_brent_invalid_search_inputs_do_not_evaluate_callback() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    for (lo, hi, guess, hw) in [
        (1.0, 0.0, 0.5, 0.1),
        (1.0, 1.0, 1.0, 0.1),
        (f64::NAN, 1.0, 0.5, 0.1),
        (0.0, f64::INFINITY, 0.5, 0.1),
        (0.0, 1.0, f64::NAN, 0.1),
        (0.0, 1.0, f64::INFINITY, 0.1),
        (0.0, 1.0, 0.5, 0.0),
        (0.0, 1.0, 0.5, -0.1),
        (0.0, 1.0, 0.5, f64::NAN),
        (0.0, 1e16, 1e16, 1e-6), // collapsed initial pair
    ] {
        let evaluations = std::cell::Cell::new(0);
        let result = solver.solve(
            |x| {
                evaluations.set(evaluations.get() + 1);
                Ok(x - 0.5)
            },
            guess,
            lo,
            hi,
            hw,
            10,
        );
        assert!(result.is_err());
        assert_eq!(evaluations.get(), 0);
    }
}

#[test]
fn test_brent_rejects_non_finite_inner_iteration() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    let f = |x: f64| {
        if x == 0.0 {
            -1.0
        } else if x == 2.0 {
            1.0
        } else {
            f64::NAN
        }
    };

    let result = solver.solve_in_bracket(|x| Ok(f(x)), 0.0, 2.0);
    assert!(
        result.is_err(),
        "Brent should reject non-finite values encountered during iteration"
    );
}

#[test]
fn test_brent_find_bracket_catches_one_sided_sign_change() {
    let solver = BrentSolver::new(1e-12, 100).unwrap();
    let root = solver
        .solve(
            |x| Ok((x - 0.05) * (x - 0.45)),
            0.025,
            -10.0,
            10.0,
            0.05,
            20,
        )
        .expect("should bracket root on expansion segment");
    assert!((root - 0.05).abs() < 1e-10 || (root - 0.45).abs() < 1e-10);
}

#[test]
fn brent_core_numerics_05_boundary_cases() {
    // Constructor rejects non-positive/non-finite tolerances & zero budget.
    for bad_tol in [0.0, -1e-8, f64::NAN, f64::INFINITY] {
        assert!(BrentSolver::new(bad_tol, 10).is_err());
    }
    assert!(BrentSolver::new(1e-12, 0).is_err());

    let solver = BrentSolver::new(1e-12, 100).unwrap();

    // Accessors.
    assert_eq!(solver.get_tolerance(), 1e-12);

    // Non-finite brackets rejected before callback.
    for (a, b) in [
        (f64::NAN, 1.0),
        (0.0, f64::NAN),
        (f64::NEG_INFINITY, 1.0),
        (0.0, f64::INFINITY),
    ] {
        assert!(
            solver
                .solve_in_bracket(|_| unreachable!("non-finite endpoint"), a, b)
                .is_err()
        );
    }

    // Singleton [x, x]: 1 evaluation; 0 succeeds, nonzero errors.
    let count = std::cell::Cell::new(0);
    assert_eq!(
        solver
            .solve_in_bracket(
                |_| {
                    count.set(count.get() + 1);
                    Ok(0.0)
                },
                -0.0,
                0.0,
            )
            .unwrap()
            .to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(count.get(), 1);
    assert!(solver.solve_in_bracket(|_| Ok(1.0), 2.0, 2.0).is_err());

    // Opposite tiny subnormal signs preserve sign bracket despite underflowing product.
    let eta = f64::from_bits(1);
    assert_eq!(eta * (-eta), 0.0);
    let root = solver
        .solve_in_bracket(|x| Ok(if x < 0.0 { -eta } else { eta }), -1.0, 1.0)
        .expect("subnormal opposite signs must bracket");
    assert!(root.abs() <= 1e-12);

    // Factor-5 total-width expansion from [-0.1, 0.1] -> [-0.5, 0.5].
    let seen = std::cell::RefCell::new(Vec::new());
    let err = solver
        .solve(
            |x| {
                seen.borrow_mut().push(x);
                Ok(1.0)
            },
            0.0,
            -10.0,
            10.0,
            0.1,
            1,
        )
        .unwrap_err();
    assert_eq!(seen.borrow().as_slice(), &[-0.1, 0.1, -0.5, 0.5]);
    assert!(matches!(
        err,
        Error::Input(InputError::SolverConvergenceFailed {
            iterations: 1,
            residual,
            last_x,
            ..
        }) if (residual - 1.0).abs() < 1e-15 && (last_x == -0.5 || last_x == 0.5)
    ));

    // Bad left expansion probe aborts BEFORE evaluating right crossing.
    let seen_lr = std::cell::RefCell::new(Vec::new());
    let err_lr = solver
        .solve(
            |x| {
                seen_lr.borrow_mut().push(x);
                if x < -0.15 {
                    Ok(f64::NAN)
                } else if x > 0.15 {
                    Ok(-1.0)
                } else {
                    Ok(1.0)
                }
            },
            0.0,
            -10.0,
            10.0,
            0.1,
            1,
        )
        .unwrap_err();
    assert_eq!(seen_lr.borrow().as_slice(), &[-0.1, 0.1, -0.5]);
    assert!(matches!(
        err_lr,
        Error::Input(InputError::SolverConvergenceFailed { last_x, .. })
            if last_x == -0.5
    ));

    // Full representable [-f64::MAX, f64::MAX] bracket finds 0 safely.
    let max_root = solver
        .solve_in_bracket(|x| Ok(x / f64::MAX), -f64::MAX, f64::MAX)
        .expect("overflow-safe midpoint on [-MAX, MAX]");
    assert_eq!(max_root, 0.0);

    // Final permitted iteration convergence (max_iterations = 1) via width check with fb != 0.
    let one_step = BrentSolver::new(1.1, 1).unwrap();
    let converged = one_step
        .solve_in_bracket(|x| Ok(if x < 1.1 { -1.0 } else { 1.0 }), 0.0, 2.0)
        .expect("iteration 1 bisection to [1.0, 2.0] reaches half-width 0.5 <= 0.55");
    assert_eq!(converged, 1.0);

    // Smallest positive tolerance f64::from_bits(1) must not underflow when halved.
    let sub_tol = f64::from_bits(1);
    let sub_bound = f64::from_bits(2);
    let one_sub = BrentSolver::new(sub_tol, 1).unwrap();
    let sub_err = one_sub
        .solve_in_bracket(
            |x| Ok(if x <= 0.0 { -1.0 } else { 0.5 }),
            -sub_bound,
            sub_bound,
        )
        .expect_err("subnormal tolerance must not falsely converge in 1 step");
    assert!(matches!(
        sub_err,
        Error::Input(InputError::SolverConvergenceFailed { iterations: 1, .. })
    ));
    let two_sub = BrentSolver::new(sub_tol, 2).unwrap();
    let sub_ok = two_sub
        .solve_in_bracket(
            |x| Ok(if x <= 0.0 { -1.0 } else { 0.5 }),
            -sub_bound,
            sub_bound,
        )
        .expect("2 bisections narrow [-1e-323, 1e-323] to subnormal tolerance");
    assert!(sub_ok == 0.0 || sub_ok == sub_tol);

    // Collapsed initial search pair rejects before invoking callback.
    let mut called = false;
    let collapsed = solver.solve(
        |x| {
            called = true;
            Ok(x - 1.0)
        },
        1.0,
        0.0,
        2.0,
        1e-20,
        5,
    );
    assert!(matches!(collapsed, Err(Error::Validation(_))));
    assert!(!called);
}

#[test]
fn opposite_signs_rejects_zeros_and_nan() {
    assert!(opposite_signs(1.0, -1.0));
    assert!(opposite_signs(-2.5, 0.3));

    assert!(!opposite_signs(1.0, 2.0));
    assert!(!opposite_signs(-1.0, -2.0));

    assert!(!opposite_signs(0.0, -0.0));
    assert!(!opposite_signs(-0.0, 0.0));
    assert!(!opposite_signs(0.0, 5.0));
    assert!(!opposite_signs(-0.0, 5.0));
    assert!(!opposite_signs(0.0, -5.0));
    assert!(!opposite_signs(5.0, 0.0));
    assert!(!opposite_signs(-5.0, 0.0));

    assert!(!opposite_signs(f64::NAN, 1.0));
    assert!(!opposite_signs(1.0, f64::NAN));
    assert!(!opposite_signs(f64::NAN, -1.0));
    assert!(!opposite_signs(-1.0, f64::NAN));
    assert!(!opposite_signs(f64::NAN, f64::NAN));
    assert!(!opposite_signs(f64::NAN, -0.0));
}
