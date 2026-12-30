//! Seasonal adjustment tests check reconstruction on the requested scale after accounting
//! for calendar effects.
//! Independent R and Gregorian calendar controls documented in reference/seasonal.md.

use finstack_quant_econ::{
    SarimaCriterion, SarimaDifferencing, SarimaFixed, SarimaMethod, SarimaOrder, SarimaSearch,
    SarimaTerm, SeasonalCalendar, SeasonalDetection, SeasonalIntervention, SeasonalKind,
    SeasonalMethod, SeasonalReconstructionSpec, SeasonalScale, SeasonalSpec, SeasonalTransform,
    X11Spec, seasonal_adjustment, seasonal_reconstruction,
};

fn close(value: f64, target: f64, tol: f64) {
    assert!(
        (value - target).abs() <= tol,
        "{value} differs from {target}"
    );
}

fn quarterly() -> SeasonalSpec {
    SeasonalSpec {
        y: vec![
            12., 15., 17., 14., 14., 17., 20., 16., 15., 19., 22., 18., 17., 20., 24., 19., 18.,
            23., 26., 21., 20., 25., 28., 23.,
        ],
        period: 4,
        start_year: 2018,
        start_period: 1,
        method: SeasonalMethod::X11,
        transform: SeasonalTransform::Additive,
        orders: vec![SarimaOrder {
            p: 0,
            d: 0,
            q: 0,
            seasonal_p: 0,
            seasonal_d: 1,
            seasonal_q: 0,
        }],
        estimation: SarimaMethod::Css,
        term: SarimaTerm::None,
        search: SarimaSearch::Grid,
        criterion: SarimaCriterion::Aic,
        fixed: Some(SarimaFixed {
            ar: vec![],
            ma: vec![],
            seasonal_ar: vec![],
            seasonal_ma: vec![],
            regression: vec![],
            constant: 0.,
            variance: 1.,
        }),
        interventions: vec![],
        calendar: None,
        detect: None,
        x11: None,
        differencing: None,
        horizon: 2,
        revise: false,
    }
}

#[test]
fn reconstruction_uses_the_requested_scale_and_removes_calendar_effects() {
    let mut s = SeasonalReconstructionSpec {
        scale: SeasonalScale::Additive,
        trend: vec![20.],
        seasonal: vec![4.],
        irregular: vec![-1.],
        calendar: None,
    };
    let c = seasonal_reconstruction(&s).unwrap();
    close(c.original[0], 23., 1e-14);
    close(c.adjusted[0], 19., 1e-14);
    s.scale = SeasonalScale::Multiplicative;
    assert!(seasonal_reconstruction(&s).is_err());
    s.irregular = vec![0.75];
    s.calendar = Some(vec![0.5]);
    let c = seasonal_reconstruction(&s).unwrap();
    close(c.original[0], 30., 1e-14);
    close(c.adjusted[0], 15., 1e-14);
    s.calendar = Some(vec![]);
    assert!(seasonal_reconstruction(&s).is_err());
}

#[test]
fn quarterly_filters_and_endpoint_revisions_match_r() {
    let fit = seasonal_adjustment(&SeasonalSpec {
        revise: true,
        fixed: None,
        ..quarterly()
    })
    .unwrap();
    assert_eq!(fit.method, Some(SeasonalMethod::X11));
    assert_eq!(fit.backcasts, [17., 14.]);
    assert_eq!(fit.forecasts, [20., 25.]);
    let c = fit.components.unwrap();
    close(c.trend[0], 14.57800625965167, 2e-12);
    close(c.seasonal[8], -2.613140368023181, 2e-12);
    close(c.irregular[19], -0.20088805683074895, 2e-12);
    close(c.adjusted[23], 24.21404479490417, 2e-12);
    close(c.original[23], 23., 2e-12);
    let r = fit.revision.unwrap();
    assert_eq!(r.start, 16);
    assert_eq!(r.previous.len(), 4);
    close(r.difference[0], -0.14017013079513063, 2e-12);
    close(r.difference[3], 0.144_048_659_673_661_2, 2e-12);
}

