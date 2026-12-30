//! Correlogram and long-run covariance tests distinguish exact calendar pairs from adjacent
//! rows. The kernel bandwidth may exceed the last reported lag.

use finstack_quant_core::Error;
use finstack_quant_econ::{CorrelogramSpec, HacKernel, correlogram};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct SeriesFixture {
    correlograms: Vec<CorrelogramReference>,
}

#[derive(Deserialize)]
struct CorrelogramReference {
    kernel: HacKernel,
    periods: Vec<i32>,
    y: Vec<f64>,
    other: Vec<f64>,
    max_lag: usize,
    fit_df: usize,
    bandwidth: usize,
    pair_counts: Vec<usize>,
    autocovariance: Vec<f64>,
    acf: Vec<f64>,
    pacf: Vec<f64>,
    cross_correlation: Vec<f64>,
    ljung_box: Option<f64>,
    p_value: Option<f64>,
    unavailable: Option<String>,
    long_run_covariance: Vec<Vec<f64>>,
}

fn spec() -> CorrelogramSpec {
    CorrelogramSpec {
        periods: None,
        other: None,
        max_lag: 2,
        fit_df: 0,
        bandwidth: 2,
        kernel: HacKernel::Bartlett,
        demean: true,
    }
}

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        assert!((a - b).abs() <= 1e-13 * b.abs().max(1.0), "{a} vs {b}");
    }
}

#[test]
fn gap_aware_correlograms_match_base_r_for_both_kernels() {
    let fixture = load_suite_from_str::<SeriesFixture>(include_str!("../golden/series.json"))
        .expect("base R series fixture");
    assert_eq!(fixture.cases.len(), 1);
    assert_eq!(fixture.cases[0].correlograms.len(), 2);
    for reference in &fixture.cases[0].correlograms {
        let fit = correlogram(
            &reference.y,
            &CorrelogramSpec {
                periods: Some(reference.periods.clone()),
                other: Some(reference.other.clone()),
                max_lag: reference.max_lag,
                fit_df: reference.fit_df,
                bandwidth: reference.bandwidth,
                kernel: reference.kernel,
                demean: true,
            },
        )
        .expect("gap-aware correlogram");
        assert_eq!(fit.n_obs, reference.y.len());
        assert_eq!(fit.pair_counts, reference.pair_counts);
        assert_eq!(fit.kernel, reference.kernel);
        close(&fit.autocovariance, &reference.autocovariance);
        close(&fit.acf, &reference.acf);
        close(&fit.pacf, &reference.pacf);
        close(
            fit.cross_correlation.as_deref().expect("cross correlation"),
            &reference.cross_correlation,
        );
        assert_eq!(fit.ljung_box, reference.ljung_box);
        assert_eq!(fit.p_value, reference.p_value);
        assert_eq!(fit.unavailable, reference.unavailable);
        for (actual, expected) in fit
            .long_run_covariance
            .iter()
            .zip(&reference.long_run_covariance)
        {
            close(actual, expected);
        }
    }
}

#[test]
fn matches_r_stats_and_direct_kernel_matrices() {
    // R 4.6.1 stats, plot=FALSE, lag.max=4 for acf, pacf and ccf(y, x).
    // Box.test(y, lag=4, type="Ljung-Box", fitdf=1).
    let y = [4., 3., 2., 8., -2., 1., 6., 5., 1., 7., -3., 4.];
    let x = [2., 1., 4., 0., -2., -3., 2., 3., -4., 6., 2., 0.];
    let mut settings = CorrelogramSpec {
        other: Some(x.to_vec()),
        max_lag: 4,
        fit_df: 1,
        bandwidth: 3,
        ..spec()
    };
    let fit = correlogram(&y, &settings).unwrap();
    assert_eq!(fit.n_obs, 12);
    assert_eq!(fit.pair_counts, [12, 11, 10, 9, 8]);
    close(
        &fit.autocovariance,
        &[
            10.5,
            -5.166666666666667,
            -0.5833333333333334,
            1.1666666666666667,
            -1.,
        ],
    );
    close(
        &fit.acf,
        &[
            1.,
            -0.49206349206349204,
            -0.05555555555555555,
            0.1111111111111111,
            -0.09523809523809523,
        ],
    );
    close(
        &fit.pacf,
        &[
            1.,
            -0.492063492063492,
            -0.392785904255319,
            -0.18759532282664,
            -0.213739735814463,
        ],
    );
    let cross = fit.cross_correlation.unwrap();
    close(
        &cross,
        &[
            0.205635424535863,
            0.250305292038035,
            -0.310378562127163,
            -0.000770170129347791,
            0.425133911399986,
            -0.342725707559771,
            0.0916502453923882,
            -0.138630623282604,
            -0.114755349272822,
        ],
    );
    assert_eq!(fit.df, 3);
    assert!(fit.unavailable.is_none());
    close(
        &[fit.ljung_box.unwrap(), fit.p_value.unwrap()],
        &[4.17071241515686, 0.243610534290642],
    );

    // Independent dense R calculation, z=scale(cbind(y,x), scale=FALSE),
    // u=abs(outer(1:12,1:12,"-"))/4, crossprod(z, K(u) %*% z)/12.
    close(&fit.long_run_covariance[0], &[2.75, 0.776041666666667]);
    close(
        &fit.long_run_covariance[1],
        &[0.776041666666667, 4.05613425925926],
    );
    settings.kernel = HacKernel::Parzen;
    let parzen = correlogram(&y, &settings).unwrap();
    close(
        &parzen.long_run_covariance[0],
        &[2.85416666666667, 1.14561631944444],
    );
    close(
        &parzen.long_run_covariance[1],
        &[1.14561631944444, 4.51714409722222],
    );

    settings.other = Some(y.to_vec());
    let swapped = correlogram(&x, &settings).unwrap();
    let reversed: Vec<_> = cross.into_iter().rev().collect();
    close(&swapped.cross_correlation.unwrap(), &reversed);
}

