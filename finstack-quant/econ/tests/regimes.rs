//! Threshold inference tests trace ties, interval endpoints and disconnected confidence
//! sets.
//! D088 / D089. Fixed reference values and error budgets in reference/regimes.md.
use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{
    RegimeForecastSpec, SmoothTransitionSpec, ThresholdSpec, ThresholdTestSpec, TransitionFamily,
    smooth_transition, threshold_test,
};

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} vs {expected}, absolute tolerance {tolerance}"
    );
}

fn vector(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        close(a, b, tolerance);
    }
}

fn threshold_case() -> ThresholdTestSpec {
    ThresholdTestSpec {
        model: ThresholdSpec {
            y: vec![1., 2., 1., 2., 9., 8., 9., 8.],
            names: vec![],
            x: vec![],
            lags: 0,
            driver: Some(vec![1., 1., 2., 2., 3., 3., 4., 4.]),
            delays: vec![],
            trim: 0.2,
        },
        replications: 99,
        seed: 31,
        level: 0.95,
        bandwidth: None,
        forecast: None,
    }
}

#[test]
fn ties_remain_intact_and_lr_inverts_cells_including_left_endpoint() -> Result<()> {
    let fit = threshold_test(&threshold_case())?;
    assert_eq!(fit.n_obs, 8);
    assert_eq!(fit.fit.states, [0, 0, 0, 0, 1, 1, 1, 1]);
    assert_eq!(fit.fit.counts, [4, 4]);
    close(fit.null_rss, 100., 1e-11);
    close(fit.fit.rss, 2., 1e-11);
    close(fit.sup_lm, 7.84, 1e-11);
    close(fit.sup_wald, 392., 1e-9);
    close(fit.critical, 7.352276694155739, 1e-12);
    vector(
        &fit.fitted,
        &[1.5, 1.5, 1.5, 1.5, 8.5, 8.5, 8.5, 8.5],
        1e-12,
    );
    assert_eq!(fit.profile.len(), 3);
    for (cell, (left, right, lr, accepted)) in fit.profile.iter().zip([
        (1., 2., 261.333333333333, false),
        (2., 3., 0., true),
        (3., 4., 261.333333333333, false),
    ]) {
        close(cell.cutoff, left, 0.);
        close(cell.next_cutoff, right, 0.);
        close(cell.lr.expect("selected delay"), lr, 1e-10);
        assert_eq!(cell.accepted, Some(accepted));
    }
    Ok(())
}

#[test]
fn disconnected_threshold_set_does_not_bridge_rejected_cells() -> Result<()> {
    let mut spec = threshold_case();
    spec.model.y = vec![0., 1., 1., 2., 5., 3., 1., -2.];
    spec.model.driver = Some(vec![1., 2., 3., 4., 5., 6., 7., 8.]);
    spec.level = 0.6;
    let result = threshold_test(&spec)?;
    assert_eq!(result.profile.len(), 5);
    for (cell, accepted) in result.profile.iter().zip([true, true, false, true, true]) {
        assert_eq!(cell.accepted, Some(accepted));
    }
    Ok(())
}

#[test]
fn setar_uses_joint_delay_maxima_kernel_profile_and_recursive_forecasts() -> Result<()> {
    let mut spec = threshold_case();
    spec.model.y = vec![
        -2., -1.4, -1.8, -2.1, 1.4, 1.9, 2.3, 1.7, -2.3, -1.8, -1.6, -1.9, 2.3, 1.8, 1.6, 2.1, 1.7,
        -1.9,
    ];
    spec.model.driver = None;
    spec.model.delays = vec![2, 1];
    spec.model.lags = 1;
    spec.replications = 4999;
    spec.bandwidth = Some(0.45);
    spec.forecast = Some(RegimeForecastSpec {
        future_driver: None,
        future_x: vec![],
        seed: 51,
        level: 0.9,
        horizon: 4,
        draws: 99,
    });
    let result = threshold_test(&spec)?;
    assert_eq!(result.fit.first, 2);
    assert_eq!(result.fit.delay, Some(2));
    assert_eq!(result.profile.len(), 15);
    assert_eq!(result.profile[6].accepted, None);
    assert_eq!(result.profile[13].accepted, Some(false));
    assert_eq!(result.profile[14].accepted, Some(true));
    close(
        result.profile[13].lr.expect("selected delay"),
        14.73759022257908,
        1e-9,
    );
    close(result.variance_ratio, 0.3363821605227998, 1e-10);
    close(result.fit.cutoff, 1.8, 0.);
    close(result.fit.rss, 29.42994138904881, 1e-10);
    close(result.null_rss, 45.22410500118245, 1e-10);
    close(result.sup_lm, 3.189662441540916, 1e-9);
    close(result.sup_wald, 28.03606784791031, 1e-8);
    close(result.lm_p_value, 0.72483, 0.04);
    assert!((0.0002..=0.002).contains(&result.wald_p_value));
    vector(
        &result.forecast.expect("SETAR path").path,
        &[
            -0.7498985224874148,
            0.04671341176630861,
            0.5984826131831589,
            0.9806627419774891,
        ],
        1e-10,
    );
    Ok(())
}

