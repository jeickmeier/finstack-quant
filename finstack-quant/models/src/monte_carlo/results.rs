//! Pricing-side Monte Carlo result types with explicit currency tags.
//!
//! This module wraps the numeric estimates from [`crate::monte_carlo::estimate`] into
//! currency-aware result types for pricing APIs. All amounts here refer to
//! discounted path values unless a field explicitly says otherwise.

pub use super::replay::PricingReplay;

use crate::capture::PricingCapture;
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

finstack_quant_core::checked_wire!(Sampling, SamplingWire, Sampling::validate);

finstack_quant_core::wire_fields! {
    /// Discounted Monte Carlo estimate tagged with a currency.
    ///
    /// The engine computes these values from discounted path outcomes. `mean` and
    /// `ci_95` are stored as [`Money`], while the auxiliary statistics remain raw
    /// `f64` values in the same currency unit as `mean.amount()`.
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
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
    }

    #[serde(remote = "MoneyEstimate", deny_unknown_fields)]
    struct MoneyEstimateWire;
}

/// Summarize repeated runs of one Monte Carlo price, grouped by path count.
///
/// Answers "does four times the paths halve the error?": for each path count
/// it compares the error the pricer reports (`mean_stderr`) with the actual
/// spread of the separate runs' estimates (`estimate_std_dev`) and, against a
/// reference price, their root-mean-square error. Runs at one path count
/// should differ only in their seed.
///
/// # Arguments
///
/// * `estimates` - Estimates of the same price from separate runs, all in
///   one currency. Groups follow the first appearance of each `num_paths`.
/// * `reference` - Exact price in the estimates' currency units, such as a
///   closed-form value; `None` leaves the error columns null.
///
/// # Returns
///
/// A table with one row per path count and columns `num_paths`, `runs`,
/// `mean_estimate`, `mean_stderr` (null when any run lacks a standard error),
/// `estimate_std_dev` (sample deviation across runs; null for one run),
/// `mean_error` and `rms_error` (estimate less `reference`).
///
/// # Errors
///
/// Returns a validation error when `estimates` is empty, mixes currencies,
/// a path count exceeds `u32`, or `reference` is not finite, and the
/// non-finite errors of the core statistics.
pub fn estimate_panel(
    estimates: &[MoneyEstimate],
    reference: Option<f64>,
) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
    use finstack_quant_core::math::stats::{mean, mean_var};
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    let first = estimates.first().ok_or_else(|| {
        finstack_quant_core::Error::Validation("estimate_panel needs at least one estimate".into())
    })?;
    if estimates
        .iter()
        .any(|e| e.mean.currency() != first.mean.currency())
    {
        return Err(finstack_quant_core::Error::Validation(
            "estimate_panel estimates must share one currency".into(),
        ));
    }
    if reference.is_some_and(|r| !r.is_finite()) {
        return Err(finstack_quant_core::Error::Validation(
            "estimate_panel reference must be finite".into(),
        ));
    }
    let mut groups: indexmap::IndexMap<usize, Vec<&MoneyEstimate>> = indexmap::IndexMap::new();
    for estimate in estimates {
        groups.entry(estimate.num_paths).or_default().push(estimate);
    }
    let width = groups.len();
    let (mut paths, mut runs) = (Vec::with_capacity(width), Vec::with_capacity(width));
    let (mut means, mut stderrs) = (Vec::with_capacity(width), Vec::with_capacity(width));
    let (mut spreads, mut errors) = (Vec::with_capacity(width), Vec::with_capacity(width));
    let mut rms = Vec::with_capacity(width);
    let count = |n: usize| {
        u32::try_from(n).map_err(|_| {
            finstack_quant_core::Error::Validation("estimate_panel count exceeds u32".into())
        })
    };
    for (num_paths, group) in groups {
        let values: Vec<f64> = group.iter().map(|e| e.mean.amount()).collect();
        let (m, var) = mean_var(&values)?;
        let reported: Option<Vec<f64>> = group.iter().map(|e| e.stderr).collect();
        paths.push(count(num_paths)?);
        runs.push(count(group.len())?);
        means.push(m.unwrap_or(f64::NAN));
        stderrs.push(match reported {
            Some(values) => mean(&values)?,
            None => None,
        });
        spreads.push(var.map(f64::sqrt));
        match reference {
            Some(reference) => {
                let errs: Vec<f64> = values.iter().map(|v| v - reference).collect();
                let squares: Vec<f64> = errs.iter().map(|e| e * e).collect();
                errors.push(mean(&errs)?);
                rms.push(mean(&squares)?.map(f64::sqrt));
            }
            None => {
                errors.push(None);
                rms.push(None);
            }
        }
    }
    TableEnvelope::new(
        vec![
            TableColumn::new("num_paths", TableColumnData::UInt32(paths)),
            TableColumn::new("runs", TableColumnData::UInt32(runs)),
            TableColumn::float64("mean_estimate", means),
            TableColumn::new("mean_stderr", TableColumnData::NullableFloat64(stderrs)),
            TableColumn::new(
                "estimate_std_dev",
                TableColumnData::NullableFloat64(spreads),
            ),
            TableColumn::new("mean_error", TableColumnData::NullableFloat64(errors)),
            TableColumn::new("rms_error", TableColumnData::NullableFloat64(rms)),
        ],
        Default::default(),
    )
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
        super::estimate::validate_spread(self.num_paths, self.std_dev, self.stderr)?;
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

