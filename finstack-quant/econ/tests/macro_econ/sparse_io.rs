//! Sparse input-output tests cover blocked solves and aggregation through the adjoint
//! system.
//! Frozen base R and analytic controls in tests/reference/sparse_io.md.
use finstack_quant_econ::{IoSpec, SparseIoEdge, SparseIoSpec, leontief, sparse_io};

fn edge(supplier: usize, purchaser: usize, value: f64) -> SparseIoEdge {
    SparseIoEdge {
        supplier,
        purchaser,
        value,
    }
}

fn example() -> SparseIoSpec {
    SparseIoSpec {
        sectors: vec!["A".into(), "B".into(), "C".into(), "D".into()],
        coefficients: vec![
            edge(0, 0, 0.1),
            edge(0, 1, 0.2),
            edge(0, 2, 0.1),
            edge(1, 0, 0.2),
            edge(1, 1, 0.2),
            edge(2, 0, 0.1),
            edge(2, 3, 0.1),
            edge(3, 1, 0.1),
            edge(3, 2, 0.2),
            edge(3, 3, 0.1),
        ],
        columns: Some(vec![3, 0, 2]),
        transpose: false,
        aggregate_only: false,
        block_size: 2,
        groups: Some(vec![
            "West".into(),
            "East".into(),
            "West".into(),
            "East".into(),
        ]),
    }
}

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        assert!((a - b).abs() <= 2e-13, "{a} vs {b}");
    }
}

#[test]
fn dense_and_blocked_sparse_solutions_match_independent_lapack_controls() {
    let d = leontief(&IoSpec {
        sectors: vec!["A".into(), "B".into(), "C".into(), "D".into()],
        transactions: vec![
            vec![10., 20., 10., 0.],
            vec![20., 20., 0., 0.],
            vec![10., 0., 0., 10.],
            vec![0., 10., 20., 10.],
        ],
        final_demand: vec![60., 60., 80., 60.],
        ..IoSpec::default()
    })
    .unwrap();
    close(
        &d.leontief_inverse[0],
        &[
            1.1912013536379016,
            0.29949238578680204,
            0.1218274111675127,
            0.013536379018612522,
        ],
    );
    close(
        &d.leontief_inverse[3],
        &[
            0.06091370558375634,
            0.15736040609137053,
            0.233502538071066,
            1.1370558375634519,
        ],
    );
    for block_size in [1, 2, 3] {
        let s = SparseIoSpec {
            block_size,
            ..example()
        };
        let fit = sparse_io(&s).unwrap();
        assert_eq!(fit.columns, [3, 0, 2]);
        assert_eq!(fit.groups, ["West", "East"]);
        assert_eq!((fit.factor_nonzeros, fit.fill_nonzeros), (13, 2));
        assert_eq!(fit.block_size, block_size);
        close(
            &fit.values[0],
            &[
                0.013536379018612522,
                0.003384094754653131,
                0.11505922165820644,
                1.1370558375634519,
            ],
        );
        close(
            &fit.values[1],
            &[
                1.1912013536379016,
                0.29780033840947545,
                0.12521150592216582,
                0.06091370558375634,
            ],
        );
        close(&fit.totals[2], &[1.1573604060913705, 0.2639593908629442]);
        close(&fit.residuals, &[0., 0., 0.]);
        let dual = sparse_io(&SparseIoSpec {
            transpose: true,
            ..s
        })
        .unwrap();
        close(
            &dual.values[0],
            &[
                0.06091370558375634,
                0.15736040609137053,
                0.233502538071066,
                1.1370558375634519,
            ],
        );
        close(
            &dual.values[2],
            &[
                0.12521150592216582,
                0.04568527918781726,
                1.0355329949238579,
                0.11505922165820644,
            ],
        );
        close(&dual.totals[1], &[1.3130287648054144, 0.3130287648054146]);
        close(&dual.residuals, &[0., 0., 0.]);
    }
}

#[test]
fn adjoint_aggregation_handles_both_orientations() {
    let s = SparseIoSpec {
        aggregate_only: true,
        columns: None,
        ..example()
    };
    let fit = sparse_io(&s).unwrap();
    assert!(fit.dual_aggregation && fit.values.is_empty());
    assert_eq!(fit.columns, [0, 1, 2, 3]);
    close(&fit.totals[1], &[0.3451776649746193, 1.4822335025380708]);
    close(&fit.totals[3], &[0.12859560067681897, 1.140439932318105]);
    close(&fit.residuals, &[0., 0.]);
    let t = sparse_io(&SparseIoSpec {
        transpose: true,
        ..s
    })
    .unwrap();
    close(&t.totals[1], &[0.32825719120135355, 1.3282571912013532]);
    close(&t.totals[3], &[0.29441624365482233, 1.2944162436548223]);
    close(&t.residuals, &[0., 0.]);
}

