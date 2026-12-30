//! Historical decomposition examples on a common regular grid. The Hamilton forecast
//! horizon and the two-sided filter endpoints determine which dates can receive estimates.

use crate::{
    BaxterKingSpec, BeveridgeNelsonSpec, BoostedHpSpec, CorrelatedComponentsSpec, HamiltonSpec,
    HpStopping, SarimaMethod,
};

fn levels() -> Vec<f64> {
    vec![1., 2., 3., 5., 8., 4., 2., 7.]
}

pub(super) fn hamilton() -> HamiltonSpec {
    HamiltonSpec {
        y: levels(),
        periods: None,
        horizon: 2,
        lags: 1,
    }
}

pub(super) fn baxter_king() -> BaxterKingSpec {
    BaxterKingSpec {
        y: levels(),
        periods: None,
        low: 2.,
        high: 4.,
        order: 1,
    }
}

pub(super) fn beveridge_nelson() -> BeveridgeNelsonSpec {
    BeveridgeNelsonSpec {
        y: levels(),
        periods: None,
        p: 1,
        q: 0,
        intercept: true,
        method: SarimaMethod::Css,
        fixed: None,
    }
}

pub(super) fn correlated_components() -> CorrelatedComponentsSpec {
    CorrelatedComponentsSpec {
        y: levels(),
        periods: None,
        drift: 0.,
        ar: [0.5, 0.],
        trend_sd: 1.,
        cycle_sd: 1.,
        correlation: -0.5,
        initial_mean: [0.; 3],
        initial_covariance: [1., 0., 0., 0., 1., 0., 0., 0., 1.],
    }
}

pub(super) fn boosted_hp() -> BoostedHpSpec {
    BoostedHpSpec {
        y: levels(),
        periods: None,
        lambda: 1.,
        max_iterations: 2,
        stopping: HpStopping::Bic,
    }
}
