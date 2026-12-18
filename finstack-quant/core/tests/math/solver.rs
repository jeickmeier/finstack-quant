//! Root-finding solver tests.
//!
//! This module consolidates all solver tests including:
//! - Brent solver tests
//! - Serialization tests

use finstack_quant_core::math::solver::BrentSolver;

// Brent Solver Tests

mod brent {
    use super::*;

    #[test]
    fn finds_root_simple_quadratic() {
        // f(x) = x^2 - 2 ⇒ root = sqrt(2)
        let f = |x: f64| x * x - 2.0;
        let solver = BrentSolver::new(1e-12, 100).unwrap();
        let r = solver
            .solve(|x| Ok(f(x)), 1.5, -1e6, 1e6, 0.015, 20)
            .unwrap();

        // Across these polynomial examples the 1e-12 coordinate budget
        // also bounds the residual below 1e-11 at the selected root.
        assert!((r - std::f64::consts::SQRT_2).abs() < 1e-12);
    }

    #[test]
    fn handles_cubic() {
        // f(x)=x^3 - x, roots at -1, 0, 1 ⇒ 1
        let f = |x: f64| x * x * x - x;
        let solver = BrentSolver::new(1e-12, 100).unwrap();
        let r = solver
            .solve(|x| Ok(f(x)), 0.85, -1e6, 1e6, 0.01, 20)
            .unwrap();

        assert!((r - 1.0).abs() < 1e-12);
    }

    #[test]
    fn simple_quadratic() {
        let f = |x: f64| x * x - 4.0; // root at x = 2
        let solver = BrentSolver::new(1e-12, 100).unwrap();

        let root = solver
            .solve(|x| Ok(f(x)), 1.8, -1e6, 1e6, 0.018, 20)
            .unwrap();

        assert!((root - 2.0).abs() < 1e-12);
    }

    #[test]
    fn with_distant_guess() {
        // Case where initial guess is far from root
        let f = |x: f64| x * x * x - x - 2.0; // Cubic with root near 1.5
        let solver = BrentSolver::new(1e-12, 100).unwrap();

        // Bad initial guess that would cause Newton to diverge
        let root = solver
            .solve(|x| Ok(f(x)), 100.0, -1e6, 1e6, 1.0, 20)
            .unwrap();

        // Independent Newton iteration at 75 decimal digits.
        assert!((root - 1.5213797068045676).abs() < 1e-12);
    }

    #[test]
    fn periodic_cashflow_yield() {
        // The cashflow owner delegates to the production root solver.
        // Independent 65-digit bisection for five annual payments, price 95.
        let result =
            finstack_quant_core::cashflow::irr(&[-95.0, 5.0, 5.0, 5.0, 5.0, 105.0]).unwrap();
        assert!((result - 0.061932282681517216).abs() < 1e-11);
    }

    #[test]
    fn sqrt_function() {
        // Pathological case where derivative is problematic
        let f = |x: f64| (x - 1.5).signum() * (x - 1.5).abs().powf(0.5);
        let solver = BrentSolver::new(1e-6, 100).unwrap();

        let root = solver
            .solve(|x| Ok(f(x)), 2.0, -1e6, 1e6, 0.02, 20)
            .unwrap();
        // The signed square root has residual below 1e-5 precisely
        // within this distance of its zero.
        assert!((root - 1.5).abs() < 1e-10);
    }
}

// Solver Error Diagnostics Tests

mod error_diagnostics {
    use super::*;
    use finstack_quant_core::{Error, InputError};

    #[test]
    fn brent_no_bracket_found_error() {
        // Function with no roots
        let f = |x: f64| x * x + 1.0;
        let solver = BrentSolver::new(1e-12, 100).unwrap();

        let err = solver
            .solve(|x| Ok(f(x)), 0.0, -1e6, 1e6, 0.01, 20)
            .expect_err("no real roots");
        let Error::Input(InputError::SolverConvergenceFailed {
            iterations,
            last_x,
            residual,
            reason,
        }) = err
        else {
            panic!("expected a sign-change failure");
        };
        // Twelve fivefold expansions of the initial interval reach both bounds.
        assert_eq!(iterations, 12);
        assert_eq!(last_x, -1e6);
        assert_eq!(residual, 1_000_000_000_001.0);
        assert!(reason.contains("no sign change"));
    }

    #[test]
    fn solver_convergence_failed_error_variant() {
        // Equal endpoint residual magnitudes force a bisection at x = 1.
        let err = BrentSolver::new(1e-12, 1)
            .unwrap()
            .solve_in_bracket(|x| Ok(x * x - 2.0), 0.0, 2.0)
            .expect_err("one bisection cannot reach the root");
        assert!(err.to_string().contains("iterations"));
        let Error::Input(InputError::SolverConvergenceFailed {
            iterations,
            last_x,
            residual,
            reason,
        }) = err
        else {
            panic!("expected an iteration-limit failure");
        };
        assert_eq!(iterations, 1);
        assert_eq!(last_x, 1.0);
        assert_eq!(residual, 1.0);
        assert!(reason.contains("max iterations (1)"));
    }
}

mod serde_tests {
    use finstack_quant_core::math::integration::GaussHermiteQuadrature;

    #[test]
    fn gauss_hermite_new_supports_all_orders() {
        // Test all supported orders
        for order in [5, 7, 10, 15, 20] {
            let quad = GaussHermiteQuadrature::new(order);
            assert!(quad.is_ok(), "Order {} should be supported", order);
            assert_eq!(quad.unwrap().get_points().len(), order);
        }

        // Test unsupported orders
        for order in [1, 3, 8, 12, 25, 32] {
            let quad = GaussHermiteQuadrature::new(order);
            assert!(quad.is_err(), "Order {} should not be supported", order);
        }
    }

    #[test]
    fn gauss_hermite_higher_order_accuracy() {
        // All three orders integrate the fourth standard normal moment
        // exactly apart from floating-point roundoff.
        for order in [10, 15, 20] {
            let quad = GaussHermiteQuadrature::new(order).expect("valid order");
            let moment = quad.integrate(|x| Ok(x.powi(4))).expect("finite integral");
            assert!((moment - 3.0).abs() < 1e-12, "order {order}");
        }
    }
}
