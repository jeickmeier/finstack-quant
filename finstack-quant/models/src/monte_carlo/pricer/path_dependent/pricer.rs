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
/// let config = PathDependentPricerConfig::new(10_000, 42, false, false);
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
///     .price(&process, 100.0, grid, &payoff, Currency::USD, 0.951229424500714)
///     .unwrap();
///
/// // Independent Philox4x32-10 and log-GBM path average, allowing binary64 roundoff.
/// assert!((result.estimate.mean.amount() - 5.128868070719926).abs() < 1e-10);
/// ```
#[derive(Clone, Debug)]
pub struct PathDependentPricer {
    pub(super) config: PathDependentPricerConfig,
    pub(super) settlement_date: Option<time::Date>,
}

impl PathDependentPricer {
    /// Create a path-dependent pricer for exact GBM transitions.
    ///
    /// # Arguments
    ///
    /// * `config` - Owned Philox settings or an explicit serial Sobol design.
    ///   The requested pricing operation validates its supported combinations.
    pub fn new(config: PathDependentPricerConfig) -> Self {
        Self {
            config,
            settlement_date: None,
        }
    }

    /// Retain selected physical paths from each valuation.
    ///
    /// # Arguments
    ///
    /// * `request` - Selection and payload settings, independent of the pricing seed.
    #[must_use]
    pub fn with_capture(mut self, request: crate::capture::PathRequest) -> Self {
        self.config.capture = Some(request);
        self
    }

    /// Label the final cashflow with its contractual date, independently of the last fixing.
    ///
    /// # Arguments
    ///
    /// * `date` - Payment date represented by the discount factor. This
    ///   optional calendar annotation does not affect valuation or early cashflows.
    #[must_use]
    pub fn with_settlement_date(mut self, date: time::Date) -> Self {
        self.settlement_date = Some(date);
        self
    }

