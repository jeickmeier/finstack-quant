//! Streaming equal-chain and nonoverlapping batch statistics.
//!
//! Partial batches never cross chain boundaries. They still contribute to
//! posterior moments and chain means. Batch diagnostics use complete batches.
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Independent chains with a common retention schedule.
///
/// Each chain runs `burn_in + thin * draws` transitions. The first saved
/// iteration is `burn_in + thin`. Retaining paths does not change which
/// iterations enter the summaries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SamplingSpec {
    /// Positive count of independent chains using distinct simulation streams.
    pub chains: usize,
    /// Initial transitions discarded per chain, zero to start thinning immediately.
    pub burn_in: usize,
    /// Positive transitions between retained iterations, including after burn-in.
    pub thin: usize,
    /// Positive retained count per chain after warm-up and thinning.
    pub draws: usize,
    /// PCG64 seed used with distinct stream selectors.
    pub seed: u32,
    /// Keep individual draws in chain-major order. False computes the same summaries
    /// without storing the returned paths.
    pub retain: bool,
}

/// Reproducible chain metadata, including attempts discarded during burn-in or thinning.
///
/// Counts cover the complete chain including burn-in and thinned iterations.
/// Rejection counts refer to different proposal types and need different
/// denominators. Rejections can leave repeated draws in the sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SamplingChain {
    /// Zero-based chain index in the returned sampling order.
    pub id: usize,
    /// Path index passed to Core’s PCG64 stream mixer. Forecasts use odd indices.
    pub stream: usize,
    /// Total chain transitions including burn-in and skipped iterations.
    pub iterations: usize,
    /// Number of iterations entering summaries after burn-in and thinning.
    pub retained: usize,
    /// Failed latent-path Metropolis proposals. Exact Gaussian smoothers always return zero.
    pub path_rejections: usize,
    /// Count of rejected proposals to change a single date’s log variance.
    pub local_rejections: usize,
    /// Rejected parameter proposals in parameter order. Fixed parameters have none.
    pub parameter_rejections: Vec<usize>,
    /// Rejected Student scale updates under leverage.
    pub scale_rejections: usize,
}

/// Coordinatewise summaries pooled over chains using equal draw weights.
///
/// Each vector follows the coordinate order of its parent result. Missing
/// entries mark unavailable diagnostics for individual coordinates. Too few
/// draws for a variance makes the entire variance vector absent.
///
/// # References
///
/// Gelman and Rubin (1992), [Inference from Iterative Simulation Using Multiple Sequences](https://doi.org/10.1214/ss/1177011136),
/// motivate comparing between-chain and within-chain variation. This fit
/// reports the classical unsplit scale reduction diagnostic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DrawSummary {
    /// Arithmetic mean of each coordinate over all pooled retained draws.
    pub mean: Vec<f64>,
    /// Sample variances with divisor N − 1, absent with one draw.
    pub variance: Option<Vec<f64>>,
    /// Effective sample sizes from nonoverlapping batch means, capped at the sample count.
    /// Absent for constant coordinates or fewer than two full batches per chain.
    pub ess: Vec<Option<f64>>,
    /// Monte Carlo errors of means using the positive batch variance with an iid variance floor.
    /// Unavailable when effective sample sizes cannot be estimated.
    pub mcse: Vec<Option<f64>>,
    /// Classical unsplit Gelman–Rubin scale reduction, absent for one chain,
    /// one draw per chain, or zero within-chain variation.
    pub r_hat: Vec<Option<f64>>,
    /// Full batch length, floor square root of retained draws per chain.
    pub batch_size: usize,
}

pub(super) fn invalid(msg: &str) -> Error {
    Error::Validation(msg.into())
}

impl SamplingSpec {
    pub(crate) fn prepare(&self, width: usize, scratch: usize, work: usize) -> Result<()> {
        if self.chains == 0 || self.thin == 0 || self.draws == 0 || width == 0 {
            return Err(invalid(
                "positive chains, thinning, retained draws and dimension required",
            ));
        }
        let steps = self.chains.saturating_mul(
            self.burn_in
                .saturating_add(self.draws.saturating_mul(self.thin)),
        );
        check_work(
            steps.saturating_mul(work.max(width)),
            "conditional posterior simulation",
        )?;
        let copied = if self.retain {
            self.chains
                .saturating_mul(self.draws)
                .saturating_mul(width.saturating_add(6))
                .saturating_mul(3)
        } else {
            0
        };
        check_workspace(
            scratch
                .saturating_add(width.saturating_mul(64))
                .saturating_add(self.chains.saturating_mul(48))
                .saturating_add(copied),
        )
    }
    pub(super) fn chain(&self, id: usize, parameters: usize) -> SamplingChain {
        SamplingChain {
            id,
            stream: id * 2,
            iterations: self.burn_in + self.draws * self.thin,
            retained: self.draws,
            path_rejections: 0,
            local_rejections: 0,
            parameter_rejections: vec![0; parameters],
            scale_rejections: 0,
        }
    }
    pub(crate) fn keep(&self, step: usize) -> bool {
        step > self.burn_in && (step - self.burn_in).is_multiple_of(self.thin)
    }
}