#[test]
fn unsupported_threshold_search_and_forecast_inputs_fail_closed() {
    for driver in [
        vec![1.; 8],
        vec![2., 2., 2., 2., 2., 2., 2., 3.],
        vec![1., 2.],
    ] {
        let mut spec = threshold_case();
        spec.model.driver = Some(driver);
        assert!(matches!(threshold_test(&spec), Err(Error::Validation(_))));
    }
    let mut spec = threshold_case();
    spec.model.trim = 0.5;
    assert!(matches!(threshold_test(&spec), Err(Error::Validation(_))));
    spec = threshold_case();
    spec.replications = usize::MAX;
    assert!(matches!(threshold_test(&spec), Err(Error::Validation(_))));
    spec = threshold_case();
    spec.seed = 9_007_199_254_740_992;
    assert!(matches!(threshold_test(&spec), Err(Error::Validation(_))));
    spec = threshold_case();
    spec.forecast = Some(RegimeForecastSpec {
        future_driver: None,
        future_x: vec![],
        seed: 0,
        draws: 99,
        horizon: 3,
        level: 0.95,
    });
    assert!(matches!(threshold_test(&spec), Err(Error::Validation(_))));
}

fn smooth_case() -> SmoothTransitionSpec {
    SmoothTransitionSpec {
        y: vec![
            2., 0.79052, 0.15417, 1.37112, 0.65125, 1.32149, 0.47906, 1.41385, 0.85043, 0.14722,
            -0.27876, -0.43388, 1.57458, 0.68552, 1.27609, 0.49257, 1.39584, 0.79796, 0.11854,
            -0.31178, -0.44134, 1.58536, 0.71169, 1.23456, 0.41002, 1.48313, 0.80208, 0.12233,
            -0.321, -0.4713, 1.58067, 0.69559, 1.26657, 0.47463, 1.42812, 0.81183, 0.11543,
        ],
        driver: Some(vec![
            0., -2., -1., 1., 0., 1.5, -0.5, 2., 0.5, -1.5, -2., -1., 1., 0., 1.5, -0.5, 2., 0.5,
            -1.5, -2., -1., 1., 0., 1.5, -0.5, 2., 0.5, -1.5, -2., -1., 1., 0., 1.5, -0.5, 2., 0.5,
            -1.5,
        ]),
        lags: 1,
        delay: None,
        family: TransitionFamily::Auto,
        grid: 7,
        forecast: None,
    }
}

fn future_path() -> RegimeForecastSpec {
    RegimeForecastSpec {
        horizon: 3,
        draws: 99,
        seed: 31,
        level: 0.95,
        future_driver: Some(vec![0.5, -2., 1.5]),
        future_x: vec![],
    }
}

