//! Posterior stochastic volatility with leverage and optional standardized Student returns.
//!
//! The latent path uses all supplied observations. Each predictive trajectory
//! starts at the final sampled state and uses its own random stream.
use super::{
    draws::{DrawSummary, SamplingChain, SamplingSpec, Summary, invalid},
    mixture::{Latent, Params, accept},
};
use crate::{CorrelogramSpec, HacKernel, check_finite, correlogram, ensure_finite_computation};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{exp, log, log1p, tanh},
        random::{Pcg64Rng, path_stream},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Independent normal priors on unconstrained parameters. Centers are given in model units.
///
/// Supply four widths for Gaussian observations or five for Student
/// observations, all finite and nonnegative. Choose zero widths for fixed
/// parameters, including zero leverage when a symmetric model is required.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VolatilityPrior {
    /// Long-run mean of log conditional variance in the squared observation units.
    /// Its exponential must be representable, finite and strictly positive.
    pub mean: f64,
    /// Stationary autoregression coefficient strictly between −1 and 1.
    pub persistence: f64,
    /// Positive standard deviation of a log variance innovation.
    pub sigma: f64,
    /// Correlation of the Gaussian observation driver with the next log variance shock, in (−1,1).
    pub leverage: f64,
    /// Student degrees of freedom above two. Omit for Gaussian observations.
    pub nu: Option<f64>,
    /// Prior standard deviations for mean, atanh(persistence), log(sigma), atanh(leverage)
    /// and, for Student innovations only, log(nu − 2). A zero fixes that parameter.
    pub widths: Vec<f64>,
}

/// Univariate stationary stochastic volatility for equally spaced, centered observations.
///
/// Center the data before estimation and retain the same observation
/// units at every date. Scaling the input changes the implied long-run
/// log variance, which matters when choosing the prior center.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StochasticVolatilitySpec {
    /// Nonempty chronological residual series in consistent units. Supply finite centered
    /// observations at every step. Zero observations are allowed.
    pub y: Vec<f64>,
    /// Stationary parameter centers, shock law and independent transformed prior scales.
    pub prior: VolatilityPrior,
    /// Future returns per draw, starting one observation ahead. Zero disables forecasts.
    pub horizon: usize,
    /// Independent chains, proposal schedule, seed and optional draw storage.
    pub sampling: SamplingSpec,
}

/// Stochastic volatility posterior summaries in chronological order.
///
/// In-sample volatility is smoothed using all observations. For a historical
/// decision, estimate on the available prefix. Averaging variance draws
/// directly retains the effect of uncertainty in the latent log variance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StochasticVolatilityFit {
    /// Number of supplied dates in each smoothed variance path.
    pub periods: usize,
    /// Number of future returns per draw.
    pub horizon: usize,
    /// Parameter order used by estimates, draws and rejection counts.
    pub parameters: Vec<String>,
    /// Parameter prior and fixed values in the supplied units.
    pub prior: VolatilityPrior,
    /// Posterior parameter moments on the original, constrained scales.
    pub estimates: DrawSummary,
    /// Natural logarithm of conditional variance by observation.
    pub log_variance: DrawSummary,
    /// Conditional variance in squared observation units, averaged after exponentiation.
    pub variance: DrawSummary,
    /// Future observation moments in horizon order, absent at horizon zero.
    pub predictive: Option<DrawSummary>,
    /// Posterior mean of observations divided by their conditional standard deviations.
    pub residuals: Vec<f64>,
    /// Lag-one correlation of standardized residuals, absent for a constant or single observation.
    pub residual_acf: Option<f64>,
    /// Lag-one correlation of squared standardized residuals, absent if undefined.
    pub squared_acf: Option<f64>,
    /// User-supplied chain lengths, thinning, burn-in, seed and retention flag.
    pub sampling: SamplingSpec,
    /// Transition and proposal rejection counts in zero-based chain order.
    pub chains: Vec<SamplingChain>,
    /// Absent unless retention is enabled. Each row in chain then draw order contains parameters,
    /// log variances in sample order and future returns from one through horizon.
    pub draws: Option<Vec<Vec<f64>>>,
}

fn fisher(x: f64) -> f64 {
    0.5 * (log1p(x) - log1p(-x))
}

struct Chain<'a> {
    prior: &'a VolatilityPrior,
    latent: Latent,
    center: Vec<f64>,
    offsets: Vec<f64>,
    p: Params,
}

