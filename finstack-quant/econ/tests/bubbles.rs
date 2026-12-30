//! Explosive root and variance tests check search windows, dated endpoints and seeded
//! bootstrap results.
//! D042 and D043. See golden/bubbles.md for independent controls and error budgets.

use finstack_quant_core::{Error, Result};
use finstack_quant_econ::{
    BubbleCalibration, BubbleEpisode, BubbleSpec, SimulatedTail, VarianceTestsFit,
    VarianceTestsSpec, VarianceWild, WrightScore, bubble_scan, variance_tests,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
struct Scan {
    adf: Vec<f64>,
    bsadf: Vec<f64>,
    start: Vec<i32>,
    sadf: f64,
    gsadf: f64,
}

#[derive(Deserialize)]
struct Band {
    p_bounds: [f64; 2],
    cv_bounds: [f64; 2],
}

#[derive(Deserialize)]
struct Wright {
    ratio: f64,
    statistic: f64,
    test: Band,
}

#[derive(Deserialize)]
struct Path {
    seed: u64,
    y: Vec<f64>,
}

#[derive(Deserialize)]
struct Controls {
    host_y: Vec<f64>,
    host_scan: Scan,
    augmented: Scan,
    host_vr: Vec<f64>,
    host_stats: [[f64; 2]; 3],
    wild_y: Vec<f64>,
    wild_bands: Vec<Band>,
    dax: Vec<f64>,
    dax_sadf: f64,
    dax_gsadf: f64,
    vr_y: Vec<f64>,
    lm_stats: [[f64; 2]; 3],
    maximum: [f64; 2],
    joint_p: [f64; 2],
    joint_cutoff: f64,
    kim_bands: [Band; 3],
    wright: [[Wright; 4]; 2],
    paths: Vec<Path>,
    size_limits: [usize; 2],
}

fn controls() -> Controls {
    load_suite_from_str::<Controls>(include_str!("golden/bubbles.json"))
        .expect("R controls")
        .cases
        .remove(0)
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 2e-10, "{actual} vs {expected}");
}

fn check_band(tail: SimulatedTail, reference: &Band) {
    let [lo, hi] = reference.p_bounds;
    assert!(
        (lo..=hi).contains(&tail.p_value),
        "{tail:?} outside [{lo}, {hi}]"
    );
    let [lo, hi] = reference.cv_bounds;
    assert!(
        tail.critical >= lo - 2e-10 && tail.critical <= hi + 2e-10,
        "{tail:?} outside [{lo}, {hi}]"
    );
}

fn scan_spec(y: Vec<f64>) -> BubbleSpec {
    BubbleSpec {
        y,
        first: 1,
        lags: 0,
        min_window: 6,
        duration: 2,
        calibration: BubbleCalibration::WildNormal,
        level: 0.95,
        replications: 39,
        seed: 421,
    }
}

#[test]
fn expanding_and_backward_paths_match_every_r_window_maximum() -> Result<()> {
    let c = controls();
    let mut spec = scan_spec(c.host_y);
    for (lag, target, first, end) in [(0, c.host_scan, 2, 7), (1, c.augmented, 3, 8)] {
        spec.lags = lag;
        let fit = bubble_scan(&spec)?;
        close(fit.sadf, target.sadf);
        close(fit.gsadf, target.gsadf);
        assert_eq!(fit.lags, lag);
        assert_eq!(fit.first, 1);
        assert_eq!(fit.last, 13);
        assert_eq!(fit.path.len(), target.adf.len());
        assert_eq!(fit.path[0].first_response, first);
        assert_eq!(fit.path[0].end, end);
        for (i, point) in fit.path.iter().enumerate() {
            close(point.adf, target.adf[i]);
            close(point.bsadf, target.bsadf[i]);
            assert_eq!(point.start, target.start[i]);
        }
    }
    Ok(())
}

#[test]
fn published_exuber_weekly_dax_benchmark() -> Result<()> {
    let c = controls();
    let mut spec = scan_spec(c.dax);
    spec.lags = 1;
    spec.min_window = 38;
    spec.replications = 19;
    spec.calibration = BubbleCalibration::GaussianWalk;
    let fit = bubble_scan(&spec)?;
    assert_eq!(fit.n_obs, 372);
    assert_eq!(fit.path.len(), 333);
    // Published output is rounded to two decimal places.
    assert!((fit.sadf - 4.95).abs() <= 0.005);
    assert!((fit.gsadf - 5.18).abs() <= 0.005);
    close(fit.sadf, c.dax_sadf);
    close(fit.gsadf, c.dax_gsadf);
    Ok(())
}

#[test]
fn wild_critical_paths_match_complete_sign_distribution_and_date_runs() -> Result<()> {
    let c = controls();
    let mut spec = BubbleSpec {
        y: c.wild_y,
        first: 90,
        lags: 0,
        min_window: 5,
        duration: 3,
        calibration: BubbleCalibration::WildRademacher,
        replications: 1999,
        level: 0.85,
        seed: 14414,
    };
    let fit = bubble_scan(&spec)?;
    check_band(fit.sadf_test, &c.wild_bands[0]);
    check_band(fit.gsadf_test, &c.wild_bands[1]);
    assert_eq!(fit.path.len(), 4);
    for (i, point) in fit.path.iter().enumerate() {
        check_band(point.adf_test, &c.wild_bands[2 + i]);
        check_band(point.bsadf_test, &c.wild_bands[6 + i]);
    }
    let expected = [BubbleEpisode { start: 96, end: 98 }];
    assert_eq!(fit.sadf_episodes, expected);
    assert_eq!(fit.episodes, expected);
    spec.duration = 4;
    assert!(bubble_scan(&spec)?.episodes.is_empty());
    Ok(())
}

