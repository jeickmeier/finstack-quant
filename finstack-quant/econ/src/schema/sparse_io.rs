//! Sparse input-output example with zero-based supplier and purchaser indices. The solve
//! requests only the first column of the untransposed system.

pub(super) fn spec() -> crate::SparseIoSpec {
    crate::SparseIoSpec {
        sectors: vec!["A".into(), "B".into()],
        coefficients: vec![
            crate::SparseIoEdge {
                supplier: 0,
                purchaser: 0,
                value: 0.2,
            },
            crate::SparseIoEdge {
                supplier: 0,
                purchaser: 1,
                value: 0.1,
            },
            crate::SparseIoEdge {
                supplier: 1,
                purchaser: 0,
                value: 0.2,
            },
        ],
        columns: Some(vec![0]),
        transpose: false,
        aggregate_only: false,
        block_size: 1,
        groups: None,
    }
}
