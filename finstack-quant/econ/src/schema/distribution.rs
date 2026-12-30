//! Den Haan example for an aggregate law of motion. The initial state precedes the
//! reference path and the productivity path covers the same periods as the reference.

pub(super) fn spec() -> crate::AggregateLawSpec {
    crate::AggregateLawSpec::DenHaan {
        initial: 2.,
        reference: vec![4., 2.],
        productivity: vec![0., 0.],
        coefficients: [0., 1., 1.],
    }
}
