//! Seasonal ARIMA tests track uncertainty from the initial state and future shocks under
//! fixed parameters.
//! Numerical references and assumptions in reference/seasonal_arima.md.
use finstack_quant_econ::{
    SarimaCriterion, SarimaFixed, SarimaMethod, SarimaOrder, SarimaSearch, SarimaSpec, SarimaTerm,
    sarima,
};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "got {actual}, expected {expected} within {tolerance}"
    );
}

fn ordinary(p: usize) -> SarimaOrder {
    SarimaOrder {
        p,
        d: 0,
        q: 0,
        seasonal_p: 0,
        seasonal_d: 0,
        seasonal_q: 0,
    }
}

fn sample() -> SarimaSpec {
    SarimaSpec {
        differencing: None,
        y: vec![
            1., 3., 2., 4., 6., 3., 4., 6., 7., 5., 3., 5., 9., 7., 8., 8., 9., 8., 6., 4.,
        ],
        x: vec![],
        future_x: vec![],
        orders: vec![ordinary(1)],
        period: 1,
        method: SarimaMethod::Exact,
        term: SarimaTerm::None,
        search: SarimaSearch::Grid,
        criterion: SarimaCriterion::Aic,
        horizon: 2,
        level: 0.95,
        fixed: None,
    }
}

#[test]
fn fixed_ar_preserves_state_and_shock_uncertainty() {
    let mut s = sample();
    s.y = vec![3., 2., 1., 4.];
    s.fixed = Some(SarimaFixed {
        ar: vec![0.5],
        ma: vec![],
        seasonal_ar: vec![],
        seasonal_ma: vec![],
        regression: vec![],
        constant: 0.,
        variance: 2.,
    });
    let fit = sarima(&s).unwrap();
    assert_eq!(fit.n_obs, 4);
    assert_eq!(fit.forecasts, [2., 1.]);
    assert_eq!(fit.forecast_variance, [2., 2.5]);
    close(fit.innovation_variance[0], 2.6666666666666665, 1e-12);
    assert_eq!(fit.iterations, 0);
    s.method = SarimaMethod::Css;
    let css = sarima(&s).unwrap();
    assert_eq!(css.start, 1);
    assert_eq!(css.innovation_variance, [2., 2., 2.]);
    assert_eq!(css.forecast_variance, [2., 2.5]);
}

#[test]
fn fixed_ma_with_rank_one_state_noise_matches_statsmodels() {
    let mut s = sample();
    s.y = vec![3., 2., 1., 4.];
    s.orders = vec![SarimaOrder {
        q: 1,
        ..ordinary(0)
    }];
    s.fixed = Some(SarimaFixed {
        ar: vec![],
        ma: vec![0.7],
        seasonal_ar: vec![],
        seasonal_ma: vec![],
        regression: vec![],
        constant: 0.,
        variance: 2.,
    });
    let fit = sarima(&s).unwrap();
    close(fit.log_likelihood, -10.170206017370138, 1e-12);
    close(fit.forecasts[0], 2.4287789766186307, 1e-12);
    close(fit.forecasts[1], 0., 1e-12);
    close(fit.forecast_variance[0], 2.0296500149331087, 1e-12);
    close(fit.forecast_variance[1], 2.98, 1e-12);
}

#[test]
fn second_differences_restore_level_and_accumulate_uncertainty() {
    let mut s = sample();
    s.y = vec![1., 4., 9., 16.];
    s.orders = vec![SarimaOrder {
        d: 2,
        ..ordinary(0)
    }];
    s.horizon = 3;
    s.fixed = Some(SarimaFixed {
        ar: vec![],
        ma: vec![],
        seasonal_ar: vec![],
        seasonal_ma: vec![],
        regression: vec![],
        constant: 0.,
        variance: 2.,
    });
    let fit = sarima(&s).unwrap();
    assert_eq!(fit.forecasts, [23., 30., 37.]);
    assert_eq!(fit.forecast_variance, [2., 10., 28.]);
    assert!(fit.aicc.is_none());
}

