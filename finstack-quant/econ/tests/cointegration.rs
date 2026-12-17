//! References use independent residual regression and reduced-rank calculations.

use finstack_quant_econ::{
    AdfRegression::{self, Constant, None, Trend},
    EngleGrangerSpec, JohansenSpec, engle_granger, johansen,
};

const Y: [f64; 12] = [1., 3., 2., 2., 5., 7., 6., 8., 6., 5., 7., 9.];
const X: [f64; 12] = [3., 2., 4., 2., 3., 6., 7., 7., 6., 4., 5., 8.];

fn pair() -> Vec<f64> {
    Y.into_iter().zip(X).flat_map(|(y, x)| [y, x]).collect()
}

fn spec(regression: AdfRegression, lags: usize) -> JohansenSpec {
    JohansenSpec {
        names: vec!["y".into(), "x".into()],
        lags,
        regression,
    }
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-11, "{actual} != {expected}");
}

#[test]
fn ordered_two_step_hedge_matches_statsmodels() {
    // statsmodels 0.15.0 coint(Y,X,trend="c" or "ct",maxlag=lags,autolag=None).
    for (regression, lags, statistic, probability) in [
        (Constant, 0, -4.183889068458163, 0.00385826021486392),
        (Constant, 1, -2.1472791316936664, 0.45169333722302724),
        (Trend, 0, -4.274330663128841, 0.011907862648475282),
        (Trend, 1, -2.8737531029853303, 0.32182936282252084),
    ] {
        let fit = engle_granger(&Y, &X, &EngleGrangerSpec { lags, regression }).unwrap();
        assert_eq!(fit.n_obs, 11 - lags);
        close(fit.statistic, statistic);
        close(fit.p_value, probability);
        if regression == Constant {
            close(fit.intercept, 0.0252252252252227);
            close(fit.hedge_ratio, 1.064864864864865);
            close(fit.trend, 0.);
            close(fit.critical_1pct, -5.169149917355372);
            close(fit.critical_5pct, -3.9479820661157023);
            close(fit.critical_10pct, -3.4524929752066114);
        } else {
            close(fit.intercept, -0.1848828420256972);
            close(fit.hedge_ratio, 0.6255479969765678);
            close(fit.trend, 0.3533635676492819);
            close(fit.critical_1pct, -6.026005950413223);
            close(fit.critical_5pct, -4.7449551239669425);
            close(fit.critical_10pct, -4.185932464312547);
        }
        for (i, &r) in fit.residuals.iter().enumerate() {
            close(
                r + fit.intercept + fit.hedge_ratio * X[i] + fit.trend * (i + 1) as f64,
                Y[i],
            );
        }
    }
}

#[test]
fn two_period_lag_order_matches_statsmodels() {
    // statsmodels 0.15.0 coint_johansen(np.c_[Y,X],0,1).
    let result = johansen(&pair(), &spec(Constant, 2)).unwrap();
    assert_eq!(result.n_obs, 10);
    close(result.eigenvalues[0], 0.5495771546514379);
    close(result.eigenvalues[1], 0.0684363498443089);
    close(result.vectors[0][0], -0.7353623661615354);
    close(result.vectors[0][1], 1.);
    close(result.vectors[1][0], 1.);
    close(result.vectors[1][1], -0.2770823059436189);
    close(result.tests[0].trace, 8.684592415465875);
    close(result.tests[0].max_eigen, 7.975684810882799);
    close(result.tests[1].trace, 0.7089076045830754);
    assert_eq!(
        [
            result.tests[0].trace_critical_10pct,
            result.tests[0].trace_critical_5pct,
            result.tests[0].trace_critical_1pct,
        ],
        [13.4294, 15.4943, 19.9349]
    );
    assert_eq!(
        [
            result.tests[0].max_eigen_critical_10pct,
            result.tests[0].max_eigen_critical_5pct,
            result.tests[0].max_eigen_critical_1pct,
        ],
        [12.2971, 14.2639, 18.5200]
    );
    assert_eq!(result.trace_rank, 0);
    assert_eq!(result.max_eigen_rank, 0);
}

