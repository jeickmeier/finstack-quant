//! Structural estimation checks cover dated measurements, parameter identification,
//! transformed priors and posterior evidence. Scalar quadrature supplies independent
//! sampler controls.

use finstack_quant_econ::{
    EstimatedParameter, EstimationSpec, InnovationScale, ModelEquation, ModelObservation, ModelOp,
    ModelParameter, ModelSpec, ModelVariable, ObservationTerm, StructuralPrior,
};

fn spec() -> EstimationSpec {
    EstimationSpec {
        model: ModelSpec {
            variables: vec![ModelVariable {
                name: "x".into(),
                ..Default::default()
            }],
            shocks: vec!["e".into()],
            parameters: vec![ModelParameter {
                name: "rho".into(),
                value: 0.5,
                lower: Some(-1.),
                upper: Some(1.),
            }],
            equations: vec![ModelEquation {
                label: "law".into(),
                residual: vec![
                    ModelOp::Current("x".into()),
                    ModelOp::Lag("x".into()),
                    ModelOp::Parameter("rho".into()),
                    ModelOp::Mul,
                    ModelOp::Sub,
                    ModelOp::Shock("e".into()),
                    ModelOp::Sub,
                ],
                ..Default::default()
            }],
            ..Default::default()
        },
        observables: vec![ModelObservation {
            name: "reading".into(),
            terms: vec![ObservationTerm {
                variable: "x".into(),
                shift: 0,
                weight: 1.,
            }],
            error_sd: 0.1,
            ..Default::default()
        }],
        data: vec![
            vec![Some(0.2)],
            vec![None],
            vec![Some(-0.1)],
            vec![Some(0.4)],
        ],
        parameters: vec![EstimatedParameter {
            name: "rho".into(),
            prior: Some(StructuralPrior::Uniform),
        }],
        shock_scales: vec![InnovationScale {
            shock: "e".into(),
            sd: 0.3,
        }],
        ..Default::default()
    }
}

use finstack_quant_core::Result;
use finstack_quant_econ::{
    EstimationMethod, ModelKernel, ModelSampler, SamplingSpec, estimate_model,
};

// Independently evaluated direct joint Gaussian controls in reference/estimation.md.
fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() < tolerance,
        "{actual} vs {expected} at {tolerance}"
    );
}

fn path(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &e) in actual.iter().zip(expected) {
        close(a, e, 1e-10);
    }
}

#[test]
fn missing_date_joint_density_and_conditional_history() -> Result<()> {
    let fit = estimate_model(&spec())?;
    close(fit.log_likelihood, -0.7537390281629566, 1e-10);
    close(fit.innovation_ss, 2.40888956774095, 1e-10);
    close(fit.log_prior, -std::f64::consts::LN_2, 1e-12);
    close(fit.log_jacobian, -0.9808292530117262, 1e-12);
    assert_eq!(fit.filter.observed_per_date, [1, 0, 1, 1]);
    assert_eq!(fit.innovations[1], None);
    close(fit.innovations[2].unwrap(), -0.4166025591708389, 1e-10);
    close(fit.score[0], -1.295363070075162, 1e-7);
    close(fit.curvature[0], 2.508206975448956, 2e-5);
    path(&fit.sensitivity[0].transition, &[1.]);
    path(&fit.sensitivity[0].impact, &[0.]);
    path(
        &fit.smoothed_levels,
        &[
            0.18228196120360468,
            0.04563922407209408,
            -0.0681839010233695,
            0.3565908049488315,
        ],
    );
    path(
        &fit.smoothed_shocks,
        &[
            0.4557049030090117,
            -0.1516725217656942,
            -0.3033450435313884,
            1.302275851535054,
        ],
    );
    path(
        &fit.initial_effect,
        &[
            0.045570490300901184,
            0.022785245150450592,
            0.011392622575225261,
            0.005696311287612665,
        ],
    );
    path(
        &fit.contributions,
        &[
            0.1367114709027035,
            0.02285397892164349,
            -0.07957652359859477,
            0.35089449366121883,
        ],
    );
    Ok(())
}