#[test]
fn log_filters_and_transformation_comparison_include_the_jacobian() {
    let mut s = SeasonalSpec {
        transform: SeasonalTransform::Log,
        fixed: None,
        ..quarterly()
    };
    let fit = seasonal_adjustment(&s).unwrap();
    let c = fit.components.unwrap();
    assert_eq!(c.scale, SeasonalScale::Multiplicative);
    // Corrected D12 and D13 in reference/seasonal.R and Census X-13.
    close(c.trend[0], 13.730_382_137_344_9, 2e-12);
    close(c.trend[23], 23.73668232156196, 2e-12);
    close(c.seasonal[8], 0.861502244776816, 2e-12);
    close(c.irregular[19], 1.000415050547324, 2e-12);
    close(c.adjusted[23], 24.17729296390681, 2e-12);
    close(c.original[23], 23., 2e-12);
    s.transform = SeasonalTransform::Auto;
    let fit = seasonal_adjustment(&s).unwrap();
    assert_eq!(fit.transform, SeasonalTransform::Additive);
    close(
        fit.choices[0].log_likelihood.unwrap(),
        -41.98853619544946,
        2e-11,
    );
    close(
        fit.choices[1].log_likelihood.unwrap(),
        -43.27900994994752,
        2e-11,
    );
    s.y[2] = 0.;
    assert!(
        seasonal_adjustment(&s).unwrap().choices[1]
            .diagnostic
            .is_some()
    );
    s.transform = SeasonalTransform::Log;
    assert!(seasonal_adjustment(&s).is_err());
}

#[test]
fn canonical_airline_signals_match_frequency_grid_and_stacked_equations() {
    let mut s = quarterly();
    s.method = SeasonalMethod::Seats;
    s.orders[0].d = 1;
    s.orders[0].q = 1;
    s.orders[0].seasonal_q = 1;
    let fixed = s.fixed.as_mut().unwrap();
    fixed.ma = vec![-0.5];
    fixed.seasonal_ma = vec![-0.6];
    let fit = seasonal_adjustment(&s).unwrap();
    assert_eq!(fit.method, Some(SeasonalMethod::Seats));
    let c = fit.components.unwrap();
    close(c.trend[0], 13.96130418183117, 2e-9);
    close(c.seasonal[8], -2.514297579729017, 2e-9);
    close(c.irregular[19], -0.1338619462561822, 2e-9);
    close(c.adjusted[23], 24.62388808167478, 2e-9);
    close(c.original[23], 23., 2e-12);
    s.orders[0].seasonal_d = 0;
    let fit = seasonal_adjustment(&s).unwrap();
    assert_eq!(fit.requested, SeasonalMethod::Seats);
    assert!(fit.method.is_none());
    assert!(fit.components.is_none());
    assert!(fit.diagnostic.unwrap().contains("SEATS"));
}

#[test]
fn monthly_trading_days_easter_leap_and_dated_interventions_are_separable() {
    assert_eq!(
        finstack_quant_core::dates::easter_monday(2024)
            .unwrap()
            .ordinal(),
        92
    );
    let mut s = SeasonalSpec {
        start_year: 2021,
        period: 12,
        y: vec![100.; 48],
        calendar: Some(SeasonalCalendar {
            trading_days: true,
            leap_year: true,
            easter_days: Some(8),
        }),
        interventions: vec![
            SeasonalIntervention {
                year: 2024,
                period: 5,
                kind: SeasonalKind::AdditiveOutlier,
                decay: None,
            },
            SeasonalIntervention {
                year: 2024,
                period: 6,
                kind: SeasonalKind::LevelShift,
                decay: None,
            },
            SeasonalIntervention {
                year: 2024,
                period: 7,
                kind: SeasonalKind::TemporaryChange,
                decay: Some(0.5),
            },
        ],
        ..quarterly()
    };
    s.fixed.as_mut().unwrap().regression = vec![1., 2., 3., 4., 5., 6., 2., 8., 10., 8., 6.];
    let fit = seasonal_adjustment(&s).unwrap();
    assert_eq!(fit.regressors.len(), 11);
    close(fit.preadjusted[0], 110., 1e-12);
    close(fit.preadjusted[1], 100.5, 1e-12);
    close(fit.preadjusted[2], 92.056, 1e-12);
    close(fit.preadjusted[37], 94.5, 1e-12);
    close(fit.preadjusted[38], 105.056, 1e-12);
    close(fit.preadjusted[39], 101.944, 1e-12);
    close(fit.preadjusted[40], 78., 1e-12);
    close(fit.preadjusted[41], 107., 1e-12);
    close(fit.preadjusted[42], 80., 1e-12);
    close(fit.preadjusted[43], 74., 1e-12);
    let c = fit.components.unwrap();
    close(c.original[42], 100., 2e-12);
    close(c.calendar[42], 6., 2e-12);
    s.interventions[2].decay = Some(1.);
    assert!(seasonal_adjustment(&s).is_err());
}

