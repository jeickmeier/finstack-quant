//! Life-cycle checks cover survival, terminal consumption and convergence after payroll
//! reform.
//! Independent controls and tolerances in tests/reference/generations.md.
use finstack_quant_core::Result;
use finstack_quant_econ::{
    CohortFit, CohortSpec, ContinuousMarket, ContinuousSpec, IlliquidGrid, LifeCycleSpec,
    YouthSpec, cohorts, continuous_economy,
};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} differs from {expected}"
    );
}

fn life() -> LifeCycleSpec {
    LifeCycleSpec {
        discount: 1.,
        risk_aversion: 1.,
        survival: vec![0.5, 0.],
        efficiency: vec![1.],
        productivity: 6.,
        capital_share: 0.5,
        depreciation: 1.,
        initial_tax: 0.,
        taxes: vec![0.2; 32],
        capital_bounds: [0.25, 1.],
        tolerance: 1e-11,
        terminal_tolerance: 1e-7,
        max_iterations: 150,
    }
}

#[test]
fn annuities_terminal_consumption_and_payroll_reform() -> Result<()> {
    let CohortFit::LifeCycle {
        population,
        initial,
        terminal,
        path,
        terminal_error,
        ..
    } = cohorts(&CohortSpec::LifeCycle { economy: life() })?
    else {
        panic!("wrong demographic model")
    };
    close(population[0], 0.6666666666666666, 1e-14);
    close(population[1], 0.3333333333333333, 1e-14);
    close(initial.capital, 0.6666666666666666, 1e-10);
    close(initial.consumption[0], 2., 1e-9);
    close(initial.assets[1], 2., 1e-9);
    close(initial.resources[1], 6., 1e-9);
    close(initial.consumption[1], 6., 1e-9);
    close(initial.saving[1], 0., 1e-14);
    close(path[0].contributions, 0.4, 1e-9);
    close(path[0].benefits, 0.4, 1e-9);
    close(path[0].pension, 1.2, 1e-9);
    close(path[1].capital, 0.47058823529411764, 1e-9);
    close(terminal.capital, 0.33217993079584773, 1e-9);
    close(terminal_error, 0., 1e-7);
    for date in path {
        close(date.saving[1], 0., 1e-14);
        close(date.clearing_error, 0., 1e-11);
        close(date.resource_error, 0., 1e-9);
    }
    Ok(())
}

#[test]
fn invalid_survival_and_unresolved_reforms_fail() {
    for economy in [
        LifeCycleSpec {
            survival: vec![0.5, 0.1],
            ..life()
        },
        LifeCycleSpec {
            taxes: vec![0.2],
            ..life()
        },
        LifeCycleSpec {
            capital_bounds: [1., 2.],
            ..life()
        },
    ] {
        assert!(cohorts(&CohortSpec::LifeCycle { economy }).is_err());
    }
}

fn youth() -> YouthSpec {
    YouthSpec {
        discount: 0.5,
        mortality: 0.5,
        productivity: 2.,
        capital_share: 0.5,
        depreciation: 0.,
        debt: 1.,
        spending: 0.,
        brackets: vec![[0.5, 1.5]],
        root: None,
        initial_capital: 1.1,
        times: vec![0., 2.],
        inflation_target: 0.02,
        feedback: 2.,
        policy: vec![0.01, 0.],
        tolerance: 1e-12,
        max_iterations: 100,
    }
}

#[test]
fn mortality_debt_and_nominal_saddle() -> Result<()> {
    let CohortFit::Youth {
        roots,
        steady,
        eigenvalues,
        slope,
        path,
        ..
    } = cohorts(&CohortSpec::Youth { economy: youth() })?
    else {
        panic!("wrong demographic model")
    };
    close(roots[0], 1., 1e-12);
    close(steady.consumption, 2., 1e-12);
    close(steady.consumption_drift, 0., 1e-12);
    close(steady.capital_drift, 0., 1e-12);
    close(steady.taxes, 1., 1e-12);
    close(steady.annuity_rate, 1.5, 1e-12);
    close(steady.nominal_rate, 1.02, 1e-12);
    close(eigenvalues[0], -0.5, 1e-12);
    close(eigenvalues[1], 2., 1e-12);
    close(slope, 1.5, 1e-12);
    close(path[0].consumption, 2.15, 1e-12);
    close(path[0].inflation, -0.0365374107544077, 1e-12);
    close(path[1].capital, 1.0367879441171443, 1e-12);
    Ok(())
}

