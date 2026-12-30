//! Structural identification tests check innovation order, orientation and the restrictions
//! on contemporaneous matrices.
//! Fixed analytic controls and independent R references documented in reference/identification.md.
use finstack_quant_core::Result;
use finstack_quant_econ::{
    IdentificationMethod as Method, IdentificationSpec, ShockDraw, ShockRestriction as Rule,
    ShockSummarySpec, VarSpec, identify, summarize_shocks,
};

fn model(method: Method) -> IdentificationSpec {
    IdentificationSpec {
        spec: VarSpec {
            names: vec!["output".into(), "rate".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        coefficients: vec![0.4, 0.2, 0., 0.5],
        covariance: vec![4., 2., 2., 2.],
        innovations: None,
        periods: None,
        method,
    }
}

fn close(actual: f64, target: f64) {
    assert!(
        (actual - target).abs() <= 1e-8,
        "{actual} differs from {target}"
    );
}

#[test]
fn ordered_impact_preserves_innovation_order_and_signed_supplied_orientation() -> Result<()> {
    let fit = identify(&model(Method::Cholesky))?;
    assert_eq!(fit.impact, [2., 0., 1., 1.]);
    assert_eq!(fit.scales, [1., 1.]);
    assert_eq!(fit.attempts, 1);
    close(fit.responses[4], 1.);
    close(fit.responses[5], 0.2);
    let supplied = identify(&model(Method::Supplied {
        impact: vec![0., -2., 1., -1.],
    }))?;
    assert_eq!(supplied.rotations[0], [0., -1., 1., 0.]);
    assert!(
        identify(&model(Method::Supplied {
            impact: vec![1., 0., 0., 1.]
        }))
        .is_err()
    );
    Ok(())
}

#[test]
fn solved_a_b_and_ab_patterns_recover_the_same_recursive_equations() -> Result<()> {
    let triangular = vec![None, Some(0.), None, None];
    let a = identify(&model(Method::System {
        a: Some(triangular.clone()),
        b: None,
    }))?;
    let b = identify(&model(Method::System {
        a: None,
        b: Some(triangular),
    }))?;
    let ab = identify(&model(Method::System {
        a: Some(vec![Some(1.), Some(0.), None, Some(1.)]),
        b: Some(vec![None, Some(0.), Some(0.), None]),
    }))?;
    for fit in [&a, &b, &ab] {
        close(fit.impact[0], 2.);
        close(fit.impact[1], 0.);
        close(fit.impact[2], 1.);
        close(fit.impact[3], 1.);
    }
    close(a.a.unwrap()[2], -0.5);
    close(b.b.unwrap()[2], 1.);
    close(ab.a.unwrap()[2], -0.5);
    let permuted = identify(&model(Method::System {
        a: None,
        b: Some(vec![Some(0.), None, None, None]),
    }))?;
    close(permuted.impact[0], 0.);
    close(permuted.impact[1], 2.);
    close(permuted.impact[2], 1.);
    close(permuted.impact[3], 1.);
    assert!(
        identify(&model(Method::System {
            a: Some(vec![None; 4]),
            b: None
        }))
        .is_err()
    );
    assert!(identify(&model(Method::System { a: None, b: None })).is_err());
    Ok(())
}

#[test]
fn blanchard_quah_matches_base_r_and_accepts_equivalent_joint_restrictions() -> Result<()> {
    let long = identify(&model(Method::LongRun))?;
    let joint = identify(&model(rotations(vec![
        Rule::LongRunZero {
            response: 0,
            shock: 1,
        },
        Rule::Sign {
            response: 0,
            shock: 0,
            horizon: 0,
            positive: true,
        },
        Rule::Sign {
            response: 1,
            shock: 1,
            horizon: 0,
            positive: true,
        },
    ])))?;
    for fit in [long, joint] {
        close(fit.impact[0], 1.972787847664287);
        close(fit.impact[1], -0.3287979746107146);
        close(fit.impact[2], 1.150792911137501);
        close(fit.impact[3], 0.8219949365267865);
    }
    let mut unit = model(Method::LongRun);
    unit.coefficients[0] = 1.;
    assert!(identify(&unit).is_err());
    unit.method = Method::Cholesky;
    close(identify(&unit)?.responses[4], 2.2);
    Ok(())
}

fn rotations(restrictions: Vec<Rule>) -> Method {
    Method::Rotations {
        restrictions,
        draws: 3,
        budget: 256,
        seed: 913,
        uhlig: false,
    }
}

#[test]
fn joint_zero_magnitude_elasticity_and_narratives_constrain_the_same_factor() -> Result<()> {
    let mut spec = model(rotations(vec![
        Rule::Zero {
            response: 0,
            shock: 1,
            horizon: 0,
        },
        Rule::Magnitude {
            response: 0,
            shock: 0,
            horizon: 1,
            lower: 0.9,
            upper: 1.1,
        },
        Rule::Elasticity {
            response: 1,
            denominator: 0,
            shock: 0,
            horizon: 0,
            lower: 0.49,
            upper: 0.51,
        },
        Rule::Narrative {
            date: 2025,
            shock: 1,
            positive: true,
        },
        Rule::Contribution {
            date: 2024,
            response: 1,
            shock: 0,
            positive: Some(true),
            dominant: true,
        },
    ]));
    spec.innovations = Some(vec![2., 1., 0., 1.]);
    spec.periods = Some(vec![2024, 2025]);
    let fit = identify(&spec)?;
    assert_eq!(fit.impacts.len(), 3);
    assert_eq!(fit.rejections.len(), 5);
    assert_eq!(fit, identify(&spec)?);
    close(fit.lower[0], 2.);
    close(fit.upper[5], 0.2);
    close(fit.lower[3], 1.);
    spec.periods = Some(vec![2024, 2026]);
    assert!(identify(&spec).is_err());
    spec.periods = None;
    spec.innovations = None;
    assert!(identify(&spec).is_err());
    Ok(())
}

#[test]
fn conflicting_signs_and_zero_denominators_fail_before_returning_an_identified_set() {
    let error = identify(&model(rotations(vec![
        Rule::Sign {
            response: 1,
            shock: 0,
            horizon: 1,
            positive: true,
        },
        Rule::Sign {
            response: 1,
            shock: 0,
            horizon: 1,
            positive: false,
        },
    ])))
    .unwrap_err();
    assert!(error.to_string().contains("conflicting"));
    let error = identify(&model(rotations(vec![
        Rule::Zero {
            response: 0,
            shock: 1,
            horizon: 0,
        },
        Rule::Elasticity {
            response: 1,
            denominator: 0,
            shock: 1,
            horizon: 0,
            lower: -1.,
            upper: 1.,
        },
    ])))
    .unwrap_err();
    assert!(error.to_string().contains("budget exhausted"));
    let error = identify(&model(rotations(vec![
        Rule::Zero {
            response: 0,
            shock: 1,
            horizon: 0,
        },
        Rule::Zero {
            response: 1,
            shock: 1,
            horizon: 0,
        },
    ])))
    .unwrap_err();
    assert!(error.to_string().contains("no orthogonal"));
}

#[test]
fn uhlig_penalty_uses_all_proposals_and_selects_a_positive_signed_impulse() -> Result<()> {
    let fit = identify(&model(Method::Rotations {
        restrictions: vec![
            Rule::Zero {
                response: 0,
                shock: 1,
                horizon: 0,
            },
            Rule::Sign {
                response: 0,
                shock: 0,
                horizon: 0,
                positive: true,
            },
        ],
        draws: 1,
        budget: 32,
        seed: 17,
        uhlig: true,
    }))?;
    assert_eq!(fit.attempts, 32);
    close(fit.penalties[0], -1.);
    close(fit.impact[0], 2.);
    Ok(())
}

#[test]
fn forecast_and_band_eigenproblems_match_independent_r_integrals() -> Result<()> {
    let full = identify(&model(Method::HorizonShare {
        target: 0,
        start: 2,
        end: 2,
        zero_impact: false,
    }))?;
    close(full.share.unwrap(), 0.9936610012725074);
    close(full.impact[0], 1.998381322476691);
    close(full.impact[2], 1.039415311567186);
    let news = identify(&model(Method::HorizonShare {
        target: 0,
        start: 2,
        end: 2,
        zero_impact: true,
    }))?;
    close(news.share.unwrap(), 0.007936507936507938);
    close(news.impact[0], 0.);
    close(news.responses[4], 0.2);
    let band = identify(&model(Method::FrequencyShare {
        target: 0,
        lower: 0.,
        upper: std::f64::consts::FRAC_PI_2,
        intervals: 8192,
        zero_impact: false,
    }))?;
    close(band.share.unwrap(), 0.9883010801199057);
    close(band.impact[0], 1.991066658171612);
    close(band.impact[2], 1.089944084189939);
    let mut tie = model(Method::HorizonShare {
        target: 0,
        start: 1,
        end: 1,
        zero_impact: true,
    });
    assert!(identify(&tie).is_err());
    tie.method = Method::FrequencyShare {
        target: 0,
        lower: 1.,
        upper: 0.,
        intervals: 10,
        zero_impact: false,
    };
    assert!(identify(&tie).is_err());
    Ok(())
}

fn proxy(instrument: Vec<f64>) -> IdentificationSpec {
    let mut input = model(Method::Proxy {
        instrument,
        target: 0,
        level: 0.95,
    });
    input.innovations = Some(vec![
        -2., 0., -2., -2., 2., 2., 2., 0., -2., -2., 2., 0., 2., 2., -2., 0.,
    ]);
    input
}

#[test]
fn strong_instrument_matches_fieller_endpoints_and_normalizes_the_target() -> Result<()> {
    let fit = identify(&proxy(vec![-1., -2., 2., 1., -2., 1., 2., -1.]))?;
    close(fit.impact[0], 1.897366596101028);
    close(fit.impact[2], 1.264911064067352);
    let diagnostics = fit.proxy.unwrap();
    assert!(!diagnostics.weak);
    close(diagnostics.relevance.unwrap(), 72.);
    close(diagnostics.sets[0][0].lower.unwrap(), 1.);
    close(diagnostics.sets[1][0].lower.unwrap(), 0.266182650847658);
    close(diagnostics.sets[1][0].upper.unwrap(), 0.916855649592162);
    Ok(())
}

#[test]
fn weak_proxies_produce_unbounded_or_disconnected_sets_but_zero_normalization_fails() -> Result<()>
{
    let weak = identify(&proxy(vec![-1., -2., 2., 1., 2., -2., -2., 1.]))?
        .proxy
        .unwrap();
    assert!(weak.weak);
    close(weak.relevance.unwrap(), 0.04395604395604396);
    assert_eq!(weak.sets[1].len(), 1);
    assert_eq!((weak.sets[1][0].lower, weak.sets[1][0].upper), (None, None));
    let tails = identify(&proxy(vec![1., -2., 2., -2., 2., -2., -2., 2.]))?
        .proxy
        .unwrap();
    assert!(tails.weak);
    assert_eq!(tails.sets[1].len(), 2);
    assert_eq!(tails.sets[1][0].lower, None);
    close(tails.sets[1][0].upper.unwrap(), 0.6193342261017782);
    close(tails.sets[1][1].lower.unwrap(), 2.594956394042235);
    assert_eq!(tails.sets[1][1].upper, None);
    assert!(identify(&proxy(vec![1.; 8])).is_err());
    assert!(identify(&proxy(vec![1., -1., 1., -1., 1., -1., 1., -1.])).is_err());
    Ok(())
}

#[test]
fn joint_posterior_preserves_paths_while_bounding_means_by_group() -> Result<()> {
    let mut spec = ShockSummarySpec {
        draws: vec![
            ShockDraw {
                responses: vec![vec![1., 2.], vec![2., 1.]],
                log_density: vec![0., -1.],
            },
            ShockDraw {
                responses: vec![vec![3., 4.], vec![4., 3.]],
                log_density: vec![-2., -3.],
            },
        ],
        level: 0.5,
    };
    let fit = summarize_shocks(&spec)?;
    assert_eq!(fit.mean_lower, [2., 2.]);
    assert_eq!(fit.mean_upper, [3., 3.]);
    assert_eq!(fit.median, [2.5, 2.5]);
    assert_eq!(fit.mode, [1., 2.]);
    assert_eq!(fit.median_target, [1., 2.]);
    assert_eq!(fit.retained, 2);
    assert_eq!(fit.hpd_lower, [1., 1.]);
    assert_eq!(fit.hpd_upper, [2., 2.]);
    spec.draws[1].log_density.pop();
    assert!(summarize_shocks(&spec).is_err());
    Ok(())
}

#[test]
fn invalid_shapes_excessive_draws_and_singular_templates_fail_validation() {
    let mut spec = model(Method::Cholesky);
    spec.spec.horizon = usize::MAX;
    assert!(identify(&spec).is_err());
    spec.spec.horizon = 0;
    spec.covariance = vec![4., -2., 2., 2.];
    assert!(identify(&spec).is_err());
    spec.covariance = vec![4., 2., 2., 1.];
    assert!(identify(&spec).is_err());
    spec.covariance = vec![1., 0., 0., 1.];
    spec.method = Method::Rotations {
        restrictions: vec![],
        draws: usize::MAX,
        budget: usize::MAX,
        seed: 0,
        uhlig: false,
    };
    assert!(identify(&spec).is_err());
    let diagonal = vec![None, Some(0.), Some(0.), Some(1.)];
    spec.method = Method::System {
        a: Some(diagonal.clone()),
        b: Some(diagonal),
    };
    // Only the ratio of the two free diagonal entries is identified.
    assert!(identify(&spec).is_err());
}
