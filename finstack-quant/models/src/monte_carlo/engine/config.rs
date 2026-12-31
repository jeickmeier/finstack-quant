//! Execution, configuration, and diagnostics for Monte Carlo pricing.
//!
use crate::capture::PathRequest;
use crate::monte_carlo::paths::ProcessParams;
use crate::monte_carlo::simulate::MAX_STORED_VALUES;
use finstack_quant_core::Result;
use finstack_quant_core::math::time_grid::TimeGrid;

/// Maximum number of Monte Carlo paths allowed per simulation run.
pub const MAX_NUM_PATHS: usize = 10_000_000;

/// Maximum number of paths that diagnostics capture may retain in memory.
///
/// Captured paths store each retained path point, its raw state vector and any
/// requested payoff snapshot. Keep this separate from [`MAX_NUM_PATHS`] so
/// production pricing can run many paths without accidentally retaining the
/// full simulation in memory.
pub const MAX_CAPTURED_PATHS: usize = crate::capture::CaptureBudget::MAX_PATHS;

/// Stores the runtime configuration for a Monte Carlo pricing run.
///
/// Construct with [`Self::new`] or [`Self::uniform`], then pass it to
/// [`McEngine`](super::McEngine). All time values are year fractions.
#[derive(Debug, Clone)]
pub struct McEngineConfig {
    /// Requested number of independent path estimators. Runtime validation
    /// requires `2..=MAX_NUM_PATHS` so the sample variance and confidence
    /// interval are defined. Antithetic pairs each count as one estimator.
    ///
    /// With [`Self::antithetic`] disabled this equals the number of simulated
    /// sample paths. With antithetic pairing enabled the engine runs
    /// `num_paths` iterations, each simulating a `(z, -z)` pair and recording
    /// the pair's mean as a single estimator, so the total simulated paths
    /// become `2 * num_paths`. The produced [`crate::monte_carlo::estimate::Estimate`]
    /// reports both counts: `num_paths` for the statistical sample size and
    /// `num_simulated_paths` for the raw simulation work.
    pub num_paths: usize,
    /// Time grid for discretization
    pub time_grid: TimeGrid,
    /// Use parallel execution (requires an RNG that supports deterministic
    /// stream splitting, e.g. `PhiloxRng`; rayon support is always compiled
    /// in).
    pub use_parallel: bool,
    /// Chunk size of the deterministic reduction tree. `None` selects a
    /// default that is a pure function of `num_paths` (never of the thread
    /// count); `Some(n)` uses exactly `n` paths per chunk.
    pub chunk_size: Option<usize>,
    /// Path capture configuration
    pub capture: Option<PathRequest>,
    /// Descriptive state layout and process parameters for diagnostics.
    pub process_params: Option<ProcessParams>,
    /// Original pricing seed, when the caller can identify the random stream.
    pub seed: Option<u64>,
    /// Contractual payment date supplied by the instrument for terminal cashflows.
    pub settlement_date: Option<time::Date>,
    /// Use antithetic variance reduction (pair `z` and `-z` per step).
    ///
    /// When enabled each of the `num_paths` iterations simulates a pair of
    /// antithetic paths, doubling the number of simulated sample paths while
    /// keeping the number of independent estimators equal to `num_paths`.
    pub antithetic: bool,
}

impl McEngineConfig {
    /// Create a fixed-budget configuration without path capture.
    ///
    /// # Arguments
    ///
    /// * `num_paths` - Requested independent path estimators in
    ///   `2..=MAX_NUM_PATHS`, validated when pricing. Each antithetic pair
    ///   contributes one estimator.
    /// * `time_grid` - Simulation grid in year fractions.
    /// * `use_parallel` - Use native worker threads. WASM requires false.
    /// * `antithetic` - Average two reflected trajectories per independent group.
    pub fn new(
        num_paths: usize,
        time_grid: TimeGrid,
        use_parallel: bool,
        antithetic: bool,
    ) -> Self {
        Self {
            num_paths,
            time_grid,
            use_parallel,
            chunk_size: None,
            capture: None,
            process_params: None,
            seed: None,
            settlement_date: None,
            antithetic,
        }
    }

