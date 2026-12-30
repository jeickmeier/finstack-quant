//! Spectral, filter and long-run covariance examples. Frequencies are cycles per
//! observation through the Nyquist limit of one half. The covariance estimate uses the row
//! count as divisor.

pub(super) fn transfer() -> crate::TransferSpec {
    crate::TransferSpec {
        numerator: vec![1.0],
        ar: vec![0.5],
        variance: 1.0,
        frequency: vec![0.0, 0.5],
    }
}

pub(super) fn ar_spectrum() -> crate::ArSpectrumSpec {
    crate::ArSpectrumSpec {
        y: vec![1.0, 1.0, 0.0, 1.0, 0.5],
        periods: None,
        order: 1,
        intercept: false,
        frequency: vec![0.0, 0.5],
    }
}

pub(super) fn fourier_filter() -> crate::FourierFilterSpec {
    crate::FourierFilterSpec {
        y: vec![2.0, 3.0, 2.0, 1.0],
        periods: Some(vec![1, 2, 3, 4]),
        low: 0.25,
        high: 0.25,
    }
}

pub(super) fn periodogram_test() -> crate::PeriodogramTestSpec {
    crate::PeriodogramTestSpec {
        y: vec![1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0],
        periods: None,
    }
}

pub(super) fn long_run_covariance() -> crate::LongRunSpec {
    crate::LongRunSpec {
        names: vec!["score".into()],
        scores: vec![1.0, 1.0, 0.0, 1.0, 0.5],
        periods: None,
        demean: false,
        prewhiten: true,
        bandwidth: 0,
        kernel: crate::HacKernel::Bartlett,
        divisor: crate::LongRunDivisor::Rows,
    }
}

pub(super) fn filter_response() -> crate::FilterResponseSpec {
    crate::FilterResponseSpec {
        filter: crate::ResponseFilter::HpCycle { lambda: 1.0 },
        frequency: vec![0., 0.25, 0.5],
    }
}

pub(super) fn burg_spectrum() -> crate::BurgSpectrumSpec {
    crate::BurgSpectrumSpec {
        y: vec![-2., 0., 2., 1., -1., -2., 1., 0., 2., 1., -1., 0.],
        periods: None,
        order: 4,
        aic: true,
        frequency: vec![0., 0.25, 0.5],
    }
}
