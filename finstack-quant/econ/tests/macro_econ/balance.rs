//! Balancing fixtures defined by margins or exact row and column scalings.
//! Two-period checks use independently hand-computed switching paths.

use finstack_quant_econ::{
    BalanceAccounts, BalanceMethod, BalanceSpec, DecompositionSpec, DemandBreakdown, IoMetadata,
    IoSpec, OutputDecomposition, OutputFactor, balance, decompose, leontief,
};

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (x, y) in actual.iter().zip(expected) {
        assert!(
            (x - y).abs() <= 1e-9 * y.abs().max(1.0),
            "{x} differs from {y}"
        );
    }
}

fn prior() -> BalanceSpec {
    BalanceSpec {
        sectors: vec!["A".into(), "B".into()],
        transactions: vec![vec![1., 1.], vec![1., 1.]],
        row_targets: vec![3., 7.],
        column_targets: vec![4., 6.],
        ..BalanceSpec::default()
    }
}

#[test]
fn independent_product_and_exact_prior() {
    let wire = serde_json::json!({"sectors":["A","B"], "transactions":[[1.,1.],[1.,1.]],"row_targets":[3.,7.],"column_targets":[4.,6.]});
    let mut spec: BalanceSpec = serde_json::from_value(wire).unwrap();
    assert_eq!(spec, prior());
    let fit = balance(&spec).unwrap();
    close(&fit.transactions[0], &[1.2, 1.8]);
    close(&fit.transactions[1], &[2.8, 4.2]);
    close(&fit.adjustments[0], &[0.2, 0.8]);
    close(&fit.row_factors, &[1.5, 3.5]);
    close(&fit.column_factors, &[0.8, 1.2]);
    assert_eq!(fit.iterations, 1);
    assert!(fit.max_error <= 1e-10);
    spec.transactions = fit.transactions;
    assert_eq!(balance(&spec).unwrap().iterations, 0);
}

#[test]
fn rectangular_table_with_zero_targets() {
    let spec = BalanceSpec {
        columns: Some(vec!["x".into(), "y".into(), "z".into()]),
        transactions: vec![vec![1., 0., 2.], vec![1., 1., 1.]],
        row_targets: vec![0., 4.],
        column_targets: vec![1., 3., 0.],
        ..prior()
    };
    let fit = balance(&spec).unwrap();
    assert_eq!(fit.columns, ["x", "y", "z"]);
    close(&fit.transactions[0], &[0., 0., 0.]);
    close(&fit.transactions[1], &[1., 3., 0.]);
}

#[test]
fn whole_table_repair_preserves_zero_and_feeds_leontief() {
    let spec = BalanceSpec {
        sectors: vec!["A".into(), "B".into()],
        transactions: vec![vec![1., 1.], vec![1., 0.]],
        accounts: Some(BalanceAccounts {
            output: vec![100., 50.],
            final_demand: vec![75., 30.],
            value_added: vec![60., 45.],
        }),
        ..BalanceSpec::default()
    };
    let fit = balance(&spec).unwrap();
    close(&fit.row_targets, &[25., 20.]);
    close(&fit.column_targets, &[40., 5.]);
    close(&fit.transactions[0], &[20., 5.]);
    close(&fit.transactions[1], &[20., 0.]);
    assert_eq!(fit.transactions[1][1], 0.);
    let a = spec.accounts.unwrap();
    let result = leontief(&IoSpec {
        sectors: fit.sectors,
        transactions: fit.transactions,
        final_demand: a.final_demand,
        value_added: Some(a.value_added),
        output: Some(a.output),
        demand_shock: Some(vec![7.8, 0.]),
        ..IoSpec::default()
    })
    .unwrap();
    close(&result.output_change, &[10., 2.]);
}

#[test]
fn signed_gras_recovers_all_negative_lines_and_mixed_signs() {
    // Constructed by applying row factors (2, 1/2, 1) and column factors
    // (2, 1, 1/2) to positive cells and their reciprocals to negatives.
    let spec = BalanceSpec {
        sectors: vec!["A".into(), "B".into(), "C".into()],
        transactions: vec![vec![1., -2., 0.], vec![0., -3., 4.], vec![-1., 0., 0.]],
        row_targets: vec![3., -5., -0.5],
        column_targets: vec![3.5, -7., 1.],
        method: BalanceMethod::Gras,
        tolerance: Some(1e-12),
        ..BalanceSpec::default()
    };
    let fit = balance(&spec).unwrap();
    close(&fit.transactions[0], &[4., -1., 0.]);
    close(&fit.transactions[1], &[0., -6., 1.]);
    close(&fit.transactions[2], &[-0.5, 0., 0.]);
    for (i, row) in spec.transactions.iter().enumerate() {
        for (j, &prior) in row.iter().enumerate() {
            let factor = fit.row_factors[i] * fit.column_factors[j];
            let expected = if prior >= 0.0 {
                prior * factor
            } else {
                prior / factor
            };
            close(&[fit.transactions[i][j]], &[expected]);
        }
    }
    assert!(fit.max_error <= 1e-12);
}