#[test]
fn fixed_regression_forecast_preserves_finite_effect_after_oversized_products_cancel() {
    let mut s = sample();
    s.orders = vec![ordinary(0)];
    s.y = vec![3., 2., 1., 4.];
    s.x = vec![
        vec![1., 0., 0.],
        vec![0., 1., 0.],
        vec![0., 0., 1.],
        vec![0., 0., 0.],
    ];
    s.fixed = Some(SarimaFixed {
        ar: vec![],
        ma: vec![],
        seasonal_ar: vec![],
        seasonal_ma: vec![],
        regression: vec![2., -2., 1.],
        constant: 0.,
        variance: 1.,
    });
    // White-noise errors have zero forecast mean. Equal exposures to
    // opposite slopes cancel exactly, leaving only the third predictor.
    s.future_x = vec![vec![1e308, 1e308, 7.], vec![-1e308, -1e308, -3.]];
    assert_eq!(sarima(&s).unwrap().forecasts, [7., -3.]);

    s.future_x[0].pop();
    assert!(sarima(&s).is_err());
}

#[test]
fn profiled_mean_preserves_small_innovations_around_a_large_level() {
    let mut s = sample();
    s.y = vec![
        1_000_000_000_001.,
        1_000_000_000_002.,
        1_000_000_000_003.,
        1_000_000_000_004.,
    ];
    s.orders = vec![ordinary(0)];
    s.term = SarimaTerm::Intercept;
    let fit = sarima(&s).unwrap();
    close(fit.mean, 1_000_000_000_002.5, 0.);
    close(fit.variance, 1.25, 1e-14);
    close(fit.innovations[0], -1.5, 1e-14);
}

fn with_regressors() -> SarimaSpec {
    let mut s = sample();
    s.x = [
        2., 4., 1., 0., 3., 8., 4., 1., 2., 3., 4., 2., 1., 2., 5., 2., 3., 1., 2., 3.,
    ]
    .into_iter()
    .map(|v| vec![v])
    .collect();
    s.future_x = [3., 5., 7., 3., 1., 5., 1., 2.]
        .into_iter()
        .map(|v| vec![v])
        .collect();
    s.horizon = 8;
    s
}

#[test]
fn fixed_seasonal_regression_matches_diffuse_statsmodels_in_levels() {
    let mut s = with_regressors();
    s.period = 4;
    s.orders = vec![SarimaOrder {
        p: 1,
        d: 1,
        q: 1,
        seasonal_p: 1,
        seasonal_d: 1,
        seasonal_q: 1,
    }];
    s.fixed = Some(SarimaFixed {
        ar: vec![0.45],
        ma: vec![-0.3],
        seasonal_ar: vec![0.4],
        seasonal_ma: vec![0.25],
        regression: vec![0.6],
        constant: 0.,
        variance: 1.8,
    });
    let fit = sarima(&s).unwrap();
    assert_eq!(fit.start, 5);
    close(fit.expanded_ar[4], -0.18, 1e-12);
    close(fit.expanded_ma[4], -0.075, 1e-12);
    close(fit.log_likelihood, -112.10849811836758, 1e-10);
    close(fit.innovations[0], -6.8, 1e-10);
    close(fit.innovations[14], -3.10059895943179, 1e-10);
    close(fit.innovation_variance[0], 2.8278715036393884, 1e-10);
    assert_eq!(fit.forecasts.len(), 8);
    for (actual, reference) in fit.forecasts.iter().zip([
        0.3064758479942635,
        3.404917988076332,
        0.1355067708352093,
        -7.596776796283799,
        -14.332712639879647,
        -9.44714455761927,
        -17.105833172991375,
        -22.949710977013527,
    ]) {
        close(*actual, reference, 1e-10);
    }
    for (actual, reference) in fit.forecast_variance.iter().zip([
        1.8001448027822244,
        4.180660737223638,
        6.848830689976557,
        9.651799669139736,
        24.911268682099518,
        42.94458621775031,
        62.30197749287227,
        82.27051548594599,
    ]) {
        close(*actual, reference, 1e-10);
    }
}

