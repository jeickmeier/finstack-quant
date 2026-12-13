//! Path-dependent Monte Carlo pricing engine and LRM Greeks.

use super::super::super::engine::{McEngine, McPricingInputs, PathInputs, PathScratch};
use super::super::super::results::{MoneyEstimate, MonteCarloResult};
use super::super::super::traits::Payoff;
use super::config::*;
use super::sobol_bridge::*;
use crate::monte_carlo::discretization::exact::ExactGbm;
use crate::monte_carlo::payoff::asian::{Asian, AsianPair};
use crate::monte_carlo::process::gbm::GbmProcess;
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::ProcessMetadata;
use crate::monte_carlo::traits::StochasticProcess;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::random::SobolRng;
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
    /// Create a path-dependent pricer for exact GBM transitions.
    ///
    /// # Arguments
    ///
    /// * `config` - Owned Philox settings or an explicit serial Sobol design.
    ///   The requested pricing operation validates its supported combinations.
    pub fn new(config: PathDependentPricerConfig) -> Self {
        Self { config }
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
        let profile = self
            .config
            .sobol
            .ok_or_else(|| Error::Validation("missing Sobol profile".into()))?;
        if !discount_factor.is_finite() || discount_factor <= 0.0 {
            return Err(Error::Validation(
                "Sobol discount_factor must be finite and positive".into(),
            ));
        }
        let sobol_dimension = time_grid.num_steps();
        self.config
            .check_sobol_dimension(sobol_dimension, process.num_factors())?;
        let disc = ExactGbm::new();
        let initial_state = [initial_spot];
        let capture_enabled = self.config.path_capture.enabled;
        let process_params = capture_enabled.then(|| process.metadata());

        // The profile has already been checked for serial, unpaired execution.
        // Use the common event and capture loop without its IID estimator.
        let engine = McEngine::new(self.config.engine_config(time_grid));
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
        let selection = self.config.path_capture.selection(self.config.num_paths)?;
        let mut captured_paths = selection.reserve(0..self.config.num_paths)?;
        let grid = &engine.config().time_grid;
        let bridge = (profile.construction == SobolConstruction::BrownianBridge)
            .then(|| SobolBridge::new(grid));
        let mut coordinates = vec![0.0; sobol_dimension];
        let mut increments = vec![0.0; sobol_dimension];
        let mut replicate_means = OnlineStats::new();
        for replicate in 0..profile.replicates {
            let label = (profile.seed ^ SOBOL_SCRAMBLE_DOMAIN_SALT)
                .wrapping_add((replicate as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut sobol = SobolRng::new(sobol_dimension, Some(label))?;
            let mut block = OnlineStats::new();
            for point in 0..profile.points_per_replicate {
                let path_id = replicate * profile.points_per_replicate + point;
                let failure = |stage: &str, err: Error| {
                    let context = format!("Sobol replicate {replicate}, point {point}, {stage}");
                    match err {
                        Error::Validation(message) => {
                            Error::Validation(format!("{context}: {message}"))
                        }
                        other => Error::Internal(format!("{context}: {other}")),
                    }
                };
                sobol
                    .fill_std_normals(&mut coordinates)
                    .map_err(|err| failure("normal coordinates", err))?;
                let normals = if let Some(bridge) = &bridge {
                    bridge
                        .fill(&coordinates, &mut increments)
                        .map_err(|err| failure("bridge construction", err))?;
                    &increments
                } else {
                    &coordinates
                };
                let mut adapter = SobolPathStream::new(
                    normals,
                    PhiloxRng::with_stream(profile.seed ^ SOBOL_AUX_DOMAIN_SALT, path_id as u64),
                );
                let value = engine
                    .simulate_discounted(
                        &mut adapter,
                        inputs,
                        &mut scratch,
                        path_id,
                        selection.contains(path_id).then_some(&mut captured_paths),
                    )
                    // Each positive-time node consumes exactly one coordinate.
                    .map_err(|err| failure(&format!("node {}", adapter.cursor), err))?;
                adapter
                    .finish()
                    .map_err(|err| failure("coordinate consumption", err))?;
                block
                    .update(value)
                    .map_err(|err| failure("block reduction", err))?;
            }
            replicate_means.update(
                block
                    .get_mean()?
                    .ok_or_else(|| Error::Internal("empty Sobol block".into()))?,
            )?;
        }
        let mean = replicate_means
            .get_mean()?
            .ok_or_else(|| Error::Internal("missing Sobol mean".into()))?;
        let spread = replicate_means
            .get_std_dev()?
            .ok_or_else(|| Error::Internal("missing Sobol spread".into()))?;
        let estimate = MoneyEstimate::from_sobol(
            finstack_quant_core::money::Money::from_model_value(mean, currency)?,
            profile,
            grid.times().to_vec(),
            spread,
        )?;
        let mut result =
            engine.finalize_captured_money_result(estimate, captured_paths, process_params)?;
        if let Some(run) = result.run.as_mut() {
            run.seed = Some(profile.seed);
            run.chunk_size = profile.points_per_replicate;
        }
        Ok(result)
    }

    /// Collect discounted arithmetic and geometric Asian payoff moments on
    /// the same simulated paths, without retaining trajectories or payoffs.
    ///
    /// The geometric control uses the arithmetic payoff's strike, quantity,
    /// fixing indices, fixing multipliers and historical fixing state. For
    /// pseudo-random paths, fixed path-ID chunks are merged in the same order
    /// in serial and parallel runs. Pooled Sobol moments cannot support this estimator.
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
    /// configured number of independent pseudorandom paths. No sampling uncertainty is inferred from these moments.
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
        if self.config.sobol.is_some() {
            return Err(Error::Validation(
                "Asian paired moments and control variates do not support Sobol sampling".into(),
            ));
        }
        let pair = AsianPair::new(payoff)?;
        let disc = ExactGbm::new();
        let initial_state = [initial_spot];
        let engine = McEngine::new(self.config.engine_config(time_grid));
        let rng = PhiloxRng::new(self.config.seed);
        engine.paired_moments(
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
        )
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
        if self.config.sobol.is_some() {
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
