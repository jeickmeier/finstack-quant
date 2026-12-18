//! Execution, configuration, and diagnostics for Monte Carlo pricing.
//!
use super::config::{MAX_NUM_PATHS, McEngineConfig};
use super::simulation::{NoiseHook, PathBuffers, PathLoop, Trace, run_path_loop};
use crate::capture::{CapturedPath, PathRecorder, PricingCapture};
use crate::monte_carlo::estimate::Estimate;
use crate::monte_carlo::paths::ProcessParams;
use crate::monte_carlo::results::{MoneyEstimate, MonteCarloResult, RunMetadata};
use crate::monte_carlo::traits::{
    Discretization, Payoff, RandomStream, StochasticProcess, settlement_amount,
};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::linalg::{CorrelationFactor, factor_correlation_matrix};
use finstack_quant_core::math::stats::{OnlineCovariance, OnlineStats};
use finstack_quant_core::money::Money;

use std::ops::Range;
use std::sync::atomic::AtomicUsize;

/// Generic Monte Carlo execution engine.
///
/// [`McEngine`] prices a payoff by simulating discounted path values under a
/// supplied process and discretization scheme. It can run serially or in
/// parallel and optionally capture paths for diagnostics.
pub struct McEngine {
    pub(super) config: McEngineConfig,
}

/// One observation for statistics, retaining both legs for pathwise scores.
pub(crate) struct DiscountedGroup {
    pub(crate) price: f64,
    pub(crate) primary: f64,
    pub(crate) reflected: Option<f64>,
}

/// Calculate the default chunk size for MC execution.
///
/// This is a **pure function of `num_paths`** by design: the chunk partition
/// fixes the `OnlineStats::merge` reduction tree, and floating-point merges
/// are order-sensitive, so any dependence on `rayon::current_num_threads()`
/// would make results differ across `RAYON_NUM_THREADS` settings for the same
/// `(seed, num_paths, num_steps)` on one build target.
///
/// Targets 64 chunks for large runs (ample work-stealing granularity up to
/// 64 threads), with a 100-path floor to amortize per-chunk overhead and a
/// 10 000-path ceiling to bound per-chunk cache footprint.
pub(crate) fn adaptive_chunk_size(num_paths: usize) -> usize {
    (num_paths / 64).clamp(100, 10_000)
}

/// Build the engine-side correlation factor for shock transformation.
///
/// Returns `None` when the discretization applies correlation internally
/// (e.g. [`crate::monte_carlo::discretization::qe_heston::QeHeston`]) or when the process does not
/// declare a correlation matrix via [`StochasticProcess::factor_correlation`].
/// Otherwise returns a Cholesky factor of the declared matrix, which the
/// engine applies to raw independent shocks before each
/// [`Discretization::step`] call.
pub(crate) fn build_correlation_factor<P, D>(
    process: &P,
    disc: &D,
) -> Result<Option<CorrelationFactor>>
where
    P: StochasticProcess,
    D: Discretization<P>,
{
    if disc.applies_correlation_internally() {
        return Ok(None);
    }
    let Some(matrix) = process.factor_correlation() else {
        return Ok(None);
    };
    let n = process.num_factors();
    let factor = factor_correlation_matrix(&matrix, n).map_err(|e| {
        finstack_quant_core::Error::Validation(format!("invalid process correlation matrix: {e}"))
    })?;
    Ok(Some(factor))
}

/// Both execution modes materialize the ranges. Native parallel execution
/// also holds all fallible chunk results until the ordered merge.
pub(super) fn chunk_storage_bytes<T>(
    num_paths: usize,
    chunk_size: usize,
    use_parallel: bool,
    capture_bytes: usize,
) -> Result<usize> {
    let mut row = size_of::<Range<usize>>();
    if use_parallel && !cfg!(target_arch = "wasm32") {
        row += if capture_bytes > 0 {
            size_of::<Result<(T, Batch)>>()
        } else {
            size_of::<Result<T>>()
        };
    }
    num_paths
        .div_ceil(chunk_size)
        .checked_mul(row)
        .and_then(|bytes| bytes.checked_add(capture_bytes))
        .filter(|&bytes| bytes <= MAX_WORKSPACE_BYTES)
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Monte Carlo chunk storage and capture exceed the pricing budget".into(),
            )
        })
}

/// Pre-sized chunk index ranges for parallel path loops (avoids `Vec` reallocations).
pub(crate) fn parallel_path_chunks(num_paths: usize, chunk_size: usize) -> Vec<Range<usize>> {
    let num_chunks = num_paths.div_ceil(chunk_size);
    let mut chunks = Vec::with_capacity(num_chunks);
    for start in (0..num_paths).step_by(chunk_size) {
        let end = (start + chunk_size).min(num_paths);
        chunks.push(start..end);
    }
    chunks
}

