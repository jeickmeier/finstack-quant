//! Residual bootstrap-after-bootstrap using a common first-stage bias estimate.
//! Kilian (1998) stability adjustment, in 0.01 increments toward the raw fit.
//!
//! The pilot estimates common coefficient bias. Second-stage refits add parameter
//! uncertainty, while future residual draws supply innovation risk. The intervals
//! summarize marginal forecasts at each horizon.
use crate::{
    SimulationSpec, VarFit, VarSpec, check_finite, check_level, check_work, check_workspace,
    series::var::{ROOT_LIMIT, companion_radius, forecast_path, reduced_form},
};
use finstack_quant_core::{
    Error, Result,
    math::{random::Pcg64Rng, stats::quantile_sorted, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Controls for two-stage predictive residual resampling.
///
/// Requires a stable starting system and at least two usable results in each stage. A
/// requested path count is a budget of attempts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarBootstrapSpec {
    /// First-stage refits for estimating coefficient bias, at least two.
    pub pilot: usize,
    /// Central interval coverage as a fraction strictly between zero and one.
    pub level: f64,
    /// Seed, second-stage attempts and optional retention of complete predictions.
    pub simulation: SimulationSpec,
}

/// Pointwise forecast intervals with parameter and future innovation uncertainty.
///
/// `point` uses corrected coefficients and zero shocks. `mean` averages the accepted
/// simulated forecasts. Check the accepted counts against the attempted budgets before
/// interpreting the tails.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarBootstrap {
    /// Settings including both attempted draw counts and the joint seed.
    pub spec: VarBootstrapSpec,
    /// Number of nonsingular pilot refits entering the bias estimate.
    pub pilot_accepted: usize,
    /// Number of complete paths used for the summaries.
    pub accepted: usize,
    /// Unstable second-stage fits retained for finite-horizon forecasts without adjustment.
    pub unstable_refits: usize,
    /// Estimated coefficient bias, equation first in the same order as the VAR coefficients.
    pub bias: Vec<f64>,
    /// Bias-corrected coefficients used for second-stage data generation.
    pub coefficients: Vec<f64>,
    /// Forecast under the corrected coefficients and zero future innovations, step then series.
    pub point: Vec<f64>,
    /// Simulation average in original units, step then series.
    pub mean: Vec<f64>,
    /// Equal-tail lower R7 empirical quantile, step then series.
    pub lower: Vec<f64>,
    /// Equal-tail upper R7 empirical quantile, step then series.
    pub upper: Vec<f64>,
    /// Successful paths in attempted order, each flattened by step then series, if requested.
    pub draws: Option<Vec<Vec<f64>>>,
}

pub(crate) fn center_residuals(pool: &[f64], k: usize) -> Result<Vec<f64>> {
    if k == 0 || pool.is_empty() || !pool.len().is_multiple_of(k) {
        return Err(Error::Validation(
            "residual pool needs complete nonempty rows".into(),
        ));
    }
    check_workspace(pool.len())?;
    let n = pool.len() / k;
    let mut centered = pool.to_vec();
    for j in 0..k {
        let avg = neumaier_sum(pool.chunks_exact(k).map(|r| r[j] / n as f64))?;
        for row in centered.chunks_exact_mut(k) {
            row[j] -= avg;
        }
    }
    check_finite(&centered)?;
    Ok(centered)
}

type Resample = (Vec<f64>, Vec<usize>, Vec<f64>);

