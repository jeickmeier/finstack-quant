//! Conditional volatility checks for asymmetric shocks and forecasts. Reference fits align
//! the initial variance and the first forecast uses the final observed shock exactly once.

use finstack_quant_core::Error;
use finstack_quant_econ::{
    GarchModel, GarchSpec, VolatilityDistribution, VolatilityMean, VolatilitySpec, garch,
    volatility_forecast,
};
use finstack_quant_test_utils::golden::load_suite_from_str;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    y: Vec<f64>,
    fits: Vec<Reference>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    spec: GarchSpec,
    coefficients: [f64; 6],
    log_likelihood: f64,
    variance: [f64; 4],
}

fn reference() -> Case {
    let suite = load_suite_from_str::<Case>(include_str!("golden/volatility.json")).unwrap();
    assert_eq!(suite.cases.len(), 1);
    suite.cases.into_iter().next().unwrap()
}

fn returns() -> Vec<f64> {
    serde_json::from_str(include_str!("data/volatility_returns.json")).unwrap()
}

fn compare(a: f64, b: f64) {
    assert!(
        (a - b).abs() < 1e-4 * (1. + b.abs()),
        "{a} differs from {b}"
    );
}

fn forecast(horizon: usize) -> VolatilitySpec {
    VolatilitySpec {
        horizon,
        seed: 42,
        simulations: 1000,
    }
}

#[test]
fn gjr_boundary_matches_sign_constrained_scipy_fit() {
    let y = [
        3, -2, 9, 9, -8, -2, 2, 0, 5, 9, -7, 0, -7, -5, -7, 1, 7, 8, -8, -3, -3, 8, -5, 7,
    ]
    .map(|x| f64::from(x) * 0.001);
    let fit = garch(
        &y,
        &GarchSpec {
            model: GarchModel::GjrGarch,
            ..GarchSpec::default()
        },
    )
    .unwrap();
    // tests/golden/volatility.py uses SLSQP on positive and negative slopes.
    assert!((fit.log_likelihood - 89.5011802648649).abs() < 1e-9);
    assert!((fit.next_variance - 5.069066681934672e-5).abs() < 1e-10);
    assert!(fit.std_errors.is_none());
    // Sign-specific constrained likelihood (positive slope free, other
    // slopes zero) from the offline SLSQP worksheet, checked by R simplex.
    // Estimate precision at this boundary is roughly one part per million.
    assert!(fit.beta < 1e-7);
    assert!((fit.alpha - 0.46930362340469195).abs() < 5e-7);
    assert!((fit.gamma.unwrap() + 0.46930362340469195).abs() < 5e-7);
    assert!((fit.omega - 2.7694775767280532e-5).abs() < 5e-11);
}

#[test]
fn changing_signs_alone_cannot_identify_garch_persistence() {
    let alternating = [0.0125, -0.0125].repeat(8);
    assert!(garch(&alternating, &GarchSpec::default()).is_err());
}

