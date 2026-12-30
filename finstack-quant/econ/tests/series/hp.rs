//! Hodrick–Prescott filter checks cover the quarterly penalty, affine histories and
//! repeated filtering of the previous residual on the original period grid.
//! Fixed dense R comparisons and hand controls in tests/reference/hp.md.

use finstack_quant_core::Error;
use finstack_quant_econ::{HpSpec, hp};

fn impulse() -> HpSpec {
    HpSpec {
        y: vec![1., 2., 10., 4., 5.],
        periods: Some(vec![-2, -1, 0, 1, 2]),
        lambda: 1.,
        iterations: 1,
    }
}

fn close(actual: &[f64], expected: &[f64], tolerance: f64) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &b) in actual.iter().zip(expected) {
        assert!((a - b).abs() <= tolerance, "{a} vs {b}");
    }
}

#[test]
fn hp_preserves_periods_and_boosts_the_previous_residual() {
    let fit = hp(&impulse()).unwrap();
    assert_eq!(fit.periods, [-2, -1, 0, 1, 2]);
    assert_eq!(fit.iterations, 1);
    assert_eq!(fit.lambda.to_bits(), 1.0_f64.to_bits());
    close(
        &fit.trend,
        &[
            1.291666666666667,
            3.75,
            5.916666666666666,
            5.75,
            5.291666666666666,
        ],
        2e-13,
    );
    close(
        &fit.cycle,
        &[
            -0.2916666666666666,
            -1.75,
            4.083333333333334,
            -1.75,
            -0.2916666666666666,
        ],
        2e-13,
    );
    let boosted = hp(&HpSpec {
        iterations: 2,
        ..impulse()
    })
    .unwrap();
    assert_eq!(boosted.iterations, 2);
    close(
        &boosted.trend,
        &[
            0.8177083333333334,
            3.8229166666666665,
            6.71875,
            5.822916666666666,
            4.817708333333333,
        ],
        2e-13,
    );
    close(
        &boosted.cycle,
        &[
            0.1822916666666666,
            -1.8229166666666665,
            3.28125,
            -1.8229166666666665,
            0.1822916666666666,
        ],
        2e-13,
    );
}

#[test]
fn hp_quarterly_penalty_matches_dense_level_solve() {
    let fit = hp(&HpSpec {
        y: vec![4., 1., 2., 8., 3., 7., 9., 2.],
        periods: None,
        lambda: 1600.,
        iterations: 1,
    })
    .unwrap();
    assert_eq!(fit.periods, [0, 1, 2, 3, 4, 5, 6, 7]);
    close(
        &fit.trend,
        &[
            2.995259477123886,
            3.426511132530437,
            3.858390750763785,
            4.290009725192895,
            4.719317954967502,
            5.146584083159102,
            5.571002179117327,
            5.99292469713984,
        ],
        2e-11,
    );
    close(
        &fit.cycle,
        &[
            1.004740522876114,
            -2.426511132530437,
            -1.858390750763785,
            3.709990274807105,
            -1.719317954967502,
            1.853415916840899,
            3.428997820882673,
            -3.99292469713984,
        ],
        2e-11,
    );
}

#[test]
fn hp_retains_affine_histories_and_handles_shortest_sample() {
    let affine = hp(&HpSpec {
        y: vec![-1., 2., 5., 8., 11.],
        lambda: 1600.,
        iterations: 5,
        ..impulse()
    })
    .unwrap();
    assert_eq!(affine.trend, [-1., 2., 5., 8., 11.]);
    assert_eq!(affine.cycle, [0.; 5]);
    let shortest = hp(&HpSpec {
        y: vec![0., 7., 0.],
        periods: None,
        ..impulse()
    })
    .unwrap();
    close(&shortest.trend, &[2., 3., 2.], 2e-13);
    close(&shortest.cycle, &[-2., 4., -2.], 2e-13);
    let identity = hp(&HpSpec {
        lambda: 0.,
        ..impulse()
    })
    .unwrap();
    assert_eq!(identity.trend, [1., 2., 10., 4., 5.]);
    assert_eq!(identity.cycle, [0.; 5]);
}

#[test]
fn hp_rejects_invalid_support_or_options_before_solving() {
    for dates in [
        vec![1, 2, 4, 5, 6],
        vec![0, 1, 1, 2, 3],
        vec![5, 4, 3, 2, 1],
        vec![1, 2],
        vec![i32::MAX, i32::MIN, 0, 1, 2],
    ] {
        assert!(matches!(
            hp(&HpSpec {
                periods: Some(dates),
                ..impulse()
            }),
            Err(Error::Validation(_))
        ));
    }
    for spec in [
        HpSpec {
            y: vec![0., 1.],
            periods: None,
            ..impulse()
        },
        HpSpec {
            y: vec![0., 1., f64::NAN],
            periods: None,
            ..impulse()
        },
        HpSpec {
            lambda: -1.,
            ..impulse()
        },
        HpSpec {
            lambda: f64::INFINITY,
            ..impulse()
        },
        HpSpec {
            iterations: 0,
            ..impulse()
        },
        HpSpec {
            iterations: usize::MAX,
            ..impulse()
        },
    ] {
        assert!(matches!(hp(&spec), Err(Error::Validation(_))));
    }
}
