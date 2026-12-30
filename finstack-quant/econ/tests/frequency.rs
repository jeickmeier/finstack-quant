//! Frequency-domain checks cover complex transfer responses and undefined phase at zero
//! gain.
//! Independent R controls and analytic references in reference/frequency.md.
use finstack_quant_core::Error;
use finstack_quant_econ::{
    ArSpectrumSpec, BurgSpectrumSpec, FilterResponseSpec, FourierFilterSpec, HacKernel,
    LongRunDivisor, LongRunSpec, PeriodogramTestSpec, ResponseFilter, TransferSpec, ar_spectrum,
    burg_spectrum, filter_response, fourier_filter, long_run_covariance, periodogram_test,
    transfer,
};

fn close(x: f64, target: f64) {
    assert!((x - target).abs() < 2e-12, "{x} vs {target}");
}

fn values(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        close(a, b);
    }
}

fn response() -> TransferSpec {
    TransferSpec {
        numerator: vec![1., -0.5, 1.],
        ar: vec![0.25],
        variance: 2.,
        frequency: vec![0., 0.125, 0.25, 0.5],
    }
}

#[test]
fn rational_response_matches_direct_complex_evaluation() {
    let fit = transfer(&response()).expect("stable response");
    values(&fit.real, &[2., 0.5894565447786848, 0.1176470588235294, 2.]);
    values(
        &fit.imaginary,
        &[0., -0.9118410340486678, 0.4705882352941175, 0.],
    );
    values(&fit.gain, &[2., 1.085777642778377, 0.4850712500726658, 2.]);
    values(
        &fit.density,
        &[8., 2.357826179114738, 0.4705882352941174, 8.],
    );
    close(fit.phase[1].expect("resolved"), -0.9969231534208825);
    close(fit.phase[2].expect("resolved"), 1.325817663668033);
    close(fit.spectral_radius, 0.25);
}

#[test]
fn finite_difference_zero_has_no_phase_and_invalid_filters_fail() {
    let fit = transfer(&TransferSpec {
        numerator: vec![1., -1.],
        ar: vec![],
        ..response()
    })
    .expect("difference");
    assert_eq!(fit.phase[0], None);
    assert_eq!(fit.density[0], 0.);
    close(fit.gain[3], 2.);
    for spec in [
        TransferSpec {
            ar: vec![1.],
            ..response()
        },
        TransferSpec {
            frequency: vec![0.1, 0.1],
            ..response()
        },
        TransferSpec {
            frequency: vec![0.51],
            ..response()
        },
        TransferSpec {
            numerator: vec![],
            ..response()
        },
        TransferSpec {
            variance: 0.,
            ..response()
        },
    ] {
        assert!(matches!(transfer(&spec), Err(Error::Validation(_))));
    }
}

#[test]
fn ar_density_matches_r_conditional_lm() {
    let mut spec = ArSpectrumSpec {
        y: vec![-2., 0., 2., 1., -1., -2., 1., 0., 2., 1., -1., 0.],
        periods: None,
        order: 2,
        intercept: true,
        frequency: vec![0., 0.125, 0.25, 0.5],
    };
    let fit = ar_spectrum(&spec).expect("AR(2)");
    assert_eq!(fit.n_obs, 10);
    close(fit.intercept.expect("constant"), 0.3660714285714287);
    values(&fit.ar, &[0.1116071428571428, -0.497767857142857]);
    close(fit.variance, 1.119866071428572);
    values(
        &fit.response.density,
        &[
            0.5828259961985373,
            1.093804212236849,
            4.230806588235292,
            0.4323660503884845,
        ],
    );
    spec.periods = Some(vec![0, 1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12]);
    assert!(matches!(ar_spectrum(&spec), Err(Error::Validation(_))));
    spec.periods = None;
    spec.y = vec![2.; 12];
    assert!(ar_spectrum(&spec).is_err());
}

