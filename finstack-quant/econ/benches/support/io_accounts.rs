//! Input-output accounts that repeat one pair of linked sectors.

use finstack_quant_econ::{IoSpec, SparseIoEdge, SparseIoSpec};

fn sectors(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("sector_{i}")).collect()
}

/// 128 sectors as a dense table.
pub(crate) fn accounts() -> IoSpec {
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

/// `n` sectors as a list of coefficients.
pub(crate) fn sparse(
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
