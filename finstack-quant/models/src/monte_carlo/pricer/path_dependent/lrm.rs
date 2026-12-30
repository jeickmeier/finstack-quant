//! Stream GBM likelihood-ratio scores alongside the engine's actual Philox draws.

use super::{PathDependentPricer, PathDependentPricerConfig};
use crate::capture::DistributionSummary;
use crate::monte_carlo::convenience::check_pricing_work;
use crate::monte_carlo::discretization::exact::ExactGbm;
use crate::monte_carlo::engine::{
    DiscountedGroup, McEngine, McPricingInputs, PathInputs, PathScratch, parallel_path_chunks,
};
use crate::monte_carlo::estimate::Estimate;
use crate::monte_carlo::greeks::lrm::LrmGreeks;
use crate::monte_carlo::process::gbm::GbmProcess;
use crate::monte_carlo::results::MoneyEstimate;
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::{Payoff, RandomStream};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::parallel::try_map_ordered;
use finstack_quant_core::{Error, Result};
use std::ops::Range;

/// One estimator group's stream. The engine drives primary and reflected
/// paths together, so the score sees each independent innovation exactly once.
#[derive(Clone)]
struct ScoreStream<'a> {
    rng: PhiloxRng,
    remaining: &'a [f64],
    inv_vol: f64,
    first: Option<f64>,
    vega: [f64; 2],
}

impl RandomStream for ScoreStream<'_> {
    fn split(&self, _stream_id: u64) -> Option<Self> {
        None
    }

    fn supports_splitting(&self) -> bool {
        false
    }

    fn fill_u01(&mut self, out: &mut [f64]) {
        self.rng.fill_u01(out);
    }

    fn fill_std_normals(&mut self, out: &mut [f64]) -> Result<()> {
        self.rng.fill_std_normals(out)?;
        for &z in out.iter() {
            let Some((&sqrt_dt, tail)) = self.remaining.split_first() else {
                return Err(Error::Validation(
                    "LRM consumed more shocks than grid intervals".into(),
                ));
            };
            self.remaining = tail;
            self.first.get_or_insert(z);
            let quadratic = (z * z - 1.0) * self.inv_vol;
            let linear = sqrt_dt * z;
            self.vega[0] += quadratic - linear;
            self.vega[1] += quadratic + linear;
        }
        Ok(())
    }
}

impl ScoreStream<'_> {
    fn contribution(
        self,
        group: usize,
        payoffs: DiscountedGroup,
        delta_scale: f64,
    ) -> Result<[f64; 3]> {
        let Some(z) = self.first.filter(|_| self.remaining.is_empty()) else {
            return Err(Error::Validation(format!(
                "LRM group {group} has incomplete shocks"
            )));
        };
        let delta = z * delta_scale;
        let leg = |price: f64, delta_score: f64, index: usize| {
            let contribution = [price * delta_score, price * self.vega[index] * 0.01];
            if !contribution.iter().all(|v| v.is_finite()) {
                return Err(Error::Validation(format!(
                    "non-finite LRM contribution in group {group}, leg {index}"
                )));
            }
            Ok(contribution)
        };
        let a = leg(payoffs.primary, delta, 0)?;
        if let Some(other) = payoffs.reflected {
            // Average complete products. The linear vega term changes sign,
            // while the squared term is identical for the two innovations.
            let b = leg(other, -delta, 1)?;
            Ok([payoffs.price, a[0].midpoint(b[0]), a[1].midpoint(b[1])])
        } else {
            Ok([payoffs.price, a[0], a[1]])
        }
    }
}

struct Chunk {
    stats: [OnlineStats; 3],
    prices: Vec<f64>,
}

pub(super) fn lrm_storage_bytes(config: &PathDependentPricerConfig, steps: usize) -> Result<usize> {
    // One sqrt(dt) per interval. At peak we hold chunk prices and the
    // concatenated buffer for quantiles, each with one price per group.
    let chunks = config.num_paths.div_ceil(config.chunk_size);
    chunks
        .checked_mul(size_of::<Range<usize>>() + size_of::<Result<Chunk>>())
        .and_then(|n| n.checked_add(config.num_paths.checked_mul(2 * size_of::<f64>())?))
        .and_then(|n| n.checked_add(steps.checked_mul(size_of::<f64>())?))
        .ok_or_else(|| Error::Validation("LRM live storage overflow".into()))
}

impl PathDependentPricer {
    pub(super) fn validate_lrm_mode(&self) -> Result<()> {
        if self.config.sobol.is_some() {
            return Err(Error::Validation(
                "LRM does not support Sobol or Brownian bridge sampling".into(),
            ));
        }
        if self.config.capture.is_some() {
            return Err(Error::Validation(
                "streamed LRM does not support path capture".into(),
            ));
        }
        Ok(())
    }

