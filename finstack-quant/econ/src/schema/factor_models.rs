//! Static and dynamic one-factor examples. The dynamic loading mask admits both series and
//! the release cutoff at month five precedes the end of the six-month grid.

use crate::{
    DynamicFactorSpec, FactorAggregation, FactorBlock, FactorMethod, FactorRank, FactorRelease,
    FactorSeries, FactorSystemSpec, StaticFactorSpec,
};

pub(super) fn static_factors() -> StaticFactorSpec {
    StaticFactorSpec {
        x: vec![vec![-1., -2.], vec![0., 0.], vec![1., 2.]],
        names: vec!["a".into(), "b".into()],
        standardize: false,
        blocks: vec![FactorBlock {
            columns: vec![0, 1],
            cap: 1,
            method: FactorRank::Fixed { rank: 1 },
        }],
        forecast: None,
    }
}

pub(super) fn factor_system() -> FactorSystemSpec {
    let mut releases = Vec::new();
    for (name, values) in [
        ("a", [-1., 2., 0., 1., 2., -1.]),
        ("b", [1., 3., 2., 4., 2., 0.]),
    ] {
        for (month, value) in (0..).zip(values) {
            releases.push(FactorRelease {
                id: format!("{name}{month}"),
                name: name.into(),
                month,
                available: month,
                value,
            })
        }
    }
    FactorSystemSpec {
        model: DynamicFactorSpec {
            series: ["a", "b"]
                .map(|name| FactorSeries {
                    name: name.into(),
                    aggregation: FactorAggregation::Monthly,
                })
                .to_vec(),
            releases,
            first_month: 0,
            last_month: 6,
            cutoff: 5,
            factors: 1,
            max_iterations: 150,
            tolerance: 0.0001,
        },
        method: FactorMethod::TwoStep,
        transition_lags: Some(1),
        allowed: vec![vec![true], vec![true]],
        autoregressive: vec![false, false],
        horizon: 2,
        level: 0.9,
        rotation: None,
    }
}