fn validate_discounted_payoff(
    path_id: usize,
    payoff_value: f64,
    discount_factor: f64,
) -> Result<f64> {
    let discounted_value = payoff_value * discount_factor;
    if discounted_value.is_finite() {
        Ok(discounted_value)
    } else {
        Err(finstack_quant_core::Error::Validation(format!(
            "non-finite discounted payoff on path {path_id}: payoff={payoff_value}, discount_factor={discount_factor}"
        )))
    }
}

impl McEngine {
    /// Create an engine from an explicit configuration.
    ///
    /// # Arguments
    ///
    /// * `config` - Fixed estimator budget, simulation grid, stream execution
    ///   controls and optional trajectory selection for every price by this engine.
    pub fn new(config: McEngineConfig) -> Self {
        Self { config }
    }

    /// Borrow the engine configuration.
    pub fn config(&self) -> &McEngineConfig {
        &self.config
    }

    fn effective_chunk_size(&self) -> usize {
        self.config
            .chunk_size
            .unwrap_or_else(|| adaptive_chunk_size(self.config.num_paths))
    }

    /// Shared by ordinary engine runs and the Asian contract preflight.
    pub(in crate::monte_carlo) fn pricing_storage_bytes(
        num_paths: usize,
        chunk_size: usize,
        use_parallel: bool,
        capture_bytes: usize,
    ) -> Result<usize> {
        chunk_storage_bytes::<OnlineStats>(num_paths, chunk_size, use_parallel, capture_bytes)
    }