impl<'a> Chain<'a> {
    fn new(prior: &'a VolatilityPrior, n: usize) -> Result<Self> {
        let p = Params {
            mean: prior.mean,
            phi: prior.persistence,
            sigma: prior.sigma,
            rho: prior.leverage,
            nu: prior.nu,
        };
        if !p.valid()
            || prior.widths.len() != 4 + usize::from(prior.nu.is_some())
            || prior.widths.iter().any(|&v| !v.is_finite() || v < 0.)
        {
            return Err(invalid(
                "require stationary log variance, positive scale, valid leverage and Student degrees, and one nonnegative prior width per parameter",
            ));
        }
        let mut center = vec![p.mean, fisher(p.phi), log(p.sigma), fisher(p.rho)];
        if let Some(df) = p.nu {
            center.push(log(df - 2.));
        }
        Ok(Self {
            prior,
            latent: Latent::new(vec![p.mean; n]),
            center,
            offsets: vec![0.; prior.widths.len()],
            p,
        })
    }

    fn proposal(&self, i: usize, x: f64) -> Params {
        let mut p = self.p;
        match i {
            0 => p.mean = x,
            1 => p.phi = tanh(x),
            2 => p.sigma = exp(x),
            3 => p.rho = tanh(x),
            _ => p.nu = Some(2. + exp(x)),
        }
        p
    }

    fn transition(
        &mut self,
        y: &[f64],
        counts: &mut SamplingChain,
        rng: &mut Pcg64Rng,
    ) -> Result<()> {
        counts.scale_rejections += self.latent.scales(self.p, y, rng)?;
        let (path, local) = self.latent.update(self.p, y, rng)?;
        counts.path_rejections += path;
        counts.local_rejections += local;
        let mut score = ensure_finite_computation(
            self.latent.score(self.p, y)?,
            "undefined latent volatility posterior",
        )?;
        let n = (y.len() as f64).sqrt();
        for (i, &sd) in self.prior.widths.iter().enumerate() {
            if sd == 0. {
                continue;
            }
            // Symmetric random walks in standard normal prior coordinates.
            // State-dependent scales would also need a Hastings correction.
            let scale = match i {
                0 => self.prior.sigma / (1. - self.prior.persistence),
                1 => 1. / (1. - self.prior.persistence * self.prior.persistence).sqrt(),
                4 => 4.,
                _ => 1.,
            };
            let old = self.offsets[i];
            let proposal = rng.normal(old, (1.5 * scale / (sd * n)).min(1.))?;
            let candidate = self.proposal(i, self.center[i] + proposal * sd);
            if candidate.valid() {
                let next = self.latent.score(candidate, y)?;
                if accept(next - score + 0.5 * (old * old - proposal * proposal), rng) {
                    score = next;
                    self.p = candidate;
                    self.offsets[i] = proposal;
                    continue;
                }
            }
            counts.parameter_rejections[i] += 1;
        }
        Ok(())
    }

    fn values(&self) -> Vec<f64> {
        let mut v = vec![self.p.mean, self.p.phi, self.p.sigma, self.p.rho];
        v.extend(self.p.nu);
        v
    }
}

fn autocorrelation(y: &[f64]) -> Result<Option<f64>> {
    if y.len() < 2 || y.iter().all(|v| v - y[0] == 0.) {
        return Ok(None);
    }
    let settings = CorrelogramSpec {
        periods: None,
        other: None,
        max_lag: 1,
        fit_df: 0,
        bandwidth: 0,
        kernel: HacKernel::Bartlett,
        demean: true,
    };
    Ok(Some(correlogram(y, &settings)?.acf[1]))
}

