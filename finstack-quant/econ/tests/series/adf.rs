//! Augmented Dickey–Fuller checks at fixed lag orders across deterministic terms.
//! Translation and unit changes exercise the regression with a constant.

use finstack_quant_econ::{AdfRegression, AdfSpec, adf};

const LEVELS: [f64; 32] = [
    10., 12., 13., 17., 15., 19., 22., 21., 24., 22., 20., 23., 17., 19., 15., 16., 18., 14., 12.,
    16., 19., 17., 12., 13., 15., 14., 17., 15., 18., 21., 16., 14.,
];

#[test]
fn constant_regression_is_invariant_to_translation_and_units() {
    let spec = AdfSpec {
        lags: 1,
        regression: AdfRegression::Constant,
    };
    let fit = adf(&LEVELS, &spec).unwrap();
    for y in [
        LEVELS.map(|v| v + 1e14),
        LEVELS.map(|v| -v * 1e-210),
        LEVELS.map(|v| v * 1e260),
    ] {
        let other = adf(&y, &spec).unwrap();
        assert!((fit.statistic - other.statistic).abs() < 1e-12);
    }
}

#[test]
fn fixed_orders_match_statsmodels_for_all_three_regressions() {
    // statsmodels 0.15.0, adfuller(LEVELS, maxlag=p, autolag=None,
    // regression=code, result_object=False), codes n, c, ct.
    // Exercise both branches of the tau approximations, with ordinary
    // Dickey–Fuller and with one or three lagged changes.
    use AdfRegression::{Constant, None, Trend};
    for (regression, lags, reference) in [
        (
            None,
            0,
            [
                -0.3126467887046147,
                0.5711666489616534,
                -2.6416367741935485,
                -1.9521180087946024,
                -1.6102250015105233,
            ],
        ),
        (
            Constant,
            0,
            [
                -2.9967561046601867,
                0.03519845180226892,
                -3.661428725118324,
                -2.960525341210433,
                -2.6193188033298647,
            ],
        ),
        (
            Trend,
            0,
            [
                -3.1263021748107778,
                0.1001116516714855,
                -4.284890375281125,
                -3.5630415894061964,
                -3.2152919724077744,
            ],
        ),
        (
            Constant,
            1,
            [
                -2.5411223289651224,
                0.10578664483635297,
                -3.6699197407407405,
                -2.9640707407407407,
                -2.621171111111111,
            ],
        ),
        (
            Trend,
            3,
            [
                -2.400115228394237,
                0.37955767456007183,
                -4.3244664923469385,
                -3.580882474489796,
                -3.2254187317784258,
            ],
        ),
    ] {
        let fit = adf(&LEVELS, &AdfSpec { lags, regression }).unwrap();
        assert_eq!(fit.regression, regression);
        assert_eq!(fit.lags, lags);
        assert_eq!(fit.n_obs, LEVELS.len() - 1 - lags);
        let results = [
            fit.statistic,
            fit.p_value,
            fit.critical_1pct,
            fit.critical_5pct,
            fit.critical_10pct,
        ];
        for (value, expected) in results.into_iter().zip(reference) {
            assert!(
                (value - expected).abs() < 1e-12,
                "{regression:?}({lags}): {value} vs {expected}"
            );
        }
    }
    let centered = LEVELS.map(|v| v - 17.0);
    let fit = adf(
        &centered,
        &AdfSpec {
            lags: 1,
            regression: None,
        },
    )
    .unwrap();
    assert!((fit.p_value - 0.00938293072548633).abs() < 1e-12);
}

#[test]
fn rejects_degenerate_designs_and_invalid_lags() {
    let mut spec = AdfSpec {
        lags: 0,
        regression: AdfRegression::Constant,
    };
    for y in [
        &[][..],
        &[1., 2., 4.],
        &[1., 1., 1., 1.],
        &[1., 2., 3., 4., 5., 6.],
        &[1., 2., 4., 8., 16.],
        &[1., 2., 3., 4., f64::INFINITY],
        &[1., 2., f64::NAN, 4., 5.],
    ] {
        assert!(adf(y, &spec).is_err(), "{y:?}");
    }
    spec.lags = 1;
    assert!(adf(&[1., 2., 1., 2., 1., 2., 1.], &spec).is_err());
    spec.lags = usize::MAX;
    assert!(adf(&LEVELS, &spec).is_err());
    spec.lags = 1000;
    assert!(adf(&vec![1.; 5000], &spec).is_err());
}
