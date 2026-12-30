//! Durbin & Koopman (2002) simulation smoothing with zero-mean auxiliaries.
//!
//! Conditional draws must respect exact observations, including quarterly
//! constraints spanning several latent monthly rows.

use super::{
    model::{Grid, invalid},
    types::*,
};
use crate::{KalmanSpec, kalman, series::var};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{cholesky_decomposition, symmetric_quadratic_form},
        random::Pcg64Rng,
        summation::neumaier_sum,
    },
};
use nalgebra::DMatrix;

pub(super) struct Parameters {
    pub beta: Vec<f64>,
    pub covariance: Vec<f64>,
    pub impact: DMatrix<f64>,
}

impl Parameters {
    pub(super) fn new(grid: &Grid<'_>, beta: Vec<f64>, covariance: Vec<f64>) -> Result<Self> {
        let k = grid.vintage.width;
        let width = k * grid.model.lags + usize::from(grid.model.intercept);
        if beta.len() != k * width || covariance.len() != k * k {
            return Err(invalid("wrong equation or covariance dimensions"));
        }
        crate::check_finite(&beta)?;
        let lower = cholesky_decomposition(&covariance, k)
            .map_err(|_| invalid("symmetric positive definite monthly innovations"))?;
        let impact = DMatrix::from_row_slice(k, k, &lower);
        Ok(Self {
            beta,
            covariance,
            impact,
        })
    }

    pub(super) fn start(grid: &Grid<'_>) -> Result<Self> {
        let k = grid.vintage.width;
        let first = usize::from(grid.model.intercept);
        let width = k * grid.model.lags + first;
        match &grid.spec.parameters {
            MixedVarParameters::Fixed {
                coefficients,
                covariance,
            } => {
                if coefficients.len() != k * width || covariance.len() != k * k {
                    return Err(invalid("wrong fixed VAR dimensions"));
                }
                Self::new(grid, coefficients.clone(), covariance.clone())
            }
            MixedVarParameters::Minnesota(prior) => {
                if prior.own_lag.len() != k
                    || prior.scales.len() != k
                    || prior.scales.iter().any(|&s| s <= 0.)
                {
                    return Err(invalid(
                        "one own-lag mean and positive fixed scale per series required",
                    ));
                }
                let mut beta = vec![0.; k * width];
                let mut covariance = vec![0.; k * k];
                for j in 0..k {
                    beta[j * width + first + j] = prior.own_lag[j];
                    covariance[j * k + j] = prior.scales[j] * prior.scales[j];
                }
                Self::new(grid, beta, covariance)
            }
        }
    }

    fn innovations(&self, n: usize, rng: &mut Pcg64Rng) -> Result<Vec<f64>> {
        let mut z = DMatrix::zeros(self.impact.nrows(), n);
        for x in z.iter_mut() {
            *x = rng.normal(0., 1.)?;
        }
        Ok((&self.impact * z).data.into())
    }

    fn system(&self, grid: &Grid<'_>) -> Result<KalmanSpec> {
        let k = grid.vintage.width;
        let p = grid.model.lags * k;
        let d = grid.states;
        let first = usize::from(grid.model.intercept);
        let mut transition = vec![0.; d * d];
        let mut offset = vec![0.; d];
        let mut noise = vec![0.; d * d];
        let mut loading = vec![0.; k * d];
        for (i, row) in self.beta.chunks_exact(p + first).enumerate() {
            if grid.model.intercept {
                offset[i] = row[0];
            }
            transition[i * d..i * d + p].copy_from_slice(&row[first..]);
            noise[i * d..i * d + k].copy_from_slice(&self.covariance[i * k..(i + 1) * k]);
            for (lag, &weight) in grid.spec.series[i].aggregation.weights().iter().enumerate() {
                loading[i * d + lag * k + i] = weight;
            }
        }
        for i in k..d {
            transition[i * d + i - k] = 1.;
        }
        // First stochastic date. Deeper lags are known or unneeded before
        // the first admissible observation of a longer aggregate.
        let mut initial_mean = var::forecast_path(
            grid.last(&grid.spec.initial),
            &self.beta,
            &grid.model,
            1,
            true,
            &[],
        )?;
        for block in grid.spec.initial.chunks_exact(k).rev().take(d / k - 1) {
            initial_mean.extend_from_slice(block);
        }
        initial_mean.resize(d, 0.);
        Ok(KalmanSpec {
            initial_mean,
            initial_covariance: noise.clone(),
            transition,
            state_offset: offset,
            process_covariance: noise,
            observation: loading,
            observation_offset: vec![0.; k],
            measurement_covariance: vec![0.; k * k],
            horizon: 0,
        })
    }