#[test]
fn differenced_regression_and_drift_match_r() {
    let mut s = with_regressors();
    s.orders = vec![SarimaOrder {
        d: 1,
        ..ordinary(0)
    }];
    s.term = SarimaTerm::Drift;
    let fit = sarima(&s).unwrap();
    close(fit.constant, 0.17027559055118105, 1e-12);
    close(fit.regression[0], -0.23523622047244094, 1e-12);
    close(
        fit.regression_covariance[0][0],
        0.031_795_407_340_814_67,
        1e-12,
    );
    close(fit.variance, 3.4004351429755495, 1e-11);
    let mut s = sample();
    s.y = vec![1., 2., 3., 5., 8., 4., 2., 7.];
    s.method = SarimaMethod::Css;
    s.orders[0].d = 1;
    s.term = SarimaTerm::Intercept;
    let fit = sarima(&s).unwrap();
    close(fit.constant, 0.8612440191387563, 1e-13);
    close(fit.ar[0], -0.1674641148325359, 1e-13);
    assert_eq!(fit.start, 2);
    assert_eq!(fit.beveridge_nelson.len(), 6);
}

#[test]
fn common_window_bic_search_matches_r_and_skips_failed_orders() {
    let mut s = sample();
    s.orders = (0..=4).map(ordinary).collect();
    s.method = SarimaMethod::Css;
    s.term = SarimaTerm::Intercept;
    s.criterion = SarimaCriterion::Bic;
    for search in [SarimaSearch::Grid, SarimaSearch::Stepwise] {
        s.search = search;
        let fit = sarima(&s).unwrap();
        assert_eq!(fit.start, 4);
        assert_eq!(fit.order.p, 1);
        assert_eq!(fit.iterations, 0);
        assert_eq!(
            fit.candidates.len(),
            if search == SarimaSearch::Grid { 5 } else { 3 }
        );
        close(fit.constant, 3.177824267782427, 1e-11);
        close(fit.ar[0], 0.4811715481171548, 1e-11);
        close(fit.aic, 68.27374255771159, 1e-10);
        close(fit.bic, 70.59150872443092, 1e-10);
        close(fit.aicc.unwrap(), 70.27374255771159, 1e-10);
        close(fit.hq, 68.39243120094095, 1e-10);
        for (candidate, value) in fit.candidates.iter().zip([
            72.03249800417852,
            70.59150872443092,
            72.43352640695845,
            73.53101528602234,
            75.71783724281123,
        ]) {
            close(candidate.score.unwrap(), value, 1e-10);
        }
    }
    s.y = vec![1., 2., 4., 8., 16., 32., 64., 128.];
    s.orders = vec![ordinary(1), ordinary(0)];
    let fit = sarima(&s).unwrap();
    assert_eq!(fit.order.p, 0);
    assert!(fit.candidates[0].failure.is_some());
    assert!(fit.candidates[1].failure.is_none());
}

fn seasonal() -> SarimaSpec {
    let mut s = sample();
    s.y = vec![
        4.172, 4.929, 5.461, 6.618, 5.539, 5.959, 6.837, 8.211, 5.935, 5.175, 5.898, 5.958, 5.086,
        3.435, 2.409, 3.559, 4.183, 2.11, 0.514, 1.594, 1.573, 0.396, 0.718, 0.077, 0.038, 0.074,
        1.703, 2.875, 3.499, 1.374, 3.216, 5.194, 2.945, 2.163, 3.203, 3.596, -0.216, -0.037,
        2.557, 4.77, 1.214, 2.519, 4.883, 6.251, 3.802, 2.929, 2.828, 2.179, 1.89, 2.234, 1.655,
        2.3, 3.57, 4.908, 1.498, 0.816, 0.588, 1.917, -0.085, -2.455, -3.203, -1.091, -1.195,
        -4.42, -4.199, -1.791, -2.729, -5.904, -3.948, -0.585, -3.043, -4.581, -2.746, -1.284,
        -1.613, -0.401, -0.052, -0.308, 0.888, 1.47, 2.847, 1.209, 1.387, 1.074,
    ];
    s.period = 4;
    s.horizon = 5;
    s.term = SarimaTerm::Intercept;
    s.orders = vec![SarimaOrder {
        p: 1,
        d: 0,
        q: 1,
        seasonal_p: 1,
        seasonal_d: 0,
        seasonal_q: 1,
    }];
    s
}

