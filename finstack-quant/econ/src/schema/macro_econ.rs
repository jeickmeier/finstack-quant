//! Input-output, Bellman and dynamic equilibrium requests. The balancing example
//! distinguishes row and column targets for two sectors with equal starting flows.

pub(super) fn balance_spec() -> crate::BalanceSpec {
    crate::BalanceSpec {
        sectors: vec!["Energy".into(), "Industry".into()],
        transactions: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        row_targets: vec![2.0, 6.0],
        column_targets: vec![6.0, 2.0],
        ..Default::default()
    }
}

pub(super) fn decomposition_spec() -> crate::DecompositionSpec {
    let account = |inputs, demand| crate::IoSpec {
        sectors: vec!["Industry".into()],
        transactions: vec![vec![inputs]],
        final_demand: vec![demand],
        ..Default::default()
    };
    crate::DecompositionSpec {
        base: account(20.0, 80.0),
        current: account(100.0, 100.0),
        ..Default::default()
    }
}

pub(super) fn io_spec() -> crate::IoSpec {
    crate::IoSpec {
        sectors: vec!["Energy".into(), "Industry".into()],
        transactions: vec![vec![0.0, 4.0], vec![0.0, 0.0]],
        final_demand: vec![28.0, 16.0],
        demand_shock: Some(vec![0.0, 4.0]),
        cost_shock: Some(vec![0.125, 0.0]),
        ..Default::default()
    }
}

pub(super) fn bellman_spec() -> crate::BellmanSpec {
    crate::BellmanSpec {
        states: vec!["empty".into(), "stocked".into()],
        actions: vec!["hold".into(), "sell".into()],
        rewards: vec![0., 0., 0., 2.],
        feasible: vec![true, false, true, true],
        transitions: vec![0., 1., 0., 0., 0., 1., 1., 0.],
        discount: 0.5,
        method: crate::BellmanMethod::PolicyIteration,
        tolerance: 1e-12,
        max_iterations: 100,
    }
}

pub(super) fn economy_spec() -> crate::EconomySpec {
    crate::EconomySpec {
        variables: vec!["output".into()],
        shocks: vec!["demand".into()],
        current: vec![1.],
        lagged: vec![0.5],
        constant: vec![2.],
        loadings: vec![0.25],
        initial: None,
        innovations: vec![1., 0., 0.],
        horizon: 3,
    }
}
