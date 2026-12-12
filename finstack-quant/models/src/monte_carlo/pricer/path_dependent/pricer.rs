//! Path-dependent Monte Carlo pricing engine and LRM Greeks.

use super::super::super::engine::{McEngine, McPricingInputs, PathInputs, PathScratch};
use super::super::super::results::{MoneyEstimate, MonteCarloResult};
use super::super::super::traits::Payoff;
use super::config::*;
use super::sobol_bridge::*;
use crate::monte_carlo::discretization::exact::ExactGbm;
use crate::monte_carlo::estimate::Estimate;
use crate::monte_carlo::payoff::asian::{Asian, AsianPair};
use crate::monte_carlo::process::gbm::GbmProcess;
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::ProcessMetadata;
use crate::monte_carlo::traits::StochasticProcess;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::random::{MAX_SOBOL_DIMENSION, SOBOL_PERIOD, SobolRng};
use finstack_quant_core::math::stats::{OnlineCovariance, OnlineStats};
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};

/// Path-dependent option pricer.
///
/// Prices options that depend on the path history (Asians, barriers, lookbacks).
///
/// The pricer is intended for higher-level payoff types that expose required
/// fixing or monitoring times. For direct GBM European pricing, prefer
/// [`crate::monte_carlo::pricer::european::EuropeanPricer`]; for custom process /
/// discretization combinations, use [`crate::monte_carlo::engine::McEngine`] directly.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::math::time_grid::TimeGrid;
/// use finstack_quant_models::monte_carlo::payoff::asian::{Asian, AveragingMethod};
/// use finstack_quant_models::monte_carlo::pricer::path_dependent::{
///     PathDependentPricer, PathDependentPricerConfig,
/// };
/// use finstack_quant_models::monte_carlo::process::gbm::GbmProcess;
/// use finstack_quant_models::types::OptionType;
///
/// let config = PathDependentPricerConfig::new(10_000)
///     .with_seed(42)
///     .with_parallel(false);
/// let pricer = PathDependentPricer::new(config);
/// let process = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.05, 0.02, 0.20).map(GbmProcess::new).unwrap();
/// let payoff = Asian::new(
///     OptionType::Call,
///     100.0,
///     1.0,
///     AveragingMethod::Arithmetic,
///     (1..=252).collect(),
/// ).expect("nonempty fixing schedule");
///
/// let grid = TimeGrid::uniform(1.0, 252).expect("valid grid");
/// let result = pricer
///     .price(&process, 100.0, grid, &payoff, Currency::USD, (-0.05_f64).exp())
///     .unwrap();
///
/// assert!(result.mean.amount().is_finite());
/// ```
pub struct PathDependentPricer {
    pub(super) config: PathDependentPricerConfig,
}

impl PathDependentPricer {
    /// Create a new path-dependent pricer.
    pub fn new(config: PathDependentPricerConfig) -> Self {
        Self { config }
    }

