//! Time-series filter checks cover target dating, endpoint loss and the distinction between
//! filtered and smoothed states.
//! Independent offline references, conditioning and tolerances in reference/filters.md.

use finstack_quant_core::Error;
use finstack_quant_econ::{
    AdfRegression, AdfSpec, BaxterKingSpec, BeveridgeNelsonSpec, BoostedHpSpec,
    CorrelatedComponentsSpec, HamiltonSpec, HpStopping, SarimaMethod, baxter_king,
    beveridge_nelson, boosted_hp, correlated_components, hamilton,
};

fn levels() -> Vec<f64> {
    vec![1., 2., 3., 5., 8., 4., 2., 7.]
}

fn close(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (got, want) in actual.iter().zip(expected) {
        assert!((got - want).abs() <= tolerance, "{got} vs {want}");
    }
}

#[test]
fn hamilton_predictors_end_at_origin_and_results_use_target_dates() {
    let mut spec = HamiltonSpec {
        y: levels(),
        periods: Some(vec![-1, 0, 1, 2, 3, 4, 5, 6]),
        horizon: 2,
        lags: 2,
    };
    let fit = hamilton(&spec).unwrap();
    assert_eq!(fit.periods, [2, 3, 4, 5, 6]);
    assert_eq!(fit.lost_start, 3);
    assert_eq!(fit.horizon, 2);
    close(
        &fit.coefficients,
        &[8.079541108986616, -0.9701720841300191, 0.3655831739961758],
        2e-12,
    );
    close(
        &fit.cycle,
        &[
            -1.5047801147227544,
            2.0998087954110916,
            -0.3254302103250483,
            -0.1460803059273433,
            -0.1235181644359461,
        ],
        2e-12,
    );
    spec.periods = Some(vec![0, 1, 2, 3, 5, 6, 7, 8]);
    assert!(matches!(hamilton(&spec), Err(Error::Validation(_))));
    spec.periods = None;
    spec.y = vec![1.; 8];
    assert!(hamilton(&spec).is_err());
    spec.lags = usize::MAX;
    assert!(matches!(hamilton(&spec), Err(Error::Validation(_))));
}

#[test]
fn baxter_king_matches_quadrature_and_drops_both_endpoints() {
    let mut spec = BaxterKingSpec {
        y: levels(),
        periods: None,
        low: 3.,
        high: 8.,
        order: 2,
    };
    let fit = baxter_king(&spec).unwrap();
    assert_eq!((fit.lost_start, fit.lost_end), (2, 2));
    assert_eq!(fit.periods, [2, 3, 4, 5]);
    close(
        &fit.weights,
        &[
            -0.2817597809703872,
            0.06581275464857576,
            0.4318940526436228,
            0.06581275464857576,
            -0.2817597809703872,
        ],
        2e-14,
    );
    close(
        &fit.cycle,
        &[
            -0.779466588262586,
            1.1928518785301243,
            2.6386683081342284,
            -0.9954136145843975,
        ],
        2e-13,
    );
    spec.y = vec![9., 8., 7., 6., 5.];
    let affine = baxter_king(&spec).unwrap();
    assert_eq!(affine.periods, [2]);
    close(&affine.cycle, &[0.], 2e-14);
    spec.order = 3;
    assert!(matches!(baxter_king(&spec), Err(Error::Validation(_))));
    spec.order = 1;
    spec.low = 1.;
    assert!(matches!(baxter_king(&spec), Err(Error::Validation(_))));
}