#[test]
fn fitted_models_match_arch_and_scipy_with_matched_initial_variance() {
    let case = reference();
    assert_eq!(case.fits.len(), 4);
    // Standardized innovations and following variance evaluated offline from
    // the four independent arch fits, in volatility.json order.
    let controls = [
        (
            [
                1.0346851596852868,
                3.7740728185972623,
                -0.4445293248894054,
                -1.5723247428824882,
            ],
            0.6911640663262257,
        ),
        (
            [
                1.0509325226388633,
                3.7714846961637356,
                -0.4130505498878246,
                -1.495610309854303,
            ],
            0.7522847384401499,
        ),
        (
            [
                1.0439057495801276,
                3.8256847590064202,
                -0.5726936406765206,
                -1.6693358404162433,
            ],
            0.6807571630504577,
        ),
        (
            [
                1.0634861333957968,
                3.857417899485628,
                -0.5518247994267285,
                -1.5886198340567708,
            ],
            0.7617757916308071,
        ),
    ];
    for (expected, (residuals, next)) in case.fits.into_iter().zip(controls) {
        let fit = garch(&case.y, &expected.spec).unwrap();
        let [omega, alpha, beta, gamma, mean, nu] = expected.coefficients;
        compare(fit.omega, omega);
        compare(fit.alpha, alpha);
        compare(fit.beta, beta);
        compare(fit.mean, mean);
        assert_eq!(fit.gamma.is_some(), fit.spec.model == GarchModel::Egarch);
        if let Some(g) = fit.gamma {
            compare(g, gamma);
        }
        assert_eq!(
            fit.nu.is_some(),
            fit.spec.distribution == VolatilityDistribution::StudentT
        );
        if let Some(df) = fit.nu {
            compare(df, nu);
        }
        assert!((fit.log_likelihood - expected.log_likelihood).abs() < 1e-6);
        for (k, (i, h)) in [0, 1, 2, case.y.len() - 1]
            .into_iter()
            .zip(expected.variance)
            .enumerate()
        {
            compare(fit.variance[i], h);
            compare(fit.standardized_residuals[i], residuals[k]);
        }
        let se = fit.std_errors.as_ref().unwrap();
        assert_eq!(fit.names.len(), se.len());
        assert!(se.iter().all(|v| v.is_finite() && *v > 0.));
        let one = volatility_forecast(&fit, &forecast(1)).unwrap();
        assert_eq!(one.paths, 0);
        compare(fit.next_variance, next);
        compare(one.variance[0], next);
        assert_eq!(one.variance, [fit.next_variance]);
        let many = volatility_forecast(&fit, &forecast(3));
        if fit.gamma.is_some() && fit.nu.is_some() {
            assert!(many.unwrap_err().to_string().contains("infinite"));
        } else {
            let many = many.unwrap();
            assert_eq!(many.variance[0], one.variance[0]);
            assert_eq!(many.paths, if fit.gamma.is_some() { 1000 } else { 0 });
            assert_eq!(many, volatility_forecast(&fit, &forecast(3)).unwrap());
        }
    }
}

#[test]
fn simulated_egarch_matches_the_exact_two_step_gaussian_moment() {
    let spec = GarchSpec {
        model: GarchModel::Egarch,
        ..GarchSpec::default()
    };
    let fit = garch(&returns(), &spec).unwrap();
    // R 4.6.1 optim (Nelder-Mead), zero-mean Gaussian EGARCH, with
    // mean square backcast. Direct Gaussian integration of the one-shock
    // conditional variance gives this second-step moment and a five-SE
    // budget of 0.004123368546752911 for 16,384 paths.
    let expected = 0.6621960301529893;
    assert!((fit.next_variance - 0.7149462437397865).abs() < 1e-5);
    let settings = VolatilitySpec {
        simulations: 16_384,
        ..forecast(2)
    };
    let prediction = volatility_forecast(&fit, &settings).unwrap();
    assert!((prediction.variance[1] - expected).abs() <= 0.004123368546752911);
}

#[test]
fn simulated_egarch_preserves_horizon_prefixes() {
    let spec = GarchSpec {
        model: GarchModel::Egarch,
        ..GarchSpec::default()
    };
    let fit = garch(&returns(), &spec).unwrap();
    let short = volatility_forecast(&fit, &forecast(2)).unwrap();
    let long = volatility_forecast(&fit, &forecast(4)).unwrap();
    assert_eq!(short.paths, 1000);
    assert_eq!(long.paths, 1000);
    assert_eq!(
        short
            .variance
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        long.variance[..2]
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        short
            .volatility
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        long.volatility[..2]
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );
}