    pub(super) fn validate_sobol_configuration(
        &self,
        steps: usize,
        num_factors: usize,
    ) -> Result<usize> {
        // Generic-config invariants (parallel/antithetic/sample-count) are
        // enforced once in `PathDependentPricerConfig::validate`, called from
        // each price entry point. Only Sobol-dimension-specific checks live
        // here.

        // Brownian bridge path construction allocates the leading Sobol
        // dimensions to terminal/midpoint increments of a single scalar
        // Brownian motion. With multi-factor processes the bridge would need
        // to be applied per-factor using the increment-covariance Cholesky,
        // which is not yet implemented. Reject the combination to prevent a
        // silently biased result.
        if self.config.use_brownian_bridge && num_factors != 1 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Brownian-bridge path construction is only supported for single-factor \
                 processes, but the supplied process reports num_factors={num_factors}. \
                 Disable `use_brownian_bridge` or use a single-factor process."
            )));
        }

        let sobol_dimension = if self.config.use_brownian_bridge {
            steps
        } else {
            steps
                .checked_mul(num_factors)
                .ok_or_else(|| Error::Validation("Sobol path dimension overflow".into()))?
        };

        if sobol_dimension == 0 || sobol_dimension > MAX_SOBOL_DIMENSION {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Sobol dimension {} is unsupported (maximum {})",
                sobol_dimension, MAX_SOBOL_DIMENSION
            )));
        }

        let replicates = SOBOL_QMC_REPLICATES.min(self.config.num_paths);
        if replicates == 0 || self.config.num_paths.div_ceil(replicates) as u64 > SOBOL_PERIOD {
            return Err(Error::Validation(format!(
                "Sobol replicates must contain 1 through {SOBOL_PERIOD} points"
            )));
        }
        Ok(sobol_dimension)
    }

    fn price_with_sobol<P>(
        &self,
        process: &GbmProcess,
        initial_spot: f64,
        time_grid: TimeGrid,
        payoff: &P,
        currency: Currency,
        discount_factor: f64,
    ) -> Result<MonteCarloResult>
    where
        P: Payoff,
    {
        let sobol_dimension =
            self.validate_sobol_configuration(time_grid.num_steps(), process.num_factors())?;
        let disc = ExactGbm::new();
        let initial_state = [initial_spot];
        let capture_enabled = self.config.path_capture.enabled;
        let process_params = capture_enabled.then(|| process.metadata());

        // Reuse the generic McEngine stepping/capture helpers; we drive a Sobol
        // RNG adapter per path, but the per-step simulate/capture logic lives
        // on the engine so there is a single code path for path construction
        // and path bookkeeping.
        // The Sobol loop below is serial and unpaired whatever the
        // configuration says (validation rejects both combinations).
        let mut engine_config = self.config.engine_config(time_grid);
        engine_config.use_parallel = false;
        engine_config.antithetic = false;
        let engine = McEngine::new(engine_config);
        engine.validate_runtime(
            process,
            &initial_state,
            discount_factor,
            process_params.as_ref(),
        )?;
        McEngine::validate_scheme_pairing(process, &disc)?;
        engine.validate_payoff_schedule(payoff)?;

        let (disc, correlation) = engine.prepare_run(process, &disc)?;
        let inputs = PathInputs {
            process,
            disc: &disc,
            initial_state: &initial_state,
            correlation: correlation.as_ref(),
            currency,
            discount_factor,
        };
        let mut scratch = PathScratch::new(inputs, payoff, false);
        let mut captured_paths = if capture_enabled {
            let estimated_capacity = match self.config.path_capture.capture_mode {
                crate::monte_carlo::engine::PathCaptureMode::All => self.config.num_paths,
                crate::monte_carlo::engine::PathCaptureMode::Sample { count, .. } => count,
            };
            Vec::with_capacity(estimated_capacity)
        } else {
            Vec::new()
        };

        // Estimate variation across replicate means. Each replicate consumes
        // a complete sequence block under its own prefix hash permutation.
        let mut replicate_means = OnlineStats::new();
        let mut overall = OnlineStats::new();
        let mut replicate_stats = OnlineStats::new();
        self.for_each_sobol_path(
            &engine.config().time_grid,
            sobol_dimension,
            |path_id, last_in_replicate, adapter| {
                let discounted_value = engine.simulate_discounted(
                    adapter,
                    inputs,
                    &mut scratch,
                    path_id,
                    capture_enabled.then_some(&mut captured_paths),
                )?;
                replicate_stats.update(discounted_value)?;
                overall.update(discounted_value)?;
                if last_in_replicate {
                    if let Some(replicate_mean) = replicate_stats.get_mean()? {
                        replicate_means.update(replicate_mean)?;
                    }
                    replicate_stats = OnlineStats::new();
                }
                Ok(())
            },
        )?;

        // Point estimate across all simulated paths (`overall.get_mean()`),
        // with variation estimated across the R permuted replicate
        // means (`replicate_means.get_stderr()`). When `num_paths % replicates != 0`,
        // an unweighted mean of replicate means would overweight shorter replicates.
        // The 95% half-width is the Student-t interval over the R replicate
        // means (R - 1 degrees of freedom); `validate_runtime` guarantees
        // `num_paths >= 2`, so R >= 2 and the interval is defined.
        let mean = overall.get_mean()?.unwrap_or(f64::NAN);
        let half_width = replicate_means.get_ci_half_width(0.05)?.unwrap_or(f64::NAN);
        let stderr = replicate_means.get_stderr()?.unwrap_or(f64::NAN);
        let std_dev = overall.get_std_dev()?.unwrap_or(f64::NAN);
        let estimate = Estimate::new(
            mean,
            stderr,
            (mean - half_width, mean + half_width),
            overall.get_count(),
        )
        .with_std_dev(std_dev);

        let mut result =
            engine.finalize_captured_result(estimate, captured_paths, currency, process_params)?;
        if let Some(run) = result.run.as_mut() {
            run.seed = Some(self.config.seed);
        }
        Ok(result)
    }

    // Own the Sobol sequence and all stream-domain decisions in one driver.
    // Both scalar estimates and paired Asian moments consume the same paths;
    // their different statistics do not alter point or replicate ordering.
    fn for_each_sobol_path<F>(
        &self,
        time_grid: &TimeGrid,
        sobol_dimension: usize,
        mut visit: F,
    ) -> Result<()>
    where
        F: for<'a> FnMut(usize, bool, &mut SobolPathStream<'a>) -> Result<()>,
    {
        let bridge = self
            .config
            .use_brownian_bridge
            .then(|| SobolBridge::new(time_grid));
        let mut z_path = vec![0.0; sobol_dimension];
        let mut z_increments = vec![0.0; if bridge.is_some() { sobol_dimension } else { 0 }];
        let replicates = SOBOL_QMC_REPLICATES.min(self.config.num_paths);
        let base_paths = self.config.num_paths / replicates;
        let remainder = self.config.num_paths % replicates;
        let mut path_id = 0usize;
        for replicate in 0..replicates {
            // The Weyl increment assigns a distinct permutation seed to each replicate.
            let scramble_seed = (self.config.seed ^ SOBOL_SCRAMBLE_DOMAIN_SALT)
                .wrapping_add((replicate as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut sobol = SobolRng::new(sobol_dimension, Some(scramble_seed))?;
            let replicate_paths = base_paths + usize::from(replicate < remainder);
            for point in 0..replicate_paths {
                sobol.fill_std_normals(&mut z_path)?;
                let increments = if let Some(bridge) = &bridge {
                    bridge.fill(&z_path, &mut z_increments)?;
                    &z_increments
                } else {
                    &z_path
                };
                // Auxiliary uniforms use disjoint per-path Philox counter
                // streams; Sobol carries only the asset normals.
                let mut adapter = SobolPathStream::new(
                    increments,
                    PhiloxRng::with_stream(
                        self.config.seed ^ SOBOL_AUX_DOMAIN_SALT,
                        path_id as u64,
                    ),
                );
                visit(path_id, point + 1 == replicate_paths, &mut adapter)?;
                path_id += 1;
            }
        }
        Ok(())
    }

    /// Collect discounted arithmetic and geometric Asian payoff moments on
    /// the same simulated paths, without retaining trajectories or payoffs.
    ///
    /// The geometric control uses the arithmetic payoff's strike, quantity,
    /// fixing indices, fixing multipliers and historical fixing state. For
    /// pseudo-random paths, fixed path-ID chunks are merged in the same order
    /// in serial and parallel runs. For Sobol, moments are folded in point
    /// order and are suitable for fitting a control coefficient and mean;
    /// their point-level variances are **not** an IID uncertainty estimate.
    ///
    /// # Arguments
    ///
    /// * `process` - GBM dynamics, including any cumulative carry schedule.
    /// * `initial_spot` - Finite initial asset price in payoff price units. For
    ///   geometric averaging, callers should supply a positive price; the
    ///   underlying GBM initial-state rules are unchanged.
    /// * `time_grid` - Owned simulation times in years from zero, containing
    ///   every contractual fixing index used by `payoff`.
    /// * `payoff` - Arithmetic Asian payoff. Its existing historical state and
    ///   fixing multipliers are preserved for both accumulators.
    /// * `currency` - Currency in which both discounted payoffs are evaluated.
    /// * `discount_factor` - Finite, non-negative present-value factor from payoff
    ///   payment to valuation, applied once to each payoff after simulation.
    ///
    /// # Returns
    ///
    /// Paired moments with arithmetic payoff as X and geometric payoff as Y,
    /// both discounted and scaled by the payoff quantity. The count is the
    /// configured number of independent pseudo-random paths or dependent
    /// Sobol points. No sampling uncertainty is inferred from these moments.
    ///
    /// # Errors
    ///
    /// Returns validation errors for non-arithmetic payoffs, antithetic or
    /// capture requests, invalid configuration, incompatible Sobol settings,
    /// invalid market inputs or fixing indices. Payoff and simulation errors
    /// propagate, including nonfinite target or control values.
    pub fn price_asian_pair(
        &self,
        process: &GbmProcess,
        initial_spot: f64,
        time_grid: TimeGrid,
        payoff: &Asian,
        currency: Currency,
        discount_factor: f64,
    ) -> Result<OnlineCovariance> {
        self.config.validate()?;
        if self.config.antithetic {
            return Err(Error::Validation(
                "Arithmetic Asian paired moments do not support antithetic sampling".into(),
            ));
        }
        if self.config.path_capture.enabled {
            return Err(Error::Validation(
                "Asian paired moments do not return captured paths".into(),
            ));
        }
        let pair = AsianPair::new(payoff)?;
        let disc = ExactGbm::new();
        let initial_state = [initial_spot];
        let engine = McEngine::new(self.config.engine_config(time_grid));
        if !self.config.use_sobol {
            let rng = PhiloxRng::new(self.config.seed);
            return engine.paired_moments(
                McPricingInputs {
                    rng: &rng,
                    process,
                    disc: &disc,
                    initial_state: &initial_state,
                    payoff: &pair,
                    currency,
                    discount_factor,
                },
                AsianPair::control_value,
            );
        }

        let sobol_dimension = self.validate_sobol_configuration(
            engine.config().time_grid.num_steps(),
            process.num_factors(),
        )?;
        engine.validate_runtime(process, &initial_state, discount_factor, None)?;
        McEngine::validate_scheme_pairing(process, &disc)?;
        engine.validate_payoff_schedule(&pair)?;
        let (disc, correlation) = engine.prepare_run(process, &disc)?;
        let inputs = PathInputs {
            process,
            disc: &disc,
            initial_state: &initial_state,
            correlation: correlation.as_ref(),
            currency,
            discount_factor,
        };
        let mut scratch = PathScratch::new(inputs, &pair, false);
        let mut moments = OnlineCovariance::new();
        self.for_each_sobol_path(
            &engine.config().time_grid,
            sobol_dimension,
            |path_id, _, adapter| {
                let (arithmetic, geometric) = engine.simulate_discounted_pair(
                    adapter,
                    inputs,
                    &mut scratch,
                    path_id,
                    &AsianPair::control_value,
                )?;
                moments.update(arithmetic, geometric)?;
                Ok(())
            },
        )?;
        Ok(moments)
    }

    /// Price a path-dependent option on a simulation grid.
    ///
    /// # Arguments
    ///
    /// * `process` - GBM dynamics, including any cumulative carry schedule.
    /// * `initial_spot` - Finite, positive initial asset price in payoff price units.
    /// * `time_grid` - Simulation times in years from zero, for example
    ///   [`TimeGrid::uniform`]`(maturity, num_steps)`; include every
    ///   contractual observation time.
    /// * `payoff` - Path payoff evaluated at the grid's observation indices.
    /// * `currency` - Currency of the discounted estimate.
    /// * `discount_factor` - Present-value factor from payoff payment to
    ///   valuation. Build it with
    ///   [`finstack_quant_core::cashflow::flat_discount_factor`] when working
    ///   from a flat continuously compounded rate and a year fraction.
    ///
    /// # Errors
    ///
    /// Returns validation or simulation errors, including incompatible
    /// capture and variance reduction.
    pub fn price<P>(
        &self,
        process: &GbmProcess,
        initial_spot: f64,
        time_grid: TimeGrid,
        payoff: &P,
        currency: Currency,
        discount_factor: f64,
    ) -> Result<MoneyEstimate>
    where
        P: Payoff,
    {
        self.run_grid(
            process,
            initial_spot,
            time_grid,
            payoff,
            currency,
            discount_factor,
        )
        .map(|result| result.estimate)
    }

    /// Price with captured paths on a grid containing the contractual events.
    ///
    /// # Arguments
    ///
    /// * `process` - GBM dynamics, including any cumulative carry schedule.
    /// * `initial_spot` - Positive initial asset price in payoff price units.
    /// * `time_grid` - Simulation times in the process clock, starting at zero.
    ///   Include every required observation time; equal-time observations are
    ///   represented by their multiplicity in the payoff.
    /// * `payoff` - Path payoff observing the supplied grid's event indices.
    /// * `currency` - Currency of the returned estimate and captured payoffs.
    /// * `discount_factor` - Present-value factor from payoff payment to valuation.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid simulation inputs, antithetic capture, or
    /// failures evaluating the process or payoff.
    pub fn price_with_paths_and_grid<P>(
        &self,
        process: &GbmProcess,
        initial_spot: f64,
        time_grid: TimeGrid,
        payoff: &P,
        currency: Currency,
        discount_factor: f64,
    ) -> Result<MonteCarloResult>
    where
        P: Payoff,
    {
        // Path capture is incompatible with antithetic pairing (the engine
        // rejects the combination); fail loudly instead of silently pricing
        // with a different estimator than the caller configured.
        if self.config.antithetic {
            return Err(Error::Validation(
                "price_with_paths_and_grid cannot honor antithetic = true: path capture and \
                 antithetic sampling are mutually exclusive. Disable antithetic or \
                 use price() without capture."
                    .to_string(),
            ));
        }
        self.run_grid(
            process,
            initial_spot,
            time_grid,
            payoff,
            currency,
            discount_factor,
        )
    }

    fn run_grid<P: Payoff>(
        &self,
        process: &GbmProcess,
        initial_spot: f64,
        time_grid: TimeGrid,
        payoff: &P,
        currency: Currency,
        discount_factor: f64,
    ) -> Result<MonteCarloResult> {
        self.config.validate()?;
        if self.config.use_sobol {
            return self.price_with_sobol(
                process,
                initial_spot,
                time_grid,
                payoff,
                currency,
                discount_factor,
            );
        }

        let engine = McEngine::new(self.config.engine_config(time_grid));

        let disc = ExactGbm::new();
        let initial_state = [initial_spot];
        let process_params = self.config.path_capture.enabled.then(|| process.metadata());

        let rng = PhiloxRng::new(self.config.seed);
        let mut result = engine.price_with_optional_capture(
            McPricingInputs {
                rng: &rng,
                process,
                disc: &disc,
                initial_state: &initial_state,
                payoff,
                currency,
                discount_factor,
            },
            process_params,
        )?;
        if let Some(run) = result.run.as_mut() {
            run.seed = Some(self.config.seed);
        }
        Ok(result)
    }

    /// Get configuration.
    pub fn config(&self) -> &PathDependentPricerConfig {
        &self.config
    }
}
