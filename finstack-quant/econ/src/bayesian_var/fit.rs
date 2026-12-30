//! Prior calibration and preflight of the complete simulation budget.
//!
//! Budget every proposed step, including burn-in and discarded unstable
//! candidates. Calibration runs once on training data before chain simulation.
use super::{
    law::{Law, invalid, validate, validate_prior},
    model::*,
    simulation::{Calibration, simulate},
};
use crate::{IdentificationMethod, check_work, check_workspace, optimize::minimize};
use finstack_quant_core::{Error, Result, math::elementary};
use std::cell::Cell;

fn preflight(s: &BayesianVarSpec) -> Result<(usize, usize)> {
    let independent = matches!(&s.prior, BayesianVarPrior::Minnesota(p) if p.cross.is_some());
    let v = &s.model;
    let n = validate(&s.x, v, independent)?;
    if s.draws < 2 || s.thin == 0 || s.chains == 0 {
        return Err(invalid(
            "Bayesian VAR needs positive thinning and chains and at least two draws per chain",
        ));
    }
    if independent && (s.sampler != BayesianVarSampler::Gibbs || s.calibration.is_some()) {
        return Err(invalid(
            "independent Minnesota requires Gibbs and fixed hyperparameters",
        ));
    }
    let k = v.names.len();
    let m = v.lags * k + usize::from(v.intercept);
    let d = m + k;
    let h = v.horizon;
    let draws = s.chains.saturating_mul(s.draws);
    let steps = s
        .chains
        .saturating_mul(s.burn_in.saturating_add(s.draws.saturating_mul(s.thin)));
    let fit_size = (n + d + k + 1).saturating_mul(d);
    let factor_cost = fit_size.saturating_mul(d);
    let path = h.saturating_mul(k);
    let history = (n + 1).saturating_add(h).saturating_mul(k * k);
    let mut per_draw = path
        .saturating_mul(4)
        .saturating_add(d * k)
        .saturating_add(32);
    let mut cost = d
        .saturating_pow(3)
        .saturating_add(path.saturating_mul(m).saturating_mul(2));
    if let Some(method) = &s.identification {
        let searches = match method {
            IdentificationMethod::Rotations {
                budget,
                restrictions,
                draws,
                ..
            } => {
                if *draws != 1 {
                    return Err(invalid(
                        "request one rotation per Bayesian VAR draw for structural accounting",
                    ));
                }
                budget.saturating_mul(restrictions.len().saturating_add(1))
            }
            IdentificationMethod::FrequencyShare { intervals, .. } => intervals.saturating_add(1),
            IdentificationMethod::System { .. } => 1000,
            _ => 1,
        };
        per_draw = per_draw
            .saturating_add(history.saturating_mul(12))
            .saturating_add(160);
        cost = cost.saturating_add(
            history
                .saturating_mul(d)
                .saturating_mul(searches.saturating_add(6)),
        );
    }
    let independent_size = if independent {
        fit_size.saturating_mul(k * k)
    } else {
        0
    };
    let per_step = if independent {
        independent_size.saturating_mul(d * k)
    } else {
        d.saturating_pow(3)
    };
    let simulation_work = steps
        .saturating_mul(per_step)
        .saturating_add(draws.saturating_mul(cost));
    check_work(
        simulation_work.saturating_add(factor_cost),
        "Bayesian VAR chains and identification",
    )?;
    let budget = (crate::checks::MAX_WORK - simulation_work) / factor_cost;
    let grid = match &s.calibration {
        Some(BayesianVarCalibration::Grid(grid)) => grid.len(),
        _ => 0,
    };
    check_workspace(
        fit_size
            .saturating_add(independent_size)
            .saturating_mul(16)
            .saturating_add(
                per_draw
                    .saturating_mul(draws.saturating_add(10))
                    .saturating_mul(if s.retain_draws { 3 } else { 1 }),
            )
            .saturating_add(m * k * 64)
            .saturating_add(grid),
    )?;
    if grid > budget {
        return Err(invalid(
            "Bayesian VAR calibration grid exceeds the work limit",
        ));
    }
    Ok((n, budget))
}