#[test]
fn selected_and_grouped_results_fit_when_the_dense_inverse_exceeds_core_limit() {
    let mut s = SparseIoSpec {
        sectors: (0..8001).map(|i| format!("sector_{i}")).collect(),
        coefficients: vec![edge(0, 0, 0.2), edge(0, 1, 0.1), edge(1, 0, 0.2)],
        columns: Some(vec![0, 8000]),
        transpose: false,
        aggregate_only: false,
        block_size: 2,
        groups: None,
    };
    let fit = sparse_io(&s).unwrap();
    assert_eq!(fit.factor_nonzeros, 8003);
    assert_eq!(fit.fill_nonzeros, 0);
    assert_eq!(fit.factor_bytes, 3585216);
    assert!(fit.workspace_bytes < 20_000_000);
    close(
        &fit.values[0][..2],
        &[1.282051282051282, 0.2564102564102564],
    );
    close(&fit.values[1][7999..], &[0., 1.]);
    close(&fit.totals[0], &[1.5384615384615385]);
    s.transpose = true;
    let t = sparse_io(&s).unwrap();
    close(&t.values[0][..2], &[1.282051282051282, 0.1282051282051282]);
    close(&t.residuals, &[0., 0.]);
    s.columns = None;
    assert!(sparse_io(&s).unwrap_err().to_string().contains("workspace"));
    s.aggregate_only = true;
    let grouped = sparse_io(&s).unwrap();
    assert!(grouped.dual_aggregation && grouped.values.is_empty());
    close(&grouped.totals[0], &[1.4102564102564104]);
    close(&grouped.totals[8000], &[1.]);
    close(&grouped.residuals, &[0.]);
}

#[test]
fn reject_nonproductive_or_malformed_requests() {
    for coefficients in [
        vec![edge(0, 0, 1.)],
        vec![edge(0, 1, 2.), edge(1, 0, 0.6)],
        vec![edge(0, 1, 0.1), edge(0, 1, 0.1)],
        vec![edge(0, 1, -0.05)],
        vec![edge(0, 1, f64::NAN)],
        vec![edge(4, 0, 0.1)],
    ] {
        assert!(
            sparse_io(&SparseIoSpec {
                coefficients,
                ..example()
            })
            .is_err()
        );
    }
    assert!(
        sparse_io(&SparseIoSpec {
            columns: Some(vec![0, 0]),
            ..example()
        })
        .is_err()
    );
    assert!(
        sparse_io(&SparseIoSpec {
            block_size: 0,
            ..example()
        })
        .is_err()
    );
    assert!(
        sparse_io(&SparseIoSpec {
            groups: Some(vec![]),
            ..example()
        })
        .is_err()
    );
}

#[test]
fn fill_in_is_charged_before_each_new_entry() {
    let s = SparseIoSpec {
        sectors: (0..1900).map(|j| format!("s{j}")).collect(),
        coefficients: (1..1900)
            .flat_map(|i| [edge(i, 0, 0.0001), edge(0, i, 0.0001)])
            .collect(),
        columns: None,
        groups: None,
        transpose: false,
        aggregate_only: false,
        block_size: 1,
    };
    assert!(sparse_io(&s).unwrap_err().to_string().contains("workspace"));
}

#[test]
fn productivity_depends_on_the_whole_matrix_and_not_a_single_column_sum() {
    let s = SparseIoSpec {
        sectors: vec!["A".into(), "B".into()],
        coefficients: vec![edge(1, 0, 0.25), edge(0, 1, 1.5)],
        columns: Some(vec![1]),
        transpose: false,
        aggregate_only: true,
        block_size: 2,
        groups: None,
    };
    let result = sparse_io(&s).unwrap();
    assert!(!result.dual_aggregation);
    assert!(result.values.is_empty());
    close(&result.totals[0], &[4.]);
    let malformed = SparseIoSpec {
        groups: Some(vec!["East".into(), "  ".into()]),
        ..s
    };
    assert!(sparse_io(&malformed).is_err());
}
