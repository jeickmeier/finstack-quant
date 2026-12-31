//! Execution, configuration, and diagnostics for Monte Carlo pricing.

use super::config::{MAX_NUM_PATHS, McEngineConfig};
use super::simulation::{NoiseHook, PathBuffers, PathLoop, Trace, run_path_loop};
use crate::capture::{CapturedPath, PathRecorder, PricingCapture};
use crate::monte_carlo::estimate::IndependentEstimatorAccumulator;
use crate::monte_carlo::paths::ProcessParams;
use crate::monte_carlo::results::{MoneyEstimate, MonteCarloResult, RunMetadata};
use crate::monte_carlo::traits::{
    Discretization, Payoff, RandomStream, StochasticProcess, settlement_amount,
};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::linalg::{PsdFactor, factor_correlation_matrix};
use finstack_quant_core::math::stats::OnlineCovariance;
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

// Pricing IDs are local to the capture population. Philox IDs are
// contiguous across pilot and held-out groups.
pub(super) enum Stage<'a> {
    Plain(Option<&'a mut PathRecorder>),
    Pilot(usize),
    Controlled {
        pilot_groups: usize,
        recorder: Option<&'a mut PathRecorder>,
    },
}

/// One observation for statistics, retaining both legs for pathwise scores.
pub(crate) struct DiscountedGroup {
    pub(crate) price: f64,
    pub(crate) primary: Money,
    pub(crate) reflected: Option<Money>,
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
pub(crate) fn build_correlation_factor<P, D>(process: &P, disc: &D) -> Result<Option<PsdFactor>>
where
    P: StochasticProcess,
    D: Discretization<P>,
{
    let tolerance = process.correlation_tolerance();
    if disc.applies_correlation_internally() {
        if tolerance.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "correlation cannot be assigned to both scheme and engine".into(),
            ));
        }
        return Ok(None);
    }
    match (process.factor_correlation(), tolerance) {
        (None, None) => Ok(None),
        (Some(matrix), Some(tol)) => Ok(Some(factor_correlation_matrix(
            &matrix,
            process.num_factors(),
            tol,
        )?)),
        _ => Err(finstack_quant_core::Error::Validation(
            "engine correlation and pivot_tolerance must be supplied together".into(),
        )),
    }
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