#[test]
fn historical_reconstruction_matches_odd_length_r_fft() {
    let spec = FourierFilterSpec {
        y: vec![1., 3., -1., 2., -2., 0., 4., 1., 3.],
        periods: None,
        low: 0.2,
        high: 0.4,
    };
    let fit = fourier_filter(&spec).expect("frequencies 2 and 3");
    assert_eq!(fit.bins, [2, 3]);
    values(
        &fit.component,
        &[
            0.5577333732808056,
            -0.1409522958785845,
            0.1418123832701001,
            0.938_701_194_914_977,
            -1.312800829899545,
            -0.6461341632328783,
            1.83689876513755,
            -0.2129135408885373,
            -1.162344886703888,
        ],
    );
    assert!(matches!(
        fourier_filter(&FourierFilterSpec {
            low: 0.45,
            high: 0.5,
            ..spec
        }),
        Err(Error::Validation(_))
    ));
}

#[test]
fn dc_and_nyquist_enter_reconstruction_once() {
    let mut spec = FourierFilterSpec {
        y: vec![3., 1., 3., 1.],
        periods: Some(vec![1, 2, 3, 4]),
        low: 0.5,
        high: 0.5,
    };
    let nyquist = fourier_filter(&spec).expect("Nyquist only");
    assert_eq!(nyquist.bins, [2]);
    values(&nyquist.component, &[1., -1., 1., -1.]);
    values(&nyquist.remainder, &[2.; 4]);
    spec.low = 0.;
    spec.high = 0.;
    let mean = fourier_filter(&spec).expect("DC only");
    values(&mean.component, &[2.; 4]);
    values(&mean.remainder, &[1., -1., 1., -1.]);
    spec.periods = Some(vec![1, 2, 4, 5]);
    assert!(matches!(fourier_filter(&spec), Err(Error::Validation(_))));
}

#[test]
fn gaussian_white_noise_tests_match_r_fft_and_ks_law() {
    let fit = periodogram_test(&PeriodogramTestSpec {
        y: vec![1., 3., -1., 2., -2., 0., 4., 1., 3.],
        periods: None,
    })
    .expect("odd length");
    values(
        &fit.cumulative,
        &[
            0.2765202979997197,
            0.3585394356898111,
            0.5345957737179801,
            1.,
        ],
    );
    close(fit.fisher_g, 0.4654042262820199);
    close(fit.fisher_p_value, 0.6091466379019641);
    close(fit.bartlett_d, 0.4654042262820199);
    // R 4.6.1's registered Kolmogorov limit with series tolerance 1e-15.
    // See frequency.md for the lower-precision ks.test observations.
    close(fit.bartlett_p_value, 0.5342442151563174);
    close(fit.grid_d, 0.2154042262820199);
    close(fit.grid_p_value, 0.992450011653406);

    let flat = periodogram_test(&PeriodogramTestSpec {
        y: vec![1., 0.2, 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.],
        periods: None,
    })
    .expect("positive volume recurrence");
    close(flat.fisher_g, 0.2308249023611397);
    close(flat.fisher_p_value, 0.9920686619707377);
    close(flat.bartlett_d, 0.2406305147274414);
    close(flat.bartlett_p_value, 0.9342930721541939);
    close(flat.grid_d, 0.1207985067973303);
    close(flat.grid_p_value, 0.9999935672018068);
}

#[test]
fn even_periodogram_omits_nyquist_and_first_tied_peak_wins() {
    let fit = periodogram_test(&PeriodogramTestSpec {
        y: vec![1., 0., 0., 0., -1., 0., 0., 0.],
        periods: None,
    })
    .expect("equal peaks");
    assert_eq!(fit.frequency, [0.125, 0.25, 0.375]);
    assert_eq!(fit.peak_frequency, 0.125);
    close(fit.fisher_g, 0.5);
    close(fit.fisher_p_value, 0.75);
    close(fit.grid_d, 0.1666666666666667);
    close(fit.grid_p_value, 0.9999967699558223);
    close(fit.bartlett_d, 0.5);
    close(fit.bartlett_p_value, 0.6993741991310154);
    for y in [
        vec![1., -1., 1., -1., 1., -1.],
        vec![4.; 8],
        vec![2., 3., 4., 5.],
    ] {
        assert!(matches!(
            periodogram_test(&PeriodogramTestSpec { y, periods: None }),
            Err(Error::Validation(_))
        ));
    }
}

