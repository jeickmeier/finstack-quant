//! Life-cycle and continuous-time production examples. Survival probabilities determine
//! cohort transitions and a generator matrix specifies continuous-time switching.

use crate::{CohortSpec, ContinuousMarket, ContinuousSpec, LifeCycleSpec};

pub(super) fn spec() -> CohortSpec {
    CohortSpec::LifeCycle {
        economy: LifeCycleSpec {
            discount: 1.,
            risk_aversion: 1.,
            survival: vec![0.5, 0.],
            efficiency: vec![1.],
            productivity: 6.,
            capital_share: 0.5,
            depreciation: 1.,
            initial_tax: 0.,
            taxes: vec![0.],
            capital_bounds: [0.3333333333333333, 1.],
            tolerance: 1e-11,
            terminal_tolerance: 1e-7,
            max_iterations: 100,
        },
    }
}

pub(super) fn continuous() -> ContinuousSpec {
    ContinuousSpec {
        assets: vec![1., 2., 3.],
        income: vec![1., 1.],
        generator: vec![vec![-2., 2.], vec![1., -1.]],
        discount: 2.,
        market: ContinuousMarket::Production {
            productivity: 1.,
            capital_share: 0.5,
            depreciation: 0.,
            capital_bounds: [0.5, 1.5],
        },
        illiquid: None,
        shocks: vec![],
        step: 1.,
        tolerance: 1e-10,
        boundary_tolerance: 1e-6,
        max_iterations: 100,
    }
}