fn grid_fit(s: &BayesianVarSpec, p: &MinnesotaPrior, grid: &[f64]) -> Result<Calibration> {
    let mut scores = Vec::with_capacity(grid.len());
    let mut best = None;
    let mut high = f64::NEG_INFINITY;
    for &tightness in grid {
        let candidate = BayesianVarPrior::Minnesota(MinnesotaPrior {
            tightness,
            ..p.clone()
        });
        let law = Law::fit(&s.x, &s.model, &candidate)?;
        let score = law.evidence()?;
        scores.push(score);
        if score > high {
            best = Some((candidate, law));
            high = score;
        }
    }
    let (prior, law) = best.ok_or_else(|| invalid("Minnesota calibration grid is empty"))?;
    Ok(Calibration {
        prior,
        law,
        grid: scores,
        iterations: None,
    })
}

fn mode_fit(
    s: &BayesianVarSpec,
    p: &MinnesotaPrior,
    log_sd: f64,
    budget: usize,
) -> Result<Calibration> {
    if !log_sd.is_finite() || log_sd <= 0. {
        return Err(invalid(
            "joint Minnesota mode requires a positive log standard deviation",
        ));
    }
    let center: Vec<_> = [Some(p.tightness), p.sum_of_coefficients, p.co_persistence]
        .into_iter()
        .flatten()
        .map(elementary::log)
        .collect();
    let candidate = |z: &[f64]| {
        let mut prior = p.clone();
        prior.tightness = elementary::exp(z[0]);
        if prior.sum_of_coefficients.is_some() {
            prior.sum_of_coefficients = Some(elementary::exp(z[1]));
        }
        if prior.co_persistence.is_some() {
            prior.co_persistence = Some(elementary::exp(z[z.len() - 1]));
        }
        BayesianVarPrior::Minnesota(prior)
    };
    let used = Cell::new(0usize);
    let objective = |z: &[f64]| {
        used.set(used.get() + 1);
        if used.get() >= budget {
            return f64::INFINITY;
        }
        let Ok(law) = Law::fit(&s.x, &s.model, &candidate(z)) else {
            return f64::INFINITY;
        };
        let Ok(evidence) = law.evidence() else {
            return f64::INFINITY;
        };
        // Lognormal density in natural units. The transformed search variables
        // do not change the estimand, hence retain the log-scale Jacobian term.
        let penalty = z
            .iter()
            .zip(&center)
            .map(|(v, mu)| {
                let delta = (v - mu) / log_sd;
                0.5 * delta * delta + v
            })
            .sum::<f64>();
        penalty - evidence
    };
    let optimum = minimize(&center, objective);
    if used.get() >= budget {
        return Err(invalid("joint Minnesota mode exceeds the work limit"));
    }
    let result = optimum?;
    for j in 0..center.len() {
        for shift in [-1e-4, 1e-4] {
            let mut point = result.point.clone();
            point[j] += shift;
            if objective(&point) < result.value - 1e-9 * (1. + result.value.abs()) {
                return Err(Error::Computation(
                    "joint Minnesota mode failed its local optimality check".into(),
                ));
            }
        }
    }
    if used.get() >= budget {
        return Err(invalid("joint Minnesota mode exceeds the work limit"));
    }
    let prior = candidate(&result.point);
    let law = Law::fit(&s.x, &s.model, &prior)?;
    Ok(Calibration {
        prior,
        law,
        grid: vec![],
        iterations: Some(result.iterations),
    })
}