    /// Validate that a process requiring a dedicated scheme is paired with it.
    ///
    /// Processes with dynamics a generic scheme cannot see (discrete
    /// dividends, jumps) declare a [`StochasticProcess::dedicated_scheme`];
    /// pairing them with anything else silently simulates the diffusion only.
    pub(crate) fn validate_scheme_pairing<P, D>(process: &P, disc: &D) -> Result<()>
    where
        P: StochasticProcess,
        D: Discretization<P>,
    {
        if let Some(required) = process.dedicated_scheme() {
            let actual = disc.scheme_id();
            if actual != required {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "this process requires its dedicated discretization '{required}' but was \
                     paired with '{actual}': a generic scheme silently simulates only the \
                     diffusion (dropping dividends/jumps) and produces systematically wrong \
                     prices"
                )));
            }
        }
        Ok(())
    }

    pub(crate) fn validate_payoff_schedule<F: Payoff>(&self, payoff: &F) -> Result<()> {
        payoff.validate_events(&self.config.time_grid)
    }

    pub(crate) fn validate_runtime<P>(
        &self,
        process: &P,
        initial_state: &[f64],
        discount_factor: f64,
        process_params: Option<&ProcessParams>,
    ) -> Result<()>
    where
        P: StochasticProcess,
    {
        if self.config.num_paths < 2 {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo num_paths must be at least 2 independent estimators; \
                 each antithetic pair counts as one estimator"
                    .to_string(),
            ));
        }

        if self.config.num_paths > MAX_NUM_PATHS {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Monte Carlo num_paths ({}) exceeds maximum ({})",
                self.config.num_paths, MAX_NUM_PATHS
            )));
        }

        if self.config.chunk_size == Some(0) {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo chunk_size must be greater than zero".to_string(),
            ));
        }

        if self.config.time_grid.num_steps() == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo time_grid must contain at least one simulation step; \
                 a zero-step grid would simply re-evaluate the payoff at t=0 with no \
                 path dynamics and is rejected to surface the configuration mistake"
                    .to_string(),
            ));
        }

        if process.dim() == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "StochasticProcess::dim() must be at least 1; a zero-dimensional process \
                 has no state to simulate"
                    .to_string(),
            ));
        }

        if process.requires_injected_noise() {
            return Err(finstack_quant_core::Error::Validation(
                "this process requires externally injected noise (e.g. Volterra/fBM \
                 increments for rough-volatility models); the generic engine would fill \
                 those factor slots with i.i.d. N(0,1) draws and silently produce wrong \
                 dynamics. Drive it through engine::simulate_path_fractional \
                 or its dedicated pricer instead."
                    .to_string(),
            ));
        }

        process.validate_initial_state(initial_state)?;
        if process.num_factors() == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "process must have at least one innovation".into(),
            ));
        }

        if !discount_factor.is_finite() || discount_factor < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "discount_factor must be finite and non-negative".to_string(),
            ));
        }

        process.validate_time_grid(&self.config.time_grid)?;
        if let Some(params) = process_params {
            params.validate()?;
            if !params.factor_names.is_empty() && params.factor_names.len() != process.dim() {
                return Err(finstack_quant_core::Error::Validation(
                    "capture factor names do not match process dimension".into(),
                ));
            }
        }

        Ok(())
    }

    pub(crate) fn validate_rng<R: RandomStream>(&self, rng: &R) -> Result<()> {
        if self.config.use_parallel && !rng.supports_splitting() {
            return Err(finstack_quant_core::Error::Validation(
                "Parallel Monte Carlo requires a splittable RNG (e.g., PhiloxRng); \
                 the supplied generator reports supports_splitting() = false — use \
                 serial mode (use_parallel: false) or switch to PhiloxRng."
                    .to_string(),
            ));
        }

        Ok(())
    }

    /// Price a payoff via discounted Monte Carlo simulation.
    ///
    /// # Type Parameters
    ///
    /// * `R` - Random stream type
    /// * `P` - Stochastic process type
    /// * `D` - Discretization scheme type
    /// * `F` - Payoff type
    ///
    /// # Arguments
    ///
    /// * `inputs` - Random stream, process, discretization, initial state,
    ///   payoff, result currency and scalar discount factor of the run; see
    ///   [`McPricingInputs`] for each field's units and constraints.
    ///
    /// # Returns
    ///
    /// A discounted estimate in the requested currency, execution metadata and
    /// optional diagnostics. The estimate uses every independent group, including
    /// groups with no retained trajectories. Inspect `capture.error` when a
    /// requested projection could not be completed.
    ///
    /// # Errors
    ///
    /// Returns an error when:
    ///
    /// * `num_paths < 2` independent estimators, including antithetic pair means
    /// * `chunk_size == 0`
    /// * chunk storage exceeds the 512,000,000-byte workspace limit
    /// * `initial_state.len() != process.dim()`
    /// * `discount_factor` is not finite or is negative
    /// * parallel mode is requested with an RNG that does not support splitting
    ///
    /// # Determinism
    ///
    /// With a splittable RNG (e.g. `PhiloxRng`) the
    /// serial and parallel paths return bit-identical estimates: both reduce
    /// per-path values through the same chunk -> `OnlineStats::merge` tree, and the
    /// per-path values themselves come from `rng.split(path_id)`, independent of
    /// thread count. The default chunk size is a pure function of `num_paths`
    /// (never of the thread count), so results are also bit-identical across
    /// `RAYON_NUM_THREADS` settings on one build target. Cross-target (native
    /// versus wasm32) bit identity is not promised; compare those results with
    /// justified tolerances.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_core::currency::Currency;
    /// use finstack_quant_models::capture::PathRequest;
    /// use finstack_quant_models::monte_carlo::discretization::exact::ExactGbm;
    /// use finstack_quant_models::monte_carlo::engine::{McEngine, McEngineConfig, McPricingInputs};
    /// use finstack_quant_models::monte_carlo::payoff::vanilla::European;
    /// use finstack_quant_models::types::OptionType;
    /// use finstack_quant_models::monte_carlo::process::gbm::GbmProcess;
    /// use finstack_quant_models::monte_carlo::rng::philox::PhiloxRng;
    ///
    /// let rng = PhiloxRng::new(11);
    /// let process = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.03, 0.01, 0.20).map(GbmProcess::new).unwrap();
    /// let engine = McEngine::new(
    ///     McEngineConfig::uniform(1_000, 1.0, 252)
    ///         .expect("valid Monte Carlo configuration")
    ///         .capture(PathRequest::sample(20, 17))
    ///         .with_process(&process),
    /// );
    /// let disc = ExactGbm::new();
    /// let payoff = European::new(OptionType::Call, 100.0, 1.0, 252);
    /// let discount_factor = 0.9704455335485082;
    ///
    /// let result = engine
    ///     .price(McPricingInputs {
    ///         rng: &rng,
    ///         process: &process,
    ///         disc: &disc,
    ///         initial_state: &[100.0],
    ///         payoff: &payoff,
    ///         currency: Currency::USD,
    ///         discount_factor,
    ///     })
    ///     .expect("pricing should succeed");
    ///
    /// // Independent Philox4x32-10 and log-GBM path average, allowing binary64 roundoff.
    /// assert!((result.estimate.mean.amount() - 9.108457288786248).abs() < 1e-10);
    /// assert_eq!(result.estimate.num_paths, 1_000);
    /// let paths = result.capture.unwrap().paths.unwrap();
    /// assert_eq!(paths.paths.len(), 20);
    /// assert_eq!(paths.paths[0].times.len(), 253);
    /// ```
    pub fn price<R, P, D, F>(
        &self,
        inputs: McPricingInputs<'_, R, P, D, F>,
    ) -> Result<MonteCarloResult>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P> + Clone,
        F: Payoff,
    {
        let _capture_scope = crate::capture::enter_direct_price(self.config.capture);
        let _span = tracing::info_span!(
            "mc_price",
            num_paths = self.config.num_paths,
            num_steps = self.config.time_grid.num_steps(),
            parallel = self.config.use_parallel,
            antithetic = self.config.antithetic,
            chunk_size = ?self.config.chunk_size,
        )
        .entered();

        self.validate_inputs(inputs, self.config.process_params.as_ref())?;
        let mut recorder = self.recorder(
            inputs.currency,
            inputs.discount_factor,
            inputs.process.dim(),
            None,
            inputs.payoff,
        )?;
        let stats = self.run_loops(
            inputs,
            recorder.as_mut(),
            |stats: &mut OnlineStats, _, _, price| {
                stats.update(price)?;
                Ok(None)
            },
            OnlineStats::merge,
        )?;
        let estimate = self.run_estimate(&stats)?;
        tracing::debug!(
            mean = estimate.mean,
            stderr = estimate.stderr,
            num_paths = estimate.num_paths,
            "mc_price completed"
        );
        self.finish_result(
            MoneyEstimate::from_estimate(estimate, inputs.currency)?,
            recorder,
        )
    }

    /// Collect discounted target/control moments from the same simulated paths.
    ///
    /// The payoff owns both accumulators; the callback only reads the completed
    /// control value. Fixed chunks are merged in path-range order in both serial
    /// and parallel runs. The captured target and control remain separate,
    /// with discount applied to each leg. Antithetic sampling is unsupported.
    ///
    /// # Arguments
    ///
    /// * `inputs` - Process, scheme, payoff and discount inputs with the same
    ///   units and validation as [`Self::price`]. Each path contributes one
    ///   independent paired observation.
    /// * `control_value` - Reads the undiscounted control payoff from the same
    ///   finished accumulator in the requested result currency; must not mutate
    ///   the accumulator or consume random draws.
    pub(crate) fn paired_moments<R, P, D, F, C>(
        &self,
        inputs: McPricingInputs<'_, R, P, D, F>,
        control_value: C,
    ) -> Result<(OnlineCovariance, Option<PricingCapture>)>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P> + Clone,
        F: Payoff,
        C: Fn(&F, Currency) -> Result<Money> + Sync,
    {
        let _capture_scope = crate::capture::enter_direct_price(self.config.capture);
        self.validate_inputs(inputs, self.config.process_params.as_ref())?;
        if self.config.antithetic {
            return Err(finstack_quant_core::Error::Validation(
                "paired moments do not support antithetic sampling".to_string(),
            ));
        }
        let mut recorder = self.recorder(
            inputs.currency,
            inputs.discount_factor,
            inputs.process.dim(),
            None,
            inputs.payoff,
        )?;
        let moments = self.run_loops(
            inputs,
            recorder.as_mut(),
            |moments: &mut OnlineCovariance, payoff, id, target| {
                let amount =
                    settlement_amount(control_value(payoff, inputs.currency)?, inputs.currency)?;
                let control = validate_discounted_payoff(id, amount, inputs.discount_factor)?;
                moments.update(target, control)?;
                Ok(Some(control))
            },
            OnlineCovariance::merge,
        )?;
        Ok((moments, self.finish_capture(recorder)))
    }

    /// Validate model, scheme and payoff inputs before drawing any paths.
    fn validate_inputs<R, P, D, F>(
        &self,
        inputs: McPricingInputs<'_, R, P, D, F>,
        process_params: Option<&ProcessParams>,
    ) -> Result<()>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P>,
        F: Payoff,
    {
        self.validate_rng(inputs.rng)?;
        self.validate_runtime(
            inputs.process,
            inputs.initial_state,
            inputs.discount_factor,
            process_params,
        )?;
        Self::validate_scheme_pairing(inputs.process, inputs.disc)?;
        inputs
            .disc
            .validate_grid(inputs.process, &self.config.time_grid)?;
        self.validate_payoff_schedule(inputs.payoff)
    }

    fn run_metadata(&self) -> RunMetadata {
        RunMetadata {
            seed: self.config.seed,
            use_parallel: self.config.use_parallel
                && !cfg!(target_arch = "wasm32")
                && !crate::capture::streaming(),
            antithetic: self.config.antithetic,
            chunk_size: self.effective_chunk_size(),
            num_steps: self.config.time_grid.num_steps(),
        }
    }

    pub(crate) fn recorder(
        &self,
        currency: Currency,
        discount_factor: f64,
        dim: usize,
        points_per_replicate: Option<usize>,
        payoff: &impl Payoff,
    ) -> Result<Option<PathRecorder>> {
        let Some(request) = self.config.capture.or_else(crate::capture::path_request) else {
            return Ok(None);
        };
        let run = self.run_metadata();
        let count = self.config.num_paths * if run.antithetic { 2 } else { 1 };
        let bytes = request.storage_bytes_for_run(
            count,
            run.num_steps,
            dim,
            run.use_parallel,
            run.antithetic,
        )?;
        Self::pricing_storage_bytes(
            self.config.num_paths,
            run.chunk_size,
            run.use_parallel,
            bytes,
        )?;
        let mut params = self
            .config
            .process_params
            .clone()
            .unwrap_or_else(|| ProcessParams::new("custom"));
        if params.factor_names.is_empty() {
            params.factor_names = (0..dim).map(|index| format!("state_{index}")).collect();
        }
        let factors = params
            .factor_names
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let mut recorder =
            PathRecorder::new(request, count, currency, &params.process_type, &factors)?;
        params.annotate(&mut recorder);
        let dataset = recorder.dataset_mut();
        dataset.as_of = payoff.observation_dates().first().copied().flatten();
        dataset.parameters = params.parameters;
        dataset
            .parameters
            .insert("settlement_discount_factor".into(), discount_factor);
        dataset.correlation = params.correlation;
        dataset.run = Some(run);
        dataset.points_per_replicate = points_per_replicate;
        Ok(Some(recorder))
    }

    fn finish_capture(&self, recorder: Option<PathRecorder>) -> Option<PricingCapture> {
        let capture = recorder?.finish();
        if self.config.capture.is_some() {
            Some(capture)
        } else {
            crate::capture::publish(capture);
            None
        }
    }

    pub(crate) fn finish_result(
        &self,
        estimate: MoneyEstimate,
        recorder: Option<PathRecorder>,
    ) -> Result<MonteCarloResult> {
        let mut result = MonteCarloResult::new(estimate).with_run_metadata(self.run_metadata());
        result.capture = self.finish_capture(recorder);
        result.validate()?;
        Ok(result)
    }

    /// Prepare the scheme and correlation factor shared by every path of a run.
    ///
    /// Hoists per-run, path-independent scheme constants out of the per-step
    /// hot path (e.g. exp(-κΔt) in exact rate / QE variance schemes). The
    /// prepared copy is shared read-only by every path (it is `Sync`).
    pub(crate) fn prepare_run<P, D>(
        &self,
        process: &P,
        disc: &D,
    ) -> Result<(D, Option<CorrelationFactor>)>
    where
        P: StochasticProcess,
        D: Discretization<P> + Clone,
    {
        let mut prepared_disc = disc.clone();
        prepared_disc.prepare(process, &self.config.time_grid);
        let correlation = build_correlation_factor(process, &prepared_disc)?;
        Ok((prepared_disc, correlation))
    }

    /// Simulate a valuation group using a caller-supplied stream, including Sobol points.
    pub(crate) fn simulate_discounted<R, P, D, F>(
        &self,
        rng: &mut R,
        inputs: PathInputs<'_, P, D>,
        scratch: &mut PathScratch<F>,
        path_id: usize,
        mut recorder: Option<&mut PathRecorder>,
    ) -> Result<f64>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P>,
        F: Payoff,
    {
        let points = recorder
            .as_mut()
            .and_then(|r| r.dataset_mut().points_per_replicate);
        let mut sink = recorder.map(|rec| Sink::Direct(rec, 0));
        let mut remaining = AtomicUsize::new(0);
        let mut legs = sink.as_ref().map(|s| {
            s.legs(
                path_id,
                &self.config,
                inputs.process.dim(),
                inputs.discount_factor,
                &mut remaining,
            )
        });
        let values =
            self.simulate_discounted_group(rng, inputs, scratch, path_id, legs.as_mut())?;
        if let (Some(sink), Some(legs)) = (sink.as_mut(), legs) {
            sink.record(legs, &values, None, points);
        }
        Ok(values.price)
    }

    /// Preserve both discounted contributions until the estimator has applied
    /// each leg's own score. Every leg must be finite before pairing.
    pub(crate) fn simulate_discounted_group<R, P, D, F>(
        &self,
        rng: &mut R,
        inputs: PathInputs<'_, P, D>,
        scratch: &mut PathScratch<F>,
        path_id: usize,
        captured: Option<&mut Legs<'_>>,
    ) -> Result<DiscountedGroup>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P>,
        F: Payoff,
    {
        let s = scratch;
        s.payoff.reset();
        let (primary_trace, reflected_trace) = match captured {
            Some([a, b]) => (a.as_mut(), b.as_mut()),
            None => (None, None),
        };
        if s.payoff_anti.is_some() {
            let (primary, reflected) =
                self.simulate_antithetic_pair(rng, inputs, s, primary_trace, reflected_trace)?;
            // Discount the group average for price and each leg for LRM.
            // Finite differences discount each Money leg in their own replay.
            let discount =
                |amount| validate_discounted_payoff(path_id, amount, inputs.discount_factor);
            return Ok(DiscountedGroup {
                price: discount(primary.midpoint(reflected))?,
                primary: discount(primary)?,
                reflected: Some(discount(reflected)?),
            });
        }
        let (payoff, buffers) = s.primary();
        let path = PathLoop {
            time_grid: &self.config.time_grid,
            process: inputs.process,
            disc: inputs.disc,
            initial_state: inputs.initial_state,
            hook: NoiseHook::Correlation(inputs.correlation),
            currency: inputs.currency,
        };
        let amount = run_path_loop(rng, &path, payoff, buffers, primary_trace)?;
        let price = validate_discounted_payoff(path_id, amount, inputs.discount_factor)?;
        Ok(DiscountedGroup {
            price,
            primary: price,
            reflected: None,
        })
    }

    /// Wrap merged run statistics in an [`Estimate`].
    fn run_estimate(&self, combined: &OnlineStats) -> Result<Estimate> {
        let num_paths = combined.get_count();
        let num_simulated_paths = if self.config.antithetic {
            num_paths.saturating_mul(2)
        } else {
            num_paths
        };
        Ok(Estimate::from_stats(combined)?.with_num_simulated_paths(num_simulated_paths))
    }

    /// Keep the same ordered chunk reductions for plain and controlled payoffs.
    fn run_loops<R, P, D, F, A>(
        &self,
        run: McPricingInputs<'_, R, P, D, F>,
        mut recorder: Option<&mut PathRecorder>,
        observe: impl Fn(&mut A, &F, usize, f64) -> Result<Option<f64>> + Sync,
        merge: fn(&mut A, &A) -> Result<()>,
    ) -> Result<A>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P> + Clone,
        F: Payoff,
        A: Default + Send,
    {
        let meta = self.run_metadata();
        let capture_bytes = recorder.as_ref().map_or(Ok(0), |rec| {
            rec.request().storage_bytes_for_run(
                self.config.num_paths * (1 + usize::from(meta.antithetic)),
                meta.num_steps,
                run.process.dim(),
                meta.use_parallel,
                meta.antithetic,
            )
        })?;
        let workspace = chunk_storage_bytes::<A>(
            self.config.num_paths,
            meta.chunk_size,
            meta.use_parallel,
            capture_bytes,
        )? - capture_bytes;
        let (disc, correlation) = self.prepare_run(run.process, run.disc)?;
        let inputs = PathInputs {
            process: run.process,
            disc: &disc,
            initial_state: run.initial_state,
            correlation: correlation.as_ref(),
            currency: run.currency,
            discount_factor: run.discount_factor,
        };
        let chunks = parallel_path_chunks(self.config.num_paths, meta.chunk_size);
        let simulate = |range: Range<usize>,
                        source: &mut RngSource<'_, R>,
                        scratch: &mut PathScratch<F>,
                        mut sink: Option<Sink<'_>>|
         -> Result<A> {
            let mut chunk = A::default();
            let mut remaining = AtomicUsize::new(0);
            for id in range {
                let mut legs = sink.as_ref().map(|s| {
                    s.legs(
                        id,
                        &self.config,
                        inputs.process.dim(),
                        inputs.discount_factor,
                        &mut remaining,
                    )
                });
                let values = source.with_path_rng(id, |rng| {
                    self.simulate_discounted_group(rng, inputs, scratch, id, legs.as_mut())
                })?;
                let control = observe(&mut chunk, &scratch.payoff, id, values.price)?;
                if let (Some(sink), Some(legs)) = (sink.as_mut(), legs) {
                    sink.record(legs, &values, control, None);
                }
            }
            Ok(chunk)
        };
        let mut combined = A::default();
        #[cfg(not(target_arch = "wasm32"))]
        if meta.use_parallel {
            use rayon::prelude::*;
            let Some(recorder) = recorder else {
                // Keep the ordinary chunk table as compact as before capture.
                // The pricing loop, split streams and merge order are shared.
                let results: Vec<Result<A>> = chunks
                    .into_par_iter()
                    .map(|range| {
                        let mut scratch = PathScratch::new(inputs, run.payoff, meta.antithetic);
                        simulate(range, &mut RngSource::Split(run.rng), &mut scratch, None)
                    })
                    .collect();
                for chunk in results {
                    merge(&mut combined, &chunk?)?;
                }
                return Ok(combined);
            };
            // Charge the entire worker header allocation up front. Every live
            // leg then reserves its own variable buffers against the same pool.
            let legs = if meta.antithetic { 2 } else { 1 };
            let total = self.config.num_paths * legs;
            let count = recorder.request().retained_count(total)?;
            let remaining = AtomicUsize::new(
                recorder
                    .remaining_bytes()
                    .saturating_sub(workspace)
                    .saturating_sub(count.saturating_mul(size_of::<CapturedPath>())),
            );
            let results: Vec<Result<(A, Batch)>> = chunks
                .into_par_iter()
                .map(|range| {
                    let mut scratch = PathScratch::new(inputs, run.payoff, meta.antithetic);
                    let mut batch = Batch::default();
                    let sink = match recorder
                        .selection()
                        .reserve(range.start * legs..range.end * legs)
                    {
                        Ok(paths) => {
                            batch.paths = paths;
                            Some(Sink::Worker(recorder, &mut batch, &remaining))
                        }
                        Err(err) => {
                            batch.error = Some(err.to_string());
                            None
                        }
                    };
                    let chunk =
                        simulate(range, &mut RngSource::Split(run.rng), &mut scratch, sink)?;
                    Ok((chunk, batch))
                })
                .collect();
            for result in results {
                let (chunk, batch) = result?;
                merge(&mut combined, &chunk)?;
                if let Some(error) = batch.error {
                    recorder.fail(error);
                } else {
                    for path in batch.paths {
                        recorder.push(path);
                    }
                }
            }
            return Ok(combined);
        }

        // A sequential unsplittable stream must live across chunk boundaries.
        let mut sequential = (!run.rng.supports_splitting()).then(|| run.rng.clone());
        let mut source = match sequential.as_mut() {
            Some(rng) => RngSource::Sequential(rng),
            None => RngSource::Split(run.rng),
        };
        let mut scratch = PathScratch::new(inputs, run.payoff, meta.antithetic);
        for range in chunks {
            let chunk = simulate(
                range,
                &mut source,
                &mut scratch,
                recorder
                    .as_deref_mut()
                    .map(|rec| Sink::Direct(rec, workspace)),
            )?;
            merge(&mut combined, &chunk)?;
        }
        Ok(combined)
    }
}