#[test]
fn exact_demeaned_and_survey_measurements() -> Result<()> {
    let mut fixed = spec();
    fixed.parameters.clear();
    fixed.observables[0].error_sd = 0.;
    close(
        estimate_model(&fixed)?.log_likelihood,
        -0.7919766651858722,
        1e-10,
    );
    let mut centered = spec();
    centered.observables[0].demean = true;
    let fit = estimate_model(&centered)?;
    path(&fit.centers, &[0.1666666666666667]);
    close(fit.log_likelihood, -0.4771492414922167, 1e-10);
    let mut survey = spec();
    survey.observables.push(ModelObservation {
        name: "spread".into(),
        terms: vec![
            ObservationTerm {
                variable: "x".into(),
                shift: -1,
                weight: 1.,
            },
            ObservationTerm {
                variable: "x".into(),
                shift: 1,
                weight: -1.,
            },
        ],
        offset: 2.,
        trend: 0.1,
        error_sd: 0.2,
        demean: false,
    });
    survey.data = vec![
        vec![Some(0.2), Some(2.1)],
        vec![None, Some(2.3)],
        vec![Some(0.4), Some(1.9)],
    ];
    let fit = estimate_model(&survey)?;
    close(fit.log_likelihood, -0.1787664373254951, 1e-10);
    close(fit.score[0], 0.1027462937241985, 1e-7);
    Ok(())
}

#[test]
fn distinguish_intercept_from_persistence_and_reject_alias() -> Result<()> {
    let mut model = spec();
    model.model.parameters.push(ModelParameter {
        name: "eta".into(),
        ..Default::default()
    });
    model.parameters.push(EstimatedParameter {
        name: "eta".into(),
        prior: None,
    });
    model.model.equations[0]
        .residual
        .extend([ModelOp::Parameter("eta".into()), ModelOp::Sub]);
    let fit = estimate_model(&model)?;
    assert_eq!(fit.identification_rank, 2);
    close(fit.score[1], 5.86222697418665, 1e-7);
    path(&fit.sensitivity[1].levels, &[2.]);
    model.model.equations[0].residual = vec![
        ModelOp::Current("x".into()),
        ModelOp::Lag("x".into()),
        ModelOp::Parameter("rho".into()),
        ModelOp::Parameter("eta".into()),
        ModelOp::Add,
        ModelOp::Mul,
        ModelOp::Sub,
        ModelOp::Shock("e".into()),
        ModelOp::Sub,
    ];
    let error = estimate_model(&model).unwrap_err();
    assert!(
        error.to_string().contains("identification rank deficient"),
        "{error}"
    );
    Ok(())
}

#[test]
fn natural_scale_modes_and_laplace_evidence() -> Result<()> {
    let mut model = spec();
    model.method = EstimationMethod::MaximumLikelihood;
    let ml = estimate_model(&model)?;
    close(ml.values[0], -0.2002475975056774, 1e-6);
    close(ml.log_likelihood, -0.3164160250575513, 1e-10);
    model.method = EstimationMethod::PosteriorMode;
    model.parameters[0].prior = Some(StructuralPrior::Normal {
        mean: 0.2,
        sd: 0.25,
    });
    let map = estimate_model(&model)?;
    close(map.values[0], 0.160292544763557, 1e-6);
    close(map.curvature[0], 17.71421010432483, 2e-5);
    close(map.laplace.unwrap(), -0.4955749294455492, 2e-6);
    Ok(())
}

fn sampler(kernel: ModelKernel, step_size: f64, draws: usize) -> ModelSampler {
    ModelSampler {
        kernel,
        step_size,
        sampling: SamplingSpec {
            chains: 2,
            draws,
            burn_in: 16,
            thin: 1,
            seed: 253,
            retain: true,
        },
    }
}

#[test]
fn evidence_and_checks_against_scalar_quadrature() -> Result<()> {
    let mut model = spec();
    model.sampler = Some(sampler(ModelKernel::RandomWalk, 1.6, 512));
    let fit = estimate_model(&model)?.posterior.unwrap();
    close(fit.summary.mean[0], -0.07706620608402619, 0.16);
    close(fit.summary.variance.unwrap()[0], 0.229228408639701, 0.10);
    close(fit.prior_overlap, 0.8840686079168028, 0.07);
    close(fit.prior_predictive.unwrap(), 0.5646410934343904, 0.03);
    close(fit.posterior_predictive, 0.5716894558098885, 0.07);
    close(fit.bridge.unwrap(), -0.6581185567971559, 0.15);
    close(fit.geweke.unwrap(), -0.6581185567971559, 0.45);
    assert_eq!(fit.draws.unwrap().len(), 1024);
    Ok(())
}

