//! End-to-end demand and price studies. Dense accounts include both inverse
//! matrices and linkage statistics. Sparse cases return only the named outputs.
//! Each pair repeats the independent two-sector control in reference/sparse_io.md.

use criterion::Criterion;
use finstack_quant_econ::{IoSpec, SparseIoEdge, SparseIoSpec, leontief, sparse_io};
use std::hint::black_box;

fn sectors(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("sector_{i}")).collect()
}

fn accounts() -> IoSpec {
    let mut transactions = vec![vec![0.; 128]; 128];
    for i in (0..128).step_by(2) {
        transactions[i][i] = 20.;
        transactions[i][i + 1] = 5.;
        transactions[i + 1][i] = 20.;
    }
    IoSpec {
        sectors: sectors(128),
        transactions,
        final_demand: [75., 30.].repeat(64),
        ..IoSpec::default()
    }
}

fn sparse(
    n: usize,
    columns: Option<Vec<usize>>,
    aggregate_only: bool,
    transpose: bool,
) -> SparseIoSpec {
    let mut coefficients = Vec::new();
    for i in (0..n).step_by(2) {
        for (supplier, purchaser, value) in [(i, i, 0.2), (i, i + 1, 0.1), (i + 1, i, 0.2)] {
            coefficients.push(SparseIoEdge {
                supplier,
                purchaser,
                value,
            });
        }
    }
    SparseIoSpec {
        sectors: sectors(n),
        coefficients,
        groups: Some(
            ["A", "B"]
                .into_iter()
                .cycle()
                .take(n)
                .map(String::from)
                .collect(),
        ),
        columns,
        aggregate_only,
        transpose,
        block_size: 8,
    }
}

pub(super) fn systems(c: &mut Criterion) {
    let mut group = c.benchmark_group("sparse_io");
    let dense = accounts();
    group.bench_function("dense_accounts_128", |b| {
        let run = || leontief(black_box(&dense)).expect("balanced sector pairs");
        let fit = run();
        assert!((fit.leontief_inverse[0][0] - 1.282051282051282).abs() < 2e-13);
        assert!((fit.leontief_inverse[1][0] - 0.2564102564102564).abs() < 2e-13);
        drop(fit);
        b.iter(run);
    });

    for (name, spec) in [
        ("blocked_all_128", sparse(128, None, false, false)),
        (
            "selected_128",
            sparse(128, Some(vec![0, 1, 126, 127]), false, false),
        ),
        ("grouped_128", sparse(128, None, true, false)),
        (
            "selected_8002",
            sparse(8002, Some(vec![0, 1, 8000, 8001]), false, false),
        ),
        ("grouped_price_8002", sparse(8002, None, true, true)),
    ] {
        group.bench_function(name, |b| {
            let run = || sparse_io(black_box(&spec)).expect("productive sparse pairs");
            let fit = run();
            assert!((fit.totals[0][0] - 1.282051282051282).abs() < 2e-13);
            let second = if spec.transpose {
                0.1282051282051282
            } else {
                0.2564102564102564
            };
            assert!((fit.totals[0][1] - second).abs() < 2e-13);
            assert_eq!(fit.dual_aggregation, spec.aggregate_only);
            assert_eq!(fit.values.is_empty(), spec.aggregate_only);
            if !spec.aggregate_only {
                assert!((fit.values[0][1] - 0.2564102564102564).abs() < 2e-13);
            }
            drop(fit);
            b.iter(run);
        });
    }
    group.finish();
}