#[test]
fn beveridge_nelson_removes_future_drift_and_retains_signed_shocks() {
    let mut spec = BeveridgeNelsonSpec {
        y: levels(),
        periods: None,
        p: 1,
        q: 0,
        intercept: true,
        method: SarimaMethod::Css,
        fixed: None,
    };
    let fit = beveridge_nelson(&spec).unwrap();
    assert_eq!(fit.periods, [2, 3, 4, 5, 6, 7]);
    assert_eq!(fit.lost_start, 2);
    close(
        &[fit.drift, fit.loading],
        &[0.737704918032787, 0.8565573770491806],
        2e-13,
    );
    close(
        &fit.cycle,
        &[
            0.03762429454446703,
            0.1810669174952867,
            0.32450954044610636,
            -0.6795888202096317,
            -0.3927035743079922,
            0.6113947863477456,
        ],
        2e-12,
    );
    spec.p = 0;
    spec.intercept = false;
    let walk = beveridge_nelson(&spec).unwrap();
    assert_eq!(walk.cycle, [0.; 7]);
    assert_eq!(walk.trend, [2., 3., 5., 8., 4., 2., 7.]);
    spec.q = 1;
    let ma = beveridge_nelson(&spec).unwrap();
    assert_eq!(ma.lost_start, 1);
    close(&ma.model.ma, &[-0.4954896024970896], 1e-6);
    close(
        &ma.cycle,
        &[
            0.4954896024970896,
            0.7409995486798134,
            1.3581367768200627,
            2.1594114591745197,
            -0.9119924844543152,
            -1.4428619985967808,
            1.7625248943425726,
        ],
        5e-6,
    );
    spec.y = vec![0., 1., 3., 7., 15., 31.];
    spec.p = 1;
    spec.q = 0;
    assert!(beveridge_nelson(&spec).is_err());
}

#[test]
fn beveridge_nelson_exact_conditions_on_the_initial_ma_state() {
    let fit = beveridge_nelson(&BeveridgeNelsonSpec {
        y: levels(),
        periods: None,
        p: 0,
        q: 1,
        intercept: false,
        method: SarimaMethod::Exact,
        fixed: Some(finstack_quant_econ::SarimaFixed {
            ar: vec![],
            ma: vec![0.5],
            seasonal_ar: vec![],
            seasonal_ma: vec![],
            regression: vec![],
            constant: 0.,
            variance: 1.,
        }),
    })
    .unwrap();
    assert_eq!(fit.lost_start, 1);
    close(
        &fit.cycle,
        &[
            -0.4,
            -0.2857142857142857,
            -0.8470588235294119,
            -1.0733137829912023,
            2.5347985347985347,
            -0.2673503021424647,
            -2.366_216_525_520_714,
        ],
        2e-12,
    );
    close(&[fit.loading], &[1.5], 2e-14);
}

fn structural() -> CorrelatedComponentsSpec {
    CorrelatedComponentsSpec {
        y: levels(),
        periods: None,
        drift: 0.,
        ar: [0.5, 0.],
        trend_sd: 1.,
        cycle_sd: 1.,
        correlation: -0.5,
        initial_mean: [0.; 3],
        initial_covariance: [1., 0., 0., 0., 1., 0., 0., 0., 1.],
    }
}

#[test]
fn filtered_and_smoothed_components_match_conditional_gaussian_moments() {
    let fit = correlated_components(&structural()).unwrap();
    assert_eq!(fit.periods, [0, 1, 2, 3, 4, 5, 6, 7]);
    close(
        &fit.filtered_trend,
        &[
            0.5,
            1.333333333333333,
            2.4,
            4.346153846153846,
            7.211678832116788,
            4.088275862068963,
            2.314419573138991,
            6.51931857234032,
        ],
        2e-11,
    );
    close(
        &fit.smoothed_trend,
        &[
            1.198444258977422,
            2.595332776932267,
            3.8573322205312,
            5.071775737640531,
            5.643477833963378,
            4.429672541607347,
            4.692424763120429,
            6.51931857234032,
        ],
        2e-11,
    );
    close(&[fit.log_likelihood], &[-31.78844679932318], 2e-11);
    for bad in [
        CorrelatedComponentsSpec {
            ar: [1.1, 0.],
            ..structural()
        },
        CorrelatedComponentsSpec {
            correlation: -1.2,
            ..structural()
        },
        CorrelatedComponentsSpec {
            trend_sd: 0.,
            ..structural()
        },
        CorrelatedComponentsSpec {
            cycle_sd: f64::NAN,
            ..structural()
        },
    ] {
        assert!(matches!(
            correlated_components(&bad),
            Err(Error::Validation(_))
        ));
    }
}

