pub(super) fn spec() -> crate::NetworkSpec {
    crate::NetworkSpec {
        table: crate::IoSpec {
            sectors: vec!["A".into()],
            transactions: vec![vec![0.]],
            final_demand: vec![100.],
            ..Default::default()
        },
        productivity: Some(vec![0.09531017980432493]),
        ..Default::default()
    }
}
