//! Reproducible time-series examples for the Econ schema registry.

use crate::{
    AdfRegression, AdfSpec, ArimaFit, ArimaSpec, CorrelogramFit, CorrelogramSpec, HacKernel,
    KalmanFit, KalmanSpec, LagSelection, SharpeSpec, SharpeTest, VarFit, VarSpec, arima,
    correlogram, kalman, select_lags, sharpe_test, var,
};
use crate::{MetricSpec, MetricTest, metric_test};
use finstack_quant_core::Result;

const LEVELS: [f64; 9] = [10., 12., 13., 17., 15., 19., 22., 21., 24.];

pub(super) const SPREAD: [f64; 32] = [
    10., 12., 13., 17., 15., 19., 22., 21., 24., 22., 20., 23., 17., 19., 15., 16., 18., 14., 12.,
    16., 19., 17., 12., 13., 15., 14., 17., 15., 18., 21., 16., 14.,
];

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
        |x| Ok(x.iter().sum::<f64>() / x.len() as f64),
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
