//! Mixed-frequency VAR example pairing monthly x with a quarterly sum of y. Releases carry
//! both reference months and availability dates. The target is x in the final grid month.

use crate::{
    FactorAggregation, FactorRelease, FactorSeries, MixedTarget, MixedVarParameters, MixedVarSpec,
};

pub(super) fn mixed_var() -> MixedVarSpec {
    MixedVarSpec {
        series: vec![
            FactorSeries {
                name: "x".into(),
                aggregation: FactorAggregation::Monthly,
            },
            FactorSeries {
                name: "y".into(),
                aggregation: FactorAggregation::Sum,
            },
        ],
        releases: vec![
            FactorRelease {
                id: "x1".into(),
                name: "x".into(),
                month: 1,
                available: 12,
                value: 0.,
            },
            FactorRelease {
                id: "q0".into(),
                name: "y".into(),
                month: 2,
                available: 21,
                value: 18.,
            },
        ],
        first_month: 0,
        last_month: 2,
        cutoff: 22,
        initial: vec![3., 4.],
        lags: 1,
        intercept: false,
        horizon: 1,
        parameters: MixedVarParameters::Fixed {
            coefficients: vec![0.; 4],
            covariance: vec![1., 0.5, 0.5, 1.],
        },
        draws: 4,
        burn_in: 0,
        seed: 17,
        retain_draws: false,
        target: Some(MixedTarget {
            name: "x".into(),
            month: 2,
        }),
    }
}
