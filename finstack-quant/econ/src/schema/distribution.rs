pub(super) fn spec() -> crate::AggregateLawSpec {
    crate::AggregateLawSpec::DenHaan {
        initial: 2.,
        reference: vec![4., 2.],
        productivity: vec![0., 0.],
        coefficients: [0., 1., 1.],
    }
}