#[test]
fn zero_net_gras_preserves_flows_and_avoids_negative_root_cancellation() {
    let spec = BalanceSpec {
        transactions: vec![vec![1., -4.], vec![-1., 4.]],
        row_targets: vec![0., 0.],
        column_targets: vec![0., 0.],
        method: BalanceMethod::Gras,
        ..prior()
    };
    let fit = balance(&spec).unwrap();
    close(&fit.transactions[0], &[2., -2.]);
    close(&fit.transactions[1], &[-2., 2.]);
    let tiny = balance(&BalanceSpec {
        sectors: vec!["supplier".into()],
        columns: Some(vec!["x".into(), "y".into()]),
        transactions: vec![vec![1., -1.]],
        row_targets: vec![-1e14],
        column_targets: vec![1e-14, -1e14],
        method: BalanceMethod::Gras,
        ..BalanceSpec::default()
    })
    .unwrap();
    close(
        &[tiny.transactions[0][0] * 1e14, tiny.transactions[0][1]],
        &[1., -1e14],
    );
}

#[test]
fn incompatible_margins_invalid_inputs_and_iteration_limit_fail() {
    for spec in [
        BalanceSpec {
            row_targets: vec![3., 6.],
            ..prior()
        },
        BalanceSpec {
            row_targets: vec![3., f64::NAN],
            ..prior()
        },
        BalanceSpec {
            transactions: vec![vec![0., 0.], vec![1., 1.]],
            ..prior()
        },
        BalanceSpec {
            transactions: vec![vec![-1., 1.], vec![1., 1.]],
            ..prior()
        },
        BalanceSpec {
            transactions: vec![vec![-1., -1.], vec![1., 1.]],
            method: BalanceMethod::Gras,
            ..prior()
        },
        BalanceSpec {
            transactions: vec![vec![1.], vec![1., 1.]],
            ..prior()
        },
        BalanceSpec {
            columns: Some(vec!["x".into(), "x".into()]),
            ..prior()
        },
        BalanceSpec {
            max_iterations: Some(0),
            ..prior()
        },
        BalanceSpec {
            tolerance: Some(f64::INFINITY),
            ..prior()
        },
    ] {
        assert!(balance(&spec).is_err(), "{spec:?}");
    }
    let failed = balance(&BalanceSpec {
        transactions: vec![vec![1., 2.], vec![3., 4.]],
        column_targets: vec![5., 5.],
        max_iterations: Some(1),
        ..prior()
    })
    .unwrap_err();
    assert!(failed.to_string().contains("after 1 sweeps"));
}

fn account(z: f64, y: f64) -> IoSpec {
    IoSpec {
        sectors: vec!["A".into()],
        transactions: vec![vec![z]],
        final_demand: vec![y],
        ..IoSpec::default()
    }
}

fn comparison() -> DecompositionSpec {
    DecompositionSpec {
        base: account(20., 80.),
        current: account(100., 100.),
        method: OutputDecomposition::Additive,
        factors: None,
        breakdown: None,
    }
}

#[test]
fn additive_polar_switches_and_fisher_growth_ratios() {
    // Requirements of 1.25 and 2 imply cross-period outputs 125 and 160.
    let mut spec = comparison();
    let fit = decompose(&spec).unwrap();
    close(&fit.change, &[100.]);
    close(&fit.technology, &[67.5]);
    close(&fit.final_demand, &[32.5]);
    close(&fit.residual, &[0.]);
    spec.method = OutputDecomposition::Multiplicative;
    let fit = decompose(&spec).unwrap();
    close(&fit.change, &[2.]);
    close(&fit.technology, &[1.6]);
    close(&fit.final_demand, &[1.25]);
    close(&fit.residual, &[0.]);
}

#[test]
fn decomposition_checks_both_solved_baselines_before_switching() {
    let mut bad = account(1. - 1e-10, 1e-10);
    bad.output = Some(vec![1. - 8e-11]);
    let mut other = bad.clone();
    other.final_demand[0] = 2e-11;
    for method in [
        OutputDecomposition::Additive,
        OutputDecomposition::Multiplicative,
    ] {
        for (base, current) in [
            (bad.clone(), other.clone()),
            (account(20., 80.), other.clone()),
        ] {
            let spec = DecompositionSpec {
                base,
                current,
                method,
                ..comparison()
            };
            let error = decompose(&spec).unwrap_err();
            assert!(error.to_string().contains("baseline output"), "{error}");
        }
        let mut current = account(60., 140. + 1e-10);
        current.output = Some(vec![200.]);
        let spec = DecompositionSpec {
            base: account(30., 70.),
            current,
            method,
            ..comparison()
        };
        let fit = decompose(&spec).unwrap();
        let neutral = if method == OutputDecomposition::Multiplicative {
            1.
        } else {
            0.
        };
        assert_eq!(fit.technology, [neutral]);
        assert_ne!(fit.residual, [0.]);
    }
}