struct Moments {
    n: usize,
    mean: Vec<f64>,
    m2: Vec<f64>,
}

impl Moments {
    fn new(width: usize) -> Self {
        Self {
            n: 0,
            mean: vec![0.; width],
            m2: vec![0.; width],
        }
    }
    fn push(&mut self, row: &[f64]) {
        self.n += 1;
        for ((mean, m2), &v) in self.mean.iter_mut().zip(&mut self.m2).zip(row) {
            let delta = v - *mean;
            *mean += delta / self.n as f64;
            *m2 += delta * (v - *mean);
        }
    }
    fn reset(&mut self) {
        self.n = 0;
        self.mean.fill(0.);
        self.m2.fill(0.);
    }
}

pub(crate) struct Summary {
    total: Moments,
    chain: Moments,
    between: Moments,
    within: Vec<f64>,
    batch: Moments,
    batches: Moments,
    batch_size: usize,
    draws: usize,
    chains: usize,
}

impl Summary {
    pub(crate) fn new(sampling: &SamplingSpec, width: usize) -> Self {
        Self {
            total: Moments::new(width),
            chain: Moments::new(width),
            between: Moments::new(width),
            within: vec![0.; width],
            batch: Moments::new(width),
            batches: Moments::new(width),
            batch_size: sampling.draws.isqrt(),
            draws: sampling.draws,
            chains: sampling.chains,
        }
    }

    pub(super) fn mean(&self) -> &[f64] {
        &self.total.mean
    }

    pub(crate) fn push(&mut self, row: &[f64]) -> Result<()> {
        if row.len() != self.total.mean.len() || self.between.n >= self.chains {
            return Err(invalid("posterior row width or draw count mismatch"));
        }
        check_finite(row)?;
        self.total.push(row);
        self.chain.push(row);
        self.batch.push(row);
        if self.batch.n == self.batch_size {
            self.batches.push(&self.batch.mean);
            self.batch.reset();
        }
        if self.chain.n == self.draws {
            self.between.push(&self.chain.mean);
            for (x, m) in self.within.iter_mut().zip(&self.chain.m2) {
                *x += *m;
            }
            self.chain.reset();
            self.batch.reset();
        }
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Result<DrawSummary> {
        if self.between.n != self.chains || self.chain.n != 0 || self.draws == 0 || self.chains == 0
        {
            return Err(invalid("incomplete posterior chains"));
        }
        let count = self.total.n as f64;
        let chains = self.between.n as f64;
        let size = self.draws as f64;
        let mut ess = Vec::new();
        let mut mcse = Vec::new();
        let mut r_hat = Vec::new();
        for (i, variance) in self.total.m2.iter_mut().enumerate() {
            if count > 1. {
                *variance /= count - 1.;
            }
            let batch_size = self.batch_size as f64;
            let effective = if *variance > 0. && self.draws / self.batch_size >= 2 {
                let spectrum = self.batches.m2[i] * batch_size / (self.batches.n - 1) as f64;
                Some(count * (*variance / spectrum.max(*variance)))
            } else {
                None
            };
            ess.push(effective);
            mcse.push(effective.map(|n| (*variance / n).sqrt()));
            r_hat.push(if self.within[i] > 0. && chains > 1. && size > 1. {
                let w = self.within[i] / (chains * (size - 1.));
                Some(((size - 1.) / size + self.between.m2[i] / ((chains - 1.) * w)).sqrt())
            } else {
                None
            });
        }
        check_finite(
            self.total
                .mean
                .iter()
                .chain(&self.total.m2)
                .chain(ess.iter().chain(&mcse).chain(&r_hat).flatten()),
        )?;
        Ok(DrawSummary {
            mean: self.total.mean,
            variance: (count > 1.).then_some(self.total.m2),
            ess,
            mcse,
            r_hat,
            batch_size: self.batch_size,
        })
    }
}
