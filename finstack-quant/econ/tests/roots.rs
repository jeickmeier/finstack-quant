//! Unit root tests separate the ADF and KPSS null hypotheses and compare lag orders over a
//! common effective sample.
//! Fixed arch, R and independent Monte Carlo references in reference/roots.md.

use finstack_quant_econ::{
    AdfRegression, RootLagSearch, RootMethod, RootNull, RootShift, RootSpec, RootTail, unit_root,
};

fn spec(method: RootMethod) -> RootSpec {
    RootSpec {
        y: vec![
            2., 1., 3., 2., 4., 5., 3., 4., 2., 5., 4., 7., 8., 8., 3., 6., 2., 1., 3., 1., 3., 6.,
            4., 2.,
        ],
        periods: None,
        method,
        regression: AdfRegression::Constant,
        lags: 1,
        lag_search: None,
        bandwidth: None,
        season: None,
        seasonal_dummies: None,
        breaks: None,
        shift: None,
        trim: None,
        frequency: None,
        max_frequency: None,
        simulations: 39,
        seed: 107,
        level: 0.05,
    }
}

fn close(value: f64, reference: f64, tolerance: f64) {
    assert!(
        (value - reference).abs() <= tolerance,
        "{value} differs from {reference}"
    );
}

#[test]
fn adf_and_kpss_retain_opposite_nulls_and_effective_dates() {
    let adf = unit_root(&spec(RootMethod::Adf)).unwrap();
    assert_eq!(adf.null, RootNull::UnitRoot);
    assert_eq!(adf.tests[0].tail, RootTail::Left);
    assert_eq!((adf.first_period, adf.last_period, adf.n_obs), (2, 23, 22));
    close(adf.tests[0].statistic, -2.332752699204124, 2e-12);
    let kpss = unit_root(&RootSpec {
        lags: 0,
        bandwidth: Some(2),
        regression: AdfRegression::Trend,
        ..spec(RootMethod::Kpss)
    })
    .unwrap();
    assert_eq!(kpss.null, RootNull::Stationarity);
    assert_eq!(kpss.tests[0].tail, RootTail::Right);
    assert_eq!(kpss.first_period, 0);
    close(kpss.tests[0].statistic, 0.1318078942850803, 2e-12);
}

#[test]
fn common_window_lag_search_matches_r_scores_and_arch_refits() {
    for (search, order, statistic, scores) in [
        (
            RootLagSearch::Aic,
            1,
            -0.7284287458899372,
            [
                0.1359178116116055,
                0.,
                1.880657535983005,
                3.6070946749368034,
                5.35701139965343,
            ],
        ),
        (
            RootLagSearch::Bic,
            0,
            -1.2893674859611994,
            [
                0.,
                0.8085211675548294,
                3.633617682704269,
                6.304493800824517,
                8.998849504707579,
            ],
        ),
    ] {
        let fit = unit_root(&RootSpec {
            lags: 4,
            lag_search: Some(search),
            regression: AdfRegression::None,
            ..spec(RootMethod::Adf)
        })
        .unwrap();
        assert_eq!(fit.lags, order);
        assert_eq!(fit.lag_scores.len(), 5);
        for (value, reference) in fit.lag_scores.iter().zip(scores) {
            close(*value, reference, 2e-11);
        }
        close(fit.tests[0].statistic, statistic, 2e-12);
    }
}

#[test]
fn phillips_perron_matches_arch_and_r_null_simulation() {
    let mut s = RootSpec {
        lags: 0,
        bandwidth: Some(2),
        simulations: 9999,
        ..spec(RootMethod::PhillipsPerron)
    };
    let fit = unit_root(&s).unwrap();
    assert_eq!(fit.n_obs, 23);
    assert_eq!(fit.tests.len(), 2);
    let tau = &fit.tests[0];
    let rho = &fit.tests[1];
    close(tau.statistic, -3.02977858983714, 2e-12);
    close(rho.statistic, -13.866948749973574, 2e-12);
    close(tau.p_value, 0.04955, 0.015);
    close(rho.p_value, 0.02745, 0.012);
    close(tau.critical_value, -3.025954314872207, 0.20);
    close(rho.critical_value, -12.21447922988795, 1.1);
    assert!(rho.reject);
    s.y = vec![2., 1., 3., 2., 4., 5., 3., 4., 2., 5., 4., 7.];
    s.simulations = 39;
    let host = unit_root(&s).unwrap();
    close(host.tests[0].statistic, -1.6822140550780356, 2e-12);
    close(host.tests[1].statistic, -7.463144886868937, 2e-12);
}

