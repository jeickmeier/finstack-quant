//! Chain transitions, stage 9 shock accounting and pointwise sample summaries.
//!
//! Use separate streams for chain transitions and future shocks. Index
//! predictions by candidate position before applying stability selection so
//! the screen cannot renumber the random streams of later candidates.
use super::{
    law::{Law, invalid},
    model::*,
};
use crate::{
    IdentificationMethod, SamplingSpec, ShockFit, ShockHistory, ShockSource, ShockSpec,
    bayesian::{joint_data, normals, numerical},
    check_finite,
    posterior::Summary,
    series::var,
    shocks,
};
use finstack_quant_core::{
    Result,
    math::{
        random::{Pcg64Rng, path_stream},
        stats::{mean_var, quantile_sorted},
    },
};
use nalgebra::DMatrix;

fn decompose(
    s: &BayesianVarSpec,
    draw: &BayesianVarDraw,
    data: &DMatrix<f64>,
    mut method: IdentificationMethod,
    sequence: usize,
) -> Result<ShockFit> {
    let v = &s.model;
    let k = v.names.len();
    let m = v.lags * k + usize::from(v.intercept);
    let n = data.nrows();
    let residuals = data.columns(m, k)
        - data.columns(0, m) * DMatrix::from_column_slice(m, k, &draw.coefficients);
    // Rotate independently per reduced-form draw, including after a stability rejection.
    if let IdentificationMethod::Rotations { ref mut seed, .. } = method {
        *seed = seed.wrapping_add(sequence as u32);
    }
    let history = ShockHistory {
        initial: s.x[..k * v.lags].to_vec(),
        periods: (0..n as i32).collect(),
        innovations: residuals.transpose().data.into(),
        deterministic: None,
    };
    let report = shocks(&ShockSpec {
        spec: v.clone(),
        source: ShockSource::Fixed {
            coefficients: draw.coefficients.clone(),
            covariance: draw.covariance.clone(),
            history: Some(history),
        },
        method,
        scales: vec![],
        cumulative: false,
        bands: vec![],
        events: vec![],
        inference: None,
    })?;
    // The fixed-system API checks its decomposition against implied levels.
    // Check the original data as well, since explosive recursion can amplify
    // roundoff in the residuals into a materially different history.
    let history = report.history.as_ref().ok_or_else(numerical)?;
    let tolerance = 512. * f64::EPSILON * n as f64 * (k * v.lags) as f64;
    for j in 0..k {
        let scale = s.x[j..]
            .iter()
            .step_by(k)
            .map(|x| x.abs())
            .fold(0., f64::max);
        if history.reconstructed[j..]
            .iter()
            .step_by(k)
            .zip(data.column(m + j).iter())
            .any(|(level, observed)| (level - observed).abs() > tolerance * scale)
        {
            return Err(finstack_quant_core::Error::Computation(
                "Bayesian VAR shock history cannot reproduce observed levels".into(),
            ));
        }
    }
    Ok(report)
}

fn summarize(rows: &[f64], n: usize) -> Result<BayesianVarSummary> {
    let width = rows.len() / n;
    let mut s = BayesianVarSummary {
        mean: Vec::with_capacity(width),
        sd: Vec::with_capacity(width),
        p10: Vec::with_capacity(width),
        p50: Vec::with_capacity(width),
        p90: Vec::with_capacity(width),
    };
    let mut sample = vec![0.; n];
    for j in 0..width {
        for (a, row) in sample.iter_mut().zip(rows.chunks_exact(width)) {
            *a = row[j];
        }
        let (mean, variance) = mean_var(&sample)?;
        s.mean.push(mean.ok_or_else(numerical)?);
        s.sd.push(variance.ok_or_else(numerical)?.sqrt());
        sample.sort_unstable_by(f64::total_cmp);
        for (level, output) in [(0.1, &mut s.p10), (0.5, &mut s.p50), (0.9, &mut s.p90)] {
            output.push(quantile_sorted(&sample, level)?.ok_or_else(numerical)?);
        }
    }
    check_finite(
        s.mean
            .iter()
            .chain(&s.sd)
            .chain(&s.p10)
            .chain(&s.p50)
            .chain(&s.p90),
    )?;
    Ok(s)
}

#[derive(Default)]
struct Samples {
    coefficients: Vec<f64>,
    covariance: Vec<f64>,
    predictive: Vec<f64>,
    responses: Vec<f64>,
    fevd: Vec<f64>,
    contributions: Vec<f64>,
    draws: Vec<BayesianVarDraw>,
}
impl Samples {
    fn push(&mut self, d: BayesianVarDraw, retain: bool) -> Result<()> {
        self.coefficients.extend_from_slice(&d.coefficients);
        self.covariance.extend_from_slice(&d.covariance);
        self.predictive.extend_from_slice(&d.predictive);
        if let Some(r) = &d.structural {
            self.responses.extend_from_slice(&r.responses);
            self.fevd.extend_from_slice(&r.fevd);
            self.contributions
                .extend_from_slice(&r.history.as_ref().ok_or_else(numerical)?.contributions);
        }
        if retain {
            self.draws.push(d);
        }
        Ok(())
    }
}

pub(super) struct Calibration {
    pub law: Law,
    pub prior: BayesianVarPrior,
    pub grid: Vec<f64>,
    pub iterations: Option<usize>,
}

