use super::*;

type GradientReference = (f64, f64, f64, f64, f64, f64, [f64; 3]);

#[derive(serde::Deserialize)]
struct DerivativeReferences {
    chi: Vec<[f64; 4]>,
    ratio: Vec<[f64; 4]>,
    grid: Vec<GradientReference>,
    boundaries: Vec<GradientReference>,
}

// Fixtures use an independent 80-digit Decimal difference of powers, defining
// logarithm and finite differences (generate_sabr_derivative_references.py).
#[test]
fn sabr_gradients_match_high_precision_grid_and_fit_boundaries() {
    let references: DerivativeReferences = serde_json::from_str(include_str!(
        "../../../tests/fixtures/sabr_derivative_references.json"
    ))
    .unwrap();
    let combinations: Vec<GradientReference> =
        serde_json::from_str(include_str!("sabr_gradients.json")).unwrap();
    assert_eq!(references.grid.len(), 1001);
    assert_eq!(references.boundaries.len(), 36);
    assert_eq!(combinations.len(), 336);
    for (alpha, beta, nu, rho, f, k, expected) in references
        .grid
        .into_iter()
        .chain(references.boundaries)
        .chain(combinations)
    {
        let parameters = SabrParameters::new(alpha, beta, nu, rho, None).unwrap();
        let convention = if beta == 0.0 {
            VolatilityConvention::Normal
        } else {
            VolatilityConvention::Lognormal
        };
        let actual = PreparedSabrStrike::new(&parameters, f, k, 2.0, convention)
            .unwrap()
            .gradient(&parameters)
            .unwrap();
        for (a, e) in actual.into_iter().zip(expected) {
            assert!(
                (a - e).abs() < 2e-8 + 2e-6 * e.abs(),
                "{parameters:?} K={k}: {a} vs {e}"
            );
        }
    }

    assert_eq!(references.chi.len(), 24);
    for [z, rho, dz, drho] in references.chi {
        let skew = Skew::new(scaled(z), rho).unwrap();
        let actual = skew.chi_z().to_f64().unwrap();
        assert!((actual - dz).abs() < 2e-10);
        assert!((skew.chi_rho().to_f64().unwrap() - drho).abs() < 2e-12);
    }
    assert_eq!(references.ratio.len(), 36);
    for [z, rho, dz, drho] in references.ratio {
        let skew = Skew::new(scaled(z), rho).unwrap();
        let actual = skew.ratio_z(rho).unwrap().to_f64().unwrap();
        assert!((actual - dz).abs() < 2e-7);
        assert!((skew.ratio_rho().to_f64().unwrap() - drho).abs() < 2e-9);
    }

    let cases: Vec<[f64; 4]> = serde_json::from_str(include_str!("sabr_seams.json")).unwrap();
    assert_eq!(cases.len(), 60);
    for [z, rho, chi, dz] in cases {
        let skew = Skew::new(scaled(z), rho).unwrap();
        assert!((skew.chi.to_f64().unwrap() - chi).abs() < 5e-14);
        assert!((skew.chi_z().to_f64().unwrap() - dz).abs() < 1e-6);
    }
    // Defining Decimal logarithm after reflecting the negative wings.
    for (z, rho, expected) in [
        (-1e15, 0.0, -35.23192357547063),
        (-1e14, 0.99, -32.241203843740195),
        (-1e12, -0.99, -32.92933848247559),
    ] {
        let skew = Skew::new(scaled(z), rho).unwrap();
        assert!((skew.chi.to_f64().unwrap() - expected).abs() < 1e-13);
    }
}

#[test]
fn sabr_preparation_matches_independent_expansion_grid() {
    type Panel<'a> = (&'a str, [Option<f64>; 3]);
    type Case<'a> = (f64, f64, f64, f64, Panel<'a>, Panel<'a>);
    let cases: Vec<Case<'_>> = serde_json::from_str(include_str!("sabr_prepared.json")).unwrap();
    assert_eq!(cases.len(), 1944);
    let mut checked = 0;
    for (alpha, beta, nu, rho, raw, displaced) in cases {
        for (forward, (strike, quotes), shift, black) in [
            (0.02, raw, None, VolatilityConvention::Lognormal),
            (
                -0.01,
                displaced,
                Some(0.03),
                VolatilityConvention::ShiftedLognormal { shift: 0.03 },
            ),
        ] {
            let strike = strike.parse::<f64>().unwrap();
            let parameters = match shift {
                Some(s) => SabrParameters::new(alpha, beta, nu, rho, Some(s)),
                None => SabrParameters::new(alpha, beta, nu, rho, None),
            }
            .unwrap();
            let convention = if beta == 0.0 {
                VolatilityConvention::Normal
            } else {
                black
            };
            for (t, expected) in [0.01, 1.0, 10.0].into_iter().zip(quotes) {
                let direct = parameters.implied_vol(forward, strike, t, convention);
                let prepared = PreparedSabrStrike::new(&parameters, forward, strike, t, convention)
                    .unwrap()
                    .evaluate(&parameters);
                assert_eq!(
                    direct
                        .as_ref()
                        .map(|q| q.to_bits())
                        .map_err(ToString::to_string),
                    prepared
                        .as_ref()
                        .map(|q| q.to_bits())
                        .map_err(ToString::to_string)
                );
                match expected {
                    Some(expected) => {
                        let actual = direct.unwrap();
                        assert!(
                            (actual - expected).abs() <= 1e-18 + 1e-8 * expected,
                            "{parameters:?} K={strike} T={t}: {actual} vs {expected}"
                        );
                    }
                    None => assert!(
                        matches!(direct, Err(Error::Internal(ref message)) if message.contains("time correction"))
                    ),
                }
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 11664);
}
