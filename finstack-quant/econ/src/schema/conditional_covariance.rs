//! Volatility examples with supplied parameters. The scalar BEKK request sets an initial
//! covariance for two series. The GARCH-MIDAS driver for period two becomes available in
//! period three.

use crate::{
    BekkModel, BekkParameters, BekkSpec, GarchMidasParameters, GarchMidasSpec, MidasRelease,
    VarianceDriver,
};

pub(super) fn bekk() -> BekkSpec {
    BekkSpec {
        names: vec!["x".into(), "y".into()],
        periods: vec![10, 11],
        innovations: vec![vec![2., -1.], vec![-1., 2.]],
        model: BekkModel::Scalar,
        parameters: Some(BekkParameters {
            factor: vec![vec![0.5, 0.], vec![0., 1.]],
            shock: vec![0.5],
            lag: vec![0.5],
        }),
        initial: Some(vec![vec![1., 0.], vec![0., 2.]]),
        horizon: 2,
    }
}

pub(super) fn garch_midas() -> GarchMidasSpec {
    GarchMidasSpec {
        periods: vec![2, 3, 4],
        returns: vec![0.01, 0., -0.02],
        driver: VarianceDriver::Macro {
            releases: vec![
                MidasRelease {
                    period: 0,
                    available: 0,
                    value: -1.,
                },
                MidasRelease {
                    period: 1,
                    available: 1,
                    value: 1.,
                },
                MidasRelease {
                    period: 2,
                    available: 3,
                    value: -1.,
                },
            ],
        },
        lags: 2,
        initial_short: 1.5,
        forecast_period: 5,
        parameters: Some(GarchMidasParameters {
            intercept: -9.210340371976182,
            loading: 1.,
            shape: 1.,
            alpha: 0.2,
            beta: 0.5,
        }),
    }
}
