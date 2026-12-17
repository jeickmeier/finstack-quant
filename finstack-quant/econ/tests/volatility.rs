use finstack_quant_core::math::special_functions::norm_cdf;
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
    assert!(fit.beta < 1e-7 && (fit.alpha + fit.gamma.unwrap()).abs() < 1e-7);
    let likelihood = |positive: f64| {
        let mut h = y.iter().map(|v| v * v).sum::<f64>() / y.len() as f64;
        let mut ll = 0.;
        for e in y {
            ll -= 0.5 * ((std::f64::consts::TAU * h).ln() + e * e / h);
            let slope = if e < 0. {
                fit.alpha + fit.gamma.unwrap()
            } else {
                positive
            };
            h = fit.omega + fit.beta * h + slope * e * e;
        }
        ll
    };
    assert!(likelihood(fit.alpha + 1e-6) <= fit.log_likelihood + 1e-11);
    assert!(likelihood(fit.alpha - 1e-6) <= fit.log_likelihood + 1e-11);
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
    for expected in case.fits {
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
        for (i, h) in [0, 1, 2, case.y.len() - 1]
            .into_iter()
            .zip(expected.variance)
        {
            compare(fit.variance[i], h);
            compare(fit.standardized_residuals[i], (case.y[i] - mean) / h.sqrt());
        }
        let se = fit.std_errors.as_ref().unwrap();
        assert_eq!(fit.names.len(), se.len());
        assert!(se.iter().all(|v| v.is_finite() && *v > 0.));
        let one = volatility_forecast(&fit, &forecast(1)).unwrap();
        assert_eq!(one.paths, 0);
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
    let case = reference();
    let spec = GarchSpec {
        model: GarchModel::Egarch,
        ..GarchSpec::default()
    };
    let fit = garch(&case.y, &spec).unwrap();
    let gamma = fit.gamma.unwrap();
    // Split the Gaussian integral at zero and complete the square for
    // each signed loading. Compute the second raw moment the same way.
    let offset = fit.omega + fit.beta * fit.next_variance.ln()
        - fit.alpha * (2. / std::f64::consts::PI).sqrt();
    let half = |k: f64| (0.5 * k * k).exp() * norm_cdf(k).unwrap();
    let moment = |k: f64| {
        (k * offset).exp() * (half(k * (fit.alpha + gamma)) + half(k * (fit.alpha - gamma)))
    };
    let expected = moment(1.);
    let settings = VolatilitySpec {
        simulations: 16_384,
        ..forecast(2)
    };
    let error = ((moment(2.) - expected * expected) / settings.simulations as f64).sqrt();
    let prediction = volatility_forecast(&fit, &settings).unwrap();
    assert!((prediction.variance[1] - expected).abs() <= 5. * error);
}

#[test]
fn hand_forecast_uses_the_last_shock_once() {
    let mut fit = garch(&reference().y, &GarchSpec::default()).unwrap();
    fit.omega = 0.2;
    fit.alpha = 0.1;
    fit.beta = 0.7;
    fit.persistence = 0.8;
    *fit.variance.last_mut().unwrap() = 2.;
    *fit.standardized_residuals.last_mut().unwrap() = 3. / 2f64.sqrt();
    fit.next_variance = 2.5;
    let result = volatility_forecast(&fit, &forecast(3)).unwrap();
    // 0.2 + 0.1 × 3² + 0.7 × 2 = 2.5. Further steps use E[z²] = 1.
    for (i, h) in [2.5, 2.2, 1.96].into_iter().enumerate() {
        assert!((result.variance[i] - h).abs() < 1e-14);
        assert!((result.volatility[i] - h.sqrt()).abs() < 1e-14);
    }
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
    compare(a.omega, 10000. * b.omega);
    compare(a.persistence, b.persistence);
    compare(a.next_variance, 10000. * b.next_variance);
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
    let base = garch(&y, &spec).unwrap();
    let shifted: Vec<_> = y.iter().map(|&v| v + 10.0).collect();
    let fit_shifted = garch(&shifted, &spec).unwrap();
    compare(fit_shifted.alpha, base.alpha);
    compare(fit_shifted.beta, base.beta);
    compare(fit_shifted.mean, base.mean + 10.0);

    let tiny = y.map(|v| v * 1e-100);
    let fit_tiny = garch(&tiny, &spec).unwrap();
    compare(fit_tiny.alpha, base.alpha);
    compare(fit_tiny.beta, base.beta);
    compare(fit_tiny.next_variance * 1e200, base.next_variance);

    let huge = y.map(|v| v * 1e100);
    let fit_huge = garch(&huge, &spec).unwrap();
    compare(fit_huge.alpha, base.alpha);
    compare(fit_huge.beta, base.beta);
    compare(fit_huge.next_variance * 1e-200, base.next_variance);

    assert!(garch(&[5.0; 12], &spec).is_err());
}