fn scores() -> LongRunSpec {
    LongRunSpec {
        names: vec!["a".into(), "b".into()],
        scores: vec![
            2., 0., -1., 3., 4., 1., 3., -2., 1., 1., -2., 1., 3., 4., 1., 0., 0., -3., 2., 0.,
            -3., 1., -1., -2.,
        ],
        periods: None,
        bandwidth: 2,
        kernel: HacKernel::Bartlett,
        divisor: LongRunDivisor::Rows,
        demean: true,
        prewhiten: true,
    }
}

#[test]
fn stable_var_prewhitening_and_recoloring_match_r() {
    let fit = long_run_covariance(&scores()).expect("bivariate VAR(1)");
    assert_eq!(fit.n_obs, 11);
    assert_eq!(fit.names, ["a", "b"]);
    assert_eq!(fit.denominator, 11.);
    let a = fit.coefficients.expect("prewhitening");
    values(&a[0], &[-0.1058567171502169, 0.1707229080833808]);
    values(&a[1], &[-0.1138874257718645, -0.008882122473718007]);
    close(fit.spectral_radius.expect("roots"), 0.1427705321426548);
    values(&fit.covariance[0], &[3.08592735561396, 0.8154063778539473]);
    values(&fit.covariance[1], &[0.8154063778539473, 2.813779056757177]);
}

#[test]
fn gaps_keep_exact_offsets_without_prewhitening() {
    let mut spec = LongRunSpec {
        periods: Some(vec![1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 13]),
        divisor: LongRunDivisor::RowsMinusOne,
        ..scores()
    };
    assert!(matches!(
        long_run_covariance(&spec),
        Err(Error::Validation(_))
    ));
    spec.prewhiten = false;
    let fit = long_run_covariance(&spec).expect("exact periods");
    assert_eq!(fit.n_obs, 12);
    assert_eq!(fit.denominator, 11.);
    assert!(fit.coefficients.is_none());
    values(&fit.covariance[0], &[4.087121212121212, 0.681818181818182]);
    values(&fit.covariance[1], &[0.681818181818182, 2.821548821548821]);
}

#[test]
fn zero_bandwidth_returns_raw_moments_and_prewhitening_requires_stability() {
    for kernel in [
        HacKernel::Bartlett,
        HacKernel::Parzen,
        HacKernel::TukeyHanning,
        HacKernel::QuadraticSpectral,
    ] {
        let fit = long_run_covariance(&LongRunSpec {
            scores: vec![1., 2., 3., 4.],
            prewhiten: false,
            demean: false,
            bandwidth: 0,
            divisor: LongRunDivisor::Sum,
            kernel,
            ..scores()
        })
        .expect("score sum");
        assert_eq!(fit.denominator, 1.);
        values(&fit.covariance[0], &[10., 14.]);
        values(&fit.covariance[1], &[14., 20.]);
    }
    let unstable = LongRunSpec {
        names: vec!["x".into()],
        scores: vec![1., 2., 4., 9., 19.],
        demean: false,
        ..scores()
    };
    assert!(matches!(
        long_run_covariance(&unstable),
        Err(Error::Validation(_))
    ));
    let deficient = LongRunSpec {
        scores: vec![1.; 24],
        ..scores()
    };
    assert!(long_run_covariance(&deficient).is_err());
}

#[test]
fn all_four_windows_use_actual_calendar_distance() {
    // R controls from series.R of the econ goldens and reference/hac_windows.R.
    for (kernel, target) in [
        (
            HacKernel::Bartlett,
            [4.446064139941692, 1.933673469387756, 3.071428571428572],
        ),
        (
            HacKernel::Parzen,
            [5.348396501457727, 1.369260204081633, 3.276785714285714],
        ),
        (
            HacKernel::TukeyHanning,
            [4.049964873299198, 2.400720394308438, 3.101015254455221],
        ),
        (
            HacKernel::QuadraticSpectral,
            [4.282276015689567, 2.840716638522222, 2.867787356842096],
        ),
    ] {
        let fit = long_run_covariance(&LongRunSpec {
            scores: vec![1., 4., 3., 0., 5., 2., 8., 1., 2., 6., 9., 3., 4., 5.],
            periods: Some(vec![1, 2, 3, 4, 5, 7, 8]),
            prewhiten: false,
            kernel,
            bandwidth: 3,
            ..scores()
        })
        .expect("calendar pairs");
        assert_eq!(fit.periods, [1, 2, 3, 4, 5, 7, 8]);
        close(fit.covariance[0][0], target[0]);
        close(fit.covariance[0][1], target[1]);
        close(fit.covariance[1][0], target[1]);
        close(fit.covariance[1][1], target[2]);
    }
}

