//! Reversible auxiliary-mixture proposals and exact stochastic volatility corrections.
//!
//! The mixture supplies an auxiliary Gaussian model for drawing a joint
//! path. Keep the proposal weights separate from the target observation
//! law when applying the Metropolis correction.
use super::{draws::invalid, smoother::sample_states};
use crate::{
    KalmanSpec, LinearStateSpec, StateInitialization, check_finite, check_workspace,
    ensure_finite_computation,
};
use finstack_quant_core::{
    Result,
    math::{
        distributions::chi_squared_quantile,
        elementary::{exp, log},
        random::Pcg64Rng,
        special_functions::ln_gamma,
    },
};

// Kim, Shephard and Chib (1998), Table 4. Columns are probability,
// mean before subtracting 1.2704 and variance.
const KSC: [(f64, f64, f64); 7] = [
    (0.00730, -10.12999, 5.79596),
    (0.10556, -3.97281, 2.61369),
    (0.00002, -8.56686, 5.17950),
    (0.04395, 2.77786, 0.16735),
    (0.34001, 0.61942, 0.64009),
    (0.24566, 1.79518, 0.34023),
    (0.25750, -1.08819, 1.26261),
];

fn mixture(x: f64) -> ([f64; 7], f64) {
    let mut weights = KSC.map(|(p, m, v)| {
        let u = x - (m - 1.2704);
        log(p) - 0.5 * (log(v) + u * u / v)
    });
    let peak = weights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut total = 0.;
    for w in &mut weights {
        *w = exp(*w - peak);
        total += *w;
    }
    for w in &mut weights {
        *w /= total;
    }
    (weights, peak + log(total))
}

#[derive(Clone, Copy)]
pub(super) struct Params {
    pub mean: f64,
    pub phi: f64,
    pub sigma: f64,
    pub rho: f64,
    pub nu: Option<f64>,
}

pub(super) fn accept(delta: f64, rng: &mut Pcg64Rng) -> bool {
    delta.is_finite() && (delta >= 0. || log(rng.uniform()) < delta)
}

fn chi_square(df: f64, rng: &mut Pcg64Rng) -> Result<f64> {
    chi_squared_quantile(rng.uniform().max(f64::EPSILON * 0.25), df)
}

fn normal_score(x: f64, variance: f64) -> f64 {
    -0.5 * (log(variance) + x * x / variance)
}

pub(super) struct Latent {
    pub h: Vec<f64>,
    precision: Vec<f64>,
}

impl Params {
    pub(super) fn valid(self) -> bool {
        self.mean.is_finite()
            && exp(self.mean) > 0.
            && exp(self.mean).is_finite()
            && self.phi.abs() < 1.
            && self.sigma > 0.
            && self.initial_variance().is_finite()
            && self.variance() > 0.
            && self.rho.abs() < 1.
            && self.nu.is_none_or(|df| df.is_finite() && df > 2.)
    }

    fn initial_variance(self) -> f64 {
        self.sigma * self.sigma / (1. - self.phi * self.phi)
    }
    fn variance(self) -> f64 {
        self.sigma * self.sigma * (1. - self.rho * self.rho)
    }
    fn next(self, h: f64, z: f64) -> f64 {
        self.mean + self.phi * (h - self.mean) + self.sigma * self.rho * z
    }

    fn transition(self, h: f64, next: f64, z: f64) -> f64 {
        normal_score(next - self.next(h, z), self.variance())
    }
}

impl Latent {
    pub(super) fn new(h: Vec<f64>) -> Self {
        Self {
            precision: vec![1.; h.len()],
            h,
        }
    }

    fn driver(&self, y: &[f64], i: usize, h: f64) -> f64 {
        y[i] * exp(-0.5 * h) * self.precision[i].sqrt()
    }

    // Incoming state density and current observation. Outgoing leverage
    // also depends on the current latent state through its standardized shock.
    fn site(&self, p: Params, y: &[f64], i: usize, h: f64) -> f64 {
        let initial = if i == 0 {
            normal_score(h - p.mean, p.initial_variance())
        } else {
            let prev = self.h[i - 1];
            p.transition(prev, h, self.driver(y, i - 1, prev))
        };
        let z = self.driver(y, i, h);
        initial - 0.5 * (h + z * z)
    }

    fn local(&self, p: Params, y: &[f64], i: usize, h: f64) -> f64 {
        let mut score = self.site(p, y, i, h);
        if i + 1 < y.len() {
            score += p.transition(h, self.h[i + 1], self.driver(y, i, h));
        }
        score
    }

    pub(super) fn score(&self, p: Params, y: &[f64]) -> Result<f64> {
        let mut total = 0.;
        if let Some(df) = p.nu {
            let shape = df * 0.5;
            let rate = (df - 2.) * 0.5;
            total += y.len() as f64 * (shape * log(rate) - ln_gamma(shape)?);
            for &v in &self.precision {
                total += (shape - 1.) * log(v) - rate * v;
            }
        }
        // Terms involving only the conditioned precisions are constant here.
        for (i, &h) in self.h.iter().enumerate() {
            total += self.site(p, y, i, h);
        }
        Ok(total)
    }