#[test]
fn levels_are_lagged_even_without_nuisance_differences() {
    // SciPy eigh(C @ solve(D,C.T),L), with C=Ylag' M ΔY, D=ΔY' M ΔY,
    // L=Ylag' M Ylag, M=I-Z pinv(Z), and Z the deterministic block.
    for (regression, trace, max_eigen, rank) in [
        (None, 17.4081284505733, 16.808436235392453, 1),
        (Constant, 20.59214038115409, 18.372324256515927, 1),
        (Trend, 29.46842902326195, 24.060897413651524, 2),
    ] {
        let result = johansen(&pair(), &spec(regression, 1)).unwrap();
        assert_eq!(result.n_obs, 11);
        close(result.tests[0].trace, trace);
        close(result.tests[0].max_eigen, max_eigen);
        assert_eq!(result.trace_rank, rank);
        assert_eq!(result.max_eigen_rank, rank);
    }
}

#[test]
fn arbitrary_units_and_column_permutation_preserve_the_system() {
    let original = johansen(&pair(), &spec(Constant, 2)).unwrap();
    let swapped: Vec<_> = Y
        .into_iter()
        .zip(X)
        .flat_map(|(y, x)| [(x + 1e14) * 4., y / 16.])
        .collect();
    let transformed = johansen(&swapped, &spec(Constant, 2)).unwrap();
    for i in 0..2 {
        close(original.eigenvalues[i], transformed.eigenvalues[i]);
        let a = &original.vectors[i];
        let b = &transformed.vectors[i];
        close(a[0] / a[1], b[1] / b[0] / 64.);
    }
}

#[test]
fn reject_invalid_or_unidentified_regressions() {
    let eg = EngleGrangerSpec {
        lags: 0,
        regression: Constant,
    };
    assert!(engle_granger(&Y, &Y, &eg).is_err());
    assert!(engle_granger(&Y, &X[1..], &eg).is_err());
    assert!(
        engle_granger(
            &Y,
            &X,
            &EngleGrangerSpec {
                lags: usize::MAX,
                ..eg
            }
        )
        .is_err()
    );
    assert!(
        engle_granger(
            &Y,
            &X,
            &EngleGrangerSpec {
                regression: None,
                ..eg
            }
        )
        .is_err()
    );
    let inputs = pair();
    for lag in [0, 4, usize::MAX] {
        assert!(johansen(&inputs, &spec(Constant, lag)).is_err());
    }
    let invalid = Y.into_iter().flat_map(|y| [y, y + 3.]).collect::<Vec<_>>();
    assert!(johansen(&invalid, &spec(Constant, 2)).is_err());
    // Neither hedge leg can disappear just because normalization underflows.
    let extreme: Vec<_> = Y
        .into_iter()
        .zip(X)
        .flat_map(|(y, x)| [y * 1e-250, x * 1e250])
        .collect();
    assert!(johansen(&extreme, &spec(Constant, 2)).is_err());
    assert!(johansen(&inputs[1..], &spec(Constant, 1)).is_err());
    let mut missing = inputs;
    missing[3] = f64::NAN;
    assert!(johansen(&missing, &spec(Constant, 1)).is_err());
}

#[test]
fn uniform_and_separated_feasible_column_scales_succeed() {
    let base = johansen(&pair(), &spec(Constant, 2)).unwrap();
    let tiny: Vec<_> = pair().into_iter().map(|v| v * 1e-200).collect();
    let fit_tiny = johansen(&tiny, &spec(Constant, 2)).unwrap();
    for i in 0..2 {
        close(fit_tiny.eigenvalues[i], base.eigenvalues[i]);
        close(
            fit_tiny.vectors[i][0] / fit_tiny.vectors[i][1],
            base.vectors[i][0] / base.vectors[i][1],
        );
    }
    let split: Vec<_> = Y
        .into_iter()
        .zip(X)
        .flat_map(|(y, x)| [y * 1e-100, x * 1e100])
        .collect();
    let fit_split = johansen(&split, &spec(Constant, 2)).unwrap();
    for i in 0..2 {
        close(fit_split.eigenvalues[i], base.eigenvalues[i]);
    }
}