#[test]
fn logistic_profile_matches_joint_nls_with_linear_and_family_tests() -> Result<()> {
    let mut spec = smooth_case();
    spec.forecast = Some(future_path());
    let fit = smooth_transition(&spec)?;
    vector(
        &fit.forecast.expect("external LSTR1").path,
        &[0.9961533900309847, 0.2117543490303289, 1.494349298230012],
        2e-6,
    );
    assert_eq!(fit.family, TransitionFamily::Lstr1);
    assert_eq!(fit.n_obs, 36);
    assert_eq!(fit.joint.df, [3, 31]);
    close(fit.joint.p_value, 0.02823727182570214, 1e-11);
    close(fit.lm3, 9.020613581532746, 1e-10);
    close(fit.lm3_p_value, 0.0290180694760456, 1e-11);
    for (t, p) in
        fit.sequential
            .iter()
            .zip([0.04536424899877352, 0.0491659198436669, 0.2552112155948497])
    {
        close(t.p_value, p, 1e-11);
    }
    close(fit.rss, 0.01037562117875693, 1e-10);
    close(fit.speed, 3.2683997882549445, 2e-6);
    vector(&fit.locations, &[0.19485362184542462], 2e-6);
    vector(
        &fit.coefficients[0],
        &[-0.3827965479093771, 0.5927689421892477],
        2e-6,
    );
    vector(
        &fit.coefficients[1],
        &[1.663414967665206, -0.4802256048014388],
        2e-6,
    );
    vector(
        &fit.standard_errors.expect("interior"),
        &[
            0.010665984966298173,
            0.007951800400701085,
            0.013960373454552914,
            0.013056913114710184,
            0.10619748283838441,
            0.02195954379910233,
        ],
        2e-6,
    );
    Ok(())
}

#[test]
fn ordered_double_logistic_matches_joint_nls() -> Result<()> {
    let mut spec = smooth_case();
    spec.family = TransitionFamily::Lstr2;
    spec.y = vec![
        2., 0.67058, 0.59145, 0.94082, 0.3605, 1.43637, 0.55188, 1.40899, 0.61475, 1.15204,
        1.16278, 0.65442, 0.91101, 0.3723, 1.43181, 0.58087, 1.42027, 0.63344, 1.16859, 1.15008,
        0.6559, 0.93943, 0.35104, 1.46647, 0.56861, 1.4046, 0.63171, 1.19076, 1.0985, 0.65862,
        0.92802, 0.33429, 1.47646, 0.58939, 1.4123, 0.6048, 1.12422,
    ];
    spec.forecast = Some(future_path());
    let fit = smooth_transition(&spec)?;
    vector(
        &fit.forecast.expect("external LSTR2").path,
        &[0.5426141190424341, 1.4171393607115927, 0.9737470851510331],
        2e-6,
    );
    assert_eq!(fit.recommended, TransitionFamily::Estr);
    assert_eq!(fit.family, TransitionFamily::Lstr2);
    close(fit.rss, 0.01217745460458453, 1e-10);
    close(fit.speed, 2.864792384995597, 2e-6);
    vector(
        &fit.locations,
        &[-1.0737081970983366, 0.7829219229213553],
        2e-6,
    );
    vector(
        &fit.standard_errors.expect("interior"),
        &[
            0.0896598000346378,
            0.0510382357614128,
            0.01546573289807328,
            0.01414280881875668,
            0.16548240483547622,
            0.03281399462361018,
            0.03191847068338887,
        ],
        2e-6,
    );
    Ok(())
}

#[test]
fn quadratic_block_selects_exponential_with_joint_nls_estimates() -> Result<()> {
    let mut spec = smooth_case();
    spec.y = vec![
        2., 0.67696, 1.02482, 0.82864, 0.10314, 1.47388, 0.63488, 1.3427, 0.50314, 1.37245,
        1.01957, 0.9635, 0.80654, 0.07027, 1.44149, 0.64535, 1.33505, 0.53948, 1.31676, 1.04076,
        0.97784, 0.83665, 0.13457, 1.42589, 0.64264, 1.35259, 0.5077, 1.37934, 1.03384, 0.9525,
        0.81919, 0.13962, 1.45824, 0.64977, 1.34542, 0.53446, 1.31034,
    ];
    spec.forecast = Some(future_path());
    let fit = smooth_transition(&spec)?;
    vector(
        &fit.forecast.expect("external ESTR").path,
        &[0.505927874775457, 1.4231450999303634, 0.9363171554498222],
        2e-6,
    );
    assert_eq!(fit.family, TransitionFamily::Estr);
    close(fit.sequential[1].p_value, 0.0007625254044287647, 1e-11);
    close(fit.rss, 0.01213515278522335, 1e-10);
    close(fit.speed, 2.078979690749299, 2e-6);
    vector(&fit.locations, &[0.09464513803769188], 2e-6);
    vector(
        &fit.standard_errors.expect("interior"),
        &[
            0.028150142039509413,
            0.024873022819503494,
            0.01413865874621328,
            0.011401720549483069,
            0.05741676085707535,
            0.007358685494850083,
        ],
        2e-6,
    );
    Ok(())
}