#[test]
fn white_noise_moments_and_offsets() {
    // Centered sequence with no lag-one or lag-two products.
    let fit = correlogram(&[1., 0., 0., -1.], &spec()).unwrap();
    assert_eq!(fit.autocovariance, [0.5, 0., 0.]);
    assert_eq!(fit.acf, [1., 0., 0.]);
    assert_eq!(fit.pacf, fit.acf);
    assert_eq!(fit.ljung_box, Some(0.));
    assert_eq!(fit.p_value, Some(1.));
    assert_eq!(fit.long_run_covariance, [vec![0.5]]);
    assert!(fit.cross_correlation.is_none());
    let level = 1e15;
    assert_eq!(
        fit,
        correlogram(&[level + 1., level, level, level - 1.], &spec()).unwrap()
    );
}

#[test]
fn bandwidth_zero_matches_uncentered_hc0_meat_per_observation() {
    let settings = CorrelogramSpec {
        other: Some(vec![0., 1., 2., 3.]),
        bandwidth: 0,
        demean: false,
        ..spec()
    };
    let fit = correlogram(&[1., -1., 3., 2.], &settings).unwrap();
    close(&fit.long_run_covariance[0], &[3.75, 2.75]);
    close(&fit.long_run_covariance[1], &[2.75, 3.5]);
}

#[test]
fn exact_calendar_pairs_survive_shuffle_and_gaps_disable_inference() {
    let mut settings = CorrelogramSpec {
        periods: Some(vec![4, 1, 2, 5]),
        max_lag: 3,
        demean: false,
        ..spec()
    };
    let fit = correlogram(&[3., 1., 2., 4.], &settings).unwrap();
    assert_eq!(fit.pair_counts, [4, 2, 1, 2]);
    close(&fit.autocovariance, &[7.5, 3.5, 1.5, 2.75]);
    close(&fit.long_run_covariance[0], &[13.166666666666668]);
    assert!(fit.ljung_box.is_none() && fit.p_value.is_none() && fit.unavailable.is_some());
    settings.periods = Some(vec![-2, -1, 1, 2]);
    assert_eq!(fit, correlogram(&[1., 2., 3., 4.], &settings).unwrap());
    settings.periods = Some(vec![i32::MIN, -10, 10, i32::MAX]);
    let sparse = correlogram(&[1., 2., 3., 4.], &settings).unwrap();
    assert_eq!(sparse.pair_counts, [4, 0, 0, 0]);
    assert_eq!(sparse.acf, [1., 0., 0., 0.]);
}

#[test]
fn hac_can_extend_beyond_the_reported_order() {
    let settings = CorrelogramSpec {
        bandwidth: 3,
        ..spec()
    };
    let fit = correlogram(&[1., 0., 0., -1.], &settings).unwrap();
    assert_eq!(fit.acf.len(), 3);
    close(&fit.long_run_covariance[0], &[0.375]);
}