#[test]
fn hamiltonian_kernels_and_short_chain_warnings() -> Result<()> {
    for kernel in [
        ModelKernel::Hmc { steps: 2 },
        ModelKernel::Nuts { max_depth: 3 },
    ] {
        let mut model = spec();
        model.sampler = Some(sampler(kernel, 0.7, 64));
        let run = estimate_model(&model)?.posterior.unwrap();
        close(run.summary.mean[0], -0.07706620608402619, 0.35);
        assert_eq!(run.divergences, [0, 0]);
        assert!(run.move_rate.iter().all(|&x| x > 0.));
        assert!(run.summary.ess[0].is_some());
    }
    let mut short = spec();
    short.sampler = Some(sampler(ModelKernel::RandomWalk, 1.6, 2));
    let fit = estimate_model(&short)?.posterior.unwrap();
    assert!(fit.bridge.is_none() && fit.geweke.is_none());
    assert!(!fit.warnings.is_empty());
    Ok(())
}

#[test]
fn invalid_measurements_scales_and_sampler_sizes_fail_before_allocation() {
    let mut bad = spec();
    bad.shock_scales[0].sd = 0.;
    assert!(estimate_model(&bad).is_err());
    let mut unknown = spec();
    unknown.observables[0].terms[0].variable = "other".into();
    assert!(estimate_model(&unknown).is_err());
    let mut large = spec();
    large.observables[0].terms[0].shift = i32::MIN;
    assert!(estimate_model(&large).is_err());
    let mut sampler_size = spec();
    sampler_size.sampler = Some(sampler(ModelKernel::RandomWalk, 0.5, usize::MAX));
    assert!(estimate_model(&sampler_size).is_err());
    let mut restricted = spec();
    restricted.model.parameters[0].upper = None;
    assert!(estimate_model(&restricted).is_err());
}

#[test]
fn implicit_lead_derivatives_include_the_equilibrium_impact_response() -> Result<()> {
    let mut economy = spec();
    economy.model.parameters[0].value = 0.45;
    economy.shock_scales[0].sd = 0.27;
    economy.model.equations[0].residual.extend([
        ModelOp::Lead("x".into()),
        ModelOp::Constant(0.2),
        ModelOp::Mul,
        ModelOp::Sub,
    ]);
    let fit = estimate_model(&economy)?;
    close(fit.log_likelihood, -0.7537390281629566, 1e-10);
    close(fit.score[0], -1.794557601020319, 1e-7);
    path(&fit.sensitivity[0].transition, &[1.25]);
    path(&fit.sensitivity[0].impact, &[0.08333333333333333]);
    Ok(())
}

#[test]
fn adaptive_tempering_targets_the_continuous_posterior() -> Result<()> {
    let mut model = spec();
    model.tempering = Some(finstack_quant_econ::ModelTempering {
        particles: 512,
        max_stages: 16,
        ess_fraction: 0.97,
        step_size: 1.1,
        seed: 751,
        retain: true,
    });
    let fit = estimate_model(&model)?.tempered.unwrap();
    assert_eq!(fit.temperatures.last(), Some(&1.));
    assert!(fit.temperatures.len() > 1);
    assert!(fit.ess.iter().all(|&x| x > 496.63));
    assert!(fit.move_rate.iter().all(|&x| x > 0.));
    assert_eq!(fit.draws.unwrap().len(), 512);
    close(fit.mean[0], -0.07706620608402619, 0.15);
    close(fit.log_evidence, -0.6581185567971559, 0.11);
    model.tempering.as_mut().unwrap().max_stages = 1;
    let error = estimate_model(&model).unwrap_err();
    assert!(error.to_string().contains("maximum tempering stages"));
    Ok(())
}

#[test]
fn positive_shock_parameter_uses_a_log_transform_and_truncated_prior() -> Result<()> {
    let mut model = spec();
    model.shock_scales.clear();
    model.model.parameters.push(ModelParameter {
        name: "sigma".into(),
        value: 0.3,
        lower: Some(0.),
        upper: None,
    });
    model.parameters = vec![EstimatedParameter {
        name: "sigma".into(),
        prior: Some(StructuralPrior::Normal { mean: 0., sd: 0.5 }),
    }];
    model.model.equations[0].residual = vec![
        ModelOp::Current("x".into()),
        ModelOp::Lag("x".into()),
        ModelOp::Parameter("rho".into()),
        ModelOp::Mul,
        ModelOp::Sub,
        ModelOp::Shock("e".into()),
        ModelOp::Parameter("sigma".into()),
        ModelOp::Mul,
        ModelOp::Sub,
    ];
    let fit = estimate_model(&model)?;
    close(fit.log_likelihood, -0.7537390281629566, 1e-10);
    close(fit.log_jacobian, -1.203972804325936, 1e-12);
    close(fit.log_prior, 0.287355827915218, 1e-12);
    close(fit.score[0], -2.104245150169604, 1e-7);
    path(&fit.sensitivity[0].impact, &[1.]);
    Ok(())
}
