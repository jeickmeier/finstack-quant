//! Configuration and validation for [`PathDependentPricer`](super::PathDependentPricer).

use super::super::super::engine::McEngineConfig;
use crate::capture::PathRequest;
use finstack_quant_core::Result;
use finstack_quant_core::math::random::MAX_SOBOL_DIMENSION;
use finstack_quant_core::math::time_grid::TimeGrid;

/// Domain-separation salt for the per-path auxiliary-uniform Philox streams
/// used alongside Sobol asset normals. Keeps the auxiliary key space disjoint
/// from any other component keyed on the same user seed.
pub(super) const SOBOL_AUX_DOMAIN_SALT: u64 = 0x5350_4448_5F41_5558; // "SPDH_AUX"

/// Domain-separation salt for Sobol prefix hash digit permutations.
pub(super) const SOBOL_SCRAMBLE_DOMAIN_SALT: u64 = 0x534F_424F_4C53_4352; // "SOBOLSCR"

/// Assignment of a Sobol point to exact GBM increments.
#[derive(
    Debug, Copy, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SobolConstruction {
    /// Use one normal coordinate per positive interval in calendar order.
    Chronological,
    /// Use the terminal increment first, then split at depth-first index midpoints.
    BrownianBridge,
}

finstack_quant_core::wire_fields! {
    /// Serial, unpaired Sobol integration with complete equal-size blocks.
    #[derive(Debug, Copy, Clone, PartialEq, Eq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct SobolProfile {
        /// Root seed, a decimal u64 string on the wire, including zero.
        #[schemars(with = "finstack_quant_core::wire::SeedWire")]
        #[serde(with = "finstack_quant_core::wire::seed")]
        pub seed: u64,
        /// Number of separately permuted blocks, between 2 and 16 inclusive.
        #[schemars(range(min = 2, max = 16))]
        pub replicates: usize,
        /// Number of points starting at zero in each block. Must be a power of two.
        #[schemars(range(min = 1, max = 4194304))]
        pub points_per_replicate: usize,
        /// Chronological increments or a terminal-first Brownian bridge.
        pub construction: SobolConstruction,
    }

    #[serde(remote = "SobolProfile", deny_unknown_fields)]
    struct SobolProfileWire;
}

impl SobolProfile {
    /// Validate the equal-block design and return the total trajectory count.
    ///
    /// # Errors
    ///
    /// Returns a validation error for incomplete dyadic blocks, invalid counts,
    /// or more than ten million simulated trajectories.
    pub fn total_points(&self) -> Result<usize> {
        if !(2..=16).contains(&self.replicates)
            || !self.points_per_replicate.is_power_of_two()
            || self.points_per_replicate as u64 > finstack_quant_core::math::random::SOBOL_PERIOD
        {
            return Err(finstack_quant_core::Error::Validation(
                "Sobol requires 2..=16 replicates and a positive power of two points per replicate"
                    .into(),
            ));
        }
        self.replicates
            .checked_mul(self.points_per_replicate)
            .filter(|n| *n <= crate::monte_carlo::engine::MAX_NUM_PATHS)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "Sobol total points must not exceed 10000000".into(),
                )
            })
    }
}

impl serde::Serialize for SobolProfile {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.total_points().map_err(serde::ser::Error::custom)?;
        SobolProfileWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for SobolProfile {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let profile = SobolProfileWire::deserialize(deserializer)?;
        profile.total_points().map_err(serde::de::Error::custom)?;
        Ok(profile)
    }
}

/// Configuration for path-dependent option pricing.
#[derive(Debug, Clone)]
pub struct PathDependentPricerConfig {
    /// Independent Monte Carlo estimators; at least two are required. With
    /// antithetic sampling each estimator averages two physical paths. For
    /// Sobol sampling this is the total point budget across separately seeded scrambles.
    pub num_paths: usize,
    /// Random seed
    pub seed: u64,
    /// Use parallel execution
    pub use_parallel: bool,
    /// Chunk size for parallel execution
    pub chunk_size: usize,
    /// Path capture configuration
    pub capture: Option<PathRequest>,
    /// Steps per year for time discretization (default: 252.0)
    pub steps_per_year: f64,
    /// Minimum number of steps regardless of maturity (default: 8)
    pub min_steps: usize,
    /// Explicit equal-block Sobol design. None selects Philox sampling.
    pub sobol: Option<SobolProfile>,
    /// Enable antithetic variates (default: false)
    pub antithetic: bool,
}

impl Default for PathDependentPricerConfig {
    fn default() -> Self {
        let defaults = &crate::monte_carlo::generated_defaults::PATH_DEPENDENT_PRICER_DEFAULTS;
        Self {
            num_paths: defaults.num_paths,
            seed: defaults.seed,
            use_parallel: defaults.use_parallel,
            chunk_size: defaults.chunk_size,
            capture: None,
            steps_per_year: defaults.steps_per_year,
            min_steps: defaults.min_steps,
            sobol: None,
            antithetic: defaults.antithetic,
        }
    }
}

impl PathDependentPricerConfig {
    /// Create a Philox run with the registry seed and execution settings.
    ///
    /// # Arguments
    ///
    /// * `num_paths` - Independent observations, 2 through 10,000,000.
    ///   Each antithetic pair contributes one observation.
    pub fn new(num_paths: usize) -> Self {
        Self {
            num_paths,
            ..Default::default()
        }
    }

    /// Set the effective seed for Philox sampling.
    ///
    /// # Arguments
    ///
    /// * `seed` - Root stream key, including zero. Must match any explicit Sobol profile.
    #[must_use]
    pub fn with_seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// Configure parallel Philox execution.
    ///
    /// # Arguments
    ///
    /// * `parallel` - Request threaded reduction. Sobol requires serial execution.
    #[must_use]
    pub fn with_parallel(mut self, parallel: bool) -> Self {
        self.use_parallel = parallel;
        self
    }