#[test]
fn multiple_stationary_brackets_require_a_selected_saddle() -> Result<()> {
    let mut economy = YouthSpec {
        spending: 0.875,
        debt: 0.125,
        brackets: vec![[0.2, 0.3], [0.5, 1.5]],
        ..youth()
    };
    assert!(
        cohorts(&CohortSpec::Youth {
            economy: economy.clone()
        })
        .is_err()
    );
    economy.root = Some(0);
    assert!(
        cohorts(&CohortSpec::Youth {
            economy: economy.clone()
        })
        .is_err()
    );
    economy.root = Some(1);
    let CohortFit::Youth { roots, steady, .. } = cohorts(&CohortSpec::Youth { economy })? else {
        panic!("wrong demographic model")
    };
    close(roots[0], 0.25, 1e-12);
    close(roots[1], 1., 1e-12);
    close(steady.consumption, 1.125, 1e-12);
    Ok(())
}

#[test]
fn tiny_nominal_flows_cannot_certify_false_stationary_roots() -> Result<()> {
    let mut economy = YouthSpec {
        discount: 0.1,
        mortality: 0.,
        productivity: 1e-7,
        capital_share: 0.5,
        depreciation: 0.1,
        debt: 0.,
        spending: 0.,
        brackets: vec![[1e-14, 2e-14], [3e-14, 4e-14], [5e-14, 7e-14]],
        root: Some(0),
        initial_capital: 1e-14,
        times: vec![0.],
        inflation_target: 0.,
        feedback: 1.5,
        policy: vec![0.],
        tolerance: 1e-14,
        max_iterations: 100,
    };
    assert!(
        cohorts(&CohortSpec::Youth {
            economy: economy.clone()
        })
        .is_err()
    );
    // Both endpoints have a positive Euler residual below the tolerance.
    economy.brackets = vec![[6.2499999999997e-14, 6.2499999999999e-14]];
    assert!(
        cohorts(&CohortSpec::Youth {
            economy: economy.clone()
        })
        .is_err()
    );
    economy.brackets = vec![[5e-14, 7e-14]];
    let CohortFit::Youth { roots, steady, .. } = cohorts(&CohortSpec::Youth { economy })? else {
        panic!("wrong demographic model")
    };
    close(roots[0], 6.25e-14, 1e-26);
    close(steady.rate, 0.1, 1e-14);
    close(steady.consumption, 1.875e-14, 1e-26);
    Ok(())
}

#[test]
fn near_zero_capital_requires_relative_and_resource_clearing() -> Result<()> {
    let economy = LifeCycleSpec {
        taxes: vec![0.],
        capital_bounds: [1e-24, 1.],
        max_iterations: 100,
        ..life()
    };
    let CohortFit::LifeCycle {
        initial,
        terminal,
        path,
        ..
    } = cohorts(&CohortSpec::LifeCycle { economy })?
    else {
        panic!("wrong demographic model")
    };
    for date in [initial.as_ref(), terminal.as_ref(), &path[0]] {
        close(date.capital, 0.6666666666666666, 1e-10);
        close(date.gross_return, 3., 1e-10);
        close(date.clearing_error, 0., 1e-11);
        close(date.resource_error, 0., 4e-11);
    }
    Ok(())
}

fn grid() -> ContinuousSpec {
    ContinuousSpec {
        assets: vec![1., 2., 3.],
        income: vec![1., 1.],
        generator: vec![vec![-2., 2.], vec![1., -1.]],
        discount: 2.,
        market: ContinuousMarket::Production {
            productivity: 1.,
            capital_share: 0.5,
            depreciation: 0.,
            capital_bounds: [0.5, 1.5],
        },
        illiquid: None,
        shocks: vec![],
        step: 1.,
        tolerance: 1e-10,
        boundary_tolerance: 1e-6,
        max_iterations: 100,
    }
}

#[test]
fn poisson_income_stationary_clearing_and_temporary_productivity() -> Result<()> {
    let fit = continuous_economy(&ContinuousSpec {
        shocks: vec![1.2, 1.],
        ..grid()
    })?;
    let d = fit.stationary;
    assert_eq!(fit.weights, [0.5, 1., 0.5, 0.5, 1., 0.5]);
    close(d.income_mass[0], 0.3333333333333333, 1e-12);
    close(d.income_mass[1], 0.6666666666666666, 1e-12);
    close(d.mass[0], 0.3333333333333333, 1e-12);
    close(d.density[3], 1.3333333333333333, 1e-12);
    close(d.capital, 1., 1e-10);
    close(d.consumption_mean, 1., 1e-10);
    close(d.value[0], 0., 1e-10);
    close(d.hand_to_mouth, 1., 1e-12);
    close(d.boundary_flux, 0., 1e-12);
    close(d.ceiling_mass, 0., 1e-12);
    close(d.hjb_error, 0., 1e-10);
    close(d.kfe_error, 0., 1e-10);
    close(d.clearing_error.unwrap(), 0., 1e-10);
    close(fit.path[0].consumption_mean, 1.2, 1e-10);
    close(fit.path[0].value[0], 0.06077385226465153, 1e-10);
    close(fit.path[1].consumption_mean, 1., 1e-10);
    close(fit.terminal_error, 0., 1e-10);
    Ok(())
}

