//! Vector simulation tests distinguish latent shock histories and stationary targets from
//! observations masked after burn-in.
//! Fixed draws and population controls from reference/generators_vector.md.

use finstack_quant_core::Result;
use finstack_quant_econ::{
    GeneratorDesign, GeneratorFit, GeneratorSource, GeneratorSpec, VariancePath,
    VectorDesign as Design, VectorInnovation as Margin, VectorLaw, generate_sample,
};

fn scalar() -> VectorLaw {
    VectorLaw {
        ar: vec![vec![vec![0.5]]],
        impact: vec![vec![1.]],
        intercept: None,
        horizon: 2,
    }
}

fn sample(design: Design, innovations: Vec<Vec<f64>>) -> Result<GeneratorFit> {
    generate_sample(&GeneratorSpec {
        design: GeneratorDesign::Vector(design),
        observations: innovations.len(),
        burn_in: 0,
        source: GeneratorSource::Fixed { innovations },
        mask: None,
    })
}

fn close(v: f64, reference: f64) {
    assert!((v - reference).abs() < 1e-10, "{v} vs {reference}");
}
fn truth(fit: &GeneratorFit, key: &str, reference: &[f64]) {
    let got = &fit.truth[key];
    assert_eq!(got.len(), reference.len());
    for (&v, &e) in got.iter().zip(reference) {
        close(v, e);
    }
}
fn date(fit: &GeneratorFit, t: usize, reference: &[f64]) {
    let got = &fit.values[t];
    assert_eq!(got.len(), reference.len());
    for (&v, &e) in got.iter().zip(reference) {
        close(v.expect("observed"), e);
    }
}

#[test]
fn stationary_targets_and_shock_history_survive_mask_and_burn() -> Result<()> {
    let law = VectorLaw {
        ar: vec![vec![vec![0.5, 0.25], vec![0., 0.25]]],
        impact: vec![vec![1., 0.], vec![0.5, 1.]],
        intercept: Some(vec![0.1, 0.2]),
        horizon: 2,
    };
    let fit = generate_sample(&GeneratorSpec {
        design: GeneratorDesign::Vector(Design::Var { law }),
        observations: 2,
        burn_in: 1,
        source: GeneratorSource::Fixed {
            innovations: vec![vec![1., -1.], vec![0., 2.], vec![-1., 0.5]],
        },
        mask: Some(vec![vec![true, false], vec![true, true]]),
    })?;
    close(fit.values[0][0].expect("first lag"), 0.575);
    assert_eq!(fit.values[0][1], None);
    date(&fit, 1, &[-0.08125, 0.73125]);
    truth(&fit, "mean", &[0.3333333333333334, 0.2666666666666667]);
    truth(
        &fit,
        "covariance",
        &[
            1.6666666666666665,
            0.6666666666666667,
            0.6666666666666667,
            1.3333333333333333,
        ],
    );
    truth(&fit, "innovation_covariance", &[1., 0.5, 0.5, 1.25]);
    truth(
        &fit,
        "irf",
        &[
            1., 0., 0.5, 1., 0.625, 0.25, 0.125, 0.25, 0.34375, 0.1875, 0.03125, 0.0625,
        ],
    );
    truth(
        &fit,
        "fevd",
        &[
            1.,
            0.,
            0.2,
            0.8,
            0.956989247311828,
            0.04301075268817205,
            0.2,
            0.8,
            0.939209726443769,
            0.060790273556231,
            0.2,
            0.8,
        ],
    );
    truth(
        &fit,
        "historical",
        &[
            1., 0., 0.5, -1., 0.625, -0.25, 0.125, 1.75, -0.65625, 0.3125, -0.46875, 0.9375,
        ],
    );
    truth(
        &fit,
        "deterministic",
        &[0.1, 0.2, 0.2, 0.25, 0.2625, 0.2625],
    );
    Ok(())
}