#[test]
fn delayed_star_recursive_path_and_empirical_innovation_support() -> Result<()> {
    let mut spec = smooth_case();
    spec.y = vec![
        -1., 1., -0.63061, 3.7457, 0.28062, 0.44727, 0.13666, 0.37935, -0.52609, 0.56469, -0.65744,
        1.60749, -0.82298, 1.83279, -0.10051, 1.34704, 0.64695, 0.83682, 0.9391, 1.23426, 1.6281,
        0.35618, 0.83877, 1.48006, 2.16622, 0.56598, 2.20742, 0.1471, 1.94628, -0.28222, 3.28109,
        -0.6785, 1.54271, 0.24925,
    ];
    spec.driver = None;
    spec.delay = Some(2);
    spec.family = TransitionFamily::Lstr1;
    spec.forecast = Some(RegimeForecastSpec {
        future_driver: None,
        future_x: vec![],
        seed: 848,
        level: 0.95,
        draws: 49999,
        horizon: 4,
    });
    let fit = smooth_transition(&spec)?;
    assert_eq!(fit.first, 2);
    close(fit.rss, 14.041387033898257, 1e-9);
    let forecast = fit.forecast.expect("predictions");
    vector(
        &forecast.path,
        &[
            1.6946368114543195,
            0.01263719002554714,
            1.8292033448006488,
            -0.1961791210603867,
        ],
        2e-6,
    );
    close(forecast.lower[0], 0.4648999521158563, 2e-6);
    close(forecast.upper[0], 3.265528484424042, 2e-6);
    Ok(())
}

#[test]
fn invalid_or_unidentified_transition_inputs_are_rejected() {
    let mut spec = smooth_case();
    spec.lags = usize::MAX;
    assert!(matches!(
        smooth_transition(&spec),
        Err(Error::Validation(_))
    ));
    spec = smooth_case();
    spec.driver = Some(vec![1.; 37]);
    assert!(matches!(
        smooth_transition(&spec),
        Err(Error::Validation(_))
    ));
    spec = smooth_case();
    spec.delay = Some(1);
    assert!(matches!(
        smooth_transition(&spec),
        Err(Error::Validation(_))
    ));
    spec = smooth_case();
    spec.grid = 21;
    assert!(matches!(
        smooth_transition(&spec),
        Err(Error::Validation(_))
    ));
}

#[test]
fn exogenous_fit_skips_trimmed_but_rank_deficient_split() -> Result<()> {
    let mut spec = threshold_case();
    spec.model.x = vec![1., 1., 1., 2., 3., 4., 5., 1., 3., 1., 4., 2.];
    spec.model.names = vec!["activity".into()];
    spec.model.y = vec![2.2, 1.7, 1.8, 3.1, 4.2, 4.8, 1.3, 4.5, 2.3, 4.3, 1.9, 3.1];
    spec.model.driver = Some(vec![1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11., 12.]);
    spec.forecast = Some(RegimeForecastSpec {
        future_driver: Some(vec![6., 7., 3.]),
        future_x: vec![1.5, 4., 2.],
        ..future_path()
    });
    let result = threshold_test(&spec)?;
    vector(
        &result.forecast.expect("future driver and activity").path,
        &[2.460416666666666, 1.86, 2.966666666666666],
        1e-11,
    );
    assert_eq!(result.fit.terms, ["intercept", "activity"]);
    assert_eq!(result.fit.candidates, 6);
    close(result.profile[0].cutoff, 4., 0.);
    close(result.fit.cutoff, 6., 0.);
    close(result.fit.rss, 0.6200833333333354, 1e-11);
    vector(
        &result.fit.coefficients[0],
        &[0.9416666666666675, 1.0125],
        1e-11,
    );
    vector(&result.fit.coefficients[1], &[4.98, -0.78], 1e-11);
    Ok(())
}

