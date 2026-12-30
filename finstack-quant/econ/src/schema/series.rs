//! Time-series examples for estimation, comparison and diagnostics. Fit constructors call
//! the public estimators with the same model specifications used in the request schemas.

use crate::{
    AdfRegression, AdfSpec, ArdlOrder, ArdlSpec, ArimaFit, ArimaSpec, BreaksSpec, BvarSpec,
    CorrelogramFit, CorrelogramSpec, DynamicRegressionSpec, EcmSpec, EngleGrangerSpec, HacKernel,
    JohansenSpec, KalmanFit, KalmanSpec, LagSelection, MetricSpec, MetricTest, NardlSpec,
    RegimeSpec, SharpeSpec, SharpeTest, ThresholdSpec, VarFit, VarSpec, VecmSpec, arima,
    checks::map_core_numeric, correlogram, kalman, metric_test, select_lags, sharpe_test, var,
};
use finstack_quant_core::{Result, math::summation::neumaier_sum};

const LEVELS: [f64; 9] = [10., 12., 13., 17., 15., 19., 22., 21., 24.];

pub(super) const SPREAD: [f64; 32] = [
    10., 12., 13., 17., 15., 19., 22., 21., 24., 22., 20., 23., 17., 19., 15., 16., 18., 14., 12.,
    16., 19., 17., 12., 13., 15., 14., 17., 15., 18., 21., 16., 14.,
];

pub(super) fn hp_spec() -> crate::HpSpec {
    crate::HpSpec {
        y: vec![1., 2., 10., 4., 5.],
        periods: Some(vec![1, 2, 3, 4, 5]),
        lambda: 1.,
        iterations: 1,
    }
}

pub(super) fn spectrum_spec() -> crate::SpectrumSpec {
    crate::SpectrumSpec {
        y: vec![0., 1., 0., -1.],
        periods: Some(vec![0, 1, 2, 3]),
        other: Some(vec![1., 0., -1., 0.]),
        demean: true,
        taper: 0.,
        segment_length: None,
        overlap: 0,
        smooth: 0,
    }
}

pub(super) fn adf_spec() -> AdfSpec {
    AdfSpec {
        lags: 1,
        regression: AdfRegression::Constant,
    }
}

pub(super) fn metric_spec() -> MetricSpec {
    MetricSpec {
        seed: 42,
        block_length: 2,
        replications: 999,
        level: 0.95,
        null_value: 17.0,
    }
}

pub(super) fn metric_comparison() -> Result<MetricTest> {
    metric_test(
        &SPREAD,
        None,
        |x| {
            Ok(neumaier_sum(x.iter().copied())
                .map_err(|err| map_core_numeric("Metric example sum overflowed", err))?
                / x.len() as f64)
        },
        &metric_spec(),
    )
}

pub(super) fn sharpe_spec() -> SharpeSpec {
    SharpeSpec {
        periods_per_year: 12.,
        bandwidth: 2,
        level: 0.95,
    }
}

pub(super) fn sharpe_comparison() -> Result<SharpeTest> {
    sharpe_test(
        &[
            0.04, 0.03, 0.02, 0.08, -0.02, 0.01, 0.06, 0.05, 0.01, 0.07, -0.03, 0.04,
        ],
        &[
            0.02, 0.01, 0.04, 0.0, -0.02, -0.03, 0.02, 0.03, -0.04, 0.06, 0.02, 0.0,
        ],
        &sharpe_spec(),
    )
}

pub(super) fn arima_spec() -> ArimaSpec {
    ArimaSpec {
        p: 1,
        d: 1,
        q: 0,
        intercept: true,
        select_p: false,
        horizon: 2,
    }
}

pub(super) fn arima_fit() -> Result<ArimaFit> {
    arima(&LEVELS, &arima_spec())
}

// Consecutive output and price observations from the synthetic VAR reference.
const SYSTEM: [f64; 24] = [
    4., 1., 6., 3., 5., 2., 3., 0., 7., 3., 5., 4., 1., 2., 8., 2., 3., 1., 9., 4., 5., 0., 6., 2.,
];

pub(super) fn var_spec() -> VarSpec {
    VarSpec {
        names: vec!["output".into(), "prices".into()],
        lags: 2,
        intercept: true,
        horizon: 2,
    }
}

pub(super) fn var_fit() -> Result<VarFit> {
    var(&SYSTEM, &var_spec())
}

pub(super) fn lag_selection() -> Result<LagSelection> {
    select_lags(&SYSTEM, &var_spec())
}

pub(super) fn kalman_spec() -> KalmanSpec {
    KalmanSpec {
        initial_mean: vec![10.],
        initial_covariance: vec![1.],
        transition: vec![1.],
        state_offset: vec![0.],
        process_covariance: vec![0.5],
        observation: vec![1.],
        observation_offset: vec![0.],
        measurement_covariance: vec![1.],
        horizon: 2,
    }
}

pub(super) fn kalman_fit() -> Result<KalmanFit> {
    kalman(&[Some(11.), None, Some(13.), Some(12.)], &kalman_spec())
}