#[test]
fn mixed_non_gaussian_coordinates_match_reference_quantiles() -> Result<()> {
    let fit = sample(
        Design::Independent {
            law: VectorLaw {
                ar: vec![],
                intercept: None,
                horizon: 0,
                impact: vec![
                    vec![1., 0., 0., 0., 0., 0.],
                    vec![0., 1., 0., 0., 0., 0.],
                    vec![0., 0., 1., 0., 0., 0.],
                    vec![0., 0., 0., 1., 0., 0.],
                    vec![0., 0., 0., 0., 1., 0.],
                    vec![0., 0., 0., 0., 0., 1.],
                ],
            },
            margins: vec![
                Margin::Student { df: 5. },
                Margin::Laplace,
                Margin::Skew,
                Margin::Mixture {
                    probability: 0.25,
                    separation: 2.,
                },
                Margin::SkewNormal { shape: 2. },
                Margin::Ged { shape: 1.5 },
            ],
        },
        vec![vec![0.5, -0.75, 0.4, -0.3, 0.9, 1., -1., 0.5]],
    )?;
    let expected = [
        0.4126046770211158,
        -0.5595343379622824,
        0.131497671330052,
        0.9071147352221453,
        0.4495936635870167,
        0.9353100547570627,
    ];
    for (&v, e) in fit.truth["shocks"].iter().zip(expected) {
        assert!((v - e).abs() < 2e-8, "{v} vs {e}");
    }
    assert_eq!(fit.truth["shocks"].len(), 6);
    Ok(())
}

#[test]
fn nonfundamental_svarma_retains_true_disturbances() -> Result<()> {
    let fit = sample(
        Design::Svarma {
            law: scalar(),
            ma: vec![vec![vec![-2.]]],
            margins: vec![Margin::Gaussian],
        },
        vec![vec![1.], vec![0.], vec![-1.]],
    )?;
    truth(&fit, "nonfundamental", &[1.]);
    truth(&fit, "ma_moduli", &[2.]);
    truth(&fit, "covariance", &[4.]);
    truth(&fit, "irf", &[1., -1.5, -0.75]);
    truth(&fit, "historical", &[1., -1.5, -1.75]);
    date(&fit, 2, &[-1.75]);
    Ok(())
}

#[test]
fn conditional_paths_use_disturbances_before_loading() -> Result<()> {
    let changing = |path| Design::Heteroskedastic {
        law: scalar(),
        path,
    };
    let fit = sample(
        changing(VariancePath::External {
            at: 1,
            variances: vec![4.],
        }),
        vec![vec![1.], vec![-1.]],
    )?;
    truth(&fit, "variances", &[1., 4.]);
    truth(&fit, "shocks", &[1., -2.]);
    date(&fit, 1, &[-1.5]);
    let fit = sample(
        changing(VariancePath::Markov {
            variances: vec![4.],
            stay_low: 0.5,
            stay_high: 0.5,
        }),
        vec![vec![1., 1.], vec![1., -1.]],
    )?;
    truth(&fit, "weight", &[1., 0.]);
    truth(&fit, "variances", &[4., 1.]);
    let fit = sample(
        changing(VariancePath::Smooth {
            variances: vec![5.],
            speed: 1.,
        }),
        vec![vec![1., 0.], vec![1., 1.0986122886681098]],
    )?;
    truth(&fit, "variances", &[3., 4.]);
    truth(&fit, "state", &[0., 1.0986122886681098]);
    let fit = sample(
        changing(VariancePath::Garch {
            alpha: 0.25,
            beta: 0.5,
        }),
        vec![vec![2.], vec![1.], vec![0.]],
    )?;
    truth(&fit, "variances", &[1., 1.75, 1.5625]);
    Ok(())
}