#[test]
fn future_driver_at_cutoff_selects_low_state_and_resamples_its_residuals() -> Result<()> {
    let mut spec = threshold_case();
    spec.forecast = Some(RegimeForecastSpec {
        future_driver: Some(vec![2., 3., 1.]),
        ..future_path()
    });
    let result = threshold_test(&spec)?.forecast.expect("external path");
    vector(&result.path, &[1.5, 8.5, 1.5], 1e-12);
    vector(&result.lower, &[1., 8., 1.], 1e-12);
    vector(&result.upper, &[2., 9., 2.], 1e-12);
    Ok(())
}

#[test]
fn delayed_model_consumes_exogenous_rows_before_lags_and_reenters_high_regime() -> Result<()> {
    let mut spec = threshold_case();
    spec.model.y = vec![
        -2., -1.4, -1.8, -2.1, 1.4, 1.9, 2.3, 1.7, -2.3, -1.8, -1.6, -1.9, 2.3, 1.8, 1.6, 2.1, 1.7,
        -1.9,
    ];
    spec.model.names = vec!["a".into(), "b".into()];
    spec.model.x = vec![
        -0.9, -0.49, -0.29, 0.25, -0.92, 1.06, -0.34, 0.36, -0.38, -3.21, 0.13, -0.48, -0.17,
        -0.63, 0.83, 0.78, -1., 0.83, 1.47, 0.78, -1.37, 0.58, 0.13, -0.13, -0.84, 0.71, 1.71, 1.,
        -1.24, 2.38, 0.99, -0.29, -1.85, 1.36, -0.19, -1.1,
    ];
    spec.model.driver = None;
    spec.model.delays = vec![2];
    spec.model.lags = 1;
    spec.forecast = Some(RegimeForecastSpec {
        horizon: 5,
        future_driver: None,
        future_x: vec![0.5, -1., 1., -4., -2., 3., 2., 1., 0.5, -1.],
        ..future_path()
    });
    let fit = threshold_test(&spec)?;
    close(fit.fit.cutoff, 1.7, 0.);
    close(fit.fit.rss, 18.93224917702109, 1e-10);
    vector(
        &fit.forecast.expect("exogenous SETAR").path,
        &[
            -0.3468355539295281,
            2.5060230985506693,
            1.0865284578205305,
            8.353573351627315,
            7.368930515067488,
        ],
        1e-10,
    );
    spec.forecast = Some(RegimeForecastSpec {
        future_driver: None,
        future_x: vec![0., 1., 2.],
        ..future_path()
    });
    assert!(matches!(threshold_test(&spec), Err(Error::Validation(_))));
    spec.forecast = Some(RegimeForecastSpec {
        future_driver: None,
        future_x: vec![0., 1., 2., 3., 4., f64::INFINITY],
        ..future_path()
    });
    assert!(matches!(threshold_test(&spec), Err(Error::Validation(_))));
    spec.forecast = Some(RegimeForecastSpec {
        future_x: vec![0., 1., 2., 3., 4., 5.],
        ..future_path()
    });
    assert!(matches!(threshold_test(&spec), Err(Error::Validation(_))));
    Ok(())
}

#[test]
fn external_forecasts_need_exact_finite_paths_without_surplus_columns() {
    for future_driver in [
        None,
        Some(vec![1., 2.]),
        Some(vec![1., 2., 3., 4.]),
        Some(vec![1., f64::NAN, 3.]),
    ] {
        let mut sharp = threshold_case();
        sharp.forecast = Some(RegimeForecastSpec {
            future_driver: future_driver.clone(),
            ..future_path()
        });
        assert!(matches!(threshold_test(&sharp), Err(Error::Validation(_))));
        let mut smooth = smooth_case();
        smooth.forecast = Some(RegimeForecastSpec {
            future_driver,
            ..future_path()
        });
        assert!(matches!(
            smooth_transition(&smooth),
            Err(Error::Validation(_))
        ));
    }
    let mut spec = smooth_case();
    spec.forecast = Some(RegimeForecastSpec {
        future_x: vec![1., 2., 3.],
        ..future_path()
    });
    assert!(matches!(
        smooth_transition(&spec),
        Err(Error::Validation(_))
    ));
}