#[test]
fn automatic_interventions_select_the_known_dates_and_refit_their_slopes() {
    for (kind, y, expected) in [
        (
            SeasonalKind::AdditiveOutlier,
            vec![
                -1., 0., 0., 1., 1., 0., -1., 0., 32., 1., 0., -1., 0., 1., -1., 0., 1., 0., 0.,
                -1., 0., -1., 0., 1.,
            ],
            32.,
        ),
        (
            SeasonalKind::LevelShift,
            vec![
                -1., 0., 0., 1., 1., 0., -1., 0., 32., 33., 32., 31., 32., 33., 31., 32., 33., 32.,
                32., 31., 32., 31., 32., 33.,
            ],
            32.,
        ),
        (
            SeasonalKind::TemporaryChange,
            vec![
                -1.,
                0.,
                0.,
                1.,
                1.,
                0.,
                -1.,
                0.,
                32.,
                17.,
                8.,
                3.,
                2.,
                2.,
                -0.5,
                0.25,
                1.125,
                0.0625,
                0.03125,
                -0.984375,
                0.0078125,
                -0.99609375,
                0.001953125,
                1.0009765625,
            ],
            32.29546356208051,
        ),
    ] {
        let mut s = SeasonalSpec {
            y,
            fixed: None,
            detect: Some(SeasonalDetection {
                threshold: 3.5,
                limit: 1,
                decay: 0.5,
            }),
            ..quarterly()
        };
        s.orders[0].seasonal_d = 0;
        let fit = seasonal_adjustment(&s).unwrap();
        let event = fit.interventions[0];
        assert_eq!((event.year, event.period, event.kind), (2020, 1, kind));
        close(fit.model.regression[0], expected, 1e-10);
    }
}

#[test]
fn automatic_airline_subset_search_matches_r_exact_likelihood() {
    let s = SeasonalSpec {
        orders: vec![],
        fixed: None,
        estimation: SarimaMethod::Exact,
        y: vec![
            20., 25., 28., 23., 20., 24.04, 26.94, 22.57, 17.48, 21.72, 23.62, 19.04, 14.91, 18.12,
            19.76, 14.62, 10.69, 15.22, 16.78, 10.91, 5.57, 10.21, 12.59, 7.61, 2.36, 6.94, 11.35,
            5.25, -0.02, 4.54, 6.75, 2.34, -2.44, 0.8, 4.01, -1.1, -7.52, -4.28, -1.45, -7.7,
            -13.01, -9.23, -8.24, -12.84, -19.29,
        ],
        ..quarterly()
    };
    let fit = seasonal_adjustment(&s).unwrap();
    assert_eq!(fit.model.candidates.len(), 4);
    assert_eq!((fit.model.order.q, fit.model.order.seasonal_q), (0, 1));
    // R arima on the stationary differences, in grid traversal order.
    for (candidate, aic) in fit.model.candidates.iter().zip([
        111.59478913860866,
        110.10594184626031,
        117.14723220256158,
        119.8263659083596,
    ]) {
        close(candidate.score.unwrap(), aic, 2e-5);
    }
    // Independent dense Toeplitz likelihood on the same 40 differences.
    close(fit.model.seasonal_ma[0], -0.6660445513733579, 2e-5);
    close(fit.model.aic, 110.1059418462516, 2e-5);
}

#[test]
fn rejects_bad_clock_calendar_dimensions_or_controls() {
    let s = quarterly();
    assert!(
        seasonal_adjustment(&SeasonalSpec {
            period: usize::MAX,
            ..s.clone()
        })
        .is_err()
    );
    assert!(
        seasonal_adjustment(&SeasonalSpec {
            start_period: 5,
            ..s.clone()
        })
        .is_err()
    );
    assert!(
        seasonal_adjustment(&SeasonalSpec {
            horizon: 0,
            ..s.clone()
        })
        .is_err()
    );
    assert!(
        seasonal_adjustment(&SeasonalSpec {
            calendar: Some(SeasonalCalendar {
                trading_days: false,
                leap_year: false,
                easter_days: Some(26)
            }),
            ..s.clone()
        })
        .is_err()
    );
    assert!(
        seasonal_adjustment(&SeasonalSpec {
            y: vec![1.; 15],
            ..s
        })
        .is_err()
    );
}