#[test]
fn gls_point_optimal_and_modified_tests_match_independent_quasi_differencing() {
    for (regression, df, ers, ng) in [
        (
            AdfRegression::Constant,
            -2.1261322182022675,
            3.888726322125928,
            [
                -7.112938604201659,
                -1.8653680321473498,
                0.2622499835785824,
                3.5212793392801998,
            ],
        ),
        (
            AdfRegression::Trend,
            -2.2442699866621743,
            12.22238446166973,
            [
                -7.67304639085567,
                -1.9050531800780737,
                0.2482785953631683,
                12.017768150235595,
            ],
        ),
    ] {
        let run = |method| {
            unit_root(&RootSpec {
                regression,
                ..spec(method)
            })
            .unwrap()
        };
        close(run(RootMethod::DfGls).tests[0].statistic, df, 2e-12);
        close(run(RootMethod::Ers).tests[0].statistic, ers, 2e-11);
        let fit = run(RootMethod::NgPerron);
        assert_eq!(fit.tests.len(), 4);
        for ((test, name), value) in fit
            .tests
            .iter()
            .zip(["mz_alpha", "mz_t", "msb", "mpt"])
            .zip(ng)
        {
            assert_eq!(test.name, name);
            assert_eq!(test.tail, RootTail::Left);
            close(test.statistic, value, 2e-11);
        }
    }
}

#[test]
fn quarterly_hegy_matches_r_lag_polynomials_and_nested_f_tests() {
    let fit = unit_root(&RootSpec {
        season: Some(4),
        ..spec(RootMethod::Hegy)
    })
    .unwrap();
    assert_eq!(fit.null, RootNull::SeasonalUnitRoots);
    assert_eq!(fit.first_period, 5);
    assert_eq!(fit.tests.len(), 5);
    for (test, (name, reference, tail)) in fit.tests.iter().zip([
        ("t_zero", -2.3226323784825293, RootTail::Left),
        ("f_harmonic_1", 5.676125525425743, RootTail::Right),
        ("t_nyquist", -1.5550990680194132, RootTail::Left),
        ("f_seasonal", 4.812593713224668, RootTail::Right),
        ("f_all", 5.853604968701259, RootTail::Right),
    ]) {
        assert_eq!(test.name, name);
        assert_eq!(test.tail, tail);
        close(test.statistic, reference, 2e-11);
    }
}

#[test]
fn seasonal_dummies_and_trend_match_r_fourier_restrictions() {
    let monthly = RootSpec {
        y: vec![
            2., 1., 3., 2., 4., 5., 3., 4., 2., 5., 4., 7., 8., 8., 3., 6., 2., 1., 3., 1., 3., 6.,
            4., 2., 7., 5., 9., 11., 13., 5., 3., 2., 0., 4., 2., 7., 1., 8., 5., 3., 1., 9., 2.,
            0., 1., 3., 4., 6.,
        ],
        season: Some(12),
        seasonal_dummies: Some(true),
        regression: AdfRegression::Trend,
        ..spec(RootMethod::Hegy)
    };
    let fit = unit_root(&monthly).unwrap();
    assert_eq!(fit.first_period, 13);
    assert_eq!(fit.tests.len(), 9);
    for (test, reference) in fit.tests.iter().zip([
        -0.7140137272574366,
        3.108176978734578,
        2.800470125722426,
        3.628348105410006,
        2.960516658365979,
        6.597168810117473,
        -3.4723834404451632,
        4.875344268244902,
        4.907623376153996,
    ]) {
        close(test.statistic, reference, 2e-10);
    }
    let odd = unit_root(&RootSpec {
        season: Some(3),
        ..monthly
    })
    .unwrap();
    assert_eq!(odd.tests.len(), 4);
    close(odd.tests[0].statistic, -3.251931532004733, 2e-11);
    close(odd.tests[1].statistic, 15.88932901592745, 2e-11);
    close(odd.tests[3].statistic, 16.90939240641104, 2e-11);
}

