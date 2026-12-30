//! Network equilibrium tests check benchmark reproduction and the response to log
//! productivity shocks at unit elasticity.
//! CES controls from reference/network_equilibrium.R and network_equilibrium.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    IoSpec, NetworkFactors, NetworkSolver, NetworkSpec, network_equilibrium,
};

fn table() -> IoSpec {
    IoSpec {
        sectors: vec!["A".into(), "B".into()],
        transactions: vec![vec![20., 5.], vec![20., 0.]],
        final_demand: vec![75., 30.],
        ..Default::default()
    }
}

fn close(value: f64, reference: f64) {
    assert!((value - reference).abs() < 2e-9, "{value} vs {reference}");
}

#[test]
fn unit_elasticity_preserves_benchmark_and_responds_to_log_productivity() -> Result<()> {
    let fit = network_equilibrium(&NetworkSpec {
        table: table(),
        ..Default::default()
    })?;
    close(fit.quantities[0], 100.);
    close(fit.quantities[1], 50.);
    close(fit.cost_shares[0][0], 0.2);
    close(fit.cost_shares[0][1], 0.2);
    close(fit.cost_shares[1][0], 0.1);
    close(fit.cost_shares[1][2], 0.9);
    close(fit.household_shares[0], 0.7142857142857143);
    close(fit.real_gdp, 105.);
    close(fit.wages[0], 1.);
    assert_eq!(fit.history.len(), 1);
    for elasticity in [1., 0.999999999999, 1.000000000001] {
        let spec = NetworkSpec {
            table: table(),
            productivity: Some(vec![0.078, 0.]),
            elasticity: Some(vec![elasticity; 2]),
            household_elasticity: elasticity,
            tolerance: 1e-13,
            ..Default::default()
        };
        let fit = network_equilibrium(&spec)?;
        close(fit.prices[0], 0.90483741803596);
        close(fit.prices[1], 0.990049833749168);
        close(fit.quantities[0], 110.51709180756);
        close(fit.quantities[1], 50.50250835420839);
    }
    Ok(())
}

#[test]
fn one_good_exact_output_and_resource_counterfactuals() -> Result<()> {
    let mut spec = NetworkSpec {
        table: IoSpec {
            sectors: vec!["A".into()],
            transactions: vec![vec![0.]],
            final_demand: vec![100.],
            ..Default::default()
        },
        productivity: Some(vec![0.09531017980432493]),
        ..Default::default()
    };
    let fit = network_equilibrium(&spec)?;
    close(fit.prices[0], 0.9090909090909091);
    close(fit.quantities[0], 110.);
    close(fit.real_gdp, 110.);
    close(fit.nominal_gdp, 100.);
    spec.endowments = Some(vec![std::f64::consts::LN_2]);
    let supplied = network_equilibrium(&spec)?;
    close(supplied.wages[0], 0.5);
    close(supplied.real_gdp, 220.);
    spec.markup_shocks = Some(vec![std::f64::consts::LN_2]);
    let taxed = network_equilibrium(&spec)?;
    close(taxed.wages[0], 0.25);
    close(taxed.profits[0], 50.);
    close(taxed.real_gdp, 220.);
    Ok(())
}

fn nonlinear() -> NetworkSpec {
    NetworkSpec {
        table: table(),
        elasticity: Some(vec![0.6, 1.4]),
        household_elasticity: 1.5,
        factors: Some(NetworkFactors::Payments {
            names: vec!["labor".into(), "capital".into()],
            values: vec![vec![30., 20.90909090909091], vec![10., 26.66666666666667]],
        }),
        productivity: Some(vec![0.1, -0.05]),
        endowments: Some(vec![0.03, -0.04]),
        markups: Some(vec![1.1, 1.2]),
        markup_shocks: Some(vec![-0.01, 0.02]),
        tolerance: 1e-12,
        ..Default::default()
    }
}

#[test]
fn sparse_newton_and_damped_prices_clear_both_nests_against_dense_r() -> Result<()> {
    for solver in [NetworkSolver::Newton, NetworkSolver::FixedPoint] {
        let mut spec = NetworkSpec {
            solver,
            ..nonlinear()
        };
        let one = network_equilibrium(&spec)?;
        close(one.prices[0], 0.888542901247423);
        close(one.prices[1], 1.074466924970556);
        close(one.wages[0], 0.9804835076585078);
        close(one.wages[1], 1.0337353300840328);
        close(one.cost_shares[0][0], 0.2105298706440702);
        close(one.profits[1], 9.016051400621215);
        close(one.factor_payments[0], 40.41374703733429);
        close(one.quantities[0], 114.47898412596177);
        close(one.real_gdp, 112.1306073169153);
        spec.intermediate_elasticity = Some(vec![1.8, 0.5]);
        let two = network_equilibrium(&spec)?;
        close(two.prices[0], 0.8879152866940824);
        close(two.wages[0], 0.9934980217494875);
        close(two.wages[1], 1.0247806641247765);
        close(two.cost_shares[0][0], 0.2347102639606808);
        close(two.sales[0], 104.32822457259658);
        close(two.factor_payments[1], 46.84301666895715);
        close(two.quantities[1], 44.18814949247565);
        close(two.real_gdp, 112.260948172036);
        assert!(two.history.len() > 1);
        let last = two.history.last().expect("recorded iterate");
        assert!(
            last.price_error <= 1e-12 && last.factor_error <= 1e-12 && last.goods_error <= 1e-12
        );
    }
    Ok(())
}

