//! Fractional integration checks distinguish conditional and stationary histories,
//! including the forecast variance and frequency bins used for memory estimation.
//! Independent dense Gaussian and FFT controls in reference/fractional.R.

use finstack_quant_core::Error;
use finstack_quant_econ::{
    ArfimaFixed, ArfimaMethod, ArfimaSpec, MemoryMethod, MemoryTestSpec, arfima, memory_test,
};

fn levels() -> Vec<f64> {
    vec![2., -1., 4., 3., 1., -2., 3., 1., 0., 2., -3., -1.]
}

fn close(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (got, want) in actual.iter().zip(expected) {
        assert!(
            (got - want).abs() <= tolerance,
            "got {got}, expected {want}"
        );
    }
}

fn mixed(method: ArfimaMethod) -> ArfimaSpec {
    ArfimaSpec {
        y: levels(),
        periods: None,
        method,
        p: 1,
        q: 1,
        d: Some(0.25),
        mean: true,
        truncation: 5,
        horizon: 3,
        fixed: Some(ArfimaFixed {
            ar: vec![0.35],
            ma: vec![-0.2],
            mean: 0.75,
            variance: 2.,
        }),
    }
}

#[test]
fn conditional_difference_impulse_and_inverse_level_forecasts() {
    let fit = arfima(&ArfimaSpec {
        y: vec![1., 0., 0., 0., 0., 0.],
        periods: None,
        method: ArfimaMethod::Conditional,
        p: 0,
        q: 0,
        d: Some(0.25),
        mean: false,
        truncation: 5,
        horizon: 2,
        fixed: Some(ArfimaFixed {
            ar: vec![],
            ma: vec![],
            mean: 0.,
            variance: 1.,
        }),
    })
    .unwrap();
    assert_eq!(
        fit.innovations,
        [
            1.,
            -0.25,
            -0.09375,
            -0.0546875,
            -0.03759765625,
            -0.0281982421875
        ]
    );
    let fit = arfima(&mixed(ArfimaMethod::Conditional)).unwrap();
    assert_eq!((fit.start, fit.n_obs, fit.truncation), (1, 11, 5));
    close(&[fit.log_likelihood], &[-29.919241054553336], 2e-12);
    close(
        &fit.innovations,
        &[
            -2.5,
            3.7921875,
            1.04203125,
            -0.8966962890624999,
            -3.15099453125,
            3.1976895825195313,
            -0.5564200302734374,
            -0.9715669040039062,
            1.524108555234375,
            -4.193663091199219,
            -0.39573182478281255,
        ],
        2e-12,
    );
    close(
        &fit.forecasts,
        &[-0.2492365085785937, 0.06681399084893747, 0.2525489158424651],
        2e-12,
    );
    close(&fit.forecast_variance, &[2., 2.32, 2.441278125], 2e-12);
}

#[test]
fn stationary_likelihood_and_multi_step_variance_match_dense_conditioning() {
    let fit = arfima(&mixed(ArfimaMethod::DurbinLevinson)).unwrap();
    assert_eq!((fit.start, fit.n_obs, fit.truncation), (0, 12, 5));
    close(&[fit.log_likelihood], &[-31.618611649205864], 2e-12);
    close(
        &fit.innovations,
        &[
            1.25,
            -2.369336362847044,
            3.8313832500590626,
            0.975207740164381,
            -0.975694326650415,
            -3.2120417827533063,
            3.1460535189357604,
            -0.5867372646544922,
            -1.071368874463764,
            1.4035284325052713,
            -4.30352428240283,
            -0.4073938425443473,
        ],
        2e-12,
    );
    close(
        &fit.innovation_variance,
        &[
            2.758837204739118,
            2.081571309304466,
            2.0436657034769556,
            2.0320011874737656,
            2.0255788747586467,
            2.0213333889363483,
            2.01836010183814,
            2.016015049593571,
            2.0141994463529365,
            2.0127542345992095,
            2.011575820754794,
            2.0105963966934954,
        ],
        2e-12,
    );
    close(
        &fit.forecasts,
        &[
            -0.1827126986519675,
            0.15247211357857426,
            0.32662790969960276,
        ],
        2e-12,
    );
    close(
        &fit.forecast_variance,
        &[2.0097695351936133, 2.3382136955835753, 2.465257083864167],
        2e-12,
    );
}