fn monthly() -> SeasonalSpec {
    SeasonalSpec {
        period: 12,
        y: vec![
            24., 21., 25., 30., 28., 29., 32., 35., 26., 24., 19., 27., 25., 23., 26., 32., 28.,
            30., 33., 34., 29., 26., 21., 30., 27., 25., 27., 34., 31., 33., 36., 38., 32., 28.,
            23., 31., 28., 26., 30., 35., 31., 35., 38., 39., 34., 29., 25., 32.,
        ],
        ..quarterly()
    }
}

#[test]
fn monthly_log_x11_corrects_the_trend_without_changing_adjusted_levels() {
    let fit = seasonal_adjustment(&SeasonalSpec {
        transform: SeasonalTransform::Log,
        ..monthly()
    })
    .unwrap();
    let c = fit.components.unwrap();
    close(c.trend[0], 24.97289275960286, 2e-12);
    close(c.trend[47], 30.34886479920839, 2e-12);
    close(c.irregular[36], 1.044850111968631, 2e-12);
    close(c.adjusted[11], 26.392_916_176_360_9, 2e-12);
    close(c.original[47], 32., 2e-12);
}

#[test]
fn canonical_monthly_signals_recover_endpoints_and_annual_harmonics() {
    let mut s = SeasonalSpec {
        method: SeasonalMethod::Seats,
        ..monthly()
    };
    s.orders[0].d = 1;
    s.orders[0].q = 1;
    s.orders[0].seasonal_q = 1;
    let fixed = s.fixed.as_mut().unwrap();
    fixed.ma = vec![-0.5];
    fixed.seasonal_ma = vec![-0.6];
    let fit = seasonal_adjustment(&s).unwrap();
    let c = fit.components.unwrap();
    close(c.trend[0], 26.18474690562127, 2e-9);
    close(c.seasonal[11], 0.0969470977532628, 2e-9);
    close(c.irregular[36], -0.3319212410225749, 2e-9);
    close(c.adjusted[47], 32.07773228214466, 2e-9);
}

#[test]
fn rejects_negative_canonical_variance_without_substituting_a_filter() {
    let mut s = quarterly();
    s.method = SeasonalMethod::Seats;
    s.orders[0].d = 1;
    s.orders[0].q = 1;
    s.orders[0].seasonal_q = 1;
    let fixed = s.fixed.as_mut().unwrap();
    fixed.ma = vec![-0.4];
    fixed.seasonal_ma = vec![0.8];
    let fit = seasonal_adjustment(&s).unwrap();
    assert!(fit.method.is_none());
    assert!(fit.components.is_none());
    assert!(
        fit.diagnostic
            .unwrap()
            .contains("negative canonical irregular variance")
    );
}

#[test]
fn easter_means_match_census_reference_manual_table_7_30() {
    let mut s = SeasonalSpec {
        start_year: 2021,
        period: 12,
        y: vec![100.; 48],
        calendar: Some(SeasonalCalendar {
            trading_days: false,
            leap_year: false,
            easter_days: Some(8),
        }),
        ..quarterly()
    };
    s.fixed.as_mut().unwrap().regression = vec![1.];
    let c = seasonal_adjustment(&s).unwrap().components.unwrap();
    close(c.calendar[37], 0., 1e-14);
    close(c.calendar[38], 0.618, 1e-14);
    close(c.calendar[39], -0.618, 1e-14);
}

#[test]
fn asymmetric_filters_choose_spans_and_retry_ambiguous_msr() {
    let s = SeasonalSpec {
        x11: Some(X11Spec {
            asymmetric: true,
            trend_span: None,
            seasonal_span: None,
            sigma: None,
        }),
        ..quarterly()
    };
    let fit = seasonal_adjustment(&s).unwrap();
    let d = fit.x11.unwrap();
    assert!(d.asymmetric);
    assert_eq!((d.trend_span, d.seasonal_span), (5, 5));
    close(d.ic_ratio.unwrap(), 0.4746410212921987, 2e-11);
    close(d.msr.unwrap(), 4.618201231124756, 2e-11);
    let c = fit.components.unwrap();
    close(c.trend[0], 14.19579848459007, 2e-11);
    close(c.seasonal[23], -2.505713868164657, 2e-11);
    close(c.adjusted[23], 25.50571386816466, 2e-11);
}