#[test]
fn gaussian_walk_rejection_counts_stay_in_predeclared_binomial_interval() -> Result<()> {
    let c = controls();
    assert_eq!(c.paths.len(), 100);
    let mut sadf = 0;
    let mut gsadf = 0;
    for sample in c.paths {
        let fit = bubble_scan(&BubbleSpec {
            y: sample.y,
            first: 0,
            lags: 0,
            min_window: 6,
            duration: 1,
            calibration: BubbleCalibration::GaussianWalk,
            level: 0.9,
            replications: 19,
            seed: sample.seed,
        })?;
        sadf += usize::from(fit.sadf_test.reject);
        gsadf += usize::from(fit.gsadf_test.reject);
    }
    let [lo, hi] = c.size_limits;
    assert!((lo..=hi).contains(&sadf), "SADF rejected {sadf}/100");
    assert!((lo..=hi).contains(&gsadf), "GSADF rejected {gsadf}/100");
    Ok(())
}

fn vr_spec(y: Vec<f64>) -> VarianceTestsSpec {
    VarianceTestsSpec {
        y,
        first: 20,
        horizons: vec![2, 3],
        level: 0.95,
        wild: Some(VarianceWild::Normal),
        replications: 39,
        seed: 901,
    }
}

fn check_lm(fit: &VarianceTestsFit, expected: &[[f64; 2]; 3]) {
    assert_eq!(fit.tests.len(), 2);
    assert_eq!(fit.tests[0].first_response, 22);
    assert_eq!(fit.tests[1].first_response, 23);
    for (i, row) in fit.tests.iter().enumerate() {
        close(row.ratio, expected[0][i]);
        close(row.statistic, expected[1][i]);
        close(row.robust_statistic, expected[2][i]);
    }
}

#[test]
fn lo_mackinlay_chow_denning_wright_and_kim_match_finite_and_normal_laws() -> Result<()> {
    let c = controls();
    let example = variance_tests(&vr_spec(c.host_vr))?;
    check_lm(&example, &c.host_stats);
    let mut spec = vr_spec(c.vr_y);
    spec.wild = Some(VarianceWild::Rademacher);
    spec.replications = 4999;
    let fit = variance_tests(&spec)?;
    check_lm(&fit, &c.lm_stats);
    close(fit.chow_denning, c.maximum[0]);
    close(fit.robust_chow_denning, c.maximum[1]);
    close(fit.chow_denning_p_value, c.joint_p[0]);
    close(fit.robust_chow_denning_p_value, c.joint_p[1]);
    close(fit.joint_critical, c.joint_cutoff);
    check_band(fit.joint_wild_test.unwrap(), &c.kim_bands[2]);
    let scores = [
        WrightScore::R1,
        WrightScore::R2,
        WrightScore::S1,
        WrightScore::S2,
    ];
    for (i, row) in fit.tests.iter().enumerate() {
        check_band(row.wild_test.unwrap(), &c.kim_bands[i]);
        assert_eq!(row.wright.len(), 4);
        for (j, actual) in row.wright.iter().enumerate() {
            let expected = &c.wright[i][j];
            assert_eq!(actual.score, scores[j]);
            close(actual.ratio, expected.ratio);
            close(actual.statistic, expected.statistic);
            check_band(actual.test, &expected.test);
        }
    }
    Ok(())
}

#[test]
fn invalid_windows_periods_variance_and_resource_limits_fail() {
    let good = scan_spec(vec![
        0.0, 2.0, -1.0, 3.0, 2.0, 5.0, 3.0, 7.0, 11.0, 19.0, 32.0, 53.0, 89.0,
    ]);
    for spec in [
        BubbleSpec {
            min_window: 2,
            ..good.clone()
        },
        BubbleSpec {
            duration: 8,
            ..good.clone()
        },
        BubbleSpec {
            duration: 0,
            ..good.clone()
        },
        BubbleSpec {
            seed: 1_u64 << 53,
            ..good.clone()
        },
        BubbleSpec {
            lags: usize::MAX,
            ..good.clone()
        },
        BubbleSpec {
            first: i32::MAX,
            ..good.clone()
        },
        BubbleSpec {
            replications: usize::MAX,
            ..good.clone()
        },
        BubbleSpec {
            level: 0.99,
            ..good.clone()
        },
        BubbleSpec {
            y: vec![0., 1., 2., f64::NAN],
            ..good
        },
    ] {
        assert!(matches!(bubble_scan(&spec), Err(Error::Validation(_))));
    }
    assert!(
        bubble_scan(&BubbleSpec {
            y: vec![0., 1., 2., 3., 4., 5., 6., 7.],
            ..good
        })
        .is_err()
    );
    let vr = vr_spec(vec![1.0, 3.0, 2.0, 5.0, 4.0, 8.0, 2.0, 6.0, 7.0, 4.0, 9.0]);
    for spec in [
        VarianceTestsSpec {
            horizons: vec![2, 2],
            ..vr.clone()
        },
        VarianceTestsSpec {
            horizons: vec![10],
            ..vr.clone()
        },
        VarianceTestsSpec {
            replications: usize::MAX,
            ..vr.clone()
        },
        VarianceTestsSpec {
            first: i32::MAX,
            ..vr.clone()
        },
        VarianceTestsSpec {
            seed: 1_u64 << 53,
            ..vr.clone()
        },
        VarianceTestsSpec {
            y: vec![0., 1., 2., 3., 4., 5., 6.],
            ..vr
        },
    ] {
        assert!(matches!(variance_tests(&spec), Err(Error::Validation(_))));
    }
}
