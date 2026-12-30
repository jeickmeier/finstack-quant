//! Examples for statistical tests, portfolio signals, volatility and risk. The schema
//! round-trip checks exercise downstream calls with the published precision of fitted
//! values.

use std::sync::OnceLock;

use super::series::SPREAD;
use crate::{
    AdfRegression, Alternative, ArchLmSpec, DccEvaluationSpec, DccSpec, DeflatedSharpeSpec,
    DistributionFamily, DistributionSpec, EngleGrangerSpec, EventAsset, EventStudySpec,
    FamaMacBethSpec, ForwardReturns, ForwardSpec, GarchFit, GarchSpec, HacKernel, HalfLifeSpec,
    JohansenSpec, JohansenTest, JointMetricSpec, JointMetricTest, KpssRegression, KpssSpec,
    MetricValues, PValueAdjustment, PredictiveSpec, ReturnRelease, ReversionSpec, RiskModel,
    RiskReplaySpec, RiskSpec, RollingSpec, SelectionSpec, SelectionTest, SignalRelease, SignalSpec,
    SpreadStudy, SpreadStudySpec, VolatilitySpec, WaldSpec, checks::map_core_numeric,
};
use finstack_quant_core::{Result, math::summation::neumaier_sum};

pub(super) const RETURNS: [f64; 6] = [0.02, -0.01, 0.04, -0.03, 0.05, 0.01];
pub(super) const X: [f64; 8] = [1., 2., 3., 4., 5., 6., 7., 8.];
pub(super) const Y: [f64; 8] = [1., 4., 3., 8., 9., 8., 10., 13.];

pub(super) fn joint_spec() -> JointMetricSpec {
    JointMetricSpec {
        names: vec!["fund".into(), "benchmark".into()],
        seed: 42,
        block_length: 2,
        replications: 99,
        level: 0.95,
        null_values: [("active".into(), 0.), ("fund".into(), 0.)].into(),
        alternative: Alternative::TwoSided,
        adjustment: PValueAdjustment::RomanoWolf,
    }
}

pub(super) fn joint_fit() -> Result<JointMetricTest> {
    let benchmark = [0.01, -0.02, 0.05, 0.02, 0.01, -0.03];
    let data: Vec<_> = RETURNS
        .into_iter()
        .zip(benchmark)
        .flat_map(|(a, b)| [a, b])
        .collect();
    crate::joint_metric_test(
        &data,
        |sample| {
            let n = RETURNS.len() as f64;
            let map_sum = |err| map_core_numeric("Joint metric example sum overflowed", err);
            let active = neumaier_sum(sample.as_chunks::<2>().0.iter().map(|row| row[0] - row[1]))
                .map_err(map_sum)?
                / n;
            let fund = neumaier_sum(sample.as_chunks::<2>().0.iter().map(|row| row[0]))
                .map_err(map_sum)?
                / n;
            Ok(MetricValues::Named(
                [("active".into(), active), ("fund".into(), fund)].into(),
            ))
        },
        &joint_spec(),
    )
}

pub(super) fn wald_spec() -> WaldSpec {
    WaldSpec {
        restrictions: vec![vec![0., 1.]],
        targets: vec![1.],
    }
}

pub(super) fn rolling_spec() -> RollingSpec {
    RollingSpec {
        names: vec!["x".into()],
        intercept: true,
        window: 5,
        periods: Some((1..=8).collect()),
        bandwidth: 1,
        kernel: HacKernel::Bartlett,
        level: 0.95,
    }
}

pub(super) fn deflated_spec() -> DeflatedSharpeSpec {
    DeflatedSharpeSpec {
        effective_trials: 10,
        trial_std_dev: 0.1,
    }
}

pub(super) fn selection_spec() -> SelectionSpec {
    SelectionSpec {
        names: vec!["fund".into()],
        seed: 42,
        block_length: 2,
        replications: 99,
    }
}

pub(super) fn selection_test() -> Result<SelectionTest> {
    crate::spa_test(&[0.; 6], &RETURNS.map(|r| -r), &selection_spec())
}

pub(super) fn kpss_spec() -> KpssSpec {
    KpssSpec {
        bandwidth: 2,
        regression: KpssRegression::Constant,
    }
}

pub(super) fn half_life_spec() -> HalfLifeSpec {
    HalfLifeSpec {
        seed: 42,
        replications: 99,
        level: 0.95,
    }
}

pub(super) const LEG_A: [f64; 12] = [1., 3., 2., 2., 5., 7., 6., 8., 6., 5., 7., 9.];
pub(super) const LEG_B: [f64; 12] = [3., 2., 4., 2., 3., 6., 7., 7., 6., 4., 5., 8.];

pub(super) fn engle_granger_spec() -> EngleGrangerSpec {
    EngleGrangerSpec {
        lags: 0,
        regression: AdfRegression::Constant,
    }
}

pub(super) const BASKET_LEVELS: [f64; 36] = [
    1., 2., 4., 2., 4., 3., 3., 5., 6., 5., 2., 2., 2., 7., 8., 6., 8., 4., 9., 2., 1., 4., 8., 7.,
    3., 9., 6., 7., 3., 4., 8., 7., 3., 2., 8., 2.,
];