#[derive(Default)]
struct Batch {
    #[cfg(not(target_arch = "wasm32"))]
    paths: Vec<CapturedPath>,
    #[cfg(not(target_arch = "wasm32"))]
    error: Option<String>,
}

type Legs<'a> = [Option<Trace<'a>>; 2];

/// Only the caller thread publishes complete groups. Workers stage selected legs.
enum Sink<'a> {
    Direct(&'a mut PathRecorder, usize),
    #[cfg(not(target_arch = "wasm32"))]
    Worker(&'a PathRecorder, &'a mut Batch, &'a AtomicUsize),
}

impl<'sink> Sink<'sink> {
    fn legs<'a>(
        &self,
        group: usize,
        config: &McEngineConfig,
        dimension: usize,
        discount_factor: f64,
        direct: &'a mut AtomicUsize,
    ) -> Legs<'a>
    where
        'sink: 'a,
    {
        let paired = config.antithetic;
        let knots = config.time_grid.times().len();
        let (rec, remaining): (&PathRecorder, &'a AtomicUsize) = match self {
            Self::Direct(rec, workspace) => {
                *direct.get_mut() = rec.remaining_bytes().saturating_sub(*workspace);
                (rec, direct)
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::Worker(rec, batch, budget) if batch.error.is_none() => (rec, *budget),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Worker(..) => return [None, None],
        };
        std::array::from_fn(|index| {
            let id = if paired { 2 * group + index } else { group };
            if (index == 1 && !paired) || !rec.includes(id) {
                return None;
            }
            let mut path = CapturedPath::new(id);
            if paired {
                path.pair(group, index == 1);
            }
            Some(Trace::new(
                path,
                *rec.request(),
                config.settlement_date,
                discount_factor,
                remaining,
                knots,
                dimension,
            ))
        })
    }

    fn record(
        &mut self,
        legs: Legs<'_>,
        values: &DiscountedGroup,
        control: Option<f64>,
        points: Option<usize>,
    ) {
        for (trace, pv) in legs
            .into_iter()
            .zip([Some(values.primary), values.reflected])
        {
            let (Some(mut trace), Some(pv)) = (trace, pv) else {
                continue;
            };
            trace.path.pv = pv;
            trace.path.control = control;
            if let Some(size) = points {
                trace.path.group = trace.path.path_id / size;
                trace.path.replicate = Some(trace.path.group);
                trace.path.point_index = Some(trace.path.path_id % size);
            }
            trace.path.filter(&trace.request);
            match self {
                Self::Direct(rec, _) => match trace.error {
                    Some(error) => rec.fail(error),
                    None => rec.push(trace.path),
                },
                #[cfg(not(target_arch = "wasm32"))]
                Self::Worker(_, batch, _) => match trace.error {
                    Some(error) => {
                        batch.error.get_or_insert(error);
                    }
                    None => batch.paths.push(trace.path),
                },
            }
        }
    }
}

/// Inputs of one [`McEngine::price`] run.
///
/// Every field is borrowed or `Copy`, so the struct itself is `Copy` and is
/// passed by value.
pub struct McPricingInputs<'a, R, P, D, F> {
    /// Random stream used to generate per-path shocks. A splittable stream
    /// (e.g. `PhiloxRng`) gives path `i` the substream `rng.split(i)`; a
    /// non-splittable one is consumed path after path (serial runs only).
    pub rng: &'a R,
    /// Stochastic process defining drift, diffusion, and state layout.
    pub process: &'a P,
    /// Time-stepping scheme compatible with `process`; the engine prepares a
    /// copy per run.
    pub disc: &'a D,
    /// Process state at time zero; its length must equal `process.dim()`.
    pub initial_state: &'a [f64],
    /// Payoff accumulator, cloned and reset for every simulated path.
    pub payoff: &'a F,
    /// Currency tag stamped on the payoff amounts and the returned estimate.
    pub currency: Currency,
    /// Present-value multiplier for the payoff horizon, finite and
    /// non-negative. Scalar only: the engine multiplies every path by this
    /// single factor and does not apply a pathwise numeraire. Hull-White and
    /// LMM derivative pricing belongs in the valuations pathwise-numeraire
    /// pricers. Do not pass a curve discount factor on top of
    /// `lmm_numeraire`. Callers holding a flat continuously compounded rate
    /// and a year fraction should build the scalar with
    /// [`finstack_quant_core::cashflow::flat_discount_factor`].
    pub discount_factor: f64,
}