#[test]
fn unknown_shift_scans_match_all_admissible_r_partitions() {
    use RootMethod::*;
    use RootShift::*;
    for (method, count, shift, dates, value) in [
        (
            ZivotAndrews,
            None,
            Some(Level),
            vec![2006],
            -4.229991001167154,
        ),
        (
            ZivotAndrews,
            None,
            Some(Both),
            vec![2006],
            -3.9761451304815423,
        ),
        (
            TwoBreakAdf,
            None,
            Some(Level),
            vec![2001, 2006],
            -5.07420059825554,
        ),
        (
            TwoBreakAdf,
            None,
            Some(Slope),
            vec![2004, 2009],
            -4.18779973497015,
        ),
        (
            TwoBreakAdf,
            None,
            Some(Both),
            vec![2001, 2006],
            -4.52332499733722,
        ),
        (MinimumLm, Some(0), None, vec![], -2.332752699204124),
        (
            MinimumLm,
            Some(1),
            Some(Level),
            vec![2006],
            -3.17352202325719,
        ),
        (
            MinimumLm,
            Some(1),
            Some(Slope),
            vec![2000],
            -2.7410390979978,
        ),
        (
            MinimumLm,
            Some(2),
            Some(Both),
            vec![2001, 2007],
            -4.26077161940728,
        ),
    ] {
        let fit = unit_root(&RootSpec {
            periods: Some(vec![
                1990, 1991, 1992, 1993, 1994, 1995, 1996, 1997, 1998, 1999, 2000, 2001, 2002, 2003,
                2004, 2005, 2006, 2007, 2008, 2009, 2010, 2011, 2012, 2013,
            ]),
            regression: AdfRegression::Trend,
            breaks: count,
            shift,
            trim: shift.map(|_| 0.2),
            ..spec(method)
        })
        .unwrap();
        assert_eq!(fit.break_periods, dates);
        assert_eq!((fit.first_period, fit.last_period), (1992, 2013));
        close(fit.tests[0].statistic, value, 2e-11);
    }
}

#[test]
fn fourier_search_refits_the_minimum_rss_frequency() {
    let adf = unit_root(&RootSpec {
        max_frequency: Some(4),
        regression: AdfRegression::Trend,
        ..spec(RootMethod::FourierAdf)
    })
    .unwrap();
    assert_eq!(adf.frequency, Some(3));
    close(adf.tests[0].statistic, -1.6743724795982615, 2e-11);
    close(adf.tests[1].statistic, 2.823154165314355, 2e-11);
    assert_eq!(adf.tests[1].tail, RootTail::Right);
    let stationarity = RootSpec {
        lags: 0,
        bandwidth: Some(2),
        max_frequency: Some(4),
        ..spec(RootMethod::FourierKpss)
    };
    let kpss = unit_root(&stationarity).unwrap();
    assert_eq!(kpss.frequency, Some(3));
    assert_eq!(kpss.tests[0].tail, RootTail::Right);
    close(kpss.tests[0].statistic, 0.1703699007158505, 2e-12);
    close(kpss.tests[1].statistic, 4.374229329561552, 2e-11);
    let fixed = unit_root(&RootSpec {
        max_frequency: None,
        frequency: Some(1),
        ..stationarity
    })
    .unwrap();
    close(fixed.tests[0].statistic, 0.07300764259386999, 2e-12);
}