// Moving blocks use only complete, nonwrapping blocks. Wild draws keep
// observation dates and attach one shared sign to the entire innovation.
pub(crate) fn resample_var(
    pool: &[f64],
    k: usize,
    steps: usize,
    block: usize,
    wild: bool,
    rng: &mut Pcg64Rng,
) -> Result<Resample> {
    if k == 0
        || !pool.len().is_multiple_of(k)
        || steps == 0
        || block == 0
        || block > pool.len() / k
        || (wild && (block != 1 || steps > pool.len() / k))
    {
        return Err(Error::Validation(
            "invalid joint VAR resampling dimensions or block length".into(),
        ));
    }
    check_workspace(steps.saturating_mul(k.saturating_add(2)))?;
    let mut sampled = Vec::with_capacity(steps * k);
    let mut indices = Vec::with_capacity(steps);
    let mut signs = Vec::with_capacity(steps);
    while indices.len() < steps {
        let first = if wild {
            indices.len()
        } else {
            rng.index(pool.len() / k - block + 1)
        };
        let len = block.min(steps - indices.len());
        for i in first..first + len {
            let sign = if wild && rng.uniform() < 0.5 { -1. } else { 1. };
            indices.push(i);
            signs.push(sign);
            sampled.extend(pool[i * k..(i + 1) * k].iter().map(|v| sign * v));
        }
    }
    check_finite(&sampled)?;
    Ok((sampled, indices, signs))
}

fn refit_budget(fit: &VarFit, draws: usize) -> Result<()> {
    if draws < 2 || !fit.stable {
        return Err(Error::Validation(
            "Kilian correction requires a stable VAR and at least two refits".into(),
        ));
    }
    let k = fit.spec.names.len();
    let width = k * fit.spec.lags;
    let cost = fit
        .n_obs
        .saturating_mul(width)
        .saturating_mul(width)
        .saturating_add(width.saturating_pow(3).saturating_mul(101))
        .saturating_add(fit.spec.horizon.saturating_mul(width).saturating_mul(k));
    check_work(draws.saturating_mul(cost), "Kilian VAR refits")
}