#[test]
fn interior_liquid_policy_on_an_irregular_grid() -> Result<()> {
    let fit = continuous_economy(&ContinuousSpec {
        assets: vec![0., 1., 3.],
        income: vec![1.],
        generator: vec![vec![0.]],
        discount: 1.,
        market: ContinuousMarket::Fixed { rate: 0., wage: 1. },
        ..grid()
    })?;
    assert_eq!(fit.weights, [0.5, 1.5, 1.]);
    close(fit.stationary.value[1], 0.36787944117144233, 1e-9);
    close(fit.stationary.consumption[1], std::f64::consts::E, 1e-8);
    close(fit.stationary.drift[1], -1.718281828459045, 1e-8);
    assert!(fit.stationary.clearing_error.is_none());
    Ok(())
}

#[test]
fn active_saving_policy_refines_toward_the_continuous_solution() -> Result<()> {
    // Same wealth of one, income and support. Independent scalar roots in generations.md.
    for (assets, index, consumption, value, continuum_bound) in [
        (
            vec![0., 0.5, 1., 1.5, 2.],
            2,
            2.8819505689404066,
            0.40545456019431986,
            0.3,
        ),
        (
            vec![
                0., 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1., 1.125, 1.25, 1.375, 1.5,
                1.625, 1.75, 1.875, 2.,
            ],
            8,
            3.0615854457145293,
            0.44556105450201017,
            0.1,
        ),
        (
            vec![
                0., 0.0625, 0.125, 0.1875, 0.25, 0.3125, 0.375, 0.4375, 0.5, 0.5625, 0.625, 0.6875,
                0.75, 0.8125, 0.875, 0.9375, 1., 1.0625, 1.125, 1.1875, 1.25, 1.3125, 1.375,
                1.4375, 1.5, 1.5625, 1.625, 1.6875, 1.75, 1.8125, 1.875, 1.9375, 2.,
            ],
            16,
            3.100910879773169,
            0.4541817889438679,
            0.05,
        ),
    ] {
        let fit = continuous_economy(&ContinuousSpec {
            assets,
            income: vec![1.],
            generator: vec![vec![0.]],
            discount: 1.,
            market: ContinuousMarket::Fixed { rate: 0., wage: 1. },
            tolerance: 1e-12,
            ..grid()
        })?;
        let d = fit.stationary;
        close(d.consumption[index], consumption, 1e-9);
        close(d.value[index], value, 1e-10);
        close(d.consumption[index], 3.1461932206205825, continuum_bound);
        close(d.mass[0], 1., 1e-12);
        close(d.hjb_error, 0., 1e-12);
        close(d.kfe_error, 0., 1e-12);
    }
    Ok(())
}

#[test]
fn two_asset_economy_liquidates_idle_wealth() -> Result<()> {
    let fit = continuous_economy(&ContinuousSpec {
        illiquid: Some(IlliquidGrid {
            assets: vec![0., 1., 2.],
            transfers: vec![-0.5, 0., 0.5],
            cost: 0.2,
            liquidity_fee: 0.,
        }),
        ..grid()
    })?;
    close(fit.stationary.transfers[3], -0.5, 1e-12);
    close(fit.stationary.consumption[3], 1.975, 1e-10);
    close(fit.stationary.capital, 1., 1e-10);
    close(fit.stationary.consumption_mean, 1., 1e-10);
    close(fit.stationary.ceiling_mass, 0., 1e-12);
    close(fit.stationary.kfe_error, 0., 1e-10);
    Ok(())
}

#[test]
fn reject_unresolved_terminal_and_upper_boundaries() {
    let short = ContinuousSpec {
        shocks: vec![8.],
        ..grid()
    };
    assert!(
        continuous_economy(&short)
            .unwrap_err()
            .to_string()
            .contains("extend transition")
    );
    let ceiling = ContinuousSpec {
        assets: vec![0., 1.],
        market: ContinuousMarket::Fixed { rate: 2., wage: 1. },
        discount: 0.1,
        ..grid()
    };
    assert!(
        continuous_economy(&ceiling)
            .unwrap_err()
            .to_string()
            .contains("upper grid boundary")
    );
}

#[test]
fn reject_negative_intensities_escaping_mass_and_excess_work() {
    for s in [
        ContinuousSpec {
            generator: vec![vec![2., -2.], vec![1., -1.]],
            ..grid()
        },
        ContinuousSpec {
            generator: vec![vec![-1., 2.], vec![1., -1.]],
            ..grid()
        },
        ContinuousSpec {
            generator: vec![vec![0., 0.], vec![0., 0.]],
            ..grid()
        },
        ContinuousSpec {
            assets: vec![1.; 100_000],
            shocks: vec![1.; 1000],
            ..grid()
        },
        ContinuousSpec {
            max_iterations: 1,
            ..grid()
        },
    ] {
        assert!(continuous_economy(&s).is_err());
    }
}
