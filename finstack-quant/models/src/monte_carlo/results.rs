//! Pricing-side Monte Carlo result types with explicit currency tags.
//!
//! This module wraps the numeric estimates from [`crate::monte_carlo::estimate`] into
//! currency-aware result types for pricing APIs. All amounts here refer to
//! discounted path values unless a field explicitly says otherwise.

use crate::monte_carlo::paths::PathDataset;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use serde::{Deserialize, Serialize};

use super::pricer::path_dependent::SobolProfile;

/// Statistical unit of a monetary Monte Carlo estimate.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Sampling {
    /// Independent pseudorandom trajectories.
    Independent,
    /// Each independent observation averages an antithetic pair.
    Antithetic,
    /// Known value with no pricing observations or sampling uncertainty.
    Deterministic,
    /// Deterministically permuted Sobol blocks, without inferential error bars.
    Sobol {
        /// Complete replay profile with root seed and block shape.
        profile: SobolProfile,
        /// Actual grid knots in years from time zero to maturity.
        #[schemars(length(min = 2, max = 41))]
        times: Vec<f64>,
        /// Whether evaluation used worker threads. Always false for Sobol.
        #[schemars(extend("const" = false))]
        use_parallel: bool,
        /// Sample standard deviation across equal block means in price units.
        #[schemars(range(min = 0.0))]
        replicate_std_dev: f64,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(
    remote = "Sampling",
    tag = "type",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum SamplingWire {
    Independent,
    Antithetic,
    Deterministic,
    Sobol {
        profile: SobolProfile,
        times: Vec<f64>,
        use_parallel: bool,
        replicate_std_dev: f64,
    },
}

impl Sampling {
    fn validate(&self) -> finstack_quant_core::Result<()> {
        if let Self::Sobol {
            profile,
            times,
            use_parallel,
            replicate_std_dev,
        } = self
        {
            profile.total_points()?;
            if *use_parallel
                || !(2..=41).contains(&times.len())
                || times.first() != Some(&0.0)
                || times.windows(2).any(|p| !p[1].is_finite() || p[1] <= p[0])
                || !replicate_std_dev.is_finite()
                || *replicate_std_dev < 0.0
            {
                return Err(finstack_quant_core::Error::Validation(
                    "invalid Sobol grid, execution mode or replicate spread".into(),
                ));
            }
        }
        Ok(())
    }
}

impl Serialize for Sampling {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        SamplingWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for Sampling {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = SamplingWire::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

finstack_quant_core::wire_fields! {
    /// Discounted Monte Carlo estimate tagged with a currency.
    ///
    /// The engine computes these values from discounted path outcomes. `mean` and
    /// `ci_95` are stored as [`Money`], while the auxiliary statistics remain raw
    /// `f64` values in the same currency unit as `mean.amount()`.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    #[schemars(extend("required" = ["sampling", "mean", "stderr", "ci_95", "num_paths", "num_simulated_paths"]))]
    pub struct MoneyEstimate {
        /// Sampling design governing counts and uncertainty availability.
        pub sampling: Sampling,
        /// Discounted mean present value.
        pub mean: Money,
        /// Standard error of the discounted mean in price units, when inferable.
        #[serde(deserialize_with = "Option::<f64>::deserialize")]
        pub stderr: Option<f64>,
        /// 95% confidence interval, absent for deterministic or Sobol pricing.
        #[serde(deserialize_with = "Option::<(Money, Money)>::deserialize")]
        pub ci_95: Option<(Money, Money)>,
        /// Independent estimator groups, or the number of equally sized Sobol blocks.
        ///
        /// See [`crate::monte_carlo::estimate::Estimate::num_paths`] for the full semantics,
        /// including how antithetic variates split simulated work across
        /// estimators.
        pub num_paths: usize,
        /// Total number of simulated sample paths driving the estimator.
        ///
        /// See [`crate::monte_carlo::estimate::Estimate::num_simulated_paths`]. Equal to
        /// `num_paths` without variance reduction, or `2 * num_paths` with
        /// antithetic variates. Sobol counts all points. Policy training is separate.
        pub num_simulated_paths: usize,
        /// Optional sample standard deviation of independent discounted estimates
        /// (pair averages when antithetic sampling is enabled).
        pub std_dev: Option<f64>,
        /// Optional median of captured discounted path values.
        ///
        /// This is populated only when captured-path diagnostics are available.
        pub median: Option<f64>,
        /// Optional 25th percentile of captured discounted path values.
        pub percentile_25: Option<f64>,
        /// Optional 75th percentile of captured discounted path values.
        pub percentile_75: Option<f64>,
        /// Optional minimum of captured discounted path values.
        pub min: Option<f64>,
        /// Optional maximum of captured discounted path values.
        pub max: Option<f64>,
    }

    #[serde(remote = "MoneyEstimate", deny_unknown_fields)]
    struct MoneyEstimateWire;
}

impl MoneyEstimate {
    /// Convert a numeric estimate into a currency-aware pricing estimate.
    ///
    /// # Arguments
    ///
    /// * `estimate` - Numeric Monte Carlo estimate on discounted path values.
    /// * `currency` - Currency tag to attach to `mean` and `ci_95`.
    ///
    /// # Returns
    ///
    /// A [`MoneyEstimate`] whose raw `f64` diagnostics remain in the same
    /// currency unit as `mean.amount()`.
    pub fn from_estimate(
        estimate: crate::monte_carlo::estimate::Estimate,
        currency: Currency,
    ) -> finstack_quant_core::Result<Self> {
        estimate.validate()?;
        let result = Self {
            mean: Money::from_model_value(estimate.mean, currency)?,
            sampling: if estimate.num_paths > 0
                && estimate.num_paths.checked_mul(2) == Some(estimate.num_simulated_paths)
            {
                Sampling::Antithetic
            } else {
                Sampling::Independent
            },
            stderr: Some(estimate.stderr),
            ci_95: Some((
                Money::from_model_value(estimate.ci_95.0, currency)?,
                Money::from_model_value(estimate.ci_95.1, currency)?,
            )),
            num_paths: estimate.num_paths,
            num_simulated_paths: estimate.num_simulated_paths,
            std_dev: estimate.std_dev,
            median: estimate.median,
            percentile_25: estimate.percentile_25,
            percentile_75: estimate.percentile_75,
            min: estimate.min,
            max: estimate.max,
        };
        result.validate()?;
        Ok(result)
    }

    /// Return a known value without sampling observations or inferred uncertainty.
    ///
    /// # Arguments
    ///
    /// * `mean` - Exact discounted value in its reporting currency.
    pub fn deterministic(mean: Money) -> Self {
        Self {
            sampling: Sampling::Deterministic,
            mean,
            stderr: None,
            ci_95: None,
            num_paths: 0,
            num_simulated_paths: 0,
            std_dev: None,
            median: None,
            percentile_25: None,
            percentile_75: None,
            min: None,
            max: None,
        }
    }

    pub(crate) fn from_sobol(
        mean: Money,
        profile: SobolProfile,
        times: Vec<f64>,
        replicate_std_dev: f64,
    ) -> finstack_quant_core::Result<Self> {
        let result = Self {
            sampling: Sampling::Sobol {
                profile,
                times,
                use_parallel: false,
                replicate_std_dev,
            },
            num_paths: profile.replicates,
            num_simulated_paths: profile.total_points()?,
            ..Self::deterministic(mean)
        };
        result.validate()?;
        Ok(result)
    }

    /// Return the dimensionless standard error divided by the absolute mean.
    ///
    /// Unavailable for zero means, unresolved ratios and designs without a sampling error.
    pub fn relative_stderr(&self) -> Option<f64> {
        super::estimate::relative_stderr(self.mean.amount(), self.stderr?)
    }

    /// Check uncertainty availability, count semantics and Sobol replay data.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent pricing summaries and inadmissible block designs.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::Error;
        super::estimate::validate_distribution(
            self.num_paths,
            self.std_dev,
            self.stderr,
            [
                self.min,
                self.percentile_25,
                self.median,
                self.percentile_75,
                self.max,
            ],
        )?;
        self.sampling.validate()?;
        match &self.sampling {
            Sampling::Sobol { profile, .. } => {
                if self.num_paths != profile.replicates
                    || self.num_simulated_paths != profile.total_points()?
                    || self.stderr.is_some()
                    || self.ci_95.is_some()
                    || self.std_dev.is_some()
                {
                    return Err(Error::Validation(
                        "Sobol counts or uncertainty fields are inconsistent".into(),
                    ));
                }
            }
            Sampling::Deterministic => {
                if self.num_paths != 0
                    || self.num_simulated_paths != 0
                    || self.std_dev.is_some()
                    || self.stderr.is_some()
                    || self.ci_95.is_some()
                {
                    return Err(Error::Validation(
                        "deterministic estimates require zero pricing paths and no uncertainty"
                            .into(),
                    ));
                }
            }
            Sampling::Independent | Sampling::Antithetic => {
                let legs = if self.sampling == Sampling::Antithetic {
                    2
                } else {
                    1
                };
                if !(2..=super::engine::MAX_NUM_PATHS).contains(&self.num_paths)
                    || self.num_paths.checked_mul(legs) != Some(self.num_simulated_paths)
                    || !self.stderr.zip(self.ci_95).is_some_and(|(se, (lo, hi))| {
                        lo.currency() == self.mean.currency()
                            && hi.currency() == self.mean.currency()
                            && super::estimate::interval_is_resolved(
                                self.mean.amount_decimal(),
                                se,
                                (lo.amount_decimal(), hi.amount_decimal()),
                            )
                    })
                {
                    return Err(Error::Validation(
                        "inconsistent Monte Carlo path counts or confidence statistics".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

impl Serialize for MoneyEstimate {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        MoneyEstimateWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for MoneyEstimate {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = MoneyEstimateWire::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

impl std::fmt::Display for MoneyEstimate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.mean)?;
        if let (Some(stderr), Some((lo, hi))) = (self.stderr, self.ci_95) {
            write!(f, " ± {stderr:.6} [{lo}, {hi}]")?;
        }
        write!(f, " (n={})", self.num_paths)
    }
}

/// Reproducibility metadata stamped on a Monte Carlo pricing run.
///
/// Records the execution policy that produced an estimate so results are
/// auditable and replayable: the same `(seed, num_paths, num_steps,
/// chunk_size)` reproduces the run bit-for-bit regardless of thread count on
/// the same build target; cross-target bit identity is not promised (see the
/// determinism notes on [`crate::monte_carlo::engine::McEngine::price`]).
///
/// A run record must include `use_parallel`, `antithetic`, `chunk_size` and
/// `num_steps`. Only the seed may be unknown.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunMetadata {
    /// Root RNG seed, when the calling pricer derived the stream from one.
    ///
    /// `None` when the engine was driven by an externally constructed
    /// [`crate::monte_carlo::traits::RandomStream`] whose seed the engine cannot observe.
    #[serde(default)]
    #[serde(with = "finstack_quant_core::wire::optional_seed")]
    #[schemars(with = "Option<finstack_quant_core::wire::SeedWire>")]
    pub seed: Option<u64>,
    /// Whether the run used the parallel execution path.
    pub use_parallel: bool,
    /// Whether antithetic variates were enabled.
    pub antithetic: bool,
    /// Effective chunk size of the deterministic reduction tree.
    #[schemars(range(min = 1))]
    #[serde(deserialize_with = "positive_count")]
    pub chunk_size: usize,
    /// Number of time-grid steps.
    #[schemars(range(min = 1))]
    #[serde(deserialize_with = "positive_count")]
    pub num_steps: usize,
}

fn positive_count<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
    std::num::NonZeroUsize::deserialize(deserializer).map(std::num::NonZeroUsize::get)
}

finstack_quant_core::wire_fields! {
    /// Monte Carlo pricing result with optional captured paths.
    ///
    /// The estimate always reflects all simulated discounted path values used by the
    /// pricing run. When `paths` is present, it contains the captured subset only.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct MonteCarloResult {
        /// Discounted pricing estimate for the full simulation.
        pub estimate: MoneyEstimate,
        /// Optional captured-path subset for diagnostics and visualization.
        pub paths: Option<PathDataset>,
        /// Reproducibility metadata for the run (execution policy and seed).
        #[serde(default)]
        pub run: Option<RunMetadata>,
    }

    #[serde(remote = "MonteCarloResult", deny_unknown_fields)]
    struct MonteCarloResultWire;
}

impl Serialize for MonteCarloResult {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate_replay().map_err(serde::ser::Error::custom)?;
        MonteCarloResultWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for MonteCarloResult {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let result = MonteCarloResultWire::deserialize(deserializer)?;
        result.validate_replay().map_err(serde::de::Error::custom)?;
        Ok(result)
    }
}

impl MonteCarloResult {
    fn validate_replay(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::Error;

        if let Some(run) = &self.run {
            let matching = match &self.estimate.sampling {
                Sampling::Independent => !run.antithetic,
                Sampling::Antithetic => run.antithetic,
                Sampling::Deterministic => true,
                Sampling::Sobol { profile, times, .. } => {
                    !run.antithetic
                        && !run.use_parallel
                        && run.seed == Some(profile.seed)
                        && run.chunk_size == profile.points_per_replicate
                        && run.num_steps.checked_add(1) == Some(times.len())
                }
            };
            if !matching || run.chunk_size == 0 || run.num_steps == 0 {
                return Err(Error::Validation(
                    "Monte Carlo run metadata conflicts with the sampling design".into(),
                ));
            }
        }
        if let Some(paths) = &self.paths {
            // PathDataset validates IDs and the shared grid. Only the run
            // and sampling design can establish whether that grid is correct.
            let first = paths
                .paths
                .first()
                .ok_or_else(|| Error::Validation("empty capture".into()))?;
            let matches_sampling = match &self.estimate.sampling {
                Sampling::Antithetic | Sampling::Deterministic => false,
                Sampling::Independent => true,
                Sampling::Sobol { times, .. } => first
                    .points
                    .iter()
                    .map(|p| p.time.to_bits())
                    .eq(times.iter().map(|t| t.to_bits())),
            };
            if !matches_sampling
                || paths.num_paths_total != self.estimate.num_simulated_paths
                || self
                    .run
                    .as_ref()
                    .is_some_and(|run| run.num_steps.checked_add(1) != Some(first.points.len()))
            {
                return Err(Error::Validation(
                    "captured paths conflict with the run or sampling design".into(),
                ));
            }
        }
        Ok(())
    }

    /// Create a result that only contains the aggregate estimate.
    pub fn new(estimate: MoneyEstimate) -> Self {
        Self {
            estimate,
            paths: None,
            run: None,
        }
    }

    /// Create a result that includes captured-path diagnostics.
    pub fn with_paths(estimate: MoneyEstimate, paths: PathDataset) -> Self {
        Self {
            estimate,
            paths: Some(paths),
            run: None,
        }
    }

    /// Attach reproducibility metadata for the run.
    #[must_use]
    pub fn with_run_metadata(mut self, run: RunMetadata) -> Self {
        self.run = Some(run);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::estimate::Estimate;

    #[test]
    fn direct_serde_calls_enforce_estimate_and_replay_invariants() {
        use crate::monte_carlo::pricer::path_dependent::SobolConstruction;
        use serde::{Deserialize, Serialize};
        use serde_json::{json, value::Serializer};

        let numeric = Estimate::new(1.0, 0.0, (1.0, 1.0), 2);
        let mut wire = Estimate::serialize(&numeric, Serializer).unwrap();
        wire["num_paths"] = json!(1);
        assert!(Estimate::deserialize(wire).is_err());
        assert!(Estimate::serialize(&numeric.with_num_simulated_paths(3), Serializer).is_err());

        let mut profile = SobolProfile {
            seed: 7,
            construction: SobolConstruction::Chronological,
            replicates: 2,
            points_per_replicate: 4,
        };
        let mut estimate = MoneyEstimate::from_sobol(
            Money::from((2_i64, Currency::USD)),
            profile,
            vec![0.0, 1.0],
            0.0,
        )
        .unwrap();
        let mut wire = SobolProfile::serialize(&profile, Serializer).unwrap();
        wire["points_per_replicate"] = json!(3);
        assert!(SobolProfile::deserialize(wire).is_err());
        profile.points_per_replicate = 3;
        assert!(SobolProfile::serialize(&profile, Serializer).is_err());

        let mut design = estimate.sampling.clone();
        let mut wire = Sampling::serialize(&design, Serializer).unwrap();
        wire["use_parallel"] = json!(true);
        assert!(Sampling::deserialize(wire).is_err());
        if let Sampling::Sobol { use_parallel, .. } = &mut design {
            *use_parallel = true;
        }
        assert!(Sampling::serialize(&design, Serializer).is_err());

        let mut wire = MoneyEstimate::serialize(&estimate, Serializer).unwrap();
        wire["stderr"] = json!(0.0);
        assert!(MoneyEstimate::deserialize(wire).is_err());
        estimate.stderr = Some(0.0);
        assert!(MoneyEstimate::serialize(&estimate, Serializer).is_err());
        estimate.stderr = None;

        let mut result = MonteCarloResult::new(estimate).with_run_metadata(RunMetadata {
            seed: Some(7),
            use_parallel: false,
            antithetic: false,
            chunk_size: 4,
            num_steps: 1,
        });
        let mut wire = MonteCarloResult::serialize(&result, Serializer).unwrap();
        assert!(MonteCarloResult::deserialize(wire.clone()).is_ok());
        wire["run"]["seed"] = json!("8");
        assert!(MonteCarloResult::deserialize(wire).is_err());
        result.run.as_mut().unwrap().seed = Some(8);
        assert!(MonteCarloResult::serialize(&result, Serializer).is_err());
    }

    #[test]
    fn confidence_endpoints_must_resolve_in_stored_money_units() {
        // All three distinct binary64 amounts round to the same 28-place cash.
        let narrow = Estimate::new(1e-27, 1e-30, (9.98e-28, 1.002e-27), 100);
        assert!(MoneyEstimate::from_estimate(narrow, Currency::USD).is_err());
        let fixed = Estimate::new(1.0, 0.0, (1.0, 1.0), 100);
        let fixed = MoneyEstimate::from_estimate(fixed, Currency::USD).unwrap();
        let mut wire = serde_json::to_value(&fixed).unwrap();
        wire["stderr"] = serde_json::json!(0.01);
        assert!(serde_json::from_value::<MoneyEstimate>(wire).is_err());
        for (se, bounds) in [(0.0, (0.9, 1.1)), (0.1, (1.0, 1.1)), (0.1, (0.9, 1.0))] {
            let estimate = Estimate::new(1.0, se, bounds, 100);
            assert!(MoneyEstimate::from_estimate(estimate, Currency::USD).is_err());
        }
    }

    #[test]
    fn replay_fields_are_required_and_match_the_sampling_design() {
        use crate::monte_carlo::pricer::path_dependent::SobolConstruction;

        let profile = SobolProfile {
            seed: 8,
            construction: SobolConstruction::Chronological,
            replicates: 3,
            points_per_replicate: 4,
        };
        let estimate = MoneyEstimate::from_sobol(
            Money::from((2_i64, Currency::USD)),
            profile,
            vec![0.0, 1.0],
            0.0,
        )
        .unwrap();
        let run = RunMetadata {
            seed: Some(8),
            use_parallel: false,
            antithetic: false,
            chunk_size: 4,
            num_steps: 1,
        };
        let result = MonteCarloResult::new(estimate).with_run_metadata(run);
        let raw = serde_json::to_value(result).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(raw.clone()).is_ok());
        for key in ["chunk_size", "use_parallel", "antithetic", "num_steps"] {
            let mut bad = raw.clone();
            bad["run"].as_object_mut().unwrap().remove(key);
            assert!(serde_json::from_value::<MonteCarloResult>(bad).is_err());
        }
        for (key, replacement) in [
            ("seed", serde_json::json!("9")),
            ("chunk_size", serde_json::json!(8)),
            ("use_parallel", serde_json::json!(true)),
            ("antithetic", serde_json::json!(true)),
            ("num_steps", serde_json::json!(2)),
        ] {
            let mut bad = raw.clone();
            bad["run"][key] = replacement;
            assert!(serde_json::from_value::<MonteCarloResult>(bad).is_err());
        }

        let fixed = MoneyEstimate::deterministic(Money::from((1_i64, Currency::USD)));
        let absent = serde_json::to_value(MonteCarloResult::new(fixed)).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(absent).is_ok());
    }

    #[test]
    fn paired_run_restores_only_with_its_execution_flags() {
        let paired = Estimate::new(2.0, 1.0, (1.0, 3.0), 4).with_num_simulated_paths(8);
        let estimate = MoneyEstimate::from_estimate(paired, Currency::USD).unwrap();
        let result = MonteCarloResult::new(estimate).with_run_metadata(RunMetadata {
            seed: None,
            use_parallel: true,
            antithetic: true,
            chunk_size: 32,
            num_steps: 2,
        });
        let mut raw = serde_json::to_value(result).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(raw.clone()).is_ok());
        for key in ["num_steps", "chunk_size"] {
            let mut bad = raw.clone();
            bad["run"][key] = serde_json::json!(0);
            assert!(serde_json::from_value::<MonteCarloResult>(bad).is_err());
        }
        raw["run"]["antithetic"] = serde_json::json!(false);
        assert!(serde_json::from_value::<MonteCarloResult>(raw).is_err());
    }

    #[test]
    fn result_restoration_checks_physical_path_ids_against_the_sample_seed() {
        use crate::monte_carlo::engine::PathCaptureConfig;
        use crate::monte_carlo::paths::{
            PathPoint, PathSamplingMethod, ProcessParams, SimulatedPath,
        };

        let numeric = Estimate::new(2.0, 1.0, (1.0, 3.0), 8);
        let estimate = MoneyEstimate::from_estimate(numeric, Currency::USD).unwrap();
        let method = PathSamplingMethod::RandomSample { count: 1, seed: 8 };
        let mut paths = PathDataset::new(8, method, ProcessParams::new("GBM"));
        let selected = PathCaptureConfig::sample(1, 8).selection(8).unwrap();
        let id = (0..8).find(|id| selected.contains(*id)).unwrap();
        let mut path = SimulatedPath::new(id);
        path.add_point(PathPoint::with_state(0, 0.0, smallvec::smallvec![100.0]));
        path.add_point(PathPoint::with_state(1, 1.0, smallvec::smallvec![101.0]));
        paths.add_path(path);
        let result = MonteCarloResult::with_paths(estimate, paths);
        let mut wire = serde_json::to_value(result).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(wire.clone()).is_ok());
        let mut captured = PathDataset::deserialize(wire["paths"].clone()).unwrap();
        captured.paths[0].path_id = (id + 1) % 8;
        assert!(PathDataset::serialize(&captured, serde_json::value::Serializer).is_err());
        wire["paths"]["paths"][0]["path_id"] = serde_json::json!((id + 1) % 8);
        assert!(PathDataset::deserialize(wire["paths"].clone()).is_err());
        assert!(serde_json::from_value::<MonteCarloResult>(wire).is_err());
    }

    #[test]
    fn captured_replay_requires_a_complete_finite_common_grid_and_unpaired_paths() {
        use crate::monte_carlo::paths::{
            PathPoint, PathSamplingMethod, ProcessParams, SimulatedPath,
        };
        use crate::monte_carlo::pricer::path_dependent::SobolConstruction;
        use serde_json::json;

        let mut paths = PathDataset::new(4, PathSamplingMethod::All, ProcessParams::new("GBM"));
        for id in 0..4 {
            let mut path = SimulatedPath::new(id);
            path.add_point(PathPoint::with_state(0, 0.0, smallvec::smallvec![100.0]));
            path.add_point(PathPoint::with_state(1, 1.0, smallvec::smallvec![101.0]));
            path.set_final_value(1.0);
            paths.add_path(path);
        }
        let numeric = Estimate::new(1.0, 0.0, (1.0, 1.0), 4);
        let estimate = MoneyEstimate::from_estimate(numeric, Currency::USD).unwrap();
        let mut result =
            MonteCarloResult::with_paths(estimate, paths).with_run_metadata(RunMetadata {
                seed: Some(8),
                use_parallel: false,
                antithetic: false,
                chunk_size: 2,
                num_steps: 1,
            });
        let raw = serde_json::to_value(&result).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(raw.clone()).is_ok());
        for (pointer, bad) in [
            ("/run/num_steps", json!(2)),
            ("/paths/paths/0/points", json!([])),
            ("/paths/paths/1/points/0/time", json!(0.1)),
            ("/paths/paths/1/points/1/time", json!(1.0_f64.next_up())),
            ("/paths/paths/1/points/1/step", json!(2)),
            ("/paths/paths/1/points/1/state", json!([100.0, 0.1])),
            ("/paths/process_params/factor_names", json!(["a", "b"])),
        ] {
            let mut wire = raw.clone();
            *wire.pointer_mut(pointer).unwrap() = bad;
            assert!(
                serde_json::from_value::<MonteCarloResult>(wire).is_err(),
                "{pointer}"
            );
        }
        let mut paired = raw;
        paired["estimate"]["sampling"]["type"] = json!("antithetic");
        paired["estimate"]["num_paths"] = json!(2);
        paired["run"]["antithetic"] = json!(true);
        assert!(serde_json::from_value::<MonteCarloResult>(paired).is_err());

        result.estimate = MoneyEstimate::from_sobol(
            Money::from((1_i64, Currency::USD)),
            SobolProfile {
                seed: 8,
                construction: SobolConstruction::Chronological,
                replicates: 2,
                points_per_replicate: 2,
            },
            vec![0.0, 1.0],
            0.0,
        )
        .unwrap();
        let mut sobol = serde_json::to_value(&result).unwrap();
        sobol["estimate"]["sampling"]["times"][1] = json!(2.0);
        assert!(serde_json::from_value::<MonteCarloResult>(sobol).is_err());
        result.paths.as_mut().unwrap().paths[1].points[1].payoff_value = Some(f64::NAN);
        assert!(serde_json::to_value(&result).is_err());
    }

    #[test]
    fn restored_capture_statistics_are_ordered_and_require_paths() {
        let fixed = MoneyEstimate::deterministic(Money::from((1_i64, Currency::USD)));
        let mut wire = serde_json::to_value(fixed).unwrap();
        wire["median"] = serde_json::json!(1.0);
        assert!(serde_json::from_value::<MoneyEstimate>(wire).is_err());

        // Captures may be a subset, so their range need not bracket the price.
        let numeric = Estimate::new(0.0, 1.0, (-2.0, 2.0), 4).with_range(3.0, 5.0);
        let sampled = MoneyEstimate::from_estimate(numeric, Currency::USD).unwrap();
        let mut wire = serde_json::to_value(sampled).unwrap();
        assert!(serde_json::from_value::<MoneyEstimate>(wire.clone()).is_ok());
        wire["percentile_75"] = serde_json::json!(6.0);
        assert!(serde_json::from_value::<MoneyEstimate>(wire).is_err());
    }

    #[test]
    fn test_from_estimate_preserves_optional_diagnostics() {
        let estimate = Estimate::new(100.0, 1.0, (98.0, 102.0), 100)
            .with_std_dev(10.0)
            .with_median(99.0)
            .with_percentiles(95.0, 105.0)
            .with_range(80.0, 120.0);

        let money_estimate = MoneyEstimate::from_estimate(estimate, Currency::USD)
            .expect("valid money estimate fixture");

        assert_eq!(money_estimate.std_dev, Some(10.0));
        assert_eq!(money_estimate.median, Some(99.0));
        assert_eq!(money_estimate.percentile_25, Some(95.0));
        assert_eq!(money_estimate.percentile_75, Some(105.0));
        assert_eq!(money_estimate.min, Some(80.0));
        assert_eq!(money_estimate.max, Some(120.0));
    }
}