pub(super) fn validate_discounted_payoff(
    path_id: usize,
    payoff_value: Money,
    currency: Currency,
    discount_factor: rust_decimal::Decimal,
) -> Result<Money> {
    settlement_amount(payoff_value, currency)?;
    payoff_value.checked_mul(discount_factor).map_err(|error| {
        finstack_quant_core::Error::Validation(format!(
            "invalid discounted payoff on path {path_id}: {error}"
        ))
    })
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
        chunk_storage_bytes::<IndependentEstimatorAccumulator>(
            num_paths,
            chunk_size,
            use_parallel,
            capture_bytes,
        )
    }

    /// Bind uniform slots to the immutable contract before any path events.
    pub(crate) fn uniform_plan(&self, payoff: &impl Payoff) -> Vec<bool> {
        (0..=self.config.time_grid.get_num_steps())
            .map(|step| payoff.needs_uniform_at(step))
            .collect()
    }

    /// Check fixed preparation storage, live worker buffers and draw counts
    /// before preparation can allocate an interval table or a path is drawn.
    pub(crate) fn check_stepper_budget<P: StochasticProcess, D: Discretization<P>>(
        process: &P,
        disc: &D,
        steps: usize,
        groups: usize,
        paired: bool,
        parallel: bool,
        uniforms: usize,
    ) -> Result<()> {
        let overflow = || {
            finstack_quant_core::Error::Validation(
                "Monte Carlo preparation, workspace or draw budget exceeded".into(),
            )
        };
        let factors = process.num_factors();
        #[cfg(not(target_arch = "wasm32"))]
        let workers = if parallel {
            rayon::current_num_threads().min(groups)
        } else {
            1
        };
        #[cfg(target_arch = "wasm32")]
        let workers = if parallel {
            return Err(finstack_quant_core::Error::Validation(
                "parallel execution is unavailable on WASM".into(),
            ));
        } else {
            1
        };
        let scratch = (process.dim() as u128 + disc.work_size(process) as u128 + factors as u128)
            * (1 + u128::from(paired))
            + factors as u128 * u128::from(process.correlation_tolerance().is_some());
        let table = disc.preparation_bytes(process, steps);
        let normals = steps.checked_mul(factors).ok_or_else(overflow)?;
        normals
            .div_ceil(2)
            .checked_mul(2)
            .and_then(|n| n.checked_add(uniforms))
            .and_then(|n| n.checked_mul(groups))
            .ok_or_else(overflow)?;
        if factors == 0
            || table > MAX_WORKSPACE_BYTES
            || scratch.saturating_mul(workers as u128)
                > (MAX_WORKSPACE_BYTES / size_of::<f64>()) as u128
        {
            return Err(overflow());
        }
        Ok(())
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
        if disc.scheme_id() == "euler" && !process.coordinatewise_euler() {
            return Err(finstack_quant_core::Error::Validation(
                "Euler requires a coordinatewise diffusion".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn validate_runtime<P>(
        &self,
        process: &P,
        initial_state: &[f64],
        discount_factor: f64,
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

        if self.config.time_grid.get_num_steps() == 0 {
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

        process.validate_initial_state(initial_state)?;
        if process.num_factors() == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "process must have at least one innovation".into(),
            ));
        }

        if !discount_factor.is_finite() || discount_factor <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "discount_factor must be finite and positive".to_string(),
            ));
        }

        process.validate_time_grid(&self.config.time_grid)?;
        if let Some(params) = &self.config.process_params {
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
        if self
            .config
            .seed
            .zip(rng.root_seed())
            .is_some_and(|(specified, actual)| specified != actual)
        {
            return Err(finstack_quant_core::Error::Validation(
                "pricing seed conflicts with the root stream".into(),
            ));
        }
        if !rng.supports_splitting() {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo requires a splittable RNG for every estimator".into(),
            ));
        }
        if cfg!(target_arch = "wasm32") && self.config.use_parallel {
            return Err(finstack_quant_core::Error::Validation(
                "parallel Monte Carlo execution is unavailable on WASM".into(),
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
    /// * `discount_factor` is not finite or is nonpositive
    /// * the RNG cannot split or WASM is asked for parallel pricing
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
    /// let rng = PhiloxRng::with_stream(11, 0);
    /// let process = finstack_quant_models::monte_carlo::process::gbm::GbmParams::new(0.03, 0.01, 0.20).map(GbmProcess::new).unwrap();
    /// let engine = McEngine::new(
    ///     McEngineConfig::uniform(1_000, 1.0, 252, true, false)
    ///         .expect("valid Monte Carlo configuration")
    ///         .capture(PathRequest::sample(20, 17))
    ///         .with_process(&process),
    /// );
    /// let disc = ExactGbm::new();
    /// let payoff = European::new(OptionType::Call, 100.0, 1.0, 252).expect("valid payoff");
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
            num_steps = self.config.time_grid.get_num_steps(),
            parallel = self.config.use_parallel,
            antithetic = self.config.antithetic,
            chunk_size = ?self.config.chunk_size,
        )
        .entered();

        let prepared = self.prepare(&inputs)?;
        let mut recorder = self.recorder(
            inputs.currency,
            inputs.discount_factor,
            inputs.process.dim(),
            None,
            inputs.payoff,
            inputs.rng.root_seed(),
        )?;
        let acc = self.run_loops(
            inputs,
            &prepared,
            Stage::Plain(recorder.as_mut()),
            || IndependentEstimatorAccumulator::new(self.config.antithetic),
            |acc: &mut IndependentEstimatorAccumulator, _, _, price| {
                acc.observe_unit_mean(price.price)?;
                Ok([None; 2])
            },
            IndependentEstimatorAccumulator::merge,
        )?;
        let estimate = acc.finish_estimate()?;
        tracing::debug!(
            mean = estimate.mean,
            stderr = estimate.stderr,
            num_paths = estimate.num_paths,
            "mc_price completed"
        );
        self.finish_result(
            MoneyEstimate::from_estimate(estimate, inputs.currency)?,
            recorder,
            inputs.rng.root_seed(),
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
        let prepared = self.prepare(&inputs)?;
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
            inputs.rng.root_seed(),
        )?;
        let discount_decimal =
            finstack_quant_core::decimal::f64_to_decimal(inputs.discount_factor)?;
        let moments = self.run_loops(
            inputs,
            &prepared,
            Stage::Plain(recorder.as_mut()),
            OnlineCovariance::new,
            |moments: &mut OnlineCovariance, payoff, id, target| {
                let amount = control_value(&payoff.payoff, inputs.currency)?;
                let control =
                    validate_discounted_payoff(id, amount, inputs.currency, discount_decimal)?;
                moments.update(target.price, control.amount())?;
                Ok([Some(control.amount()), None])
            },
            OnlineCovariance::merge,
        )?;
        Ok((moments, self.finish_capture(recorder)))
    }

    fn parallel_execution(&self) -> bool {
        self.config.use_parallel && !cfg!(target_arch = "wasm32") && !crate::capture::streaming()
    }

    fn run_metadata(&self, stream_seed: Option<u64>) -> RunMetadata {
        RunMetadata {
            seed: stream_seed.or(self.config.seed),
            times: self.config.time_grid.get_times().to_vec(),
            use_parallel: self.parallel_execution(),
            antithetic: self.config.antithetic,
            chunk_size: self.effective_chunk_size(),
            num_steps: self.config.time_grid.get_num_steps(),
        }
    }

    pub(crate) fn recorder(
        &self,
        currency: Currency,
        discount_factor: f64,
        dim: usize,
        points_per_replicate: Option<usize>,
        payoff: &impl Payoff,
        stream_seed: Option<u64>,
    ) -> Result<Option<PathRecorder>> {
        let Some(request) = self.config.capture.or_else(crate::capture::path_request) else {
            return Ok(None);
        };
        let run = self.run_metadata(stream_seed);
        let count = self.config.num_paths * if run.antithetic { 2 } else { 1 };
        let bytes = request.storage_bytes_for_run(
            count,
            run.num_steps,
            dim,
            run.use_parallel,
            run.antithetic,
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
        let chunk_size = run.chunk_size;
        let parallel = run.use_parallel;
        dataset.run = Some(run);
        dataset.points_per_replicate = points_per_replicate;
        Self::pricing_storage_bytes(
            self.config.num_paths,
            chunk_size,
            parallel,
            recorder.storage_with_header(bytes)?,
        )?;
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
        stream_seed: Option<u64>,
    ) -> Result<MonteCarloResult> {
        let mut result =
            MonteCarloResult::new(estimate).with_run_metadata(self.run_metadata(stream_seed));
        result.capture = self.finish_capture(recorder);
        result.validate()?;
        Ok(result)
    }

    /// Validate a run, then prepare the scheme and correlation factor its paths share.
    ///
    /// Hoists per-run, path-independent scheme constants out of the per-step
    /// hot path (e.g. exp(-κΔt) in exact rate / QE variance schemes). The
    /// prepared copy is shared read-only by every path (it is `Sync`).
    pub(crate) fn prepare<R, P, D, F>(
        &self,
        run: &McPricingInputs<'_, R, P, D, F>,
    ) -> Result<(D, Option<PsdFactor>)>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P> + Clone,
        F: Payoff,
    {
        let grid = &self.config.time_grid;
        self.validate_rng(run.rng)?;
        self.validate_runtime(run.process, run.initial_state, run.discount_factor)?;
        Self::validate_scheme_pairing(run.process, run.disc)?;
        let steps = grid.get_num_steps();
        let uniforms = if run.payoff.needs_uniform_random() {
            (0..=steps)
                .filter(|&i| run.payoff.needs_uniform_at(i))
                .count()
        } else {
            0
        };
        Self::check_stepper_budget(
            run.process,
            run.disc,
            steps,
            self.config.num_paths,
            self.config.antithetic,
            self.parallel_execution(),
            uniforms,
        )?;
        run.disc.validate_grid(run.process, grid)?;
        run.payoff.validate_events(grid)?;
        run.payoff
            .validate_settlement(run.currency, run.discount_factor)?;
        let mut disc = run.disc.clone();
        disc.prepare(run.process, grid);
        let correlation = build_correlation_factor(run.process, &disc)?;
        Ok((disc, correlation))
    }

    /// Simulate a valuation group using a caller-supplied stream, including Sobol points.
    pub(crate) fn simulate_discounted<R, P, D, F>(
        &self,
        rng: &mut R,
        inputs: PathInputs<'_, P, D>,
        scratch: &mut PathScratch<F>,
        path_id: usize,
        recorder: Option<&mut PathRecorder>,
    ) -> Result<f64>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P>,
        F: Payoff,
    {
        let points = recorder
            .as_ref()
            .and_then(|r| r.get_dataset().points_per_replicate);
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
            sink.record(legs, &values, [None; 2], points);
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
            let discount = |amount| {
                validate_discounted_payoff(
                    path_id,
                    amount,
                    inputs.currency,
                    inputs.discount_decimal,
                )
            };
            let primary = discount(primary)?;
            let reflected = discount(reflected?)?;
            let price = primary.amount().midpoint(reflected.amount());
            if price == 0.0 && primary.amount_decimal() != -reflected.amount_decimal() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "unrepresentable paired midpoint on path {path_id}"
                )));
            }
            return Ok(DiscountedGroup {
                price,
                primary,
                reflected: Some(reflected),
            });
        }
        let (payoff, buffers) = s.primary();
        let path = PathLoop {
            time_grid: &self.config.time_grid,
            process: inputs.process,
            disc: inputs.disc,
            initial_state: inputs.initial_state,
            uniform_plan: Some(inputs.uniform_plan),
            hook: NoiseHook::Correlation(inputs.correlation),
            currency: inputs.currency,
        };
        let amount = run_path_loop(rng, &path, payoff, buffers, primary_trace)?;
        let price =
            validate_discounted_payoff(path_id, amount, inputs.currency, inputs.discount_decimal)?;
        Ok(DiscountedGroup {
            price: price.amount(),
            primary: price,
            reflected: None,
        })
    }

    /// Keep the same ordered chunk reductions for plain and controlled payoffs.
    pub(super) fn run_loops<R, P, D, F, A>(
        &self,
        run: McPricingInputs<'_, R, P, D, F>,
        (disc, correlation): &(D, Option<PsdFactor>),
        stage: Stage<'_>,
        init: impl Fn() -> A + Sync,
        observe: impl Fn(&mut A, &PathScratch<F>, usize, &DiscountedGroup) -> Result<[Option<f64>; 2]>
        + Sync,
        merge: fn(&mut A, &A) -> Result<()>,
    ) -> Result<A>
    where
        R: RandomStream,
        P: StochasticProcess,
        D: Discretization<P> + Clone,
        F: Payoff,
        A: Send,
    {
        let (groups, offset, mut recorder, shifted) = match stage {
            Stage::Plain(recorder) => (self.config.num_paths, 0, recorder, false),
            Stage::Pilot(groups) => (groups, 0, None, true),
            Stage::Controlled {
                pilot_groups,
                recorder,
            } => (self.config.num_paths, pilot_groups, recorder, true),
        };
        let parallel = self.parallel_execution();
        let chunk_size = self.effective_chunk_size();
        let capture_bytes = recorder.as_ref().map_or(Ok(0), |rec| {
            let rows = rec.request().storage_bytes_for_run(
                groups * (1 + usize::from(self.config.antithetic)),
                self.config.time_grid.get_num_steps(),
                run.process.dim(),
                parallel,
                self.config.antithetic,
            )?;
            rec.storage_with_header(rows)
        })?;
        let workspace =
            chunk_storage_bytes::<A>(groups, chunk_size, parallel, capture_bytes)? - capture_bytes;
        let plan = self.uniform_plan(run.payoff);
        let inputs = PathInputs {
            uniform_plan: &plan,
            process: run.process,
            disc,
            initial_state: run.initial_state,
            correlation: correlation.as_ref(),
            currency: run.currency,
            discount_factor: run.discount_factor,
            discount_decimal: finstack_quant_core::decimal::f64_to_decimal(run.discount_factor)?,
        };
        let chunks = parallel_path_chunks(groups, chunk_size);
        let simulate = |range: Range<usize>,
                        scratch: &mut PathScratch<F>,
                        mut sink: Option<Sink<'_>>|
         -> Result<A> {
            let mut chunk = init();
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
                let mut rng = run.rng.split((offset + id) as u64).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "RandomStream split() returned None for estimator {id}"
                    ))
                })?;
                let values = self
                    .simulate_discounted_group(&mut rng, inputs, scratch, id, legs.as_mut())
                    .map_err(|error| {
                        finstack_quant_core::Error::Validation(format!("estimator {id}: {error}"))
                    })?;
                let control = observe(&mut chunk, scratch, id, &values)?;
                if let (Some(sink), Some(legs)) = (sink.as_mut(), legs) {
                    sink.record(legs, &values, control, None);
                }
            }
            Ok(chunk)
        };
        let mut combined = init();
        // Shifted statistics use the first group as a deterministic origin.
        // Finish its entire chunk before dispatch so recording and reduction
        // retain the same chunk boundaries and order on every target.
        let chunks = if shifted {
            let (first, rest) = chunks.split_first().ok_or_else(|| {
                finstack_quant_core::Error::Validation("empty shifted sample".into())
            })?;
            let mut scratch = PathScratch::new(inputs, run.payoff, self.config.antithetic);
            let first = simulate(
                first.clone(),
                &mut scratch,
                recorder.as_deref_mut().map(|r| Sink::Direct(r, workspace)),
            )?;
            merge(&mut combined, &first)?;
            rest
        } else {
            chunks.as_slice()
        };
        #[cfg(not(target_arch = "wasm32"))]
        if parallel {
            use rayon::prelude::*;
            let Some(recorder) = recorder else {
                // Keep the ordinary chunk table as compact as before capture.
                // The pricing loop, split streams and merge order are shared.
                let results: Vec<Result<A>> = chunks
                    .par_iter()
                    .cloned()
                    .map(|range| {
                        let mut scratch =
                            PathScratch::new(inputs, run.payoff, self.config.antithetic);
                        simulate(range, &mut scratch, None)
                    })
                    .collect();
                for chunk in results {
                    merge(&mut combined, &chunk?)?;
                }
                return Ok(combined);
            };
            // Charge the entire worker header allocation up front. Every live
            // leg then reserves its own variable buffers against the same pool.
            let legs = if self.config.antithetic { 2 } else { 1 };
            let total = groups * legs;
            // A shifted run has already delivered the initial chunk. Its
            // paths occupy recorder storage and need no worker headers.
            let count = recorder
                .request()
                .retained_count(total)?
                .saturating_sub(recorder.get_dataset().paths.len());
            let remaining = AtomicUsize::new(
                recorder
                    .remaining_bytes()
                    .saturating_sub(workspace)
                    .saturating_sub(count.saturating_mul(size_of::<CapturedPath>())),
            );
            let results: Vec<Result<(A, Batch)>> = chunks
                .par_iter()
                .cloned()
                .map(|range| {
                    let mut scratch = PathScratch::new(inputs, run.payoff, self.config.antithetic);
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
                    let chunk = simulate(range, &mut scratch, sink)?;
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

        let mut scratch = PathScratch::new(inputs, run.payoff, self.config.antithetic);
        for range in chunks {
            let chunk = simulate(
                range.clone(),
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
        let knots = config.time_grid.get_times().len();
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
        controls: [Option<f64>; 2],
        points: Option<usize>,
    ) {
        for ((trace, pv), control) in legs
            .into_iter()
            .zip([Some(values.primary), values.reflected])
            .zip(controls)
        {
            let (Some(mut trace), Some(pv)) = (trace, pv) else {
                continue;
            };
            trace.path.pv = pv.amount();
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
    /// (e.g. `PhiloxRng`) gives path `i` the substream `rng.split(i)` in both execution modes.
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
    /// pricers. Do not pass a curve discount factor on top of a pathwise
    /// numeraire. Callers holding a flat continuously compounded rate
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
    pub(crate) uniform_plan: &'a [bool],
    /// Process driving the simulated state.
    pub(crate) process: &'a P,
    /// Prepared discretization (see [`McEngine::prepare`]).
    pub(crate) disc: &'a D,
    /// State at time zero; its length equals `process.dim()`.
    pub(crate) initial_state: &'a [f64],
    /// Engine-applied shock correlation, if any.
    pub(crate) correlation: Option<&'a PsdFactor>,
    /// Currency of the payoff amounts.
    pub(crate) currency: Currency,
    /// Scalar present-value factor applied to every path.
    pub(crate) discount_factor: f64,
    pub(crate) discount_decimal: rust_decimal::Decimal,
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