#[test]
fn unchanged_technology_after_permuting_both_axes() {
    let spec = DecompositionSpec {
        base: IoSpec {
            sectors: vec!["A".into(), "B".into()],
            transactions: vec![vec![20., 5.], vec![20., 0.]],
            final_demand: vec![75., 30.],
            ..IoSpec::default()
        },
        current: IoSpec {
            sectors: vec!["B".into(), "A".into()],
            transactions: vec![vec![0., 22.], vec![5.2, 22.]],
            final_demand: vec![30., 82.8],
            ..IoSpec::default()
        },
        ..comparison()
    };
    let fit = decompose(&spec).unwrap();
    assert_eq!(fit.sectors, ["A", "B"]);
    close(&fit.current_output, &[110., 52.]);
    close(&fit.technology, &[0., 0.]);
    close(&fit.final_demand, &[10., 2.]);
}

fn direct(demand: [f64; 2]) -> IoSpec {
    IoSpec {
        sectors: vec!["A".into(), "B".into()],
        transactions: vec![vec![0., 0.], vec![0., 0.]],
        final_demand: demand.to_vec(),
        ..IoSpec::default()
    }
}

#[test]
fn destination_mix_and_level_follow_requested_paths() {
    let mut spec = DecompositionSpec {
        base: direct([60., 40.]),
        current: direct([60., 140.]),
        breakdown: Some(DemandBreakdown {
            destinations: vec!["investment".into(), "households".into()],
            base: vec![vec![50., 10.], vec![0., 40.]],
            current: vec![vec![0., 60.], vec![50., 90.]],
        }),
        ..comparison()
    };
    let fit = decompose(&spec).unwrap();
    close(&fit.change, &[0., 100.]);
    close(&fit.technology, &[0., 0.]);
    close(&fit.level.unwrap(), &[45., 55.]);
    close(&fit.mix.unwrap(), &[-45., 45.]);
    close(&fit.destination.unwrap(), &[0., 0.]);
    spec.factors = Some(vec![
        OutputFactor::Mix,
        OutputFactor::Level,
        OutputFactor::Destination,
        OutputFactor::Technology,
    ]);
    let custom = decompose(&spec).unwrap();
    close(&custom.residual, &[0., 0.]);
    close(&custom.level.unwrap(), &[30., 70.]);
    spec.breakdown = None;
    spec.factors = Some(vec![
        OutputFactor::Level,
        OutputFactor::Mix,
        OutputFactor::Technology,
    ]);
    let split = decompose(&spec).unwrap();
    close(&split.level.unwrap(), &[45., 55.]);
    close(&split.mix.unwrap(), &[-45., 45.]);
}

#[test]
fn unmatched_accounts_undefined_ratios_and_invalid_decompositions_fail() {
    let mut spec = comparison();
    spec.current.sectors[0] = "other".into();
    assert!(decompose(&spec).is_err());
    let mut spec = comparison();
    spec.base.metadata = Some(IoMetadata {
        region: "CA".into(),
        year: 2020,
        unit: "million CAD".into(),
        valuation: "basic".into(),
        source: "test".into(),
        final_demand_label: "sales".into(),
        primary_input_label: "inputs".into(),
    });
    spec.current.metadata = spec.base.metadata.clone();
    let meta = spec.current.metadata.as_mut().unwrap();
    meta.year = 2021;
    meta.unit = "million USD".into();
    assert!(decompose(&spec).is_err());
    let spec = DecompositionSpec {
        base: direct([0., 1.]),
        current: direct([1., 1.]),
        method: OutputDecomposition::Multiplicative,
        ..comparison()
    };
    assert!(decompose(&spec).is_err());
    let spec = DecompositionSpec {
        factors: Some(vec![OutputFactor::Technology, OutputFactor::Technology]),
        ..comparison()
    };
    assert!(decompose(&spec).is_err());
    let spec = DecompositionSpec {
        breakdown: Some(DemandBreakdown {
            destinations: vec!["sales".into()],
            base: vec![vec![80.]],
            current: vec![vec![999.]],
        }),
        ..comparison()
    };
    assert!(decompose(&spec).is_err());
}