#[test]
fn checked_upper_tail_does_not_cancel_to_zero() {
    let y: Vec<_> = (0..100).map(|i| f64::from(i % 2)).collect();
    let fit = correlogram(&y, &spec()).unwrap();
    // At two degrees of freedom the upper tail is exp(-Q/2).
    assert!((fit.ljung_box.unwrap() - 200.94).abs() < 1e-11);
    assert!((fit.p_value.unwrap() - 2.3250559231970073e-44).abs() < 2.325055923197007e-56);
}

#[test]
fn invalid_dates_lengths_moments_and_orders_fail_before_estimation() {
    let y = [1., 2., 3., 4.];
    for settings in [
        CorrelogramSpec {
            max_lag: 0,
            ..spec()
        },
        CorrelogramSpec {
            max_lag: usize::MAX,
            ..spec()
        },
        CorrelogramSpec {
            fit_df: 2,
            ..spec()
        },
        CorrelogramSpec {
            bandwidth: 4,
            ..spec()
        },
        CorrelogramSpec {
            periods: Some(vec![1, 2]),
            ..spec()
        },
        CorrelogramSpec {
            periods: Some(vec![1, 2, 1, 4]),
            ..spec()
        },
        CorrelogramSpec {
            other: Some(vec![1.]),
            ..spec()
        },
        CorrelogramSpec {
            other: Some(vec![0.; 4]),
            ..spec()
        },
        CorrelogramSpec {
            other: Some(vec![f64::NAN; 4]),
            ..spec()
        },
    ] {
        assert!(matches!(
            correlogram(&y, &settings),
            Err(Error::Validation(_))
        ));
    }
    assert!(correlogram(&[], &spec()).is_err());
    assert!(correlogram(&[3.; 4], &spec()).is_err());
    assert!(correlogram(&[1., 0., f64::INFINITY], &spec()).is_err());
    assert!(correlogram(&[1e200, 0., -1e200], &spec()).is_err());
    assert!(correlogram(&[1e-200, 0., -1e-200], &spec()).is_err());
    let large = CorrelogramSpec {
        max_lag: 40_000,
        ..spec()
    };
    assert!(correlogram(&vec![0.; 40_001], &large).is_err());
}

#[test]
fn calendar_gap_and_consecutive_rows_are_distinct_information_sets() {
    // R stats::acf, Box.test and dense kernel matrices, see 2026-12-29-inference.md and hac_windows.R.
    let y = [1., 3., 5., 8., 2., 9., 4.];
    for (kernel, consecutive, dated) in [
        (
            HacKernel::Bartlett,
            [4.817784256559768, 1.9744897959183676, 3.2142857142857144],
            [4.446064139941691, 1.9336734693877553, 3.0714285714285716],
        ),
        (
            HacKernel::TukeyHanning,
            [4.57927936277351, 2.352776671759101, 3.539739227578861],
            [4.0499648732991975, 2.400720394308438, 3.101015254455221],
        ),
        (
            HacKernel::QuadraticSpectral,
            [4.315016394538223, 2.523487117570883, 2.8598788319819684],
            [4.2822760156895665, 2.840716638522222, 2.867787356842096],
        ),
        (
            HacKernel::Parzen,
            [4.863520408163266, 1.7838010204081631, 3.6160714285714284],
            [5.348396501457727, 1.3692602040816324, 3.2767857142857144],
        ),
    ] {
        let mut config = CorrelogramSpec {
            other: Some(vec![4., 0., 2., 1., 6., 3., 5.]),
            max_lag: 3,
            fit_df: 1,
            bandwidth: 3,
            kernel,
            ..spec()
        };
        let rows = correlogram(&y, &config).unwrap();
        assert_eq!(rows.pair_counts, [7, 6, 5, 4]);
        close(
            &rows.acf,
            &[
                1.,
                -0.303951367781155,
                0.16071428571428573,
                -0.15387537993920966,
            ],
        );
        close(&[rows.ljung_box.unwrap()], &[1.6684266980049145]);
        close(&rows.long_run_covariance[0], &consecutive[..2]);
        close(&rows.long_run_covariance[1], &consecutive[1..]);
        config.periods = Some(vec![1, 2, 3, 4, 5, 7, 8]);
        let calendar = correlogram(&y, &config).unwrap();
        assert_eq!(calendar.pair_counts, [7, 5, 4, 4]);
        close(
            &calendar.acf,
            &[
                1.,
                -0.09194528875379938,
                -0.36132218844984804,
                0.15729483282674778,
            ],
        );
        assert_eq!(calendar.ljung_box, None);
        assert_eq!(calendar.p_value, None);
        close(&calendar.long_run_covariance[0], &dated[..2]);
        close(&calendar.long_run_covariance[1], &dated[1..]);
    }
}