#[test]
fn calibrated_rejection_counts_stay_in_predeclared_binomial_intervals() {
    // Each row is a fixed seed and three complete independent-reference
    // samples. Only production code computes and decides the tests.
    let mut counts = [0usize; 5];
    let data = include_str!("data/roots.csv");
    assert_eq!(data.lines().count(), 100);
    for line in data.lines() {
        let mut fields = line.split(',');
        let seed = fields.next().unwrap().parse::<u32>().unwrap();
        let rows: Vec<f64> = fields.map(|field| field.parse::<f64>().unwrap()).collect();
        assert_eq!(rows.len(), 48);
        let trials = [
            RootSpec {
                y: rows[..16].to_vec(),
                lags: 0,
                bandwidth: Some(1),
                ..spec(RootMethod::Kpss)
            },
            RootSpec {
                y: rows[16..32].to_vec(),
                lags: 0,
                bandwidth: Some(1),
                ..spec(RootMethod::PhillipsPerron)
            },
            RootSpec {
                y: rows[16..32].to_vec(),
                lags: 2,
                lag_search: Some(RootLagSearch::Bic),
                ..spec(RootMethod::Adf)
            },
            RootSpec {
                y: rows[32..].to_vec(),
                season: Some(4),
                lags: 0,
                ..spec(RootMethod::Hegy)
            },
            RootSpec {
                y: rows[16..32].to_vec(),
                max_frequency: Some(2),
                ..spec(RootMethod::FourierAdf)
            },
        ];
        for (count, trial) in counts.iter_mut().zip(trials) {
            let fit = unit_root(&RootSpec {
                seed,
                level: 0.1,
                ..trial
            })
            .unwrap();
            if fit.tests[0].reject {
                *count += 1;
            }
        }
    }
    for count in counts {
        assert!((1..=23).contains(&count), "{counts:?}");
    }
}

#[test]
fn plus_one_calibration_preserves_the_finite_probability_grid() {
    let mut request = RootSpec {
        y: vec![1., -1., 1., -1., 1., -1., 1., -1., 1., -1., 1., -0.99],
        lags: 0,
        level: 0.025,
        ..spec(RootMethod::Adf)
    };
    let lower = unit_root(&request).unwrap();
    close(lower.tests[0].statistic, -2169.9771469261627, 2e-7);
    assert_eq!(lower.tests[0].exceedances, 0);
    close(lower.tests[0].p_value, 0.025, 0.);
    assert!(lower.tests[0].reject);
    request.y = vec![
        1., 2., 4., 8., 16., 32., 64., 128., 256., 512., 1024., 2047.,
    ];
    let upper = unit_root(&request).unwrap();
    close(upper.tests[0].statistic, 6462.265937248921, 2e-7);
    assert_eq!(upper.tests[0].exceedances, 39);
    close(upper.tests[0].p_value, 1., 0.);
    assert!(!upper.tests[0].reject);
}

#[test]
fn rejects_impossible_lags_trimming_dates_calibration_and_aliases() {
    use RootMethod::*;
    for trial in [
        RootSpec {
            lags: usize::MAX,
            ..spec(Adf)
        },
        RootSpec {
            simulations: usize::MAX,
            ..spec(Adf)
        },
        RootSpec {
            lags: 0,
            bandwidth: Some(24),
            ..spec(PhillipsPerron)
        },
        RootSpec {
            simulations: 9,
            ..spec(Adf)
        },
        RootSpec {
            y: vec![1., 2., 3., 4., 5., 6.],
            periods: Some(vec![1, 2, 3, 4, 5, 7]),
            ..spec(Adf)
        },
        RootSpec {
            regression: AdfRegression::Trend,
            trim: Some(0.4),
            shift: Some(RootShift::Both),
            ..spec(TwoBreakAdf)
        },
        RootSpec {
            regression: AdfRegression::Trend,
            breaks: Some(3),
            shift: Some(RootShift::Level),
            ..spec(MinimumLm)
        },
        RootSpec {
            frequency: Some(12),
            ..spec(FourierAdf)
        },
        RootSpec {
            season: Some(4),
            seasonal_dummies: Some(true),
            regression: AdfRegression::None,
            ..spec(Hegy)
        },
        RootSpec {
            y: vec![1.; 24],
            ..spec(DfGls)
        },
    ] {
        assert!(unit_root(&trial).is_err());
    }
}
