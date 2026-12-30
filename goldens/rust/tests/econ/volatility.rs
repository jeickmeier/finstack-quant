//! Conditional volatility checks for asymmetric shocks and forecasts. Reference fits align
//! the initial variance and the first forecast uses the final observed shock exactly once.

use finstack_quant_econ::{
    GarchModel, GarchSpec, VolatilityDistribution, VolatilitySpec, garch, volatility_forecast,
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
    let suite =
        load_suite_from_str::<Case>(include_str!("../../../data/econ/volatility.json")).unwrap();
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