fn boosted() -> BoostedHpSpec {
    BoostedHpSpec {
        y: vec![
            4., 1., 2., 8., 3., 7., 9., 2., 1., 7., 3., 5., 1., 1., 6., 9., 4., 7., 12., 20., 26.,
            27., 26., 25., 28., 27., 30., 27., 26., 27., 25., 28.,
        ],
        periods: None,
        lambda: 100.,
        max_iterations: 5,
        stopping: HpStopping::Bic,
    }
}

#[test]
fn hp_bic_matches_the_complete_dense_trace_path_and_interior_minimum() {
    let fit = boosted_hp(&boosted()).unwrap();
    assert_eq!(fit.fit.iterations, 3);
    assert_eq!(fit.rejected, None);
    assert!(fit.tests.is_empty());
    close(
        &fit.effective_df,
        &[
            4.608770876743334,
            5.529105984828924,
            6.111253331038791,
            6.551824577045828,
            6.912605114210384,
        ],
        2e-11,
    );
    close(
        &fit.scores,
        &[
            1.583134937955208,
            1.447338307028055,
            1.435820808160382,
            1.450391025075546,
            1.47116649932171,
        ],
        2e-11,
    );
    let affine = BoostedHpSpec {
        y: vec![0., 1., 2., 3., 4.],
        ..boosted()
    };
    assert!(matches!(boosted_hp(&affine), Err(Error::Validation(_))));
    let huge = BoostedHpSpec {
        max_iterations: usize::MAX,
        ..boosted()
    };
    assert!(matches!(boosted_hp(&huge), Err(Error::Validation(_))));
}

#[test]
fn hp_adf_distinguishes_a_binding_limit_from_first_rejection() {
    let test = AdfSpec {
        lags: 0,
        regression: AdfRegression::Constant,
    };
    let mut spec = BoostedHpSpec {
        stopping: HpStopping::Adf { test, alpha: 0.05 },
        max_iterations: 8,
        lambda: 1600.,
        ..boosted()
    };
    let fit = boosted_hp(&spec).unwrap();
    assert_eq!(fit.fit.iterations, 5);
    assert_eq!(fit.rejected, Some(true));
    assert!(fit.effective_df.is_empty());
    assert_eq!(fit.scores.len(), 5);
    let stats: Vec<_> = fit.tests.iter().map(|test| test.statistic).collect();
    close(
        &stats,
        &[
            -2.345860432273899,
            -2.495421530042561,
            -2.65112421109939,
            -2.804888356272761,
            -2.950338029990417,
        ],
        2e-10,
    );
    spec.max_iterations = 4;
    let capped = boosted_hp(&spec).unwrap();
    assert_eq!(capped.fit.iterations, 4);
    assert_eq!(capped.rejected, Some(false));
    spec.stopping = HpStopping::Adf { test, alpha: 1. };
    assert!(matches!(boosted_hp(&spec), Err(Error::Validation(_))));
}

#[test]
fn ar_two_cycle_propagates_prior_lag_and_distinct_shock_scales() {
    let spec = CorrelatedComponentsSpec {
        y: levels(),
        periods: None,
        drift: 0.25,
        ar: [0.6, -0.5],
        trend_sd: 0.5,
        cycle_sd: 1.,
        correlation: 0.4,
        initial_mean: [2., 0.25, -0.5],
        initial_covariance: [0.2, 0., 0., 0., 0.5, 0., 0., 0., 0.1],
    };
    let fit = correlated_components(&spec).unwrap();
    close(
        &fit.filtered_cycle,
        &[
            -0.6428571428571429,
            0.0346024400504838,
            0.634033244806981,
            1.665169460331747,
            3.095778243640673,
            -0.2762574897851828,
            -2.282347929863477,
            1.0949503480522704,
        ],
        2e-11,
    );
    close(
        &fit.smoothed_cycle,
        &[
            -0.8657991248076042,
            -0.4019506048406184,
            0.1035420106535009,
            1.3858736595084324,
            3.1703629359866103,
            -0.6467026032990366,
            -2.747510211874854,
            1.0949503480522704,
        ],
        2e-11,
    );
}
