//! Scalar state realization from impulse responses. The first response includes an
//! immediate effect and subsequent values trace first-order memory.

pub(super) fn spec() -> crate::RealizationSpec {
    crate::RealizationSpec {
        source: crate::RealizationSource::Responses {
            inputs: vec!["shock".into()],
            outputs: vec!["output".into()],
            responses: vec![vec![1.], vec![1.], vec![0.5], vec![0.25], vec![0.125]],
        },
        block_rows: 2,
        block_columns: 2,
        tolerance: 1e-10,
        order: None,
        inference: None,
    }
}