finstack_quant_core::checked_wire!(MoneyEstimate, MoneyEstimateWire, MoneyEstimate::validate);

impl std::fmt::Display for MoneyEstimate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.mean)?;
        if let (Some(stderr), Some((lo, hi))) = (self.stderr, self.ci_95) {
            write!(f, " ± {stderr:.6} [{lo}, {hi}]")?;
        }
        write!(f, " (n={})", self.num_paths)
    }
}

finstack_quant_core::wire_fields! {
    /// Reproducibility metadata stamped on a Monte Carlo pricing run.
    ///
    /// Records the execution policy that produced an estimate so results are
    /// auditable and replayable: given the same model, payoff, scheme, stream profile,
    /// inputs and execution settings, ordered reductions replay bit-for-bit on
    /// the same build target; cross-target bit identity is not promised (see the
    /// determinism notes on [`crate::monte_carlo::engine::McEngine::price`]).
    ///
    /// A run record must include `use_parallel`, `antithetic`, `chunk_size` and
    /// `num_steps` and exact `times`. This describes execution only. Generic
    /// callback implementations cannot be reconstructed from these fields.
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct RunMetadata {
        /// Root RNG seed, when the calling pricer derived the stream from one.
        ///
        /// `None` when the engine was driven by an externally constructed
        /// [`crate::monte_carlo::traits::RandomStream`] whose seed the engine cannot observe.
        #[schemars(with = "Option<finstack_quant_core::wire::SeedWire>")]
        #[serde(default, with = "finstack_quant_core::wire::optional_seed")]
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
        /// Ordered simulation knots in years, including the origin and final horizon.
        pub times: Vec<f64>,
    }
    #[serde(remote = "RunMetadata", deny_unknown_fields)]
    struct RunMetadataWire;
}

impl RunMetadata {
    /// Verify the effective chunk size and exact positive-horizon time grid.
    ///
    /// # Errors
    ///
    /// Rejects zero counts, missing intervals or invalid time knots.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.chunk_size == 0
            || self.num_steps == 0
            || self.num_steps.checked_add(1) != Some(self.times.len())
            || self.times.first() != Some(&0.0)
            || self
                .times
                .windows(2)
                .any(|pair| !pair[1].is_finite() || pair[0] >= pair[1])
        {
            return Err(finstack_quant_core::Error::Validation(
                "invalid Monte Carlo execution counts or simulation grid".into(),
            ));
        }
        Ok(())
    }
}

finstack_quant_core::checked_wire!(RunMetadata, RunMetadataWire, RunMetadata::validate);

fn positive_count<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<usize, D::Error> {
    std::num::NonZeroUsize::deserialize(deserializer).map(std::num::NonZeroUsize::get)
}

finstack_quant_core::wire_fields! {
    /// Monte Carlo pricing result with optional captured paths.
    ///
    /// The estimate always reflects all simulated discounted path values used by the
    /// pricing run. A diagnostic subset is available through capture.paths.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct MonteCarloResult {
        /// Typed built-in contract and model inputs or explicit replay unavailability.
        pub replay: PricingReplay,
        /// Discounted pricing estimate for the full simulation.
        pub estimate: MoneyEstimate,
        /// Requested diagnostics, including any capture failure independent of pricing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub capture: Option<PricingCapture>,
        /// Reproducibility metadata for the run (execution policy and seed).
        #[serde(default)]
        pub run: Option<RunMetadata>,
    }

    #[serde(remote = "MonteCarloResult", deny_unknown_fields)]
    struct MonteCarloResultWire;
}

