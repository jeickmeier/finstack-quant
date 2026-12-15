//! Reproducible time-series examples for the Econ schema registry.

use crate::{
    ArimaFit, ArimaSpec, CorrelogramFit, CorrelogramSpec, HacKernel, KalmanFit, KalmanSpec,
    LagSelection, VarFit, VarSpec, arima, correlogram, kalman, select_lags, var,
};
use finstack_quant_core::Result;

const LEVELS: [f64; 9] = [10., 12., 13., 17., 15., 19., 22., 21., 24.];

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