#[test]
fn weighted_filter_restores_the_extreme_to_the_irregular() {
    let s = SeasonalSpec {
        x11: Some(X11Spec {
            asymmetric: true,
            trend_span: None,
            seasonal_span: None,
            sigma: Some([1.5, 2.5]),
        }),
        y: vec![
            12., 15., 17., 14., 14., 17., 20., 16., 15., 19., 22., 18., 17., 20., 24., 19., 18.,
            60., 26., 21., 20., 25., 28., 23., 22., 26., 28., 26., 21., 25., 31., 29., 24., 28.,
            32., 26., 24., 27., 37., 28.,
        ],
        ..quarterly()
    };
    let fit = seasonal_adjustment(&s).unwrap();
    let d = fit.x11.unwrap();
    close(d.weights[15], 0.7742389642153678, 2e-10);
    close(d.weights[17], 0., 2e-12);
    close(d.weights[18], 0.2566649642069603, 2e-10);
    close(d.weights[19], 1., 2e-12);
    close(d.ic_ratio.unwrap(), 0.6590559837371232, 2e-10);
    close(d.msr.unwrap(), 4.676477604797802, 2e-10);
    let c = fit.components.unwrap();
    close(c.trend[17], 27.20715098100743, 2e-10);
    close(c.irregular[17], 31.86136627508619, 2e-10);
    close(c.original[17], 60., 2e-12);
}

#[test]
fn monthly_long_averages_use_all_available_endpoint_observations() {
    let s = SeasonalSpec {
        period: 12,
        x11: Some(X11Spec {
            asymmetric: true,
            trend_span: Some(23),
            seasonal_span: None,
            sigma: None,
        }),
        y: vec![
            24., 21., 25., 30., 28., 29., 32., 35., 26., 24., 19., 27., 25., 23., 26., 32., 28.,
            30., 33., 34., 29., 26., 21., 30., 27., 25., 27., 34., 31., 33., 36., 38., 32., 28.,
            23., 31., 28., 26., 30., 35., 31., 35., 38., 39., 34., 29., 25., 32.,
        ],
        ..quarterly()
    };
    let fit = seasonal_adjustment(&s).unwrap();
    let d = fit.x11.unwrap();
    assert_eq!((d.trend_span, d.seasonal_span), (23, 9));
    assert!(d.ic_ratio.is_none());
    close(d.msr.unwrap(), 11.888674469292713, 2e-10);
    let c = fit.components.unwrap();
    close(c.trend[0], 25.1401645792494, 2e-11);
    close(c.seasonal[11], 0.2537047257042362, 2e-11);
    close(c.irregular[36], -0.6993795996644145, 2e-11);
    close(c.adjusted[47], 29.14367985111844, 2e-11);
}

#[test]
fn seasonal_adjustment_reports_automatic_differencing_and_rejects_conflicting_controls() {
    let mut s = quarterly();
    s.differencing = Some(SarimaDifferencing {
        bandwidth: 0,
        simulations: 39,
        seed: 107,
    });
    s.orders[0].seasonal_d = 0;
    s.orders[0].d = 1;
    assert!(seasonal_adjustment(&s).is_err());
    s.fixed = None;
    let fit = seasonal_adjustment(&s).unwrap();
    assert_eq!(fit.model.order.d, 1);
    close(
        fit.model.ordinary_tests[0].statistic,
        1.598636570866937,
        2e-11,
    );
    s.x11 = Some(X11Spec {
        asymmetric: false,
        trend_span: Some(5),
        seasonal_span: Some(5),
        sigma: Some([2., 1.]),
    });
    assert!(seasonal_adjustment(&s).is_err());
    s.x11 = Some(X11Spec {
        asymmetric: false,
        trend_span: Some(23),
        seasonal_span: None,
        sigma: None,
    });
    assert!(seasonal_adjustment(&s).is_err());
    s.x11 = Some(X11Spec {
        asymmetric: true,
        trend_span: None,
        seasonal_span: Some(11),
        sigma: None,
    });
    assert!(seasonal_adjustment(&s).is_err());
}
