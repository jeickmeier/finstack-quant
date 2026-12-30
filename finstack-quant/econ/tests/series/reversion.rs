//! Hurst and autoregressive persistence tests cover paired levels, signed slopes and shock
//! decay in periods. Nonstationary fits have no finite half-life.

use finstack_quant_econ::{hurst, mean_reversion};

const LEVELS: [f64; 16] = [
    10., 12., 13., 17., 15., 19., 22., 21., 24., 22., 20., 23., 17., 19., 15., 16.,
];

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-13 * expected.abs().max(1.0),
        "{actual} vs {expected}"
    );
}

#[test]
fn hurst_matches_overlapping_increment_regression() {
    // NumPy 2.5.1, sd[h] = std(y[h:] - y[:-h], ddof=0) for h = 1..5,
    // then polyfit(log(arange(1, 6)), log(sd), 1)[0].
    let fit = hurst(&LEVELS, 5).unwrap();
    assert_eq!(fit.n_obs, LEVELS.len());
    assert_eq!(fit.max_lag, 5);
    assert_eq!(fit.lag_std_dev.len(), 5);
    for (&sd, reference) in fit.lag_std_dev.iter().zip([
        2.961981318869742,
        3.2646842520075543,
        4.434933940122946,
        5.643949562732349,
        6.052115264397541,
    ]) {
        close(sd, reference);
    }
    close(fit.exponent, 0.47882561296108755);
}

#[test]
fn two_lags_preserve_a_negative_slope() {
    let fit = hurst(&[1., 3., 1., 3.05], 2).unwrap();
    close(fit.exponent, -6.24603785863809);
}

#[test]
fn reversion_matches_exact_paired_moments() {
    // Rational OLS from the 15 adjacent pairs with a free intercept.
    let fit = mean_reversion(&LEVELS).unwrap();
    assert_eq!(fit.n_obs, 15);
    close(fit.phi, 0.6180811808118081);
    close(fit.intercept, 7.249077490774908);
    close(fit.equilibrium.unwrap(), 18.980676328502415);
    close(fit.half_life.unwrap(), 1.440648682823572);
}

#[test]
fn half_life_tracks_shock_magnitude_in_periods() {
    // The gap to 10 halves at each step, with and without a sign flip.
    for (levels, phi) in [([18., 14., 12., 11.], 0.5), ([18., 6., 12., 9.], -0.5)] {
        let fit = mean_reversion(&levels).unwrap();
        close(fit.phi, phi);
        close(fit.equilibrium.unwrap(), 10.);
        close(fit.half_life.unwrap(), 1.);
    }
    let no_memory = mean_reversion(&[4., 6., 6.]).unwrap();
    assert_eq!(no_memory.phi, 0.);
    assert_eq!(no_memory.equilibrium, Some(6.));
    assert_eq!(no_memory.half_life, Some(0.));
}

#[test]
fn unit_roots_and_explosive_fits_have_no_half_life_or_long_run_mean() {
    for (levels, phi) in [
        ([1., 2., 3., 4.], 1.),
        // Positive residual variance, but the centred products still sum
        // to exactly the same 2/3 as the centred predictor squares.
        ([2., 1., 2., 5.], 1.),
        ([1., 2., 1., 2.], -1.),
        ([1., 2., 4., 8.], 2.),
        ([1., -2., 4., -8.], -2.),
    ] {
        let fit = mean_reversion(&levels).unwrap();
        close(fit.phi, phi);
        assert_eq!(fit.equilibrium, None);
        assert_eq!(fit.half_life, None);
    }
}

#[test]
fn scaling_or_shifting_levels_preserves_persistence() {
    // Adjacent-pair OLS and NumPy overlapping-increment references in
    // each native unit. The translated equilibrium has a 0.125-unit ULP.
    for (scale, offset, equilibrium, eq_budget, dispersion) in [
        (
            1e200,
            0.,
            1.8980676328502415e201,
            1.898e188,
            [
                2.9619813188697418e+200,
                3.264684252007554e+200,
                4.4349339401229456e+200,
                5.643949562732349e+200,
                6.0521152643975404e+200,
            ],
        ),
        (
            1e-200,
            0.,
            1.8980676328502416e-199,
            1.898e-212,
            [
                2.961981318869742e-200,
                3.2646842520075545e-200,
                4.4349339401229455e-200,
                5.643949562732349e-200,
                6.052115264397541e-200,
            ],
        ),
        (
            -1.,
            1e15,
            999999999999981.,
            0.125,
            [
                2.961981318869742,
                3.2646842520075543,
                4.434933940122946,
                5.643949562732349,
                6.052115264397541,
            ],
        ),
    ] {
        let levels = LEVELS.map(|x| scale * x + offset);
        let fit = mean_reversion(&levels).unwrap();
        close(fit.phi, 0.6180811808118081);
        close(fit.half_life.unwrap(), 1.440648682823572);
        assert!((fit.equilibrium.unwrap() - equilibrium).abs() <= eq_budget);
        let hurst_fit = hurst(&levels, 5).unwrap();
        close(hurst_fit.exponent, 0.47882561296108755);
        assert_eq!(hurst_fit.lag_std_dev.len(), 5);
        for (sd, expected) in hurst_fit.lag_std_dev.iter().zip(dispersion) {
            assert!((sd - expected).abs() <= 1e-13 * expected);
        }
    }
}

#[test]
fn reject_unidentified_or_invalid_fits_before_reporting_statistics() {
    for levels in [
        &[][..],
        &[1., 2.],
        &[1., 1., 1., 2.],
        &[1., 2., 3., f64::NAN],
    ] {
        assert!(mean_reversion(levels).is_err());
    }
    for lag in [0, 1, LEVELS.len() - 1, usize::MAX] {
        assert!(hurst(&LEVELS, lag).is_err());
    }
    assert!(hurst(&[], 2).is_err());
    assert!(hurst(&[1., 2., 3., f64::INFINITY], 2).is_err());
    assert!(hurst(&[1., 2., 3., 4.], 2).is_err());
    assert!(hurst(&[1., 2., 1., 2.], 2).is_err());
    assert!(hurst(&[-f64::MAX, f64::MAX, 1., 2.], 2).is_err());
    assert!(hurst(&vec![0.; 40_000], 30_000).is_err());
    assert!(mean_reversion(&[1., 1.5, f64::MAX]).is_err());
    assert!(mean_reversion(&[1e308, 1e-305, 2e-305, 3e-305]).is_err());
}