#[test]
fn estimate_memory_and_profile_variance_under_both_histories() {
    let mut spec = ArfimaSpec {
        y: levels(),
        periods: None,
        p: 0,
        q: 0,
        d: None,
        mean: false,
        method: ArfimaMethod::Conditional,
        truncation: 5,
        horizon: 3,
        fixed: None,
    };
    let fit = arfima(&spec).unwrap();
    assert!(fit.estimated_d);
    close(
        &[fit.d, fit.variance],
        &[0.0754757861277849, 4.868075841028859],
        2e-7,
    );
    close(&[fit.log_likelihood], &[-26.523454925507775], 2e-10);
    spec.method = ArfimaMethod::DurbinLevinson;
    let fit = arfima(&spec).unwrap();
    close(
        &[fit.d, fit.variance],
        &[0.06791567061414325, 4.868222756532566],
        2e-7,
    );
    close(&[fit.log_likelihood], &[-26.533557937445522], 2e-10);
    close(
        &fit.forecasts,
        &[
            -0.039161016050474326,
            0.007403970824020402,
            0.022838545037328874,
        ],
        2e-7,
    );
}

#[test]
fn conditional_mean_estimation_and_zero_order_reduction() {
    let mut spec = ArfimaSpec {
        y: levels(),
        periods: None,
        p: 1,
        q: 0,
        d: Some(0.25),
        mean: true,
        method: ArfimaMethod::Conditional,
        truncation: 5,
        horizon: 3,
        fixed: None,
    };
    let fit = arfima(&spec).unwrap();
    close(&fit.ar, &[-0.2701425925001271], 2e-7);
    close(
        &[fit.mean, fit.variance],
        &[0.45606407321034687, 4.751362346052777],
        2e-7,
    );
    close(&[fit.log_likelihood], &[-24.17969649166048], 2e-10);
    spec.d = Some(0.);
    spec.mean = false;
    spec.method = ArfimaMethod::DurbinLevinson;
    let fit = arfima(&spec).unwrap();
    assert!(!fit.estimated_d);
    close(&fit.ar, &[0.016_973_156_860_279_29], 2e-7);
    close(&[fit.variance], &[4.915134203432069], 2e-7);
    close(&[fit.log_likelihood], &[-26.581320811808933], 2e-10);
    spec.y = vec![2., -1., 4.];
    spec.horizon = 2;
    spec.fixed = Some(ArfimaFixed {
        ar: vec![0.5],
        ma: vec![],
        mean: 0.,
        variance: 2.,
    });
    let fixed = arfima(&spec).unwrap();
    close(&fixed.forecasts, &[2., 1.], 2e-12);
    close(&fixed.forecast_variance, &[2., 2.5], 2e-12);
}

#[test]
fn fractional_orders_roots_fixed_point_contract_and_work_limits() {
    let mut spec = mixed(ArfimaMethod::Conditional);
    for d in [Some(0.5), Some(-0.5), None, Some(f64::NAN)] {
        spec.d = d;
        assert!(matches!(arfima(&spec), Err(Error::Validation(_))));
    }
    spec.d = Some(0.25);
    spec.fixed.as_mut().unwrap().ma = vec![1.];
    assert!(matches!(arfima(&spec), Err(Error::Validation(_))));
    spec.fixed.as_mut().unwrap().ma = vec![0.];
    spec.fixed.as_mut().unwrap().ar = vec![1.2];
    assert!(matches!(arfima(&spec), Err(Error::Validation(_))));
    let mut spec = mixed(ArfimaMethod::DurbinLevinson);
    spec.periods = Some(vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12]);
    assert!(matches!(arfima(&spec), Err(Error::Validation(_))));
    spec.periods = None;
    spec.horizon = usize::MAX;
    assert!(matches!(arfima(&spec), Err(Error::Validation(_))));
    spec.horizon = 1;
    spec.truncation = 0;
    assert!(matches!(arfima(&spec), Err(Error::Validation(_))));
}