fn refit(
    x: &[f64],
    fit: &VarFit,
    beta: &[f64],
    pool: &[f64],
    rng: &mut Pcg64Rng,
) -> Result<Option<(Vec<f64>, f64)>> {
    let k = fit.spec.names.len();
    let width = fit.spec.lags * k;
    let (innovations, _, _) = resample_var(pool, k, fit.n_obs, 1, false, rng)?;
    let mut sample = x[..width].to_vec();
    sample.extend(forecast_path(
        &sample,
        beta,
        &fit.spec,
        fit.n_obs,
        true,
        &innovations,
    )?);
    // A discrete residual pool can generate a singular regression. Count
    // these as rejected attempts, propagating numerical failures separately.
    match reduced_form(&sample, &fit.spec, false) {
        Ok((est, radius)) => Ok(Some((est.coefficients, radius))),
        Err(Error::Validation(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn pilot(x: &[f64], fit: &VarFit, draws: usize, seed: u32) -> Result<(Vec<f64>, usize)> {
    refit_budget(fit, draws)?;
    let mut rng = Pcg64Rng::new(seed.into(), 0);
    let pool = center_residuals(&fit.innovations, fit.spec.names.len())?;
    let mut bias = vec![0.; fit.coefficients.len()];
    let mut accepted = 0;
    for _ in 0..draws {
        if let Some((beta, _)) = refit(x, fit, &fit.coefficients, &pool, &mut rng)? {
            accepted += 1;
            for ((b, draw), actual) in bias.iter_mut().zip(beta).zip(&fit.coefficients) {
                *b += (draw - actual - *b) / accepted as f64;
            }
        }
    }
    if accepted < 2 {
        return Err(Error::Computation(
            "too few nonsingular VAR bias refits".into(),
        ));
    }
    check_finite(&bias)?;
    Ok((bias, accepted))
}

pub(crate) fn kilian_bias(x: &[f64], fit: &VarFit, draws: usize, seed: u32) -> Result<Vec<f64>> {
    Ok(pilot(x, fit, draws, seed)?.0)
}

pub(crate) fn kilian_adjust(
    coefficients: &[f64],
    covariance: &[f64],
    model: &VarSpec,
    bias: &[f64],
) -> Result<Vec<f64>> {
    let k = model.names.len();
    if k == 0
        || coefficients.len() != bias.len()
        || covariance.len() != k * k
        || coefficients.len() != k * (model.lags * k + usize::from(model.intercept))
    {
        return Err(Error::Validation(
            "bias and VAR coefficient dimensions differ".into(),
        ));
    }
    if companion_radius(coefficients, covariance, model)? >= ROOT_LIMIT {
        return Ok(coefficients.to_vec());
    }
    let mut adjusted = coefficients.to_vec();
    for step in (1..=100).rev() {
        let weight = f64::from(step) / 100.;
        for ((b, c), d) in adjusted.iter_mut().zip(coefficients).zip(bias) {
            *b = c - weight * d;
        }
        if companion_radius(&adjusted, covariance, model)? < ROOT_LIMIT {
            return Ok(adjusted);
        }
    }
    Ok(coefficients.to_vec())
}

pub(super) fn predict(x: &[f64], fit: &VarFit, spec: &VarBootstrapSpec) -> Result<VarBootstrap> {
    check_level(spec.level)?;
    spec.simulation.validate()?;
    let attempts = spec.simulation.replications;
    let model = &fit.spec;
    let k = model.names.len();
    let len = model.horizon * k;
    refit_budget(fit, spec.pilot.saturating_add(attempts))?;
    check_workspace(
        len.saturating_add(5)
            .saturating_mul(attempts)
            .saturating_add(12 * x.len()),
    )?;
    let (bias, pilot_accepted) = pilot(x, fit, spec.pilot, spec.simulation.seed)?;
    let coefficients = kilian_adjust(&fit.coefficients, &fit.covariance, model, &bias)?;
    let pool = center_residuals(&fit.innovations, k)?;
    let last = &x[x.len() - model.lags * k..];
    let point = forecast_path(last, &coefficients, model, model.horizon, true, &[])?;
    let mut refits = Pcg64Rng::new(spec.simulation.seed.into(), 1);
    let mut future = Pcg64Rng::new(spec.simulation.seed.into(), 2);
    let mut paths = Vec::with_capacity(attempts);
    let mut unstable_refits = 0;
    for _ in 0..attempts {
        let Some((raw, radius)) = refit(x, fit, &coefficients, &pool, &mut refits)? else {
            continue;
        };
        unstable_refits += usize::from(radius >= ROOT_LIMIT);
        let adjusted = kilian_adjust(&raw, &fit.covariance, model, &bias)?;
        let (innovations, _, _) = resample_var(&pool, k, model.horizon, 1, false, &mut future)?;
        paths.push(forecast_path(
            last,
            &adjusted,
            model,
            model.horizon,
            true,
            &innovations,
        )?);
    }
    let accepted = paths.len();
    if accepted < 2 {
        return Err(Error::Computation(
            "too few nonsingular VAR prediction refits".into(),
        ));
    }
    let mut mean = Vec::with_capacity(len);
    let mut lower = Vec::with_capacity(len);
    let mut upper = Vec::with_capacity(len);
    let tail = (1. - spec.level) * 0.5;
    for j in 0..len {
        let mut sample: Vec<_> = paths.iter().map(|row| row[j]).collect();
        mean.push(neumaier_sum(sample.iter().map(|v| v / accepted as f64))?);
        sample.sort_by(f64::total_cmp);
        let quantile = |p| {
            quantile_sorted(&sample, p)?
                .ok_or_else(|| Error::Computation("empty prediction sample".into()))
        };
        lower.push(quantile(tail)?);
        upper.push(quantile(1. - tail)?);
    }
    Ok(VarBootstrap {
        spec: spec.clone(),
        pilot_accepted,
        accepted,
        unstable_refits,
        bias,
        coefficients,
        point,
        mean,
        lower,
        upper,
        draws: spec.simulation.retain_draws.then_some(paths),
    })
}