#[test]
fn requested_adjustments_and_category_splits_are_disclosed() -> Result<()> {
    let mut spec = NetworkSpec {
        table: table(),
        factors: Some(NetworkFactors::Categories {
            names: vec!["L".into(), "K".into()],
            shares: vec![0.8, 0.2],
        }),
        ..Default::default()
    };
    spec.table.transactions[1][1] = -1.;
    assert!(network_equilibrium(&spec).is_err());
    spec.adjust_negative = true;
    let fit = network_equilibrium(&spec)?;
    assert_eq!(fit.adjustments.len(), 1);
    assert_eq!(fit.adjustments[0].supplier, "B");
    assert_eq!(fit.adjustments[0].purchaser.as_deref(), Some("B"));
    close(fit.adjustments[0].original, -1.);
    close(fit.factor_payments[0], 84.);
    close(fit.factor_payments[1], 21.);
    close(fit.cost_shares[0][2], 0.48);
    Ok(())
}

#[test]
fn unsupported_payments_wedges_and_failed_clearing_are_rejected() {
    for spec in [
        NetworkSpec {
            markups: Some(vec![0.9, 1.]),
            ..nonlinear()
        },
        NetworkSpec {
            markups: Some(vec![3., 1.]),
            ..nonlinear()
        },
        NetworkSpec {
            markups: None,
            ..nonlinear()
        },
        NetworkSpec {
            endowments: Some(vec![0.1]),
            ..nonlinear()
        },
        NetworkSpec {
            elasticity: Some(vec![1., -1.]),
            ..nonlinear()
        },
        NetworkSpec {
            max_iterations: 1,
            ..nonlinear()
        },
        NetworkSpec {
            max_iterations: 1,
            solver: NetworkSolver::FixedPoint,
            ..nonlinear()
        },
        NetworkSpec {
            factors: Some(NetworkFactors::Categories {
                names: vec!["L".into(), "K".into()],
                shares: vec![0.5, 0.6],
            }),
            ..nonlinear()
        },
    ] {
        assert!(network_equilibrium(&spec).is_err());
    }
}

#[test]
fn benchmark_price_residual_cannot_hide_a_self_funded_cost_loop() {
    for solver in [NetworkSolver::Newton, NetworkSolver::FixedPoint] {
        // At markup two, sector A's entire cost is its own product. Any
        // price satisfies its equation, although the sales system is invertible.
        let spec = NetworkSpec {
            table: IoSpec {
                sectors: vec!["A".into(), "B".into()],
                transactions: vec![vec![50., 0.], vec![0., 0.]],
                final_demand: vec![50., 100.],
                ..Default::default()
            },
            markups: Some(vec![2., 1.]),
            solver,
            ..Default::default()
        };
        assert!(network_equilibrium(&spec).is_err());
    }
}

#[test]
fn adjustment_audit_labels_count_against_workspace_before_cloning() {
    let spec = NetworkSpec {
        table: IoSpec {
            sectors: (0..1000).map(|i| format!("{i:01024}")).collect(),
            transactions: vec![vec![-1.; 1000]; 1000],
            final_demand: vec![1.; 1000],
            ..Default::default()
        },
        adjust_negative: true,
        ..Default::default()
    };
    assert!(matches!(network_equilibrium(&spec),
        Err(finstack_quant_core::Error::Validation(msg)) if msg.contains("workspace")));
}

#[test]
fn factor_price_lu_is_billed_before_factorization() {
    let spec = NetworkSpec {
        table: IoSpec {
            sectors: vec!["A".into()],
            transactions: vec![vec![0.]],
            final_demand: vec![100.],
            ..Default::default()
        },
        factors: Some(NetworkFactors::Categories {
            names: (0..1280).map(|j| format!("Factor {j}")).collect(),
            shares: vec![0.00078125; 1280],
        }),
        endowments: Some(vec![0.01; 1280]),
        ..Default::default()
    };
    assert!(matches!(network_equilibrium(&spec),
        Err(finstack_quant_core::Error::Validation(msg)) if msg.contains("work limit")));
}