#[test]
fn forecast_uses_the_last_shock_once() {
    // Independent R simplex fit on the volatility_returns.json series, zero mean
    // and sample mean square backcast. Compare both levels in native units
    // allowing 1e-5 for optimizing the conditional likelihood independently.
    let fit = garch(&returns(), &GarchSpec::default()).unwrap();
    let result = volatility_forecast(&fit, &forecast(3)).unwrap();
    assert_eq!(result.variance.len(), 3);
    assert_eq!(result.volatility.len(), 3);
    for (i, (variance, volatility)) in [
        (0.6169274389123508, 0.785447285890244),
        (0.5619837746832101, 0.7496557707929754),
        (0.5229999689712117, 0.7231873678177818),
    ]
    .into_iter()
    .enumerate()
    {
        assert!((result.variance[i] - variance).abs() < 1e-5);
        assert!((result.volatility[i] - volatility).abs() < 1e-5);
    }
}
#[test]
fn hand_forecast_uses_the_last_shock_once() {
    // A saved state small enough to follow by hand: omega 0.2, alpha 0.1,
    // beta 0.7, last variance 2 and last residual 3, so the last
    // standardized residual is 3 / sqrt(2).
    let mut fit = garch(&returns(), &GarchSpec::default()).unwrap();
    fit.omega = 0.2;
    fit.alpha = 0.1;
    fit.beta = 0.7;
    fit.persistence = 0.8;
    *fit.variance.last_mut().unwrap() = 2.;
    *fit.standardized_residuals.last_mut().unwrap() = 3. / 2f64.sqrt();
    fit.next_variance = 2.5;
    let result = volatility_forecast(&fit, &forecast(3)).unwrap();
    // Step 1 uses the last shock: 0.2 + 0.1 × 3² + 0.7 × 2 = 2.5.
    // Later steps use E[z²] = 1, so the shock enters once:
    // 0.2 + 0.8 × 2.5 = 2.2 and 0.2 + 0.8 × 2.2 = 1.96.
    // Volatilities are their square roots: √2.5, √2.2 and 1.4.
    for (i, (variance, volatility)) in [
        (2.5, 1.581_138_830_084_189_8),
        (2.2, 1.483_239_697_419_132_6),
        (1.96, 1.4),
    ]
    .into_iter()
    .enumerate()
    {
        assert!((result.variance[i] - variance).abs() < 1e-14);
        assert!((result.volatility[i] - volatility).abs() < 1e-14);
    }
}

#[test]
fn forecast_rejects_inconsistent_saved_state() {
    let mut fit = garch(&returns(), &GarchSpec::default()).unwrap();
    fit.next_variance = 1.;
    assert!(volatility_forecast(&fit, &forecast(2)).is_err());
}

#[test]
fn zero_mean_model_and_rescaling() {
    let y = [
        0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2.0, -1.5, 1.7, -1.9, 1.2, -1.0, 0.4, -0.3, 0.3, -0.2,
        0.3, -0.2, 1.6, -1.3, 1.9, -1.6, 1.3, -1.0, 0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3,
    ];
    let spec = GarchSpec::default();
    let a = garch(&y, &spec).unwrap();
    let b = garch(&y.map(|v| v / 100.), &spec).unwrap();
    assert_eq!(a.mean, 0.);
    // R conditional Gaussian likelihood, beta at the zero boundary.
    compare(a.omega, 0.38873166916658697);
    compare(a.persistence, 0.5631483029544309);
    compare(a.next_variance, 0.4394150164324897);
    assert!((b.omega - 3.8873166916658696e-5).abs() < 1e-8);
    compare(b.persistence, 0.5631483029544309);
    assert!((b.next_variance - 4.394150164324897e-5).abs() < 1e-8);
    assert!(volatility_forecast(&a, &forecast(0)).is_err());
    assert!(volatility_forecast(&a, &forecast(usize::MAX)).is_err());
    assert!(garch(&y[..11], &spec).is_err());
    assert!(garch(&[1.; 12], &spec).is_err());
    assert!(garch(&[f64::NAN; 12], &spec).is_err());
}

