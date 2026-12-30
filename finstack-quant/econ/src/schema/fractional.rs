//! Fractional memory examples on a regular grid. A unit impulse illustrates conditional
//! ARFIMA with fixed order one quarter and a separate series supplies the GPH test.

use crate::{ArfimaFixed, ArfimaMethod, ArfimaSpec, MemoryMethod, MemoryTestSpec};

pub(super) fn arfima() -> ArfimaSpec {
    ArfimaSpec {
        y: vec![1., 0., 0., 0., 0., 0.],
        periods: None,
        p: 0,
        q: 0,
        d: Some(0.25),
        mean: false,
        method: ArfimaMethod::Conditional,
        truncation: 5,
        horizon: 2,
        fixed: Some(ArfimaFixed {
            ar: vec![],
            ma: vec![],
            mean: 0.,
            variance: 1.,
        }),
    }
}

pub(super) fn memory_test() -> MemoryTestSpec {
    MemoryTestSpec {
        y: vec![2., -1., 4., 3., 1., -2., 3., 1., 0., 2., -3., -1.],
        periods: None,
        method: MemoryMethod::Gph,
        bandwidth: 5,
        trim: 1,
        null: 0.,
    }
}