pub(super) fn correlogram_spec() -> CorrelogramSpec {
    CorrelogramSpec {
        periods: None,
        other: None,
        max_lag: 3,
        fit_df: 0,
        bandwidth: 2,
        kernel: HacKernel::Bartlett,
        demean: true,
    }
}

pub(super) fn correlogram_fit() -> Result<CorrelogramFit> {
    correlogram(&LEVELS, &correlogram_spec())
}

pub(crate) fn ecm_example() -> EcmSpec {
    let mut y = Vec::new();
    let mut x = Vec::new();
    let mut base = 100;
    for t in 1..=48 {
        base += (17 * t * t + 53 * t) % 101 - 47;
        x.push(f64::from(base));
        y.push(f64::from(2 * base + 30 + (11 * t * t + 7 * t) % 41 - 20));
    }
    EcmSpec {
        y,
        x,
        relation: EngleGrangerSpec {
            lags: 1,
            regression: AdfRegression::Constant,
        },
        lags: 1,
        future_x: vec![397., 398., 396.],
    }
}

pub(crate) fn vecm_example() -> VecmSpec {
    let pair = ecm_example();
    VecmSpec {
        levels: pair
            .y
            .iter()
            .zip(pair.x)
            .map(|(&y, x)| vec![y, x])
            .collect(),
        system: JohansenSpec {
            names: vec!["issuer".into(), "index".into()],
            lags: 2,
            regression: AdfRegression::Constant,
        },
        rank: 1,
        horizon: 3,
    }
}

pub(crate) fn breaks_example() -> BreaksSpec {
    BreaksSpec {
        names: vec![],
        x: vec![vec![]; 18],
        y: vec![
            1., 2., 1., 2., 1., 2., 11., 12., 11., 12., 11., 12., 4., 5., 4., 5., 4., 5.,
        ],
        periods: (100..118).collect(),
        available: (200..218).collect(),
        as_of: 217,
        min_segment: 4,
        max_breaks: 2,
        alpha: 0.05,
        replications: 49,
        seed: 8,
    }
}

pub(crate) fn nardl_example() -> NardlSpec {
    NardlSpec {
        periods: (0..16).collect(),
        x: [
            2., 4., 3., 6., 2., 3., 4., 3., 1., 4., 3., 5., 3., 4., 7., 5.,
        ]
        .into_iter()
        .map(|x| vec![x])
        .collect(),
        y: [
            3., 5., 4., 6., 4., 3., 5., 4., 2., 4., 4., 6., 4., 4., 7., 5.,
        ]
        .into_iter()
        .map(Some)
        .collect(),
        dynamics: ArdlSpec {
            names: vec!["cost".into()],
            seasonal: false,
            orders: vec![ArdlOrder { p: 1, q: 1 }],
            start: None,
        },
        horizon: 4,
    }
}

pub(crate) fn bvar_example() -> BvarSpec {
    BvarSpec {
        model: VarSpec {
            names: vec!["growth".into(), "inflation".into()],
            lags: 1,
            intercept: true,
            horizon: 2,
        },
        x: vec![1., 6., 2., 0., 3., 17., 3., 17., 5., 5., 6., 22., 7., 16.],
        own_lag: vec![0., 1.],
        tightness: vec![0.2, 0.5],
        decay: 1.,
        scales: Some(vec![2., 5.]),
        seed: 2026,
        draws: 32,
        retain_draws: false,
        actuals: Some(vec![8., 11., 9., 13.]),
    }
}

pub(crate) fn threshold_example() -> ThresholdSpec {
    ThresholdSpec {
        y: vec![1., 2., 1., 2., 9., 8., 9., 8.],
        names: vec![],
        x: vec![],
        lags: 0,
        driver: Some(vec![1., 1., 2., 2., 3., 3., 4., 4.]),
        delays: vec![],
        trim: 0.2,
    }
}

pub(crate) fn regime_example() -> RegimeSpec {
    RegimeSpec {
        y: vec![
            -2., -1.4, -1.8, -2.1, 1.4, 1.9, 2.3, 1.7, -2.3, -1.8, -1.6, -1.9, 2.3, 1.8, 1.6, 2.1,
            1.7, -1.9,
        ],
        x: vec![],
        names: vec![],
        lags: 0,
        train_rows: 16,
    }
}

pub(crate) fn dynamic_regression_example() -> DynamicRegressionSpec {
    DynamicRegressionSpec {
        y: vec![Some(1.), Some(4.), None],
        names: vec!["market".into()],
        x: vec![1., 2., 3.],
        initial_mean: vec![0.],
        initial_covariance: vec![1.],
        process_variance: vec![0.5],
        measurement_variance: 1.,
        train_rows: None,
    }
}

pub(crate) fn fitted_regression_example() -> DynamicRegressionSpec {
    DynamicRegressionSpec {
        train_rows: Some(10),
        x: vec![-2., 2., 1., 0., -1., -2., 2., 1., 0., -1., -2., 2.],
        y: [-2., 6., -5., 4., -6., 4., -5., 6., -2., -3., 3., 3.]
            .into_iter()
            .map(Some)
            .collect(),
        ..dynamic_regression_example()
    }
}