#[test]
fn conditional_multiplicative_fit_matches_r_css() {
    let mut s = seasonal();
    s.method = SarimaMethod::Css;
    let fit = sarima(&s).unwrap();
    assert_eq!(fit.n_obs, 79);
    close(fit.ar[0], 0.61852611057532, 3e-6);
    close(fit.ma[0], 0.3465375740228583, 3e-6);
    close(fit.seasonal_ar[0], 0.497378554127754, 3e-6);
    close(fit.seasonal_ma[0], 0.3980718495406027, 3e-6);
    close(fit.mean, 1.3788219632186836, 3e-6);
    close(fit.variance, 1.20370820368632, 1e-9);
    close(fit.log_likelihood, -119.41971911314234, 1e-8);
}

#[test]
fn exact_and_conditional_start_match_r_ml() {
    let mut s = seasonal();
    for method in [SarimaMethod::Exact, SarimaMethod::CssExact] {
        s.method = method;
        let fit = sarima(&s).unwrap();
        assert_eq!(fit.n_obs, 84);
        close(fit.ar[0], 0.630066029762182, 3e-6);
        close(fit.ma[0], 0.33668929157672467, 3e-6);
        close(fit.seasonal_ar[0], 0.4145557112901713, 3e-6);
        close(fit.seasonal_ma[0], 0.48012611930655796, 3e-6);
        close(fit.mean, 1.831410116286644, 3e-6);
        close(fit.variance, 1.143652500266696, 3e-6);
        close(fit.log_likelihood, -127.09013629685094, 1e-8);
        close(fit.forecasts[0], 2.481572528848452, 3e-6);
        close(fit.forecasts[4], 1.782_621_400_526_594, 3e-6);
    }
}

#[test]
fn reject_incomparable_orders_unresolved_errors_roots_and_resource_overflow() {
    let mut s = sample();
    s.orders[0].seasonal_p = 1;
    assert!(sarima(&s).is_err());
    s.period = usize::MAX;
    assert!(sarima(&s).is_err());
    let mut s = sample();
    s.orders.push(SarimaOrder {
        d: 1,
        ..ordinary(0)
    });
    assert!(sarima(&s).is_err());
    let mut s = sample();
    s.y = vec![0.; 12];
    assert!(sarima(&s).is_err());
    s.y = vec![4.; 12];
    s.orders = vec![ordinary(0)];
    s.term = SarimaTerm::Intercept;
    assert!(sarima(&s).is_err());
    let mut s = sample();
    s.horizon = usize::MAX;
    assert!(sarima(&s).is_err());
    let mut s = sample();
    s.orders[0].p = usize::MAX;
    assert!(sarima(&s).is_err());
    let mut s = sample();
    s.orders[0].q = 1;
    s.fixed = Some(SarimaFixed {
        ar: vec![0.5],
        ma: vec![-1.],
        seasonal_ar: vec![],
        seasonal_ma: vec![],
        regression: vec![],
        constant: 0.,
        variance: 1.,
    });
    assert!(sarima(&s).is_err());
    let mut s = with_regressors();
    s.future_x.pop();
    assert!(sarima(&s).is_err());
}

fn automatic() -> SarimaSpec {
    SarimaSpec {
        y: vec![
            1., 3., 4., 3., 6., 8., 7., 8., 11., 10., 11., 13., 15., 12., 14., 16., 13., 16., 20.,
            19.,
        ],
        orders: vec![SarimaOrder {
            d: 2,
            ..ordinary(0)
        }],
        differencing: Some(finstack_quant_econ::SarimaDifferencing {
            bandwidth: 1,
            simulations: 199,
            seed: 17,
        }),
        ..sample()
    }
}

#[test]
fn ordinary_differences_stop_at_stationarity_or_the_limit() {
    let mut spec = automatic();
    let fit = sarima(&spec).unwrap();
    assert_eq!(fit.order.d, 1);
    assert_eq!(fit.n_obs, 19);
    assert_eq!(fit.forecasts, [19., 19.]);
    assert!(fit.seasonal_test.is_none());
    assert_eq!(fit.ordinary_tests.len(), 2);
    close(fit.ordinary_tests[0].statistic, 1.0470218647901484, 1e-12);
    close(fit.ordinary_tests[1].statistic, 0.04629577225649438, 1e-12);
    close(fit.variance, 4.842105263157896, 1e-12);

    spec.y = vec![
        1., 4., 8., 11., 17., 25., 32., 40., 51., 61., 72., 85., 100., 112., 126., 142., 155.,
        171., 191., 210.,
    ];
    let fit = sarima(&spec).unwrap();
    assert_eq!(fit.order.d, 2);
    assert_eq!(fit.start, 2);
    close(
        fit.ordinary_tests[0].statistic,
        1.057_148_211_090_451,
        1e-12,
    );
    close(fit.ordinary_tests[1].statistic, 0.9870975983648439, 1e-12);
    close(fit.variance, 4.888888888888889, 1e-12);
}