fn moments(law: &Law, s: &BayesianVarSpec, last: &[f64]) -> Result<Option<BayesianVarMoments>> {
    let Law::Joint(law, log_evidence) = law else {
        return Ok(None);
    };
    let (m, k) = law.beta.shape();
    let root = law
        .rx
        .solve_upper_triangular(&DMatrix::identity(m, m))
        .ok_or_else(numerical)?;
    let v = &root * root.transpose();
    let sigma = law.ry.transpose() * &law.ry / (law.df - k - 1) as f64;
    check_finite(v.iter().chain(&sigma).chain(&law.beta))?;
    if v.diagonal()
        .iter()
        .chain(sigma.diagonal().iter())
        .any(|&v| v <= 0.)
    {
        return Err(numerical());
    }
    let forecasts = var::forecast_path(
        last,
        law.beta.as_slice(),
        &s.model,
        s.model.horizon,
        true,
        &[],
    )?;
    Ok(Some(BayesianVarMoments {
        coefficients: law.beta.as_slice().to_vec(),
        term_covariance: v.data.into(),
        covariance: sigma.data.into(),
        df: law.df,
        log_evidence: *log_evidence,
        forecasts,
    }))
}

pub(super) fn simulate(
    s: &BayesianVarSpec,
    fit: Calibration,
    nobs: usize,
) -> Result<BayesianVarFit> {
    let v = &s.model;
    let k = v.names.len();
    let m = v.lags * k + usize::from(v.intercept);
    let last = &s.x[s.x.len() - v.lags * k..];
    let posterior = moments(&fit.law, s, last)?;
    let accounting = s
        .identification
        .as_ref()
        .map(|method| (method, joint_data(&s.x, v, 0)));
    let mut samples = Samples::default();
    let mut diagnostics = Summary::new(
        &SamplingSpec {
            chains: s.chains,
            draws: s.draws,
            burn_in: s.burn_in,
            thin: s.thin,
            seed: s.seed,
            retain: false,
        },
        k * m,
    );
    let mut chain_counts = vec![0; s.chains];
    let mut unstable = 0;
    let gibbs = s.sampler == BayesianVarSampler::Gibbs;
    for (chain, count) in chain_counts.iter_mut().enumerate() {
        let mut rng = Pcg64Rng::new(u64::from(s.seed), path_stream(2 * chain as u64));
        let mut state = if gibbs {
            posterior.as_ref().map(|p| p.covariance.clone())
        } else {
            None
        };
        for iteration in 1..=s.burn_in + s.draws * s.thin {
            let (beta, sigma, f) = fit.law.step(state.as_deref(), &mut rng)?;
            if gibbs {
                state = Some(sigma.as_slice().to_vec());
            }
            if iteration <= s.burn_in || !(iteration - s.burn_in).is_multiple_of(s.thin) {
                continue;
            }
            diagnostics.push(beta.as_slice())?;
            let spectral_radius = var::companion_radius(beta.as_slice(), sigma.as_slice(), v)?;
            if spectral_radius >= var::ROOT_LIMIT {
                unstable += 1;
                if s.stable_only {
                    continue;
                }
            }
            let sequence = chain * s.draws + (iteration - s.burn_in) / s.thin - 1;
            let mut shocks = Pcg64Rng::new(u64::from(s.seed), path_stream(2 * sequence as u64 + 1));
            let innovations = f.transpose() * normals(&mut shocks, k, v.horizon)?;
            let forecasts = var::forecast_path(last, beta.as_slice(), v, v.horizon, true, &[])?;
            let predictive = var::forecast_path(
                last,
                beta.as_slice(),
                v,
                v.horizon,
                true,
                innovations.as_slice(),
            )?;
            let mut draw = BayesianVarDraw {
                chain,
                iteration,
                coefficients: beta.data.into(),
                covariance: sigma.data.into(),
                spectral_radius,
                forecasts,
                innovations: innovations.data.into(),
                predictive,
                structural: None,
            };
            if let Some((method, data)) = &accounting {
                draw.structural = Some(decompose(s, &draw, data, (*method).clone(), sequence)?);
            }
            samples.push(draw, s.retain_draws)?;
            *count += 1;
        }
    }
    let accepted = chain_counts.iter().sum();
    if accepted < 2 {
        return Err(invalid(
            "Bayesian VAR needs two accepted draws after stability selection",
        ));
    }
    let structural = if s.identification.is_some() {
        Some(BayesianVarStructural {
            responses: summarize(&samples.responses, accepted)?,
            fevd: summarize(&samples.fevd, accepted)?,
            contributions: summarize(&samples.contributions, accepted)?,
        })
    } else {
        None
    };
    Ok(BayesianVarFit {
        model: v.clone(),
        nobs,
        prior: fit.prior,
        grid_evidence: fit.grid,
        mode_iterations: fit.iterations,
        posterior,
        sampler: s.sampler,
        seed: s.seed,
        burn_in: s.burn_in,
        thin: s.thin,
        candidates: s.draws,
        unstable,
        stable_only: s.stable_only,
        chain_counts,
        accepted,
        diagnostics: diagnostics.finish()?,
        coefficients: summarize(&samples.coefficients, accepted)?,
        covariance: summarize(&samples.covariance, accepted)?,
        predictive: summarize(&samples.predictive, accepted)?,
        structural,
        draws: samples.draws,
    })
}