impl<R, P, D, F> Clone for McPricingInputs<'_, R, P, D, F> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R, P, D, F> Copy for McPricingInputs<'_, R, P, D, F> {}

/// Path-invariant inputs shared by every path of one run.
pub(crate) struct PathInputs<'a, P, D> {
    /// Process driving the simulated state.
    pub(crate) process: &'a P,
    /// Prepared discretization (see [`McEngine::prepare_run`]).
    pub(crate) disc: &'a D,
    /// State at time zero; its length equals `process.dim()`.
    pub(crate) initial_state: &'a [f64],
    /// Engine-applied shock correlation, if any.
    pub(crate) correlation: Option<&'a CorrelationFactor>,
    /// Currency of the payoff amounts.
    pub(crate) currency: Currency,
    /// Scalar present-value factor applied to every path.
    pub(crate) discount_factor: f64,
}

impl<P, D> Clone for PathInputs<'_, P, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P, D> Copy for PathInputs<'_, P, D> {}

/// Per-path scratch buffers and payoff accumulators reused across paths.
///
/// The antithetic buffers and second payoff exist only for antithetic runs.
pub(crate) struct PathScratch<F> {
    pub(super) state: Vec<f64>,
    pub(super) z: Vec<f64>,
    /// Independent shocks when the engine applies correlation; zero-length
    /// otherwise.
    pub(super) z_raw: Vec<f64>,
    pub(super) work: Vec<f64>,
    pub(super) state_anti: Vec<f64>,
    pub(super) z_anti: Vec<f64>,
    pub(super) work_anti: Vec<f64>,
    pub(super) payoff: F,
    pub(super) payoff_anti: Option<F>,
}