    /// Stream a GBM price, delta per spot unit and vega per volatility point (0.01).
    ///
    /// The first consumed normal gives the delta score `z₁/(S₀ σ √dt₁)`.
    /// The vega score sums `(zᵢ² − 1)/σ − √dtᵢ zᵢ` over the actual grid.
    /// Each antithetic pair contributes one observation to every statistic.
    /// Price quantiles use the same group observations.
    ///
    /// # Arguments
    ///
    /// * `process` - Exact flat-carry GBM with strictly positive annual decimal volatility.
    /// * `initial_spot` - Finite positive opening level in the payoff's price units.
    /// * `time_grid` - Positive-horizon grid in years containing every payoff event.
    /// * `payoff` - Payoff whose only dependence on spot and volatility is through
    ///   the path density, as certified by [`Payoff::supports_lrm_greeks`].
    /// * `currency` - Settlement currency of the price and underlying cash observations.
    /// * `discount_factor` - Positive finite scalar discount applied once per leg.
    ///
    /// # Errors
    ///
    /// Rejects unsupported payoffs, Sobol, capture, scheduled drift, invalid
    /// market or grid inputs, unrepresentable work and nonfinite contributions.
    pub fn price_with_lrm_greeks_from_payoff<P: Payoff>(
        &self,
        process: &GbmProcess,
        initial_spot: f64,
        time_grid: TimeGrid,
        payoff: &P,
        currency: Currency,
        discount_factor: f64,
    ) -> Result<LrmGreeks> {
        self.config.validate()?;
        self.validate_lrm_mode()?;
        if !payoff.supports_lrm_greeks() {
            return Err(Error::Validation(
                "LRM requires a payoff independent of spot and volatility given the post-zero observations. Use common-random-number finite differences for explicit dependence".into(),
            ));
        }
        if process.drift_schedule().is_some() {
            return Err(Error::Validation("LRM requires constant GBM carry".into()));
        }
        let vol = process.params().sigma;
        for (name, value) in [
            ("initial_spot", initial_spot),
            ("vol", vol),
            ("discount_factor", discount_factor),
        ] {
            finstack_quant_core::validation::validate_f64_positive(value, name)?;
        }
        let first_root = time_grid.get_dt(0)?.sqrt();
        let delta_scale = 1.0 / (initial_spot * vol * first_root);
        let inv_vol = 1.0 / vol;
        finstack_quant_core::validation::validate_f64_positive(
            delta_scale,
            "LRM first-step delta scale",
        )?;
        finstack_quant_core::validation::validate_f64_positive(inv_vol, "LRM inverse volatility")?;
        let steps = time_grid.get_num_steps();
        let count = self.config.num_paths;
        let paired = self.config.antithetic;
        let simulated = check_pricing_work(
            count,
            steps,
            paired,
            1,
            payoff.needs_uniform_random(),
            lrm_storage_bytes(&self.config, steps)?,
        )?;
        let engine = McEngine::new(self.config.engine_config(time_grid));
        let initial_state = [initial_spot];
        let disc = ExactGbm::new();
        let rng = PhiloxRng::new(self.config.seed);
        let (disc, correlation) = engine.prepare(&McPricingInputs {
            rng: &rng,
            process,
            disc: &disc,
            initial_state: &initial_state,
            payoff,
            currency,
            discount_factor,
        })?;
        let inputs = PathInputs {
            process,
            disc: &disc,
            initial_state: &initial_state,
            correlation: correlation.as_ref(),
            currency,
            discount_factor,
        };
        let roots: Vec<f64> = engine
            .config()
            .time_grid
            .get_dts()
            .iter()
            .map(|dt| dt.sqrt())
            .collect();

        let run = |range: Range<usize>| -> Result<Chunk> {
            let mut scratch = PathScratch::new(inputs, payoff, paired);
            let mut stats = std::array::from_fn(|_| OnlineStats::new());
            let mut prices = Vec::with_capacity(range.len());
            for group in range {
                let mut stream = ScoreStream {
                    rng: rng.substream(group as u64),
                    remaining: &roots,
                    inv_vol,
                    first: None,
                    vega: [0.0; 2],
                };
                let payoffs = engine.simulate_discounted_group(
                    &mut stream,
                    inputs,
                    &mut scratch,
                    group,
                    None,
                )?;
                let observation = stream.contribution(group, payoffs, delta_scale)?;
                for (accumulator, value) in stats.iter_mut().zip(observation) {
                    accumulator.update(value)?;
                }
                prices.push(observation[0]);
            }
            Ok(Chunk { stats, prices })
        };
        let chunks = parallel_path_chunks(count, self.config.chunk_size);
        let chunks = if self.config.use_parallel {
            try_map_ordered(chunks, run)?
        } else {
            chunks.into_iter().map(run).collect::<Result<Vec<_>>>()?
        };

        let mut combined: [OnlineStats; 3] = std::array::from_fn(|_| OnlineStats::new());
        let mut prices = Vec::with_capacity(count);
        for chunk in chunks {
            for (stats, part) in combined.iter_mut().zip(&chunk.stats) {
                stats.merge(part)?;
            }
            prices.extend(chunk.prices);
        }
        let [price, delta, vega] = combined;
        let estimate = |stats: &OnlineStats| -> Result<Estimate> {
            Ok(Estimate::from_stats(stats)?.with_num_simulated_paths(simulated))
        };
        let price = MoneyEstimate::from_estimate(estimate(&price)?, currency)?;
        Ok(LrmGreeks {
            price,
            price_distribution: DistributionSummary::from_values(
                &mut prices,
                currency,
                "estimator_groups",
            )?,
            delta: estimate(&delta)?,
            vega: estimate(&vega)?,
        })
    }
}