pub(super) fn basket_spec() -> crate::BasketSpec {
    crate::BasketSpec {
        names: vec!["a".into(), "b".into(), "c".into()],
        grid: vec![-2, -1, 0, 1, 2],
        gross_units: 4,
        max_net_units: 0,
        max_legs: 3,
        min_std: 1.5,
        max_std: Some(2.),
        exposures: vec![crate::BasketExposure {
            loadings: vec![1., 2., -1.],
            lower: 0.,
            upper: 1.,
        }],
        turnover: Some(crate::BasketTurnover {
            previous_units: vec![2, 0, -2],
            max_units: 2,
        }),
    }
}

pub(super) fn johansen_spec() -> JohansenSpec {
    JohansenSpec {
        names: vec!["a".into(), "b".into()],
        lags: 2,
        regression: AdfRegression::Constant,
    }
}

pub(super) fn johansen_test() -> Result<JohansenTest> {
    let levels: Vec<_> = LEG_A
        .into_iter()
        .zip(LEG_B)
        .flat_map(|(a, b)| [a, b])
        .collect();
    crate::johansen(&levels, &johansen_spec())
}

pub(super) fn reversion_spec() -> ReversionSpec {
    ReversionSpec {
        lags: 1,
        bandwidth: 2,
        max_lag: 5,
        horizons: vec![2, 4],
        regression: AdfRegression::Constant,
        interval: half_life_spec(),
    }
}

pub(super) fn spread_spec() -> SpreadStudySpec {
    SpreadStudySpec {
        names: vec!["a".into(), "b".into()],
        periods: (0..64).collect(),
        train_end: 31,
        report: reversion_spec(),
        weights: None,
    }
}

pub(super) fn spread_study() -> Result<SpreadStudy> {
    let levels: Vec<_> = (0..64)
        .flat_map(|i| {
            let t = i as f64;
            [2. * t + SPREAD[i % SPREAD.len()], t + ((i * 7) % 3) as f64]
        })
        .collect();
    crate::spread_study(&levels, &spread_spec())
}

pub(super) fn forward_spec() -> ForwardSpec {
    let mut signals = Vec::new();
    let mut returns = Vec::new();
    for (period, outcomes) in [
        (1, [0.01, -0.01, 0.03, 0.05]),
        (2, [-0.02, 0.02, 0.01, 0.03]),
        (3, [0.01, 0.03, 0.05, 0.02]),
    ] {
        for (score, value) in outcomes.into_iter().enumerate() {
            let entity = format!("fund_{score}");
            signals.push(SignalRelease {
                entity: entity.clone(),
                period,
                available: period,
                values: vec![Some(score as f64)],
                member: true,
            });
            returns.push(ReturnRelease {
                entity,
                period: period + 1,
                available: period + 1,
                value: Some(value),
            });
        }
    }
    ForwardSpec {
        names: vec!["score".into()],
        horizon: 1,
        delays: vec![0],
        as_of: 4,
        signals,
        returns,
    }
}

pub(super) fn panel() -> Result<ForwardReturns> {
    static PANEL: OnceLock<Result<ForwardReturns>> = OnceLock::new();
    PANEL
        .get_or_init(|| crate::forward_returns(&forward_spec()))
        .clone()
}

pub(super) fn signal_spec() -> SignalSpec {
    SignalSpec {
        signal: "score".into(),
        quantiles: 2,
        bandwidth: 0,
        level: 0.95,
    }
}

pub(super) fn fama_macbeth_spec() -> FamaMacBethSpec {
    FamaMacBethSpec {
        bandwidth: 0,
        level: 0.95,
    }
}

pub(super) const RESIDUALS: [f64; 24] = [
    -1., 0., 1., 0., -1., 1., 10., -11., 8., -9., 10., -6., 1., -1., 0., 1., -1., 0., 8., -11.,
    11., -9., 8., -9.,
];

pub(super) fn arch_spec() -> ArchLmSpec {
    ArchLmSpec { lags: 2, fit_df: 0 }
}

pub(super) fn distribution_spec() -> DistributionSpec {
    DistributionSpec {
        family: DistributionFamily::Normal,
        seed: 42,
        replications: 99,
    }
}

pub(super) fn garch_fit() -> Result<GarchFit> {
    static FIT: OnceLock<Result<GarchFit>> = OnceLock::new();
    FIT.get_or_init(|| {
        let observations = [
            0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2.0, -1.5, 1.7, -1.9, 1.2, -1.0, 0.4, -0.3, 0.3, -0.2,
            0.3, -0.2, 1.6, -1.3, 1.9, -1.6, 1.3, -1.0, 0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3,
        ];
        crate::garch(&observations, &GarchSpec::default())
    })
    .clone()
}

pub(super) fn volatility_spec() -> VolatilitySpec {
    VolatilitySpec {
        horizon: 2,
        seed: 42,
        simulations: 999,
    }
}

