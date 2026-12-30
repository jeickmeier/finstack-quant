//! Frozen-date analysis and forward state simulation conditional on a complete path.
//!
//! Stability checks precede prediction. Means and quantiles pool only
//! eligible paths, even when the caller discards complete draws.
use super::{
    innovations::Transitions,
    states::{State, numerical},
    types::*,
};
use crate::series::var::{ROOT_LIMIT, companion_radius, forecast_path, responses, shares};
use finstack_quant_core::{
    Result,
    math::{
        random::{Pcg64Rng, path_stream},
        stats::quantile_sorted,
    },
};
use nalgebra::DVector;

fn future(
    spec: &TvpVarSpec,
    prior: &State,
    terminal: &State,
    dynamics: &Transitions,
    index: usize,
) -> Result<Vec<f64>> {
    let mut rng = Pcg64Rng::new(u64::from(spec.seed), path_stream(index as u64));
    let model = &spec.model;
    let k = model.names.len();
    let width = k * model.lags;
    let mut state = terminal.clone();
    let mut data = spec.x[spec.x.len() - width..].to_vec();
    let mut z = DVector::zeros(k);
    for step in 0..model.horizon {
        state.advance(prior, spec, dynamics, &mut rng)?;
        for v in z.iter_mut() {
            *v = rng.normal(0., 1.)?;
        }
        let innovation = state.impact()? * &z;
        let next = forecast_path(
            &data[step * k..],
            &state.beta,
            model,
            1,
            true,
            innovation.as_slice(),
        )?;
        data.extend(next);
    }
    Ok(data.split_off(width))
}

pub(super) fn analyze(
    spec: &TvpVarSpec,
    prior: &State,
    path: &[State],
    dynamics: &Transitions,
    index: usize,
    iteration: usize,
) -> Result<Option<TvpVarDraw>> {
    let model = &spec.model;
    let k = model.names.len();
    let mut covariance = Vec::with_capacity(k * k * path.len());
    let mut spectral_radius = Vec::with_capacity(path.len());
    for state in path {
        let factor = state.impact()?;
        let sigma = &factor * factor.transpose();
        if sigma.iter().any(|v| !v.is_finite())
            || (0..k).any(|j| {
                sigma[(j, j)] <= 0.
                    || factor[(j, j)]
                        <= (16. * f64::EPSILON * k as f64).sqrt() * sigma[(j, j)].sqrt()
            })
        {
            return Err(numerical());
        }
        let radius = companion_radius(&state.beta, sigma.as_slice(), model)?;
        if spec.stability == TvpStability::EveryDate && radius >= ROOT_LIMIT {
            return Ok(None);
        }
        spectral_radius.push(radius);
        covariance.extend_from_slice(sigma.as_slice());
    }
    if spec.stability == TvpStability::Terminal
        && *spectral_radius.last().ok_or_else(numerical)? >= ROOT_LIMIT
    {
        return Ok(None);
    }
    let mut analyses = Vec::with_capacity(spec.response_dates.len());
    for &date in &spec.response_dates {
        let state = &path[date - spec.training];
        let irf = responses(&state.beta, &state.impact()?, model)?;
        let fevd = shares(&irf, model)?;
        analyses.push(TvpResponse { date, irf, fevd });
    }
    let terminal = path.last().ok_or_else(numerical)?;
    let last = &spec.x[spec.x.len() - model.lags * k..];
    let forecasts = forecast_path(last, &terminal.beta, model, model.horizon, true, &[])?;
    let predictive = future(spec, prior, terminal, dynamics, index)?;
    Ok(Some(TvpVarDraw {
        iteration,
        coefficient_steps: dynamics
            .coefficients
            .as_ref()
            .map(|w| w.covariance())
            .unwrap_or_default(),
        loading_steps: dynamics.loadings.iter().map(|w| w.covariance()).collect(),
        volatility_steps: dynamics.sigma.iter().map(|v| v * v).collect(),
        coefficients: path.iter().flat_map(|s| s.beta.iter().copied()).collect(),
        covariance,
        log_variance: path.iter().flat_map(|s| s.h.iter().copied()).collect(),
        loadings: path
            .iter()
            .flat_map(|s| s.loadings.iter().copied())
            .collect(),
        spectral_radius,
        responses: analyses,
        forecasts,
        predictive,
    }))
}