#[test]
fn cointegrated_levels_and_spurious_regression_have_distinct_errors() -> Result<()> {
    let fit = sample(
        Design::Vecm {
            adjustment: vec![vec![-0.25], vec![0.25]],
            cointegrating: vec![vec![1.], vec![-1.]],
            differences: vec![vec![vec![0.25, 0.], vec![0., 0.25]]],
            impact: vec![vec![1., 0.], vec![0., 1.]],
            intercept: None,
            horizon: 2,
        },
        vec![vec![1., -1.], vec![0., 2.], vec![-1., 0.5]],
    )?;
    date(&fit, 0, &[1., -1.]);
    date(&fit, 1, &[0.75, 1.25]);
    date(&fit, 2, &[-0.1875, 2.1875]);
    truth(&fit, "equilibrium_errors", &[2., -0.5, -2.375]);
    assert!(!fit.truth.contains_key("covariance"));
    let regression = |spurious| {
        sample(
            Design::Cointegrated {
                beta: vec![2., -1.],
                correlation: 0.6,
                scale: 2.,
                spurious,
            },
            vec![vec![1., 2., -0.5], vec![0.5, -1., 1.]],
        )
    };
    let fit = regression(false)?;
    date(&fit, 0, &[0.4, 1., 2.]);
    date(&fit, 1, &[4.2, 1.5, 1.]);
    truth(&fit, "equilibrium_errors", &[0.4, 2.2]);
    let fit = regression(true)?;
    date(&fit, 1, &[0.5, 1.5, 1.]);
    truth(&fit, "equilibrium_errors", &[-0.5, -1.5]);
    Ok(())
}

#[test]
fn unit_offsets_instruments_and_logistic_states_have_known_paths() -> Result<()> {
    let fit = sample(
        Design::PanelVar {
            law: scalar(),
            units: 2,
            spread: 2.,
        },
        vec![vec![1., 0., 0.5, -1.], vec![0., 2., 10., 10.]],
    )?;
    date(&fit, 0, &[2., -2.]);
    date(&fit, 1, &[1.5, 0.]);
    truth(&fit, "unit_effects", &[1., -2.]);
    let fit = sample(
        Design::ProjectionIv {
            relevance: 2.,
            effect: 1.5,
            horizon: 2,
        },
        vec![vec![1., -1., 0.5, 0.], vec![0., 1., -1., 1.]],
    )?;
    date(&fit, 0, &[1., 1.4, 0.4, 1.]);
    date(&fit, 1, &[1., 1.8, 1.52, 0.]);
    truth(&fit, "irf", &[1.5, 0.75, 0.375]);
    let fit = sample(
        Design::StateDependent {
            law: VectorLaw {
                ar: vec![vec![vec![0.2]]],
                ..scalar()
            },
            expansion: vec![vec![vec![0.8]]],
            speed: 1.,
        },
        vec![vec![1., 0.], vec![0., 1.0986122886681098]],
    )?;
    truth(&fit, "weight", &[0.5, 0.75]);
    truth(&fit, "recession_irf", &[1., 0.2, 0.04]);
    truth(&fit, "expansion_irf", &[1., 0.8, 0.64]);
    date(&fit, 1, &[0.65]);
    Ok(())
}

#[test]
fn reject_bad_rank_shapes_roots_and_unbounded_work() {
    for design in [
        Design::Var {
            law: VectorLaw {
                ar: vec![vec![vec![1.1]]],
                ..scalar()
            },
        },
        Design::Var {
            law: VectorLaw {
                impact: vec![vec![0.]],
                ..scalar()
            },
        },
        Design::Var {
            law: VectorLaw {
                impact: vec![vec![]],
                ..scalar()
            },
        },
        Design::Var {
            law: VectorLaw {
                horizon: usize::MAX,
                ..scalar()
            },
        },
        Design::PanelVar {
            law: scalar(),
            units: usize::MAX,
            spread: 1.,
        },
        Design::Independent {
            law: scalar(),
            margins: vec![Margin::Student { df: 2. }],
        },
        Design::Heteroskedastic {
            law: scalar(),
            path: VariancePath::Garch {
                alpha: 0.75,
                beta: 0.5,
            },
        },
        Design::Svarma {
            law: scalar(),
            ma: vec![vec![vec![-1.]]],
            margins: vec![Margin::Gaussian],
        },
    ] {
        assert!(sample(design, vec![vec![1.]]).is_err());
    }
    let unstable = Design::Vecm {
        adjustment: vec![vec![0.5], vec![0.]],
        cointegrating: vec![vec![1.], vec![-1.]],
        differences: vec![],
        impact: vec![vec![1., 0.], vec![0., 1.]],
        intercept: None,
        horizon: 1,
    };
    assert!(sample(unstable, vec![vec![1., 1.]]).is_err());
}
