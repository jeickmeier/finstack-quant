//! Structural shock examples for independent components, variance shifts and shock tests.
//! Each pair of innovations follows the declared x, y column order.

use crate::{
    SeparationMethod, SeparationSpec, ShockTestsSpec, VarianceShiftMethod, VarianceShiftSpec,
};

pub(super) fn separate() -> SeparationSpec {
    SeparationSpec {
        names: vec!["x".into(), "y".into()],
        innovations: vec![
            -1., -2., -1., 0., -1., 0., -1., 2., 1., -2., 1., 0., 1., 0., 1., 2.,
        ],
        method: SeparationMethod::Jade,
        starts: 1,
        covariance: None,
    }
}

pub(super) fn variance_shifts() -> VarianceShiftSpec {
    VarianceShiftSpec {
        names: vec!["x".into(), "y".into()],
        innovations: vec![
            -1., -2., -1., 2., 1., -2., 1., 2., -2., -1., -2., 1., 2., -1., 2., 1.,
        ],
        method: VarianceShiftMethod::External {
            regimes: vec![0, 0, 0, 0, 1, 1, 1, 1],
        },
        tolerance: 1e-6,
    }
}

pub(super) fn shock_tests() -> ShockTestsSpec {
    ShockTestsSpec {
        names: vec!["a".into(), "b".into()],
        shocks: vec![
            -1., -2., -1., 0., -1., 0., -1., 2., 1., -2., 1., 0., 1., 0., 1., 2.,
        ],
        permutations: 31,
        seed: 97,
        level: 0.05,
    }
}