    fn engine(&self, process: &GbmProcess, grid: TimeGrid) -> McEngine {
        let mut config = self.config.engine_config(grid);
        config.settlement_date = self.settlement_date;
        if let Some(profile) = self.config.sobol {
            config.chunk_size = Some(profile.points_per_replicate);
        }
        McEngine::new(config.with_process(process))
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
        let _capture_scope = crate::capture::enter_direct_price(self.config.capture);
        let profile = self
            .config
            .sobol
            .ok_or_else(|| Error::Validation("missing Sobol profile".into()))?;
        if !discount_factor.is_finite() || discount_factor <= 0.0 {
            return Err(Error::Validation(
                "Sobol discount_factor must be finite and positive".into(),
            ));
        }
        let sobol_dimension = time_grid.get_num_steps();
        self.config
            .check_sobol_dimension(sobol_dimension, process.num_factors())?;
        let disc = ExactGbm::new();
        let initial_state = [initial_spot];

        // The profile has already been checked for serial, unpaired execution.
        // Use the common event and capture loop without its IID estimator.
        let engine = self.engine(process, time_grid);
        let (disc, correlation) = engine.prepare(&McPricingInputs {
            rng: &PhiloxRng::with_stream(profile.seed, 0),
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
        let mut scratch = PathScratch::new(inputs, payoff, false);
        let mut recorder = engine.recorder(
            currency,
            discount_factor,
            1,
            Some(profile.points_per_replicate),
            payoff,
            Some(profile.seed),
        )?;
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
                        recorder.as_mut(),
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
            grid.get_times().to_vec(),
            spread,
        )?;
        engine.finish_result(estimate, recorder, Some(profile.seed))
    }

    /// Collect discounted arithmetic and geometric Asian payoff moments on
    /// the same simulated paths, retaining the requested target and control outcomes.
    ///
    /// The geometric control uses the arithmetic payoff's strike, quantity,
    /// fixing indices, fixing multipliers and historical fixing state. For
    /// pseudo-random paths, fixed path-ID chunks are merged in the same order
    /// in serial and parallel runs. Pooled Sobol moments cannot support this estimator.
    ///
    /// # Arguments
    ///
    /// * `process` - GBM dynamics, including any cumulative carry schedule.
    /// * `initial_spot` - Finite, positive opening asset price in the strike units.
    /// * `time_grid` - Owned simulation times in years from zero, containing
    ///   every contractual fixing index used by `payoff`.
    /// * `payoff` - Arithmetic Asian payoff. Its existing historical state and
    ///   fixing multipliers are preserved for both accumulators.
    /// * `currency` - Currency in which both discounted payoffs are evaluated.
    /// * `discount_factor` - Finite, positive present-value factor from payoff
    ///   payment to valuation, applied once to each payoff after simulation.
    ///
    /// # Returns
    ///
    /// Paired moments and optional diagnostics, with arithmetic payoff as X and geometric payoff as Y,
    /// both discounted and scaled by the payoff quantity. The count is the
    /// configured number of independent pseudorandom paths. No sampling uncertainty is inferred from these moments.
    ///
    /// # Errors
    ///
    /// Returns validation errors for non-arithmetic payoffs, antithetic
    /// requests, invalid configuration, incompatible Sobol settings,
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
    ) -> Result<(OnlineCovariance, Option<crate::capture::PricingCapture>)> {
        self.config.validate()?;
        if self.config.antithetic {
            return Err(Error::Validation(
                "Arithmetic Asian paired moments do not support antithetic sampling".into(),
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
        let engine = self.engine(process, time_grid);
        let rng = PhiloxRng::with_stream(self.config.seed, 0);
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

    /// Price an arithmetic Asian against its geometric control on the same paths.
    ///
    /// Sampling uncertainty is conditional on the frozen coefficient and excludes
    /// centering error in the geometric law. Pilot observations are never captured.
    ///
    /// # Arguments
    ///
    /// * `process` - Exact GBM process with the carry and decimal volatility used for the control.
    /// * `initial_spot` - Positive opening level in the strike units.
    /// * `time_grid` - Exact year fractions containing every scheduled fixing.
    /// * `payoff` - Arithmetic target with positive historical observations.
    /// * `currency` - Common target and control settlement currency.
    /// * `control` - Positive discount from the terminal payment and an independent coefficient policy.
    ///   The geometric expectation uses the target process, history, fixing rows and quantity.
    ///
    /// # Errors
    ///
    /// Rejects incompatible sampling, invalid terms, a constant fitted control
    /// or an unresolved leg, coefficient or adjusted observation.
    pub fn price_controlled_asian(
        &self,
        process: &GbmProcess,
        initial_spot: f64,
        time_grid: TimeGrid,
        payoff: &Asian,
        currency: Currency,
        control: crate::monte_carlo::control_variate::AsianControl,
    ) -> Result<crate::monte_carlo::control_variate::ControlledPrice> {
        use crate::monte_carlo::control_variate::Coefficient;
        use crate::monte_carlo::convenience::check_pricing_work;
        self.config.validate()?;
        if self.config.sobol.is_some() {
            return Err(Error::Validation(
                "Asian control requires Philox sampling".into(),
            ));
        }
        let steps = time_grid.get_num_steps();
        let check = |groups| {
            check_pricing_work(
                groups,
                steps,
                self.config.antithetic,
                1,
                false,
                // Calendar of auxiliary draw slots, plus result metadata.
                (steps + 1) * (size_of::<bool>() + size_of::<f64>()),
            )
        };
        let pricing_legs = check(self.config.num_paths)?;
        if let Coefficient::Pilot(groups) = control.coefficient {
            let pilot_legs = check(groups)?;
            // Exact GBM consumes at most (steps + 1) uniforms per group.
            pricing_legs
                .checked_add(pilot_legs)
                .and_then(|legs| legs.checked_mul(steps + 1))
                .ok_or_else(|| Error::Validation("combined Asian control work overflow".into()))?;
        }
        let pair = AsianPair::new(payoff)?;
        self.engine(process, time_grid).controlled_asian(
            McPricingInputs {
                rng: &PhiloxRng::with_stream(self.config.seed, 0),
                process,
                disc: &ExactGbm::new(),
                initial_state: &[initial_spot],
                payoff: &pair,
                currency,
                discount_factor: control.discount_factor,
            },
            control,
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
    /// # Returns
    ///
    /// A discounted price with full-run inference and any requested path observations.
    ///
    /// # Errors
    ///
    /// Returns validation or simulation errors, including invalid selections and
    /// incompatible sampling designs.
    pub fn price<P>(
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

        let engine = self.engine(process, time_grid);

        let disc = ExactGbm::new();
        let initial_state = [initial_spot];
        let rng = PhiloxRng::with_stream(self.config.seed, 0);
        engine.price(McPricingInputs {
            rng: &rng,
            process,
            disc: &disc,
            initial_state: &initial_state,
            payoff,
            currency,
            discount_factor,
        })
    }

    /// Get configuration.
    pub fn config(&self) -> &PathDependentPricerConfig {
        &self.config
    }
}