#[test]
fn scalar_prewhitening_uses_the_innovation_row_divisor() {
    let fit = long_run_covariance(&LongRunSpec {
        names: vec!["score".into()],
        scores: vec![1., 1., 0., 1., 0.5],
        bandwidth: 0,
        demean: false,
        ..scores()
    })
    .expect("four conditional equations");
    assert_eq!(fit.periods, [1, 2, 3, 4]);
    assert_eq!(fit.divisor, LongRunDivisor::Rows);
    close(fit.covariance[0][0], 1.5);
    close(fit.coefficients.expect("prewhitened")[0][0], 0.5);
}

#[test]
fn named_filter_responses_agree_with_complex_difference_polynomials() {
    let mut spec = FilterResponseSpec {
        filter: ResponseFilter::HpTrend { lambda: 1. },
        frequency: vec![0., 0.25, 0.5],
    };
    let trend = filter_response(&spec).expect("HP trend");
    values(&trend.gain, &[1., 0.2, 0.05882352941176471]);
    spec.filter = ResponseFilter::HpCycle { lambda: 1. };
    let cycle = filter_response(&spec).expect("HP cycle");
    values(&cycle.gain, &[0., 0.8, 0.9411764705882353]);
    assert_eq!(cycle.phase[0], None);
    spec.filter = ResponseFilter::BaxterKing {
        low: 2.,
        high: 4.,
        order: 1,
    };
    let bk = filter_response(&spec).expect("symmetric band pass");
    values(&bk.real, &[0., 0.5455399241225272, 1.091079848245054]);
    values(&bk.imaginary, &[0.; 3]);
    spec.filter = ResponseFilter::HamiltonDifference { horizon: 1 };
    let difference = filter_response(&spec).expect("difference");
    values(&difference.real, &[0., 1., 2.]);
    values(&difference.imaginary, &[0., 1., 0.]);
    close(
        difference.phase[1].expect("nonzero"),
        std::f64::consts::FRAC_PI_4,
    );
    for filter in [
        ResponseFilter::BaxterKing {
            low: 2.,
            high: 2.,
            order: 1,
        },
        ResponseFilter::HpTrend { lambda: -1. },
        ResponseFilter::HamiltonDifference { horizon: 0 },
    ] {
        spec.filter = filter;
        assert!(matches!(filter_response(&spec), Err(Error::Validation(_))));
    }
}

#[test]
fn burg_orders_and_variances_match_r_ar_burg_and_spec_ar() {
    let mut spec = BurgSpectrumSpec {
        y: vec![-2., 0., 2., 1., -1., -2., 1., 0., 2., 1., -1., 0.],
        periods: None,
        order: 4,
        aic: true,
        frequency: vec![0., 0.25, 0.5],
    };
    let fit = burg_spectrum(&spec).expect("AIC order");
    assert_eq!(fit.order, 3);
    values(
        &fit.ar,
        &[
            -0.1052527212867473,
            -0.4615165723864431,
            -0.4684130822249236,
        ],
    );
    close(fit.variance, 0.9726908879758042);
    values(
        &fit.aic_difference,
        &[
            0.9999429176467309,
            2.895709320807605,
            0.9724753579201888,
            0.,
            0.09945359297002732,
        ],
    );
    values(
        &fit.response.density,
        &[0.2348378962895817, 2.305775121087612, 1.233942427795692],
    );
    spec.aic = false;
    let fixed = burg_spectrum(&spec).expect("fixed order");
    assert_eq!(fixed.order, 4);
    close(fixed.variance, 0.8302173008807232);
    values(
        &fixed.response.density,
        &[0.1048376796379296, 1.3730786247469, 0.5508636509729836],
    );
    spec.y = vec![1.; 12];
    assert!(matches!(burg_spectrum(&spec), Err(Error::Validation(_))));
}