#[test]
fn seasonal_root_is_tested_before_ordinary_differencing() {
    let mut s = automatic();
    s.period = 4;
    s.orders[0].seasonal_d = 1;
    s.y = vec![
        2., -3., -3., -2., 3., -5., -4., -3., 6., -7., -5., 0., 5., -10., -8., -3., 2., -9., -8.,
        -2., 5., -12., -11., -2., 7., -15., -13., -3., 9., -17., -13., -6., 8., -17., -14., -6.,
        6., -16., -15., -5., 9., -16., -14., -6., 9., -18., -17., -9., 12., -15., -16., -11., 11.,
        -16., -18., -11., 9., -18., -15., -12., 11., -16., -13., -9.,
    ];
    let fit = sarima(&s).unwrap();
    assert_eq!(fit.n_obs, 60);
    assert_eq!((fit.order.d, fit.order.seasonal_d), (0, 1));
    let hegy = fit.seasonal_test.unwrap();
    assert_eq!(hegy.tests[3].name, "f_seasonal");
    assert!(!hegy.tests[3].reject);
    close(hegy.tests[3].statistic, 0.5400023883499716, 1e-10);
    close(fit.ordinary_tests[0].statistic, 0.24658687405277435, 1e-12);
    close(fit.variance, 4.016666666666667, 1e-12);
    assert_eq!(fit.forecasts, [11., -16.]);

    s.y = vec![
        -4., 3., 2., 3., 2., 0., -5., 3., -3., -2., -1., -2., 5., 0., -4., 1., 4., 3., -3., -3.,
        4., -4., -2., -5., 3., 2., -5., 0., -4., 5., 0., 0., -4., -3., -2., -1., 3., -2., -2., -5.,
        -3., 5., 2., 2., 2., 5., -5., 2., -4., 2., 3., 2., 0., 5., 5., -3., -4., 0., 3., -2., -2.,
        3., 2., -4.,
    ];
    let fit = sarima(&s).unwrap();
    assert_eq!((fit.order.d, fit.order.seasonal_d), (0, 0));
    let hegy = fit.seasonal_test.unwrap();
    assert!(hegy.tests[3].reject);
    close(hegy.tests[3].statistic, 10.76189008416385, 1e-10);
    close(fit.ordinary_tests[0].statistic, 0.08863418054046204, 1e-12);
}

#[test]
fn differencing_uses_regression_residuals_and_refits_in_levels() {
    let mut s = automatic();
    s.x = (1..=20).map(|v| vec![f64::from(v)]).collect();
    s.future_x = vec![vec![21.], vec![22.]];
    s.term = SarimaTerm::Intercept;
    let fit = sarima(&s).unwrap();
    assert_eq!(fit.order.d, 0);
    close(fit.ordinary_tests[0].statistic, 0.08341481827659342, 1e-12);
    close(fit.intercept, 1.1684210526315775, 1e-12);
    close(fit.regression[0], 0.8887218045112785, 1e-12);
    close(fit.variance, 1.7882706766917285, 1e-12);
}

#[test]
fn automatic_differencing_rejects_incompatible_settings() {
    let mut s = automatic();
    s.orders[0].d = 0;
    assert!(sarima(&s).is_err());
    s.orders[0].seasonal_d = 1;
    s.period = 4;
    s.differencing.as_mut().unwrap().simulations = 18;
    assert!(sarima(&s).is_err());
    let mut s = automatic();
    s.differencing.as_mut().unwrap().bandwidth = usize::MAX;
    assert!(sarima(&s).is_err());
    let mut s = automatic();
    s.fixed = Some(SarimaFixed {
        ar: vec![],
        ma: vec![],
        seasonal_ar: vec![],
        seasonal_ma: vec![],
        constant: 0.,
        regression: vec![],
        variance: 1.,
    });
    assert!(sarima(&s).is_err());
}
