//! Conditional state updates using the shared simulation smoother and SV mixture.
//!
//! Separate the lagged design from contemporaneous innovations. Each sweep
//! conditions on the latest values of the other blocks and holds disabled
//! blocks at the values obtained from the training prefix.
use super::{
    innovations::{Transitions, Walk},
    types::TvpVarSpec,
};
use crate::{
    KalmanSpec, LinearStateSpec, StateInitialization,
    posterior::{sample_states, sample_volatility},
    series::var::lag_design,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        random::Pcg64Rng,
        summation::scaled_dot,
    },
};
use nalgebra::DMatrix;

pub(super) fn numerical() -> Error {
    Error::Computation(
        "TVP VAR requires representable parameters and nonsingular innovation factors".into(),
    )
}

fn sd(h: f64) -> Result<f64> {
    let s = exp(h * 0.5);
    if s > 0. && s.is_finite() {
        Ok(s)
    } else {
        Err(numerical())
    }
}

fn start(i: usize) -> usize {
    i * i.saturating_sub(1) / 2
}

#[derive(Clone)]
pub(super) struct State {
    pub(super) beta: Vec<f64>,
    pub(super) loadings: Vec<f64>,
    pub(super) h: Vec<f64>,
}

impl State {
    // If L is the lower Cholesky factor, A = diag(L) L^{-1} has
    // unit diagonal and A u has independent entries. Store -A below it.
    pub(super) fn training(beta: Vec<f64>, covariance: &[f64], k: usize) -> Result<Self> {
        let lower = DMatrix::from_row_slice(k, k, covariance)
            .cholesky()
            .ok_or_else(numerical)?
            .l();
        let inverse = lower
            .solve_lower_triangular(&DMatrix::identity(k, k))
            .ok_or_else(numerical)?;
        let mut h = Vec::with_capacity(k);
        let mut loadings = Vec::with_capacity(start(k));
        for i in 0..k {
            h.push(2. * log(lower[(i, i)]));
            loadings.extend((0..i).map(|j| -lower[(i, i)] * inverse[(i, j)]));
        }
        if h.iter().chain(&loadings).any(|v| !v.is_finite()) {
            return Err(numerical());
        }
        Ok(Self { beta, loadings, h })
    }

    pub(super) fn loading_row(&self, i: usize) -> &[f64] {
        &self.loadings[start(i)..start(i + 1)]
    }

    pub(super) fn impact(&self) -> Result<DMatrix<f64>> {
        let k = self.h.len();
        let mut a = DMatrix::identity(k, k);
        let mut d = DMatrix::zeros(k, k);
        for i in 0..k {
            d[(i, i)] = sd(self.h[i])?;
            for (j, &b) in self.loading_row(i).iter().enumerate() {
                a[(i, j)] = -b;
            }
        }
        let factor = a.solve_lower_triangular(&d).ok_or_else(numerical)?;
        if factor.iter().any(|x| !x.is_finite()) {
            return Err(numerical());
        }
        Ok(factor)
    }

    pub(super) fn advance(
        &mut self,
        prior: &Self,
        spec: &TvpVarSpec,
        dynamics: &Transitions,
        rng: &mut Pcg64Rng,
    ) -> Result<()> {
        if let Some(drift) = &dynamics.coefficients {
            drift.advance(&mut self.beta, rng)?;
        }
        for (j, drift) in dynamics.loadings.iter().enumerate() {
            drift.advance(&mut self.loadings[start(j + 1)..start(j + 2)], rng)?;
        }
        if let Some(vol) = spec.volatility {
            for ((h, &mean), &sigma) in self.h.iter_mut().zip(&prior.h).zip(&dynamics.sigma) {
                *h = rng.normal(mean + vol.persistence * (*h - mean), sigma)?;
            }
        }
        Ok(())
    }
}

// Observations have already been whitened date by date. The measurement
// system thus uses identity covariance with time-varying loadings.
fn walk(
    prior: &[f64],
    drift: &Walk,
    series: usize,
    y: Vec<f64>,
    design: Vec<f64>,
    rng: &mut Pcg64Rng,
) -> Result<Vec<f64>> {
    let n = prior.len();
    let diagonal = |size: usize, value: f64| {
        DMatrix::from_diagonal_element(size, size, value)
            .as_slice()
            .to_vec()
    };
    let spec = LinearStateSpec {
        system: KalmanSpec {
            initial_mean: prior.to_vec(),
            initial_covariance: diagonal(n, drift.prior.initial_sd * drift.prior.initial_sd),
            transition: diagonal(n, 1.),
            state_offset: vec![0.; n],
            process_covariance: drift.covariance(),
            observation: vec![0.; series * n],
            observation_offset: vec![0.; series],
            measurement_covariance: diagonal(series, 1.),
            horizon: 0,
        },
        observed: vec![true; y.len()],
        y,
        initialization: StateInitialization::Explicit,
        observation_path: Some(design),
        cross: None,
        regularization: 0.,
    };
    sample_states(&spec, rng)
}