    /// Configure a serial, unpaired run from an explicit Sobol profile.
    ///
    /// # Arguments
    ///
    /// * `profile` - Root seed, construction, replicate count and dyadic block size.
    ///
    /// # Errors
    ///
    /// Rejects inadmissible block shapes and trajectory counts.
    pub fn sobol(profile: SobolProfile) -> Result<Self> {
        Ok(Self {
            num_paths: profile.total_points()?,
            seed: profile.seed,
            use_parallel: false,
            antithetic: false,
            sobol: Some(profile),
            ..Self::default()
        })
    }

    /// Configure antithetic pairing for Philox sampling.
    ///
    /// # Arguments
    ///
    /// * `antithetic` - Average each path and its reflected partner. Must be false with Sobol.
    #[must_use]
    pub fn with_antithetic(mut self, antithetic: bool) -> Self {
        self.antithetic = antithetic;
        self
    }

    /// Build a time grid from the configuration's step density and required event times.
    ///
    /// # Arguments
    ///
    /// * `time_to_maturity` - Simulation horizon in years from the valuation
    ///   date; must be positive and finite.
    /// * `required_times` - Event times in years (fixings, observations,
    ///   exercise dates) in `[0, time_to_maturity]` merged into the uniform
    ///   grid as exact knots, so the result may be non-uniform.
    ///
    /// # Errors
    ///
    /// Returns an error when the horizon is invalid, grid construction would
    /// exceed 512,000,000 bytes or the merged grid fails validation.
    pub fn build_time_grid(
        &self,
        time_to_maturity: f64,
        required_times: &[f64],
    ) -> Result<TimeGrid> {
        if !self.steps_per_year.is_finite() || self.steps_per_year <= 0.0 || self.min_steps == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "MC grid step density and minimum count must be positive".into(),
            ));
        }
        let steps = (time_to_maturity * self.steps_per_year).round();
        if !steps.is_finite() || steps >= usize::MAX as f64 || time_to_maturity <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "MC grid horizon or step count is outside the supported range".into(),
            ));
        }
        let steps = self.min_steps.max(steps as usize);
        self.check_sobol_dimension(steps, 1)?;
        McEngineConfig::check_grid_storage(steps, required_times.len())?;
        let grid = TimeGrid::uniform_with_required_times(time_to_maturity, steps, required_times)?;
        self.check_sobol_dimension(grid.num_steps(), 1)?;
        Ok(grid)
    }

    pub(super) fn check_sobol_dimension(&self, steps: usize, num_factors: usize) -> Result<()> {
        if self.sobol.is_some() && (num_factors != 1 || !(1..=MAX_SOBOL_DIMENSION).contains(&steps))
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Sobol dimension {steps} is unsupported (maximum {MAX_SOBOL_DIMENSION}, one factor required)"
            )));
        }
        Ok(())
    }

    /// Translate this configuration into the engine configuration for one run.
    ///
    /// Path count, parallelism, chunk size, path capture and antithetic
    /// pairing are copied as configured. The caller supplies the grid and
    /// random stream. Only the dedicated Sobol pricer handles complete blocks.
    ///
    /// # Arguments
    ///
    /// * `time_grid` - Simulation times in years, starting at zero, typically
    ///   from [`Self::build_time_grid`]; moved into the returned configuration.
    pub fn engine_config(&self, time_grid: TimeGrid) -> McEngineConfig {
        McEngineConfig {
            num_paths: self.num_paths,
            time_grid,
            use_parallel: self.use_parallel,
            chunk_size: Some(self.chunk_size),
            capture: self.capture,
            process_params: None,
            seed: Some(self.seed),
            settlement_date: None,
            antithetic: self.antithetic,
        }
    }

    /// Validate the configuration eagerly, before any path is simulated.
    ///
    /// Surface configuration mistakes at builder time rather than at
    /// `price()` time, where the failure is more expensive to debug. The
    /// pricer also calls this internally so callers who skip the explicit
    /// `validate()` step still receive the same diagnostics.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when:
    ///
    /// - `num_paths` is outside `2..=10_000_000` independent estimators,
    /// - `chunk_size == 0`,
    /// - Sobol with parallel or antithetic sampling, an inadmissible profile,
    ///   or a conflicting total point budget or seed,
    /// - `steps_per_year` is non-positive or non-finite,
    /// - the retained trajectory count exceeds the capture limit or is invalid.
    pub fn validate(&self) -> Result<()> {
        crate::monte_carlo::convenience::validate_estimator_count(self.num_paths)?;
        if self.chunk_size == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "PathDependentPricerConfig: chunk_size must be greater than zero".to_string(),
            ));
        }
        if !(self.steps_per_year.is_finite() && self.steps_per_year > 0.0) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "PathDependentPricerConfig: steps_per_year must be finite and positive, got {}",
                self.steps_per_year
            )));
        }
        if let Some(profile) = self.sobol {
            if self.use_parallel || self.antithetic {
                return Err(finstack_quant_core::Error::Validation(
                    "Sobol requires serial execution without antithetic variates".into(),
                ));
            }
            if self.num_paths != profile.total_points()? || self.seed != profile.seed {
                return Err(finstack_quant_core::Error::Validation(
                    "Sobol profile conflicts with num_paths or seed".into(),
                ));
            }
        }
        if let Some(request) = &self.capture {
            request.retained_count(self.num_paths * (1 + usize::from(self.antithetic)))?;
        }
        Ok(())
    }
}