finstack_quant_core::checked_wire!(
    MonteCarloResult,
    MonteCarloResultWire,
    MonteCarloResult::validate_owner
);

impl MonteCarloResult {
    /// Verify estimator, execution policy, and retained physical observations agree.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        self.estimate.validate()?;
        if let Some(capture) = &self.capture {
            capture.validate()?;
        }
        self.validate_owner()
    }

    // Nested estimates and datasets have their own checked wire contracts.
    // Only compare them here, so serialization never re-sorts the population.
    fn validate_owner(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::Error;

        if self.run.is_none() && !matches!(self.estimate.sampling, Sampling::Deterministic) {
            return Err(Error::Validation(
                "sampled estimates require execution metadata".into(),
            ));
        }
        if let Some(run) = &self.run {
            run.validate()?;
            let matching = match &self.estimate.sampling {
                Sampling::Independent => !run.antithetic,
                Sampling::Antithetic => run.antithetic,
                Sampling::Deterministic => true,
                Sampling::Sobol { profile, times, .. } => {
                    !run.antithetic
                        && !run.use_parallel
                        && run.seed == Some(profile.seed)
                        && run.chunk_size == profile.points_per_replicate
                        && run.times == *times
                }
            };
            if !matching {
                return Err(Error::Validation(
                    "Monte Carlo run metadata conflicts with the sampling design".into(),
                ));
            }
        }
        if let Some(capture) = &self.capture
            && capture.error.is_none()
            && (capture.path_count() != Some(self.estimate.num_simulated_paths)
                || capture
                    .paths
                    .as_ref()
                    .is_some_and(|paths| !self.matches_paths(paths)))
        {
            return Err(Error::Validation(
                "captured paths conflict with the run or sampling design".into(),
            ));
        }
        self.replay.validate(self)
    }

    fn matches_paths(&self, data: &crate::capture::PathDataset) -> bool {
        if data.currency != self.estimate.mean.currency()
            || data
                .run
                .as_ref()
                .zip(self.run.as_ref())
                .is_some_and(|(captured, run)| captured != run)
        {
            return false;
        }
        let Some(reference) = data.paths.iter().max_by_key(|path| path.times.len()) else {
            return false;
        };
        let (grid, block) = match &self.estimate.sampling {
            Sampling::Sobol { times, profile, .. } => {
                (times.as_slice(), Some(profile.points_per_replicate))
            }
            _ => (
                self.run
                    .as_ref()
                    .map_or(reference.times.as_slice(), |run| run.times.as_slice()),
                None,
            ),
        };
        if data.points_per_replicate != block {
            return false;
        }
        let observations = data.request.states || data.request.payoffs;
        let horizon = self
            .run
            .as_ref()
            .or(data.run.as_ref())
            .map(|run| run.num_steps)
            .or_else(|| block.and_then(|_| grid.len().checked_sub(1)));
        let width = data.factors.len();
        let initial = reference.state(0, width);
        // The generic engine reads a single final settlement. Rate products
        // can have multiple discounted payments and no terminal snapshot.
        if !matches!(data.model.as_str(), "hull_white" | "hull_white_issuer")
            && !data.parameters.contains_key("settlement_discount_factor")
        {
            return false;
        }
        data.paths.iter().all(|path| {
            let paired = matches!(self.estimate.sampling, Sampling::Antithetic);
            if paired != path.antithetic.is_some()
                || path
                    .termination_step
                    .zip(horizon)
                    .is_some_and(|(step, last)| step >= last)
            {
                return false;
            }
            if !observations {
                // Without a retained grid, only the owner knows the final step.
                return horizon.is_none_or(|last| {
                    path.events.iter().all(|e| e.step <= last)
                        && path.cashflows.iter().all(|c| c.step <= last)
                });
            }
            if path.times.first() != Some(&0.0)
                || !grid.starts_with(&path.times)
                || (data.request.states && (initial.is_none() || path.state(0, width) != initial))
            {
                return false;
            }
            let end = path.times.len() - 1;
            match path.termination_step {
                Some(step) => step == end,
                None => {
                    end > 0 && path.times.len() == grid.len() && horizon.is_none_or(|n| end == n)
                }
            }
        })
    }

    /// Create a result that only contains the aggregate estimate.
    ///
    /// # Arguments
    ///
    /// * `estimate` - Full-run estimate in the pricing currency.
    pub fn new(estimate: MoneyEstimate) -> Self {
        Self {
            replay: PricingReplay::Unavailable,
            estimate,
            capture: None,
            run: None,
        }
    }

    /// Attach reproducibility metadata for the run.
    ///
    /// # Arguments
    ///
    /// * `run` - Sampling and execution settings used to produce the estimate.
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
            times: vec![0., 1.],
        });
        let mut wire = MonteCarloResult::serialize(&result, Serializer).unwrap();
        assert!(MonteCarloResult::deserialize(wire.clone()).is_ok());
        wire["run"]["seed"] = json!("8");
        assert!(MonteCarloResult::deserialize(wire).is_err());
        result.run.as_mut().unwrap().seed = Some(8);
        assert!(MonteCarloResult::serialize(&result, Serializer).is_err());
    }

    /// Two runs of 100 paths at 1 and 3 (stderr 0.5) and two of 400 at 2 and 2
    /// (stderr 0.25), reference 2. By hand: the 100-path runs spread by
    /// sqrt(2) with RMS error 1, the 400-path runs not at all.
    #[test]
    fn estimate_panel_groups_runs_by_path_count() {
        use finstack_quant_core::table::TableColumnData;
        let run = |mean: f64, se: f64, n: usize| {
            MoneyEstimate::from_estimate(
                Estimate::new(mean, se, (mean - 1.96 * se, mean + 1.96 * se), n),
                Currency::USD,
            )
            .unwrap()
        };
        let runs = [
            run(1.0, 0.5, 100),
            run(2.0, 0.25, 400),
            run(3.0, 0.5, 100),
            run(2.0, 0.25, 400),
        ];
        let table = super::estimate_panel(&runs, Some(2.0)).unwrap();
        let column = |name: &str| table.column(name).unwrap().data.clone();
        assert_eq!(column("num_paths"), TableColumnData::UInt32(vec![100, 400]));
        assert_eq!(column("runs"), TableColumnData::UInt32(vec![2, 2]));
        assert_eq!(
            column("mean_estimate"),
            TableColumnData::Float64(vec![2.0, 2.0])
        );
        assert_eq!(
            column("mean_stderr"),
            TableColumnData::NullableFloat64(vec![Some(0.5), Some(0.25)])
        );
        let TableColumnData::NullableFloat64(spread) = column("estimate_std_dev") else {
            panic!("spread");
        };
        assert!((spread[0].unwrap() - 2.0_f64.sqrt()).abs() < 1e-12);
        assert_eq!(spread[1], Some(0.0));
        assert_eq!(
            column("rms_error"),
            TableColumnData::NullableFloat64(vec![Some(1.0), Some(0.0)])
        );
        assert!(super::estimate_panel(&[], None).is_err());
        assert!(super::estimate_panel(&runs, Some(f64::NAN)).is_err());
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
            times: vec![0., 1.],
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
            times: vec![0., 0.5, 1.],
        });
        let mut raw = serde_json::to_value(result).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(raw.clone()).is_ok());
        for key in ["num_steps", "chunk_size"] {
            let mut bad = raw.clone();
            bad["run"][key] = serde_json::json!(0);
            assert!(serde_json::from_value::<MonteCarloResult>(bad).is_err());
        }
        for times in [
            serde_json::json!([0., 1.]),
            serde_json::json!([0., 1., 1.]),
            serde_json::json!([0., -1., 1.]),
        ] {
            let mut bad = raw.clone();
            bad["run"]["times"] = times;
            assert!(serde_json::from_value::<MonteCarloResult>(bad).is_err());
        }
        let mut missing = raw.clone();
        missing.as_object_mut().unwrap().remove("run");
        assert!(serde_json::from_value::<MonteCarloResult>(missing).is_err());
        raw["run"]["antithetic"] = serde_json::json!(false);
        assert!(serde_json::from_value::<MonteCarloResult>(raw).is_err());
    }

    fn captured_result(request: crate::capture::PathRequest, paired: bool) -> MonteCarloResult {
        use crate::capture::{CapturedPath, PathRecorder};
        let mut recorder = PathRecorder::new(request, 8, Currency::USD, "GBM", &["spot"]).unwrap();
        recorder
            .dataset_mut()
            .parameters
            .insert("settlement_discount_factor".into(), 1.);
        for id in 0..8 {
            if !recorder.includes(id) {
                continue;
            }
            let mut path = CapturedPath::new(id);
            if paired {
                path.pair(id / 2, id % 2 == 1);
            }
            path.point(0., &[100.], None);
            path.point(1., &[101.], request.payoffs.then_some(1.));
            path.settlement = Some(Money::from((1_i64, Currency::USD)));
            path.pv = 1.;
            recorder.push(path);
        }
        let numeric =
            Estimate::new(1., 0., (1., 1.), if paired { 4 } else { 8 }).with_num_simulated_paths(8);
        MonteCarloResult {
            replay: PricingReplay::Unavailable,
            estimate: MoneyEstimate::from_estimate(numeric, Currency::USD).unwrap(),
            capture: Some(recorder.finish()),
            run: Some(RunMetadata {
                seed: Some(8),
                use_parallel: false,
                antithetic: paired,
                chunk_size: 2,
                num_steps: 1,
                times: vec![0., 1.],
            }),
        }
    }

    #[test]
    fn result_restoration_checks_physical_path_ids_against_the_sample_seed() {
        let mut result = captured_result(crate::capture::PathRequest::sample(1, 8), false);
        let mut raw = serde_json::to_value(&result).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(raw.clone()).is_ok());
        let captured = result.capture.as_mut().unwrap().paths.as_mut().unwrap();
        let id = (captured.paths[0].path_id + 1) % 8;
        captured.paths[0].path_id = id;
        captured.paths[0].group = id;
        assert!(serde_json::to_value(result).is_err());
        let path = &mut raw["capture"]["paths"]["paths"][0];
        path["path_id"] = id.into();
        path["group"] = id.into();
        assert!(serde_json::from_value::<MonteCarloResult>(raw).is_err());
    }

    #[test]
    fn captured_replay_requires_a_finite_common_grid_and_matching_sampling_design() {
        use serde_json::json;
        let mut result = captured_result(crate::capture::PathRequest::all().with_payoffs(), false);
        let raw = serde_json::to_value(&result).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(raw.clone()).is_ok());
        for (pointer, bad) in [
            ("/run/num_steps", json!(2)),
            ("/capture/paths/paths/0/times", json!([])),
            ("/capture/paths/paths/1/times/0", json!(0.1)),
            ("/capture/paths/paths/1/times/1", json!(1.0_f64.next_up())),
            ("/capture/paths/paths/1/states", json!([100.0, 101.0, 0.1])),
            ("/capture/paths/paths/1/states/0", json!(99.5)),
            ("/capture/paths/paths/1/payoffs/1", json!(null)),
            ("/capture/paths/paths/1/payoffs/1", json!(1.25)),
            ("/capture/paths/paths/1/group", json!(5)),
            ("/capture/paths/factors", json!([])),
            ("/capture/paths/currency", json!("CAD")),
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
        paired["estimate"]["num_paths"] = json!(4);
        paired["run"]["antithetic"] = json!(true);
        assert!(serde_json::from_value::<MonteCarloResult>(paired).is_err());
        result
            .capture
            .as_mut()
            .unwrap()
            .paths
            .as_mut()
            .unwrap()
            .paths[1]
            .payoffs = vec![None, Some(f64::NAN)];
        assert!(serde_json::to_value(result).is_err());
        let genuine = captured_result(crate::capture::PathRequest::sample(1, 8), true);
        let wire = serde_json::to_value(&genuine).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(wire).is_ok());
    }

    #[test]
    fn event_only_capture_still_checks_the_priced_grid() {
        use crate::capture::{PathRequest, PricingEvent};
        let mut result = captured_result(
            PathRequest {
                states: false,
                ..PathRequest::all()
            },
            false,
        );
        let data = result.capture.as_mut().unwrap().paths.as_mut().unwrap();
        data.paths[0].events.push(PricingEvent {
            step: 1,
            time: 0.5,
            kind: "bridge_hit".into(),
            ..Default::default()
        });
        let mut bad = serde_json::to_value(result).unwrap();
        bad["capture"]["paths"]["paths"][0]["events"][0]["step"] = 2.into();
        assert!(serde_json::from_value::<MonteCarloResult>(bad).is_err());
    }

    #[test]
    fn payoff_only_grids_require_a_common_prefix_and_explicit_termination() {
        use crate::capture::PathRequest;
        let mut result = captured_result(
            PathRequest {
                states: false,
                events: false,
                cashflows: false,
                ..PathRequest::all().with_payoffs()
            },
            false,
        );
        result.run.as_mut().unwrap().num_steps = 2;
        result.run.as_mut().unwrap().times.push(2.);
        let paths = &mut result
            .capture
            .as_mut()
            .unwrap()
            .paths
            .as_mut()
            .unwrap()
            .paths;
        for (row, path) in paths.iter_mut().enumerate() {
            if row == 0 {
                path.termination_step = Some(1);
            } else {
                path.point(2., &[], path.settlement.map(|v| v.amount()));
            }
        }
        let valid = serde_json::to_value(&result).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(valid.clone()).is_ok());
        for (pointer, value) in [
            (
                "/capture/paths/paths/0/termination_step",
                serde_json::json!(null),
            ),
            ("/capture/paths/paths/0/times/1", serde_json::json!(0.5)),
            ("/capture/paths/paths/1/times/2", serde_json::json!(3.)),
            ("/capture/paths/paths/1/payoffs/2", serde_json::json!(null)),
        ] {
            let mut bad = valid.clone();
            *bad.pointer_mut(pointer).unwrap() = value;
            assert!(
                serde_json::from_value::<MonteCarloResult>(bad).is_err(),
                "{pointer}"
            );
        }
    }

    #[test]
    fn sobol_capture_checks_replicate_id_and_grid() {
        use crate::monte_carlo::pricer::path_dependent::SobolConstruction;
        let mut result = captured_result(crate::capture::PathRequest::all(), false);
        result.estimate = MoneyEstimate::from_sobol(
            Money::from((1_i64, Currency::USD)),
            SobolProfile {
                seed: 8,
                construction: SobolConstruction::Chronological,
                replicates: 4,
                points_per_replicate: 2,
            },
            vec![0.0, 1.0],
            0.0,
        )
        .unwrap();
        let data = result.capture.as_mut().unwrap().paths.as_mut().unwrap();
        data.points_per_replicate = Some(2);
        for p in &mut data.paths {
            p.group = p.path_id / 2;
            p.replicate = Some(p.path_id / 2);
            p.point_index = Some(p.path_id % 2);
        }
        let mut wire = serde_json::to_value(&result).unwrap();
        assert!(serde_json::from_value::<MonteCarloResult>(wire.clone()).is_ok());
        let mut bad = wire.clone();
        bad["estimate"]["sampling"]["times"][1] = serde_json::json!(2.0);
        assert!(serde_json::from_value::<MonteCarloResult>(bad).is_err());
        let mut bad_group = wire.clone();
        bad_group["capture"]["paths"]["paths"][1]["group"] = 1.into();
        assert!(serde_json::from_value::<MonteCarloResult>(bad_group).is_err());
        let mut snapshots = result;
        let data = snapshots.capture.as_mut().unwrap().paths.as_mut().unwrap();
        data.request.states = false;
        data.request.payoffs = true;
        for path in &mut data.paths {
            path.states.clear();
            path.payoffs = vec![None, path.settlement.map(|v| v.amount())];
        }
        let mut bad_grid = serde_json::to_value(&snapshots).unwrap();
        bad_grid["estimate"]["sampling"]["times"][1] = 2.into();
        assert!(serde_json::from_value::<MonteCarloResult>(bad_grid).is_err());
        wire["capture"]["paths"]["paths"][0]["replicate"] = 2.into();
        assert!(serde_json::from_value::<MonteCarloResult>(wire).is_err());
    }

    #[test]
    fn estimate_preserves_group_spread_and_rejects_obsolete_capture_fields() {
        let estimate = Estimate::new(100.0, 1.0, (98.0, 102.0), 100).with_std_dev(10.0);
        let price = MoneyEstimate::from_estimate(estimate, Currency::USD).unwrap();
        assert_eq!(price.std_dev, Some(10.0));
        let mut wire = serde_json::to_value(&price).unwrap();
        wire["median"] = serde_json::json!(1.0);
        assert!(serde_json::from_value::<MoneyEstimate>(wire).is_err());
        let result = MonteCarloResult::new(price).with_run_metadata(RunMetadata {
            seed: None,
            antithetic: false,
            use_parallel: false,
            chunk_size: 100,
            num_steps: 1,
            times: vec![0., 1.],
        });
        let mut wire = serde_json::to_value(result).unwrap();
        wire["paths"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<MonteCarloResult>(wire).is_err());
    }
}