    /// Create a configuration on a uniform time grid.
    ///
    /// # Arguments
    ///
    /// * `num_paths` - Requested independent path estimators in
    ///   `2..=MAX_NUM_PATHS`, validated when pricing.
    /// * `t_max` - Positive finite simulation horizon in years.
    /// * `num_steps` - Positive number of uniform time steps.
    /// * `use_parallel` - Use native worker threads. WASM requires false.
    /// * `antithetic` - Average two reflected trajectories per independent group.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid horizon, step count or grid
    /// requiring more than 512,000,000 bytes.
    pub fn uniform(
        num_paths: usize,
        t_max: f64,
        num_steps: usize,
        use_parallel: bool,
        antithetic: bool,
    ) -> Result<Self> {
        Self::check_grid_storage(num_steps, 0)?;
        Ok(Self::new(
            num_paths,
            TimeGrid::uniform(t_max, num_steps)?,
            use_parallel,
            antithetic,
        ))
    }

    /// Charge knots and interval lengths before allocating the uniform grid.
    /// While merging events, the base interval lengths are still live and
    /// every supplied time is reserved before sorting and deduplication.
    pub(in crate::monte_carlo) fn check_grid_storage(steps: usize, events: usize) -> Result<()> {
        let merged_steps = steps as u128 + events as u128;
        let base_intervals = if events == 0 { 0 } else { steps as u128 };
        if 2 * merged_steps + 1 + base_intervals > MAX_STORED_VALUES as u128 {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo grid storage exceeds the pricing budget".into(),
            ));
        }
        Ok(())
    }

    /// Install path-capture configuration.
    ///
    /// # Arguments
    ///
    /// * `request` - Physical trajectory selection and columns to retain.
    #[must_use]
    pub fn capture(mut self, request: PathRequest) -> Self {
        self.capture = Some(request);
        self
    }

    /// Resolve the built-in process description only when this valuation records paths.
    ///
    /// # Arguments
    ///
    /// * `process` - The configured process used for pricing. Call after setting
    ///   any explicit capture policy and before dispatching parallel work.
    #[must_use]
    pub fn with_process(
        mut self,
        process: &impl crate::monte_carlo::traits::ProcessMetadata,
    ) -> Self {
        if self.capture.is_some() || crate::capture::path_request().is_some() {
            self.process_params = Some(process.metadata());
        }
        self
    }

    /// Record model metadata for interpreting the raw state coordinates.
    ///
    /// # Arguments
    ///
    /// * `params` - Model name, inputs, optional correlation and coordinate labels.
    #[must_use]
    pub fn process_params(mut self, params: ProcessParams) -> Self {
        self.process_params = Some(params);
        self
    }

    /// Enable or disable parallel execution.
    ///
    /// # Arguments
    ///
    /// * `parallel` - True to distribute independent groups across native workers.
    ///   Parallel execution requires deterministic stream splitting.
    #[must_use]
    pub fn parallel(mut self, parallel: bool) -> Self {
        self.use_parallel = parallel;
        self
    }

    /// Set the parallel chunk size to exactly `size`.
    ///
    /// Leave unset (the default) to keep the engine's adaptive chunking. Runtime
    /// validation rejects `0`.
    ///
    /// # Arguments
    ///
    /// * `size` - Positive number of independent groups per reduction chunk.
    #[must_use]
    pub fn chunk_size(mut self, size: usize) -> Self {
        self.chunk_size = Some(size);
        self
    }

    /// Enable or disable antithetic path pairing.
    ///
    /// # Arguments
    ///
    /// * `enabled` - Whether the optional execution feature is enabled.
    #[must_use]
    pub fn antithetic(mut self, enabled: bool) -> Self {
        self.antithetic = enabled;
        self
    }
}