    pub(super) fn predict(
        &self,
        grid: &Grid<'_>,
        monthly: &mut Vec<f64>,
        rng: Option<&mut Pcg64Rng>,
    ) -> Result<()> {
        let h = grid.model.horizon;
        let innovations = match rng {
            Some(rng) => self.innovations(h, rng)?,
            None => vec![],
        };
        let forecast = var::forecast_path(
            grid.last(monthly),
            &self.beta,
            &grid.model,
            h,
            true,
            &innovations,
        )?;
        monthly.extend(forecast);
        Ok(())
    }
}

// The fixed parameter case can reuse its conditional mean and smoother model.
pub(super) struct Conditional {
    centered: Option<KalmanSpec>,
    pub mean: Vec<f64>,
    pub target_variance: f64,
}

impl Conditional {
    pub(super) fn new(grid: &Grid<'_>, params: &Parameters) -> Result<Self> {
        let k = grid.vintage.width;
        let mut mean = grid.spec.initial.clone();
        let mut centered = None;
        let n = grid.vintage.months - mean.len() / k;
        let mut target_variance = 0.;
        let target = grid
            .target
            .filter(|&i| i >= mean.len() && grid.vintage.cells.get(i).is_none_or(Option::is_none));
        if n > 0 || target.is_some() {
            let mut system = params.system(grid)?;
            let mut observed = grid.vintage.cells[mean.len()..]
                .iter()
                .map(|r| r.map(|x| x.value))
                .collect::<Vec<_>>();
            // For a future target carry the same state to the measurement
            // date. Trailing unknown rows leave historical smoothing intact.
            if let Some(index) = target {
                let end = (index / k + 1) * k - mean.len();
                if end > observed.len() {
                    observed.resize(end, None);
                }
            }
            let fit = kalman(&observed, &system)?;
            if let Some(index) = target {
                let d = grid.states;
                let start = (index - mean.len()) / k * d * d;
                let row = index % k * d;
                target_variance = symmetric_quadratic_form(
                    &fit.smoothed_covariance[start..start + d * d],
                    &system.observation[row..row + d],
                )?
                .variance_f64()?;
            }
            for block in fit.smoothed_mean.chunks_exact(grid.states).take(n) {
                mean.extend_from_slice(&block[..k]);
            }
            system.initial_mean.fill(0.);
            system.state_offset.fill(0.);
            centered = (n > 0).then_some(system);
        }
        grid.verify(&mean)?;
        Ok(Self {
            centered,
            mean,
            target_variance,
        })
    }

    pub(super) fn path(
        &self,
        grid: &Grid<'_>,
        params: &Parameters,
        rng: &mut Pcg64Rng,
    ) -> Result<Vec<f64>> {
        let Some(system) = &self.centered else {
            return Ok(self.mean.clone());
        };
        let k = grid.vintage.width;
        let start = grid.spec.initial.len();
        let n = grid.vintage.months - start / k;
        // Simulate the centered process. Its deviation from its own smoothed
        // path is independent of its observations and has the required
        // conditional covariance, including cross-date covariances.
        let mut auxiliary = vec![0.; start];
        let innovations = params.innovations(n, rng)?;
        let simulated = var::forecast_path(
            grid.last(&auxiliary),
            &params.beta,
            &grid.model,
            n,
            false,
            &innovations,
        )?;
        auxiliary.extend(simulated);
        let mut measured = Vec::with_capacity(n * k);
        for i in start..auxiliary.len() {
            measured.push(if grid.vintage.cells[i].is_some() {
                grid.measure(&auxiliary, i)?
            } else {
                None
            });
        }
        let fit = kalman(&measured, system)?;
        let mut path = self.mean.clone();
        for (i, block) in fit.smoothed_mean.chunks_exact(grid.states).enumerate() {
            for (j, &expected) in block[..k].iter().enumerate() {
                let index = start + i * k + j;
                path[index] = neumaier_sum([path[index], auxiliary[index], -expected])?;
            }
        }
        Ok(path)
    }
}

impl Grid<'_> {
    pub(super) fn verify(&self, path: &[f64]) -> Result<f64> {
        let mut error = 0.0_f64;
        for (i, cell) in self.vintage.cells.iter().take(path.len()).enumerate() {
            let Some(row) = cell else { continue };
            let value = self
                .measure(path, i)?
                .ok_or_else(|| invalid("observed aggregate needs all component months"))?;
            let difference = (value - row.value).abs();
            let k = self.vintage.width;
            let scale = self.spec.series[i % k]
                .aggregation
                .weights()
                .iter()
                .enumerate()
                .fold(row.value.abs(), |s, (lag, w)| {
                    s.max((path[i - k * lag] * w).abs())
                });
            if i < self.spec.initial.len() {
                if difference > 32. * f64::EPSILON * scale {
                    return Err(invalid(
                        "fixed history consistent with each published measurement",
                    ));
                }
            } else if difference > 1e-9 * scale.max(1.) {
                return Err(Error::Computation(
                    "Conditional monthly path violates an observed aggregate".into(),
                ));
            }
            error = error.max(difference);
        }
        Ok(error)
    }
}