#[test]
fn trimmed_gph_and_local_whittle_retain_the_specified_frequency_range() {
    let mut spec = MemoryTestSpec {
        y: levels(),
        periods: None,
        method: MemoryMethod::Gph,
        bandwidth: 5,
        trim: 0,
        null: 0.,
    };
    let all = memory_test(&spec).unwrap();
    close(
        &[all.d, all.std_error],
        &[-0.09788967697752664, 0.6036562875780933],
        2e-12,
    );
    spec.trim = 1;
    let fit = memory_test(&spec).unwrap();
    assert_eq!((fit.trim, fit.bandwidth, fit.retained), (1, 5, 4));
    close(
        &[
            fit.d,
            fit.std_error,
            fit.regression_std_error.unwrap(),
            fit.p_value.unwrap(),
        ],
        &[
            -0.18874734595199774,
            1.2788788584013735,
            0.9819540980036163,
            0.8826678192312285,
        ],
        2e-12,
    );
    spec.method = MemoryMethod::LocalWhittle;
    let fit = memory_test(&spec).unwrap();
    assert!(!fit.boundary);
    assert_eq!(fit.regression_std_error, None);
    close(
        &[fit.d, fit.std_error, fit.p_value.unwrap()],
        &[-0.15129201923068764, 0.25, 0.5450673245820876],
        2e-12,
    );
    spec.y = vec![-2., 0., 2., 1., -1., -2., 1., 0., 2., 1., -1., 0.];
    let upper = memory_test(&spec).unwrap();
    assert!(upper.boundary);
    assert_eq!(upper.p_value, None);
    close(&[upper.d], &[0.5], 0.);
}

#[test]
fn no_frequency_inference_from_empty_power_or_unsupported_bins() {
    let mut spec = MemoryTestSpec {
        y: levels(),
        periods: None,
        method: MemoryMethod::Gph,
        bandwidth: 6,
        trim: 0,
        null: 0.,
    };
    assert!(matches!(memory_test(&spec), Err(Error::Validation(_))));
    spec.bandwidth = 5;
    spec.trim = 3;
    assert!(matches!(memory_test(&spec), Err(Error::Validation(_))));
    spec.trim = 0;
    spec.y = vec![1., -1., 1., -1., 1., -1., 1., -1., 1., -1., 1., -1.];
    assert!(matches!(memory_test(&spec), Err(Error::Validation(_))));
    spec.y = levels();
    spec.periods = Some(vec![1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13]);
    assert!(matches!(memory_test(&spec), Err(Error::Validation(_))));
}

#[test]
fn fixed_zero_order_recovers_conditional_and_exact_arma_with_a_mean() {
    let mut spec = mixed(ArfimaMethod::Conditional);
    spec.d = Some(0.);
    let css = arfima(&spec).unwrap();
    assert_eq!(css.start, 1);
    close(&[css.log_likelihood], &[-27.508385665293016], 2e-12);
    close(
        &css.forecasts,
        &[0.38174317568000005, 0.621110111488, 0.7048885390208],
        2e-12,
    );
    close(&css.forecast_variance, &[2., 2.045, 2.0505125], 2e-12);
    spec.method = ArfimaMethod::DurbinLevinson;
    let exact = arfima(&spec).unwrap();
    assert_eq!(exact.start, 0);
    close(&[exact.log_likelihood], &[-29.00807366561579], 2e-12);
    close(
        &exact.forecasts,
        &[0.38174317066382024, 0.621110109732337, 0.7048885384063179],
        2e-12,
    );
    close(&exact.forecast_variance, &[2., 2.045, 2.0505125], 2e-12);
}

#[test]
fn negative_order_conditions_on_the_full_stationary_history() {
    let spec = ArfimaSpec {
        y: levels(),
        periods: None,
        method: ArfimaMethod::DurbinLevinson,
        p: 0,
        q: 0,
        d: Some(-0.3),
        mean: false,
        truncation: 5,
        horizon: 3,
        fixed: Some(ArfimaFixed {
            ar: vec![],
            ma: vec![],
            mean: 0.,
            variance: 1.,
        }),
    };
    let fit = arfima(&spec).unwrap();
    close(&[fit.log_likelihood], &[-47.344324775025946], 2e-12);
    close(
        &fit.forecasts,
        &[
            -0.002284130229904861,
            -0.13420111596020212,
            -0.13830017253307866,
        ],
        2e-12,
    );
    close(
        &fit.forecast_variance,
        &[1.007053079869984, 1.0931328049399944, 1.1030924425514006],
        2e-12,
    );
}
