//! Explosive root and variance tests check search windows, dated endpoints and seeded
//! bootstrap results.
//! D042 and D043. The econ goldens hold the comparisons with independent controls.

use finstack_quant_core::Error;
use finstack_quant_econ::{
    BubbleCalibration, BubbleSpec, VarianceTestsSpec, VarianceWild, bubble_scan, variance_tests,
};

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