pub(super) const PNL: [f64; 8] = [-0.04, 0.01, 0.02, -0.05, 0.01, 0.02, 0.03, -0.06];

pub(super) fn risk_spec() -> RiskSpec {
    RiskSpec {
        confidence: 0.95,
        bandwidth: 0,
    }
}

pub(super) fn risk_replay_spec() -> RiskReplaySpec {
    RiskReplaySpec {
        periods: (1..=8).collect(),
        confidence: 0.95,
        bandwidth: 0,
        window: 4,
        expanding: false,
        model: RiskModel::Historical,
    }
}

pub(crate) fn dcc_example() -> DccSpec {
    let credit = [
        2, 1, -2, 4, 3, 5, 2, 1, -3, -4, 1, 3, -2, 2, 1, -1, 5, -2, 2, 1, -2, 5, 4, 3,
    ];
    let stocks = [
        1, 2, -3, 2, 2, 3, 2, 1, 2, 5, -1, -1, 3, -1, -1, 1, -4, -1, 3, 1, -2, 3, 2, -1,
    ];
    DccSpec {
        names: vec!["credit".into(), "stocks".into()],
        frequency: "monthly".into(),
        periods: (1..=24).collect(),
        returns: credit
            .into_iter()
            .zip(stocks)
            .map(|(x, y)| vec![f64::from(x) / 100., f64::from(y) / 100.])
            .collect(),
        marginal: GarchSpec::default(),
        constant: false,
        corrected: false,
        forecast: VolatilitySpec {
            horizon: 1,
            seed: 42,
            simulations: 99,
        },
        evaluation: Some(DccEvaluationSpec {
            holdout: 3,
            decay: 0.94,
        }),
    }
}

pub(crate) fn event_study_example() -> EventStudySpec {
    EventStudySpec {
        sessions: (0..10).collect(),
        market: vec![0., 0.01, -0.02, 0., 0.01, -0.01, 0., 0.01, 0., 0.],
        assets: vec![
            EventAsset {
                issuer: "A".into(),
                returns: vec![0., 0.02, -0.04, 0., 0.02, -0.02, 0.01, 0.04, 0.03, 0.]
                    .into_iter()
                    .map(Some)
                    .collect(),
                announcements: vec![7],
            },
            EventAsset {
                issuer: "B".into(),
                returns: vec![0., 0.01, -0.02, 0., 0.01, -0.01, 0., 0.02, -0.02, -0.01]
                    .into_iter()
                    .map(Some)
                    .collect(),
                announcements: vec![8],
            },
        ],
        estimation: 5,
        gap: 1,
        before: 1,
        after: 1,
        level: 0.95,
    }
}

pub(crate) fn predictive_example() -> PredictiveSpec {
    let mut a = 0;
    let mut b = 0;
    PredictiveSpec {
        names: vec!["spread".into(), "yield".into()],
        periods: (0..=48).collect(),
        x: (0..=48)
            .map(|i| {
                a += (i * 5) % 13 - 6;
                b += (i * 7) % 17 - 8;
                vec![a as f64, b as f64]
            })
            .collect(),
        returns: (1..=48)
            .map(|i| ((i * 23) % 37 - 18) as f64 / 100.)
            .collect(),
        horizon: 3,
        first_forecast: 24,
    }
}

pub(super) fn vine_spec() -> crate::VineSpec {
    use crate::VineFamily::{Clayton, Frank, Gaussian, Gumbel, Independence, StudentT};
    crate::VineSpec {
        names: vec!["a".into(), "b".into(), "c".into()],
        training: 8,
        selection: crate::VineSelection::Automatic {
            families: vec![Independence, Gaussian, StudentT, Clayton, Gumbel, Frank],
        },
        student_df: Some(5.),
    }
}

pub(super) fn sparse_spec() -> crate::SparseSpec {
    crate::SparseSpec {
        names: vec!["a".into(), "b".into(), "c".into()],
        max_legs: 3,
        search: crate::SparseSearch::Exhaustive,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::ARTIFACTS;
    use finstack_quant_core::schema::find_schema_artifact;
    use serde::de::DeserializeOwned;

    fn published<T: DeserializeOwned>(name: &str) -> T {
        let artifact = find_schema_artifact(ARTIFACTS, name).unwrap();
        let schema = artifact.generate().unwrap();
        serde_json::from_value(schema["examples"][0].clone()).unwrap()
    }

    #[test]
    fn published_panel_and_volatility_fit_remain_usable_after_schema_rounding() {
        let panel: ForwardReturns = published("forward_returns.schema.json");
        assert_eq!(panel.rows.len(), 12);
        crate::signal_study(&panel, &signal_spec()).unwrap();
        crate::fama_macbeth(&panel, &fama_macbeth_spec()).unwrap();

        let fit: GarchFit = published("garch_fit.schema.json");
        let forecast = crate::volatility_forecast(&fit, &volatility_spec()).unwrap();
        assert_eq!(forecast.variance[0], fit.next_variance);
        assert!(forecast.variance[1].is_finite() && forecast.variance[1] > 0.);
    }
}