pub(super) struct Data<'a> {
    x: Vec<f64>,
    y: &'a [f64],
    k: usize,
    terms: usize,
}

impl<'a> Data<'a> {
    pub(super) fn new(spec: &'a TvpVarSpec) -> Self {
        let k = spec.model.names.len();
        let width = spec.model.lags * k;
        let y = &spec.x[spec.training * k..];
        let lags = lag_design(
            &spec.x[spec.training * k - width..],
            &spec.model,
            y.len() / k,
        );
        let terms = width + usize::from(spec.model.intercept);
        let mut x = Vec::with_capacity(y.len() / k * terms);
        for row in lags.chunks_exact(width) {
            if spec.model.intercept {
                x.push(1.);
            }
            x.extend_from_slice(row);
        }
        Self { x, y, k, terms }
    }

    fn draw_coefficients(
        &self,
        path: &mut [State],
        prior: &State,
        drift: &Walk,
        rng: &mut Pcg64Rng,
    ) -> Result<()> {
        let k = self.k;
        let width = prior.beta.len();
        let mut y = Vec::with_capacity(self.y.len());
        let mut design = vec![0.; self.y.len() * width];
        for (t, state) in path.iter().enumerate() {
            let obs = &self.y[t * k..(t + 1) * k];
            let predictors = &self.x[t * self.terms..(t + 1) * self.terms];
            for i in 0..k {
                let scale = sd(state.h[i])?;
                let a = state.loading_row(i);
                let projection = scaled_dot(a, &obs[..i])?;
                y.push((obs[i] - projection) / scale);
                let mut offset = (t * k + i) * width;
                for multiplier in a.iter().map(|b| -b).chain(std::iter::once(1.)) {
                    for &value in predictors {
                        design[offset] = multiplier * value / scale;
                        offset += 1;
                    }
                }
            }
        }
        let draw = walk(&prior.beta, drift, k, y, design, rng)?;
        for (state, sample) in path.iter_mut().zip(draw.chunks_exact(width)) {
            state.beta.copy_from_slice(sample);
        }
        Ok(())
    }

    pub(super) fn sweep(
        &self,
        path: &mut [State],
        prior: &State,
        spec: &TvpVarSpec,
        dynamics: &Transitions,
        rng: &mut Pcg64Rng,
    ) -> Result<()> {
        if let Some(drift) = &dynamics.coefficients {
            self.draw_coefficients(path, prior, drift, rng)?;
        }
        let Some(vol) = spec.volatility else {
            return Ok(());
        };
        let k = self.k;
        let mut u = self.y.to_vec();
        for (t, state) in path.iter().enumerate() {
            let x = &self.x[t * self.terms..(t + 1) * self.terms];
            for (i, eq) in state.beta.chunks_exact(self.terms).enumerate() {
                u[t * k + i] -= scaled_dot(x, eq)?;
            }
        }
        for (j, drift) in dynamics.loadings.iter().enumerate() {
            let i = j + 1;
            let mut y = Vec::with_capacity(path.len());
            let mut design = Vec::with_capacity(path.len() * i);
            for (t, state) in path.iter().enumerate() {
                let scale = sd(state.h[i])?;
                y.push(u[t * k + i] / scale);
                design.extend(u[t * k..t * k + i].iter().map(|v| v / scale));
            }
            let draw = walk(prior.loading_row(i), drift, 1, y, design, rng)?;
            for (state, row) in path.iter_mut().zip(draw.chunks_exact(i)) {
                state.loadings[start(i)..start(i + 1)].copy_from_slice(row);
            }
        }
        // Refresh mixture indicators only after drawing both Gaussian
        // parameter blocks, using their newly implied structural residuals.
        for i in 0..k {
            let mut shocks = Vec::with_capacity(path.len());
            let mut h = Vec::with_capacity(path.len());
            for (state, row) in path.iter().zip(u.chunks_exact(k)) {
                let fitted = scaled_dot(state.loading_row(i), &row[..i])?;
                shocks.push(row[i] - fitted);
                h.push(state.h[i]);
            }
            // At an exactly zero shock the observation density grows as
            // exp(-h/2) toward -infinity. Integrated over a scale-mixture
            // initial law this has infinite mass when the residual is fixed.
            if vol.sigma_df.is_some() && shocks.contains(&0.) {
                return Err(Error::Validation(
                    "TVP VAR requires nonzero structural shocks when estimating log variance shock scales".into(),
                ));
            }
            sample_volatility(
                &shocks,
                &mut h,
                prior.h[i],
                vol.persistence,
                dynamics.sigma[i],
                rng,
            )?;
            for (state, value) in path.iter_mut().zip(h) {
                state.h[i] = value;
            }
        }
        Ok(())
    }
}