/// Estimate a Bayesian VAR and simulate predictive paths and structural decompositions.
///
/// Conditional on the initial lag window, the conjugate update uses augmented
/// QR. Minnesota dummies enter the prior before computing training evidence.
/// Grid calibration maximizes that evidence. Joint mode fits the positive
/// shrinkage hyperparameters with independent lognormal hyperpriors.
/// Gibbs updates condition on the preceding covariance, including all skipped
/// iterations. Direct draws are independent. Stability selection affects only
/// the reported sample. Structural accounting calls the same identification
/// and historical reconstruction as [`crate::shocks()`] for each selected draw.
///
/// # Arguments
///
/// * `spec` - [`crate::BayesianVarSpec`] defines a consecutive training sample,
///   the prior and the posterior simulation. Flatten finite rows of `x` by
///   date then series, including the initial p lag rows. Leave at least one
///   row beyond those lags and use a positive forecast horizon. Choose a
///   proper prior for short samples or meet the full-rank requirements of
///   [`crate::BayesianVarPrior`]. Independent Minnesota coefficients require
///   Gibbs sampling with fixed hyperparameters. Set a positive chain count
///   and thinning interval, with at least two candidates per chain. Optional
///   identification uses zero-based innovation dates and, for rotations,
///   one admissible impact per draw with the rotation seed incremented by
///   the zero-based candidate number modulo 2³².
///
/// # Returns
///
/// [`crate::BayesianVarFit`] separates unrestricted analytic moments, when
/// available, from empirical summaries pooled over selected draws. Chain
/// diagnostics include candidates removed by stability selection. Predictive
/// summaries include future shocks. With identification, structural paths
/// use the same parameter draws, including their historical innovations.
///
/// # References
///
/// Giannone, Lenza and Primiceri (2015), [Prior Selection for Vector Autoregressions](https://doi.org/10.1162/REST_a_00483),
/// motivate joint shrinkage calibration. Here the mode uses lognormal
/// hyperpriors and simulation conditions on the selected hyperparameters.
///
/// # Examples
///
/// Use a diffuse prior for a full-rank design and request recursive
/// identification on each draw. Summary-only storage keeps the responses.
///
/// ```
/// use finstack_quant_econ::{
///     BayesianVarPrior, BayesianVarSampler, BayesianVarSpec,
///     IdentificationMethod, VarSpec, bayesian_var,
/// };
///
/// let fit = bayesian_var(&BayesianVarSpec {
///     model: VarSpec { names: vec!["growth".into()], lags: 1, intercept: false, horizon: 2 },
///     x: vec![1., 1., 0., 0., 1.],
///     prior: BayesianVarPrior::Diffuse, calibration: None,
///     sampler: BayesianVarSampler::Direct,
///     seed: 314, draws: 8, chains: 1, burn_in: 0, thin: 1,
///     retain_draws: false, stable_only: false,
///     identification: Some(IdentificationMethod::Cholesky),
/// })?;
/// assert_eq!(fit.chain_counts, [8]);
/// assert!(fit.structural.is_some());
/// assert!(fit.draws.is_empty());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects incompatible settings, nonpositive scales, singular or insufficient
/// diffuse data, invalid covariance matrices, resource overruns, failed
/// calibration or identification, and fewer than two accepted draws.
pub fn bayesian_var(spec: &BayesianVarSpec) -> Result<BayesianVarFit> {
    let (n, budget) = preflight(spec)?;
    let fit = if let Some(calibration) = &spec.calibration {
        let BayesianVarPrior::Minnesota(p) = &spec.prior else {
            return Err(invalid("calibration requires a Minnesota prior"));
        };
        validate_prior(p, spec.model.names.len())?;
        match calibration {
            BayesianVarCalibration::Grid(grid) => grid_fit(spec, p, grid)?,
            BayesianVarCalibration::Mode { log_sd } => mode_fit(spec, p, *log_sd, budget)?,
        }
    } else {
        Calibration {
            law: Law::fit(&spec.x, &spec.model, &spec.prior)?,
            prior: spec.prior.clone(),
            grid: vec![],
            iterations: None,
        }
    };
    simulate(spec, fit, n)
}