    pub(super) fn scales(&mut self, p: Params, y: &[f64], rng: &mut Pcg64Rng) -> Result<usize> {
        let Some(df) = p.nu else { return Ok(0) };
        let mut rejects = 0;
        for (i, &h) in self.h.iter().enumerate() {
            let v = y[i] * exp(-0.5 * h);
            // Precision ~ Gamma(df/2,(df-2)/2). Without leverage, the
            // proposed conditional is exact. Otherwise only the next-state
            // transition remains in the acceptance ratio.
            let proposal = chi_square(df + 1., rng)? / (df - 2. + v * v);
            if !proposal.is_finite() || proposal <= 0. {
                return Err(invalid("unresolved Student scale"));
            }
            let delta = if let Some(&next) = self.h.get(i + 1) {
                p.transition(h, next, v * proposal.sqrt())
                    - p.transition(h, next, v * self.precision[i].sqrt())
            } else {
                0.
            };
            if accept(delta, rng) {
                self.precision[i] = proposal;
            } else {
                rejects += 1;
            }
        }
        Ok(rejects)
    }

    fn log_square(&self, p: Params, y: &[f64], i: usize) -> f64 {
        log(y[i] * y[i] * self.precision[i] + 0.001 * exp(p.mean))
    }

    fn correction(&self, p: Params, y: &[f64], path: &[f64]) -> f64 {
        let mut value = 0.;
        for (i, &h) in path.iter().enumerate() {
            let z = self.driver(y, i, h);
            value -= 0.5 * (h + z * z) + mixture(self.log_square(p, y, i) - h).1;
            if p.rho != 0. && i + 1 < path.len() {
                value += p.transition(h, path[i + 1], z)
                    - normal_score(path[i + 1] - p.next(h, 0.), p.sigma * p.sigma);
            }
        }
        value
    }

    fn auxiliary(&self, p: Params, y: &[f64], rng: &mut Pcg64Rng) -> Result<Vec<f64>> {
        let mut load = Vec::with_capacity(y.len());
        let mut observations = Vec::with_capacity(y.len());
        for (i, &h) in self.h.iter().enumerate() {
            let x = self.log_square(p, y, i);
            let (weights, normalizer) = mixture(x - h);
            ensure_finite_computation(normalizer, "invalid volatility mixture weights")?;
            let mut u = rng.uniform();
            let j = weights
                .iter()
                .position(|w| {
                    u -= w;
                    u <= 0.
                })
                .unwrap_or(KSC.len() - 1);
            let (_, m, v) = KSC[j];
            // Unit measurement noise, with both sides divided by the
            // selected mixture component's standard deviation.
            load.push(1. / v.sqrt());
            observations.push((x - (m - 1.2704)) / v.sqrt());
        }
        let spec = LinearStateSpec {
            system: KalmanSpec {
                initial_mean: vec![p.mean],
                initial_covariance: vec![p.initial_variance()],
                transition: vec![p.phi],
                state_offset: vec![p.mean * (1. - p.phi)],
                process_covariance: vec![p.sigma * p.sigma],
                observation: vec![1.],
                observation_offset: vec![0.],
                measurement_covariance: vec![1.],
                horizon: 0,
            },
            observed: vec![true; y.len()],
            y: observations,
            observation_path: Some(load),
            initialization: StateInitialization::Explicit,
            cross: None,
            regularization: 0.,
        };
        sample_states(&spec, rng)
    }

    pub(super) fn update(
        &mut self,
        p: Params,
        y: &[f64],
        rng: &mut Pcg64Rng,
    ) -> Result<(usize, usize)> {
        let proposal = self.auxiliary(p, y, rng)?;
        // Drawing labels given h, then h' given labels, is reversible with
        // respect to the mixture marginal. Its proposal ratio is therefore
        // available without summing over label combinations.
        let current = ensure_finite_computation(
            self.correction(p, y, &self.h),
            "invalid volatility path score",
        )?;
        let accepted = accept(self.correction(p, y, &proposal) - current, rng);
        if accepted {
            self.h = proposal;
        }
        // A second invariant kernel keeps long leveraged paths mobile even
        // when whole-path acceptance is low. Always run this sweep.
        let mut rejects = 0;
        for i in 0..y.len() {
            let old = self.h[i];
            let new = rng.normal(old, p.variance().sqrt())?;
            let delta = self.local(p, y, i, new) - self.local(p, y, i, old);
            if accept(delta, rng) {
                self.h[i] = new;
            } else {
                rejects += 1;
            }
        }
        Ok((usize::from(!accepted), rejects))
    }

    pub(super) fn predict(
        &self,
        p: Params,
        y: &[f64],
        future: &mut [f64],
        rng: &mut Pcg64Rng,
    ) -> Result<()> {
        let i = y.len() - 1;
        let mut h = self.h[i];
        let mut z = self.driver(y, i, h);
        for value in future {
            h = rng.normal(p.next(h, z), p.variance().sqrt())?;
            z = rng.normal(0., 1.)?;
            let precision = match p.nu {
                Some(df) => chi_square(df, rng)? / (df - 2.),
                None => 1.,
            };
            *value = exp(0.5 * h) * z / precision.sqrt();
        }
        Ok(())
    }
}

pub(crate) fn sample_volatility(
    y: &[f64],
    log_variance: &mut [f64],
    mean: f64,
    persistence: f64,
    sigma: f64,
    rng: &mut Pcg64Rng,
) -> Result<()> {
    let p = Params {
        mean,
        phi: persistence,
        sigma,
        rho: 0.,
        nu: None,
    };
    if y.len() != log_variance.len() || y.is_empty() || !p.valid() {
        return Err(invalid("invalid volatility path or stationary parameters"));
    }
    check_workspace(y.len().saturating_mul(128))?;
    check_finite(y.iter().chain(log_variance.iter()))?;
    let mut latent = Latent::new(log_variance.to_vec());
    latent.update(p, y, rng)?;
    log_variance.copy_from_slice(&latent.h);
    Ok(())
}
