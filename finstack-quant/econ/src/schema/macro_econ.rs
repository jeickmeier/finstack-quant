//! Small input-output accounts for the published schema examples.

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