#[test]
fn extreme_scale_and_constant_mean_rejection() {
    let y = [
        0.2, -0.1, 0.1, -0.3, 0.2, -0.2, 2.0, -1.5, 1.7, -1.9, 1.2, -1.0, 0.4, -0.3, 0.3, -0.2,
        0.3, -0.2, 1.6, -1.3, 1.9, -1.6, 1.3, -1.0, 0.3, -0.5, 0.2, -0.2, 0.3, -0.2, 0.2, -0.3,
    ];
    let spec = GarchSpec {
        mean: VolatilityMean::Constant,
        ..GarchSpec::default()
    };
    // Constant-mean Gaussian maximum likelihood, R optim (Nelder-Mead),
    // backcast at the sample population variance. Native variances carry
    // the same 1e-4 absolute budget in base response units.
    for (unit, shift, mean, variance, tol) in [
        (1., 0., 0.12595030002966917, 0.4357201814684386, 1e-4),
        (1., 10., 10.12595030002967, 0.4357201814684386, 1e-4),
        (
            1e-100,
            0.,
            1.2595030002966916e-101,
            4.357201814684386e-201,
            1e-204,
        ),
        (
            1e100,
            0.,
            1.2595030002966918e99,
            4.357201814684386e199,
            1e196,
        ),
    ] {
        let fit = garch(&y.map(|v| v * unit + shift), &spec).unwrap();
        compare(fit.alpha, 0.7227155084437791);
        compare(fit.beta, 0.);
        assert!((fit.mean - mean).abs() < 1e-4 * unit);
        assert!((fit.next_variance - variance).abs() < tol);
    }

    assert!(garch(&[5.0; 12], &spec).is_err());

    // Representable extreme constant-mean scale (variance ~4.36e305 < f64::MAX).
    let fit = garch(&y.map(|v| v * 1e153), &spec).unwrap();
    compare(fit.alpha, 0.7227155084437791);
    compare(fit.beta, 0.);
    assert!((fit.mean - 1.259_503_000_296_691_8e152).abs() < 1e149);
    assert!((fit.next_variance - 4.357_201_814_684_386e305).abs() < 1e302);

    // Genuine variance overflow (> f64::MAX) and exp = 1024 ranges must return
    // Error::Computation cleanly without NaN, panic, or premature exponent overflow.
    assert!(matches!(
        garch(&y.map(|v| v * 1e155), &spec),
        Err(Error::Computation(_))
    ));
    let extreme_nonneg = [
        0.0, 1e308, 0.0, 1e308, 0.5e308, 1e308, 0.0, 0.2e308, 1e308, 0.0, 0.8e308, 1e308,
    ];
    let extreme_sym = [
        -1e308, 1e308, -0.5e308, 1e308, -1e308, 0.2e308, -1e308, 1e308, -0.8e308, 1e308, -1e308,
        0.4e308,
    ];
    assert!(matches!(
        garch(&extreme_nonneg, &spec),
        Err(Error::Computation(_))
    ));
    assert!(matches!(
        garch(&extreme_sym, &spec),
        Err(Error::Computation(_))
    ));
}

#[test]
fn zero_mean_gjr_rejects_one_signed_in_sample_shocks() {
    let spec = GarchSpec {
        model: GarchModel::GjrGarch,
        mean: VolatilityMean::Zero,
        ..GarchSpec::default()
    };
    let nonneg_in_sample = [0.0, 1.0, 2.0, 1.5, 3.0, 0.5, 2.5, 1.0, 4.0, 0.2, 1.8, -5.0];
    let nonpos_in_sample = [
        0.0, -1.0, -2.0, -1.5, -3.0, -0.5, -2.5, -1.0, -4.0, -0.2, -1.8, 5.0,
    ];
    for series in [nonneg_in_sample, nonpos_in_sample] {
        let err = garch(&series, &spec).unwrap_err();
        assert!(matches!(err, Error::Validation(_)), "got {err:?}");
        assert!(err.to_string().contains("positive and negative residuals"));
    }
}
