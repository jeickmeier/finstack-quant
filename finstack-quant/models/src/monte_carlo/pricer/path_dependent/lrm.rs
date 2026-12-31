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
use crate::monte_carlo::results::{MoneyEstimate, RunMetadata};
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::{Payoff, RandomStream};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::math::summation::NeumaierAccumulator;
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
    vol: ScaledFloat,
    first: Option<f64>,
    quadratic: NeumaierAccumulator,
    linear: NeumaierAccumulator,
}

impl RandomStream for ScoreStream<'_> {
    fn split(&self, _stream_id: u64) -> Option<Self> {
        None
    }

    fn supports_splitting(&self) -> bool {
        false
    }

    fn fill_u01(&mut self, out: &mut [f64]) -> finstack_quant_core::Result<()> {
        self.rng.fill_u01(out)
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
            // Philox draws are bounded. Keep the two sums separate until settlement.
            self.quadratic.add(z.mul_add(z, -1.0))?;
            self.linear.add(sqrt_dt * z)?;
        }
        Ok(())
    }
}

impl ScoreStream<'_> {
    fn contribution(
        self,
        group: usize,
        payoffs: DiscountedGroup,
        delta_denominator: ScaledFloat,
    ) -> Result<[f64; 3]> {
        let Some(z) = self.first.filter(|_| self.remaining.is_empty()) else {
            return Err(Error::Validation(format!(
                "LRM group {group} has incomplete shocks"
            )));
        };
        let delta = ScaledFloat::new(z).div_scaled(delta_denominator);
        let quadratic = ScaledFloat::new(self.quadratic.get_total()?).div_scaled(self.vol);
        let linear = ScaledFloat::new(self.linear.get_total()?);
        let leg = |price: f64,
                   delta_score: ScaledFloat,
                   linear: ScaledFloat,
                   index: usize|
         -> Result<[f64; 2]> {
            let pv = ScaledFloat::new(price);
            let weighted = |score: ScaledFloat| {
                pv.mul_scaled(score).checked_value().map_err(|err| {
                    Error::Validation(format!(
                        "LRM group {group}, leg {index} contribution: {err}"
                    ))
                })
            };
            Ok([
                weighted(delta_score)?,
                weighted(quadratic.add_scaled(linear))?,
            ])
        };
        let a = leg(payoffs.primary.amount(), delta, linear.neg_scaled(), 0)?;
        if let Some(other) = payoffs.reflected {
            // Average complete products. The linear vega term changes sign,
            // while the squared term is identical for the two innovations.
            let b = leg(other.amount(), delta.neg_scaled(), linear, 1)?;
            let paired = |i: usize| -> Result<f64> {
                let mean = a[i].midpoint(b[i]);
                if mean == 0. && !a[i].eq(&-b[i]) {
                    return Err(Error::Validation(format!(
                        "LRM group {group} unresolved Greek midpoint"
                    )));
                }
                Ok(mean)
            };
            Ok([payoffs.price, paired(0)?, paired(1)?])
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
    // One sqrt(dt) per interval, plus the result grid. At peak we hold chunk prices and the
    // concatenated buffer for quantiles, each with one price per group.
    let chunks = config.num_paths.div_ceil(config.chunk_size);
    chunks
        .checked_mul(size_of::<Range<usize>>() + size_of::<Result<Chunk>>())
        .and_then(|n| n.checked_add(config.num_paths.checked_mul(2 * size_of::<f64>())?))
        .and_then(|n| n.checked_add(steps.checked_mul(2 * size_of::<f64>())?))
        .and_then(|n| n.checked_add(steps.checked_add(1)?.checked_mul(size_of::<bool>())?))
        .and_then(|n| n.checked_add(size_of::<f64>()))
        .ok_or_else(|| Error::Validation("LRM live storage overflow".into()))
}

impl PathDependentPricer {
    pub(super) fn validate_lrm_mode(&self) -> Result<()> {
        if cfg!(target_arch = "wasm32") && self.config.use_parallel {
            return Err(Error::Validation(
                "parallel LRM requires native execution".into(),
            ));
        }
        if self.config.sobol.is_some() {
            return Err(Error::Validation(
                "LRM does not support Sobol or Brownian bridge sampling".into(),
            ));
        }
        if self.config.capture.is_some()
            || crate::capture::path_request().is_some()
            || crate::capture::streaming()
        {
            return Err(Error::Validation(
                "streamed LRM does not support path capture".into(),
            ));
        }
        Ok(())
    }

    /// Stream a GBM price, delta per spot unit and vega per 1.0 of annual decimal volatility.
    ///
    /// The first consumed normal gives the delta score `z₁/(S₀ σ √dt₁)`.
    /// The vega score sums `(zᵢ² − 1)/σ − √dtᵢ zᵢ` over the actual grid.
    /// Each antithetic pair contributes one observation to every statistic.
    /// Price quantiles use the same group observations.
    ///
    /// # Arguments
    ///
    /// * `process` - Exact GBM with frozen deterministic carry and strictly positive annual decimal volatility.
    /// * `initial_spot` - Finite positive opening level in the payoff's price units.
    /// * `time_grid` - Positive-horizon grid in years containing every payoff event.
    /// * `payoff` - Payoff whose only dependence on spot and volatility is through
    ///   the path density, as certified by [`Payoff::supports_lrm_greeks`].
    /// * `currency` - Settlement currency of the price and underlying cash observations.
    /// * `discount_factor` - Positive finite scalar discount applied once per leg.
    ///
    /// # Errors
    ///
    /// Rejects unsupported payoffs, Sobol, capture, invalid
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
        let vol = process.params().sigma;
        for (name, value) in [
            ("initial_spot", initial_spot),
            ("vol", vol),
            ("discount_factor", discount_factor),
        ] {
            finstack_quant_core::validation::validate_f64_positive(value, name)?;
        }
        let first_root = time_grid.get_dt(0)?.sqrt();
        let vol = ScaledFloat::new(vol);
        let delta_denominator = ScaledFloat::new(initial_spot)
            .mul_scaled(vol)
            .mul_scaled(ScaledFloat::new(first_root));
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
        let rng = PhiloxRng::with_stream(self.config.seed, 0);
        let (disc, correlation) = engine.prepare(&McPricingInputs {
            rng: &rng,
            process,
            disc: &disc,
            initial_state: &initial_state,
            payoff,
            currency,
            discount_factor,
        })?;
        let plan = engine.uniform_plan(payoff);
        let inputs = PathInputs {
            uniform_plan: &plan,
            process,
            disc: &disc,
            initial_state: &initial_state,
            correlation: correlation.as_ref(),
            currency,
            discount_factor,
            discount_decimal: finstack_quant_core::decimal::f64_to_decimal(discount_factor)?,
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
                    vol,
                    first: None,
                    quadratic: NeumaierAccumulator::new(),
                    linear: NeumaierAccumulator::new(),
                };
                let payoffs = engine
                    .simulate_discounted_group(&mut stream, inputs, &mut scratch, group, None)
                    .map_err(|error| {
                        Error::Validation(format!("LRM group {group} simulation: {error}"))
                    })?;
                let observation = stream.contribution(group, payoffs, delta_denominator)?;
                for ((accumulator, value), component) in stats
                    .iter_mut()
                    .zip(observation)
                    .zip(["price", "delta", "vega"])
                {
                    accumulator.update(value).map_err(|error| {
                        Error::Validation(format!(
                            "LRM group {group}, {component} observation: {error}"
                        ))
                    })?;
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
            run: RunMetadata {
                times: engine.config().time_grid.get_times().to_vec(),
                seed: Some(self.config.seed),
                use_parallel: self.config.use_parallel,
                antithetic: paired,
                chunk_size: self.config.chunk_size,
                num_steps: steps,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::payoff::{
        asian::{Asian, AveragingMethod},
        vanilla::{Digital, European},
    };
    use crate::monte_carlo::process::gbm::GbmParams;
    use crate::types::OptionType;
    use finstack_quant_core::money::Money;

    #[test]
    fn tiny_discounted_cash_resolves_an_unrepresentable_isolated_score() -> Result<()> {
        // Every terminal spot rounds back to its opening level. A strike-zero
        // digital still pays exactly 1e-28. Its delta denominator is 1e-330.
        // Independent Philox4x32-10 replay, scaling the sample mean and SE
        // of z by 1e302 and of z^2-1 by 100. The vega linear term is below
        // binary64 resolution here. Tolerances allow libm and reduction error.
        let pricer =
            PathDependentPricer::new(PathDependentPricerConfig::new(64, 543, false, false));
        let result = pricer.price_with_lrm_greeks_from_payoff(
            &GbmProcess::new(GbmParams::new(0., 0., 1e-30)?),
            1e-300,
            TimeGrid::uniform(1., 1)?,
            &Digital::call(0., Money::new(1e-28, Currency::USD)?, 1)?,
            Currency::USD,
            1.,
        )?;
        assert_eq!(result.price.mean.amount(), 1e-28);
        assert!((result.delta.mean + 9.651612645994594e300).abs() < 1e288);
        assert!((result.delta.stderr - 1.4367030162011145e301).abs() < 1e288);
        assert!((result.vega.mean - 30.970816342650114).abs() < 1e-11);
        assert!((result.vega.stderr - 22.632871391139926).abs() < 1e-11);
        Ok(())
    }

    #[test]
    fn marginal_and_joint_density_estimates_use_native_units() -> Result<()> {
        let pricer =
            PathDependentPricer::new(PathDependentPricerConfig::new(2048, 543, false, true));
        let process = GbmProcess::new(GbmParams::new(0.05, 0.02, 0.2)?);
        let grid = TimeGrid::uniform(1., 1)?;
        let call = pricer.price_with_lrm_greeks_from_payoff(
            &process,
            100.,
            grid.clone(),
            &European::new(OptionType::Call, 100., 1., 1)?,
            Currency::USD,
            0.951229424500714,
        )?;
        let digital = pricer.price_with_lrm_greeks_from_payoff(
            &process,
            100.,
            grid,
            &Digital::call(100., Money::new(1., Currency::USD)?, 1)?,
            Currency::USD,
            0.951229424500714,
        )?;
        let linear = pricer.price_with_lrm_greeks_from_payoff(
            &GbmProcess::new(GbmParams::new(0., 0., 0.2)?),
            100.,
            TimeGrid::from_times(vec![0., 0.25, 1.])?,
            &Asian::new(
                OptionType::Call,
                0.,
                1.,
                AveragingMethod::Arithmetic,
                vec![1, 2],
            )?,
            Currency::USD,
            1.,
        )?;
        // NumPy, independent Philox4x32-10 replay and two-pass statistics
        // on the completed pair products. Allow libm and reduction roundoff.
        // The last column is the independent ideal-law integral in record 26.
        for (actual, independent, ideal) in [
            (
                call,
                [
                    9.002225790904,
                    0.5748665301914826,
                    38.28618134979381,
                    0.019640166670312924,
                    3.8009395652909634,
                ],
                [9.22700550815, 0.586851146135, 37.901157510017],
            ),
            (
                digital,
                [
                    0.49651574940979637,
                    0.018444700675996496,
                    -0.5257924516752108,
                    0.0003224335373722717,
                    0.07107316458836135,
                ],
                [0.494581091053, 0.018950578755, -0.473764468875],
            ),
            (
                linear,
                [
                    99.98220779065446,
                    0.9822367483756022,
                    -18.55064213808312,
                    0.03675800039602633,
                    22.083481866121048,
                ],
                [100., 1., 0.],
            ),
        ] {
            let observed = [
                actual.price.mean.amount(),
                actual.delta.mean,
                actual.vega.mean,
                actual.delta.stderr,
                actual.vega.stderr,
            ];
            for (value, target) in observed.into_iter().zip(independent) {
                assert!((value - target).abs() < 1e-10);
            }
            for ((value, reference), error) in observed.into_iter().zip(ideal).zip([
                actual.price.stderr.unwrap(),
                actual.delta.stderr,
                actual.vega.stderr,
            ]) {
                assert!((value - reference).abs() < 5. * error);
            }
        }
        Ok(())
    }
}