/// Sample stationary stochastic volatility, optionally with leverage and Student returns.
///
/// A Kim–Shephard–Chib log-square mixture supplies Gaussian path proposals.
/// A Metropolis correction targets the original observation likelihood.
/// A second sweep updates individual sites and independent random walks
/// update the free transformed parameters. Future returns use separate streams.
///
/// # Arguments
///
/// * `spec` - [`crate::StochasticVolatilitySpec`] controls the observation law,
///   prior, sampling schedule and forecast length. Supply a nonempty finite
///   series of centered observations at equal intervals in one unit. Set
///   `prior.nu` above two for Student innovations or omit it for Gaussian
///   innovations. Both have unit variance. Leverage couples today's Gaussian
///   driver to tomorrow's log variance innovation. Set a transformed prior
///   width to zero to fix that parameter. The horizon counts future periods,
///   with zero disabling forecasts. Draw counts apply per chain after burn-in
///   and thinning, and retention controls storage of individual draws.
///
/// # Returns
///
/// [`crate::StochasticVolatilityFit`] with constrained parameter moments,
/// smoothed log variance and variance by sample date, and future returns
/// by step if the horizon is positive. The residual diagnostics use posterior
/// mean standardized residuals. Constant or too-short series give no
/// autocorrelation estimate.
///
/// # References
///
/// Kim, Shephard and Chib (1998), [Stochastic Volatility: Likelihood Inference and Comparison with ARCH Models](https://doi.org/10.1111/1467-937X.00050),
/// supply the normal mixture for log squared disturbances. Here it
/// provides a proposal for the latent path, with a separate acceptance
/// step using the chosen return law.
///
/// # Examples
///
/// Keep leverage fixed at zero while estimating persistence and volatility.
///
/// ```
/// use finstack_quant_econ::{
///     SamplingSpec, StochasticVolatilitySpec, VolatilityPrior, stochastic_volatility,
/// };
///
/// let fit = stochastic_volatility(&StochasticVolatilitySpec {
///     y: vec![0.9, -1.1, 0., 0.5], horizon: 2,
///     prior: VolatilityPrior {
///         mean: 0., persistence: 0.8, sigma: 0.25, leverage: 0., nu: None,
///         widths: vec![0.5, 0.3, 0.2, 0.],
///     },
///     sampling: SamplingSpec { chains: 2, draws: 8, burn_in: 4, thin: 1, seed: 17, retain: false },
/// })?;
/// assert_eq!(fit.variance.mean.len(), 4);
/// assert!(fit.predictive.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid transformed priors, empty data or chains, excessive workloads,
/// nonfinite observations and unrepresentable posterior or predictive moments.
pub fn stochastic_volatility(spec: &StochasticVolatilitySpec) -> Result<StochasticVolatilityFit> {
    let n = spec.y.len();
    if n == 0 {
        return Err(invalid(
            "stochastic volatility requires at least one observation",
        ));
    }
    let s = &spec.sampling;
    let forecast = spec.horizon;
    let mut parameters = vec![
        "mean".to_owned(),
        "persistence".into(),
        "sigma".into(),
        "leverage".into(),
    ];
    if spec.prior.nu.is_some() {
        parameters.push("nu".into());
    }
    let d = parameters.len();
    s.prepare(
        n.saturating_add(forecast).saturating_add(d),
        n.saturating_mul(256),
        n.saturating_mul(120)
            .saturating_add(forecast.saturating_mul(16)),
    )?;
    check_finite(&spec.y)?;
    let mut estimates = Summary::new(s, d);
    let mut logs = Summary::new(s, n);
    let mut variance = Summary::new(s, n);
    let mut residuals = Summary::new(s, n);
    let mut predictive = (forecast > 0).then(|| Summary::new(s, forecast));
    let mut chains = Vec::new();
    let mut draws = s.retain.then(Vec::new);
    let mut future = vec![0.; forecast];
    let mut conditional = vec![0.; n];
    let mut standardized = vec![0.; n];
    for id in 0..s.chains {
        let mut chain = Chain::new(&spec.prior, n)?;
        let mut counts = s.chain(id, d);
        let mut rng = Pcg64Rng::new(u64::from(s.seed), path_stream(counts.stream as u64));

        for step in 1..=counts.iterations {
            chain.transition(&spec.y, &mut counts, &mut rng)?;
            if !s.keep(step) {
                continue;
            }
            let mut values = chain.values();
            estimates.push(&values)?;
            let h = &chain.latent.h;
            logs.push(h)?;
            for (i, &log_var) in h.iter().enumerate() {
                conditional[i] = exp(log_var);
                if conditional[i] <= 0. {
                    return Err(invalid("conditional variance underflow"));
                }
                standardized[i] = spec.y[i] * exp(-0.5 * log_var);
            }
            variance.push(&conditional)?;
            residuals.push(&standardized)?;
            if let Some(summary) = &mut predictive {
                let index = id * s.draws + (step - s.burn_in) / s.thin - 1;
                let mut prediction =
                    Pcg64Rng::new(u64::from(s.seed), path_stream(2 * index as u64 + 1));
                chain
                    .latent
                    .predict(chain.p, &spec.y, &mut future, &mut prediction)?;
                summary.push(&future)?;
            }
            if let Some(rows) = &mut draws {
                values.extend_from_slice(h);
                values.extend_from_slice(&future);
                rows.push(values);
            }
        }
        chains.push(counts);
    }
    let residuals = residuals.finish()?.mean;
    let residual_acf = autocorrelation(&residuals)?;
    let squared_acf = autocorrelation(&residuals.iter().map(|v| v * v).collect::<Vec<_>>())?;
    Ok(StochasticVolatilityFit {
        periods: n,
        horizon: forecast,
        parameters,
        prior: spec.prior.clone(),
        estimates: estimates.finish()?,
        log_variance: logs.finish()?,
        variance: variance.finish()?,
        predictive: predictive.map(Summary::finish).transpose()?,
        residuals,
        residual_acf,
        squared_acf,
        sampling: s.clone(),
        chains,
        draws,
    })
}
