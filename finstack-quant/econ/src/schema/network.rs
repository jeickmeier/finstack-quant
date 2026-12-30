//! One-sector production network example. With all output going to final demand, the
//! productivity shock acts without intermediate purchases.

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