fn update(average: &mut Vec<f64>, sample: &[f64], n: usize) -> Result<()> {
    if n == 1 {
        average.extend_from_slice(sample);
        return Ok(());
    }
    for (a, &x) in average.iter_mut().zip(sample) {
        *a += (x - *a) / n as f64;
        if !a.is_finite() {
            return Err(numerical());
        }
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Summary {
    coefficients: Vec<f64>,
    covariance: Vec<f64>,
    log_variance: Vec<f64>,
    loadings: Vec<f64>,
    coefficient_steps: Vec<f64>,
    loading_steps: Vec<Vec<f64>>,
    volatility_steps: Vec<f64>,
    stable_probability: Vec<f64>,
    responses: Vec<TvpResponse>,
    forecasts: Vec<f64>,
    terminal: Vec<f64>,
    predictive: Vec<f64>,
    draws: Vec<TvpVarDraw>,
    count: usize,
}

impl Summary {
    pub(super) fn push(&mut self, sample: TvpVarDraw, retain: bool) -> Result<()> {
        self.count += 1;
        let n = self.count;
        let width = sample.coefficients.len() / sample.spectral_radius.len();
        let stable: Vec<_> = sample
            .spectral_radius
            .iter()
            .map(|&v| f64::from(v < ROOT_LIMIT))
            .collect();
        update(&mut self.coefficients, &sample.coefficients, n)?;
        update(&mut self.covariance, &sample.covariance, n)?;
        update(&mut self.log_variance, &sample.log_variance, n)?;
        update(&mut self.loadings, &sample.loadings, n)?;
        update(&mut self.stable_probability, &stable, n)?;
        update(&mut self.forecasts, &sample.forecasts, n)?;
        update(&mut self.coefficient_steps, &sample.coefficient_steps, n)?;
        update(&mut self.volatility_steps, &sample.volatility_steps, n)?;
        if n == 1 {
            self.loading_steps = vec![Vec::new(); sample.loading_steps.len()];
        }
        for (a, b) in self.loading_steps.iter_mut().zip(&sample.loading_steps) {
            update(a, b, n)?;
        }
        if n == 1 {
            self.responses = sample.responses.clone();
        } else {
            for (a, b) in self.responses.iter_mut().zip(&sample.responses) {
                update(&mut a.irf, &b.irf, n)?;
                update(&mut a.fevd, &b.fevd, n)?;
            }
        }
        self.terminal
            .extend_from_slice(&sample.coefficients[sample.coefficients.len() - width..]);
        self.predictive.extend_from_slice(&sample.predictive);
        if retain {
            self.draws.push(sample);
        }
        Ok(())
    }

    pub(super) fn finish(
        self,
        spec: &TvpVarSpec,
        prior: State,
        training_covariance: Vec<f64>,
    ) -> Result<TvpVarFit> {
        if self.count == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "TVP VAR stability selection retained no paths".into(),
            ));
        }
        let sampling = crate::SamplingSpec {
            chains: 1,
            draws: self.count,
            seed: spec.seed,
            burn_in: spec.burn_in,
            thin: spec.thin,
            retain: false,
        };
        let summarize = |values: &[f64]| {
            let width = values.len() / self.count;
            let mut stats = crate::posterior::Summary::new(&sampling, width);
            for row in values.chunks_exact(width) {
                stats.push(row)?;
            }
            stats.finish()
        };
        let terminal = summarize(&self.terminal)?;
        let predictive = summarize(&self.predictive)?;
        let width = self.forecasts.len();
        let mut cell = Vec::with_capacity(self.count);
        let mut p10 = Vec::new();
        let mut p50 = Vec::new();
        let mut p90 = Vec::new();
        for i in 0..width {
            cell.clear();
            cell.extend(self.predictive.chunks_exact(width).map(|row| row[i]));
            cell.sort_unstable_by(f64::total_cmp);
            for (p, out) in [(0.1, &mut p10), (0.5, &mut p50), (0.9, &mut p90)] {
                out.push(quantile_sorted(&cell, p)?.ok_or_else(numerical)?);
            }
        }
        Ok(TvpVarFit {
            model: spec.model.clone(),
            training: spec.training,
            n_obs: self.stable_probability.len(),
            training_coefficients: prior.beta,
            training_covariance,
            coefficients: self.coefficients,
            covariance: self.covariance,
            log_variance: self.log_variance,
            loadings: self.loadings,
            coefficient_steps: self.coefficient_steps,
            loading_steps: self.loading_steps,
            volatility_steps: self.volatility_steps,
            stable_probability: self.stable_probability,
            responses: self.responses,
            forecasts: self.forecasts,
            terminal,
            predictive,
            p10,
            p50,
            p90,
            stability: spec.stability,
            seed: spec.seed,
            burn_in: spec.burn_in,
            thin: spec.thin,
            retained: self.count,
            rejected: spec.draws - self.count,
            draws: self.draws,
        })
    }
}