impl<F: Payoff> PathScratch<F> {
    /// Allocate scratch sized for `inputs.process` and `inputs.disc`.
    pub(crate) fn new<P, D>(inputs: PathInputs<'_, P, D>, payoff: &F, antithetic: bool) -> Self
    where
        P: StochasticProcess,
        D: Discretization<P>,
    {
        let dim = inputs.process.dim();
        let num_factors = inputs.process.num_factors();
        let work_size = inputs.disc.work_size(inputs.process);
        let anti = |n: usize| vec![0.0; if antithetic { n } else { 0 }];
        Self {
            state: vec![0.0; dim],
            z: vec![0.0; num_factors],
            z_raw: vec![
                0.0;
                if inputs.correlation.is_some() {
                    num_factors
                } else {
                    0
                }
            ],
            work: vec![0.0; work_size],
            state_anti: anti(dim),
            z_anti: anti(num_factors),
            work_anti: anti(work_size),
            payoff: payoff.clone(),
            payoff_anti: antithetic.then(|| payoff.clone()),
        }
    }

    /// Borrow the primary payoff together with the primary path buffers.
    fn primary(&mut self) -> (&mut F, PathBuffers<'_>) {
        (
            &mut self.payoff,
            PathBuffers {
                state: &mut self.state,
                z: &mut self.z,
                z_raw: &mut self.z_raw,
                work: &mut self.work,
            },
        )
    }
}

/// Where each path's random stream comes from.
enum RngSource<'a, R> {
    /// Splittable root: path `i` draws from `root.split(i)`.
    Split(&'a R),
    /// One non-splittable stream consumed path after path.
    Sequential(&'a mut R),
}

impl<R: RandomStream> RngSource<'_, R> {
    fn with_path_rng<T>(
        &mut self,
        path_id: usize,
        f: impl FnOnce(&mut R) -> Result<T>,
    ) -> Result<T> {
        match self {
            Self::Split(root) => {
                let mut path_rng = root.split(path_id as u64).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "RandomStream reports splitting support but split() returned None"
                            .to_string(),
                    )
                })?;
                f(&mut path_rng)
            }
            Self::Sequential(stream) => f(&mut **stream),
        }
    }
}
