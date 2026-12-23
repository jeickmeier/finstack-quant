use crate::monte_carlo::engine::MAX_NUM_PATHS;
use crate::monte_carlo::generated_defaults::LSMC_DEFAULTS;
use crate::monte_carlo::results::{MoneyEstimate, Sampling};
use crate::monte_carlo::simulate::{MAX_STORED_VALUES, TimeGridSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::{Error, Result};

/// Contract grid and numerical controls for a held-out GBM exercise policy.
///
/// `time_grid`, `exercise_at_start` and `currency` describe the contract and
/// are required. The other fields are numerical settings with the defaults
/// stated on each: [`LsmcSettings::new`] fills them, and deserialization fills
/// any that are omitted. They come from the `rust.lsmc` block of the embedded
/// Monte Carlo defaults.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_models::monte_carlo::pricer::lsmc::LsmcSettings;
/// use finstack_quant_models::monte_carlo::simulate::TimeGridSpec;
///
/// let grid = TimeGridSpec::Uniform { expiry: 1.0, num_steps: 50 };
/// let settings = LsmcSettings {
///     num_paths: 100_000,
///     ..LsmcSettings::new(grid, true, Currency::USD)
/// };
/// assert_eq!(settings.training_paths, 20_000);
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(transform = omit_target_dependent_default)]
pub struct LsmcSettings {
    /// Exact model-year grid beginning at zero and ending at the market expiry.
    pub time_grid: TimeGridSpec,
    /// Whether the holder may exercise at the opening spot. A contract term
    /// that changes the price, so it has no default.
    pub exercise_at_start: bool,
    /// Independent Philox groups reserved for training, 2 through 10 million.
    /// Defaults to 20,000.
    #[serde(default = "default_training_paths")]
    pub training_paths: usize,
    /// Independent Philox groups reserved for pricing, 2 through 10 million.
    /// Defaults to 20,000.
    #[serde(default = "default_num_paths")]
    pub num_paths: usize,
    /// Root seed shared by disjoint training and pricing stream ranges.
    /// Defaults to 42.
    #[serde(default = "default_seed", with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Pair each trajectory with the trajectory driven by the reflected normals.
    /// Defaults to true.
    #[serde(default = "default_antithetic")]
    pub antithetic: bool,
    /// Generate path rows in parallel. Results are identical either way.
    /// Defaults to true on native targets and to false on WASM, which rejects
    /// true.
    #[serde(default = "default_use_parallel")]
    pub use_parallel: bool,
    /// Highest power of (spot minus strike) divided by strike, from 0 to 4.
    /// Defaults to 3.
    #[serde(default = "default_basis_degree")]
    pub basis_degree: usize,
    /// Strict lower bound on the scaled singular-value ratio, in (0, 1).
    /// Defaults to 1e-10.
    #[serde(default = "default_rank_tolerance")]
    pub rank_tolerance: f64,
    /// Positive iteration budget for the singular value decomposition.
    /// Defaults to 100.
    #[serde(default = "default_max_iterations")]
    pub max_iterations: usize,
    /// Currency of spot, strike and discounted unit payoff.
    pub currency: Currency,
}

fn default_training_paths() -> usize {
    LSMC_DEFAULTS.training_paths
}

fn default_num_paths() -> usize {
    LSMC_DEFAULTS.num_paths
}

fn default_seed() -> u64 {
    LSMC_DEFAULTS.seed
}

fn default_antithetic() -> bool {
    LSMC_DEFAULTS.antithetic
}

fn default_use_parallel() -> bool {
    LSMC_DEFAULTS.use_parallel && !cfg!(target_arch = "wasm32")
}

fn default_basis_degree() -> usize {
    LSMC_DEFAULTS.basis_degree
}

fn default_rank_tolerance() -> f64 {
    LSMC_DEFAULTS.rank_tolerance
}

fn default_max_iterations() -> usize {
    LSMC_DEFAULTS.max_iterations
}

/// One schema serves both hosts, so it cannot state the `use_parallel` value
/// that each target fills in. The field stays optional and its description
/// gives both values.
fn omit_target_dependent_default(schema: &mut schemars::Schema) {
    if let Some(field) = schema
        .pointer_mut("/properties/use_parallel")
        .and_then(serde_json::Value::as_object_mut)
    {
        field.remove("default");
    }
}

finstack_quant_core::wire_fields! {
    /// Training diagnostics for one interior exercise date.
    #[derive(Clone, Debug, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct ExerciseBoundaryPoint {
        /// Exact grid index, excluding inception and expiry.
        pub step: usize,
        /// Model years from inception.
        pub time: f64,
        /// Strike-adjacent crossing within observed in-the-money training spots, when found.
        pub critical_spot: Option<f64>,
        /// Eligible training legs, including antithetic partners.
        pub itm_paths: usize,
        /// Distinct training groups contributing eligible legs.
        pub itm_groups: usize,
        /// Training legs selected for immediate exercise before earlier decisions.
        pub exercised_paths: usize,
        /// True when eligible groups could not support the requested fit.
        pub continue_only: bool,
        /// Coefficients on scaled strike-centered powers in ascending order, empty for continue-only.
        pub continuation_coeffs: Vec<f64>,
        /// Training maximum absolute column values in coefficient order.
        pub column_scales: Vec<f64>,
        /// Training response scale, one for the unscaled intercept and absent for sparse dates.
        pub response_scale: Option<f64>,
        /// Minimum to maximum singular-value ratio for a dense fit.
        pub rank_ratio: Option<f64>,
    }

    #[serde(remote = "ExerciseBoundaryPoint", deny_unknown_fields)]
    struct PointWire;
}

finstack_quant_core::wire_fields! {
    /// Held-out policy price, actual training work and exercise diagnostics.
    #[derive(Clone, Debug, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct LsmcResult {
        /// Price with sampling error conditional on the policy. Counts cover pricing only.
        pub estimate: MoneyEstimate,
        /// Optional pricing paths and the aggregate opening decision under the frozen policy.
        /// Immediate exercise has no pricing legs. A positive-step zero-volatility
        /// policy has one deterministic trajectory. Training paths are never exposed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub capture: Option<crate::capture::PricingCapture>,
        /// Training dates in chronological order, including sparse continue-only rules.
        pub exercise_boundary: Vec<ExerciseBoundaryPoint>,
        /// Independent groups actually used to determine the policy.
        pub training_groups: usize,
        /// Actual training trajectories including antithetic partners.
        pub training_simulated_paths: usize,
        /// Whether the frozen decision exercises at the opening spot.
        pub exercised_at_start: bool,
        /// Known exercise step for a deterministic path or frozen origin exercise.
        pub deterministic_step: Option<usize>,
        /// First held-out Philox stream, absent when pricing requires no simulation.
        #[schemars(with = "Option<finstack_quant_core::wire::SeedWire>")]
        #[schemars(!default)]
        #[serde(default, with = "finstack_quant_core::wire::optional_seed")]
        pub pricing_start: Option<u64>,
        /// Highest power requested by the holder.
        pub basis_degree: usize,
        /// Strict minimum scaled singular-value ratio selected for training.
        pub rank_tolerance: f64,
    }

    #[serde(remote = "LsmcResult", deny_unknown_fields)]
    struct ResultWire;
}

impl serde::Serialize for ExerciseBoundaryPoint {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        PointWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for ExerciseBoundaryPoint {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = PointWire::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

impl serde::Serialize for LsmcResult {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        ResultWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for LsmcResult {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let value = ResultWire::deserialize(deserializer)?;
        value.validate().map_err(serde::de::Error::custom)?;
        Ok(value)
    }
}

impl ExerciseBoundaryPoint {
    pub(super) fn predictor_size(&self) -> Result<usize> {
        let p = self.continuation_coeffs.len();
        if self.continue_only || !(1..=5).contains(&p) || self.column_scales.len() != p {
            return Err(Error::Validation(
                "invalid LSMC predictor dimensions".into(),
            ));
        }
        Ok(p)
    }

    fn validate(&self) -> Result<()> {
        if !(1..100_000).contains(&self.step)
            || !self.time.is_finite()
            || self.time <= 0.
            || self
                .critical_spot
                .is_some_and(|s| !s.is_finite() || s <= 0.)
            || self.itm_groups > MAX_NUM_PATHS
            || !(self.itm_groups..=2 * self.itm_groups).contains(&self.itm_paths)
            || self.exercised_paths > self.itm_paths
        {
            return Err(Error::Validation(
                "invalid LSMC exercise date or training counts".into(),
            ));
        }
        if self.continue_only {
            // A standalone sparse point lacks the requested degree. Even a
            // quartic must fit when five independent groups are eligible.
            if self.itm_groups >= 5
                || self.exercised_paths != 0
                || self.critical_spot.is_some()
                || !self.continuation_coeffs.is_empty()
                || !self.column_scales.is_empty()
                || self.response_scale.is_some()
                || self.rank_ratio.is_some()
            {
                return Err(Error::Validation("invalid LSMC continue-only rule".into()));
            }
            return Ok(());
        }
        let p = self.predictor_size()?;
        // The constant fit is the mean of nonnegative discounted holder
        // payoffs. Higher-degree regressions can have signed intercepts.
        if p == 1 && self.continuation_coeffs[0] < 0. {
            return Err(Error::Validation(
                "negative LSMC constant continuation".into(),
            ));
        }
        // Every training row is strictly in the money. Zero continuation
        // therefore selects all rows and cannot cross the immediate payoff.
        let zero_fit = self.continuation_coeffs.iter().all(|&c| c == 0.);
        if self.itm_groups < p.max(2)
            || self.continuation_coeffs.iter().any(|x| !x.is_finite())
            || self.column_scales[0].to_bits() != 1.0_f64.to_bits()
            || self
                .column_scales
                .iter()
                .any(|s| !s.is_finite() || *s <= 0.)
            || self.response_scale.is_none_or(|s| !s.is_finite() || s < 0.)
            || (self.response_scale == Some(0.) && !zero_fit)
            || (zero_fit
                && (self.exercised_paths != self.itm_paths || self.critical_spot.is_some()))
        {
            return Err(Error::Validation(
                "invalid LSMC fit coverage, weights or scales".into(),
            ));
        }
        let valid_rank = if p == 1 {
            self.rank_ratio.is_none() && self.response_scale == Some(1.)
        } else {
            self.rank_ratio.is_some_and(|r| r > 0. && r <= 1.)
        };
        if !valid_rank {
            return Err(Error::Validation(
                "invalid LSMC fit rank diagnostics".into(),
            ));
        }
        Ok(())
    }
}

impl LsmcResult {
    fn validate_origin(&self, events: &[crate::capture::PricingEvent]) -> bool {
        let [decision] = events else {
            return !self.exercised_at_start && events.is_empty();
        };
        let Some(immediate) = decision.exercise else {
            return false;
        };
        if decision.step != 0 || decision.time != 0. || immediate < 0. {
            return false;
        }
        if self.exercised_at_start {
            decision.kind == "exercise"
                && decision.value == Some(immediate)
                && decision
                    .continuation
                    .is_some_and(|value| value >= 0. && value < immediate)
                && finstack_quant_core::money::Money::from_model_value(
                    immediate,
                    self.estimate.mean.currency(),
                )
                .is_ok_and(|amount| amount == self.estimate.mean)
        } else {
            decision.kind == "continue"
                && decision.value == decision.continuation
                && decision
                    .continuation
                    .map_or(immediate == 0., |value| value >= immediate)
        }
    }

    fn validate(&self) -> Result<()> {
        let p = validated_columns(self.basis_degree, self.rank_tolerance)?;
        let groups = self.training_groups;
        if groups == 1
            || groups > MAX_NUM_PATHS
            || (groups == 0 && !self.exercise_boundary.is_empty())
            || (self.training_simulated_paths != groups
                && self.training_simulated_paths != 2 * groups)
        {
            return Err(Error::Validation("invalid LSMC training counts".into()));
        }
        let legs = if self.training_simulated_paths == groups {
            1
        } else {
            2
        };
        let deterministic = self.estimate.sampling == Sampling::Deterministic;
        if let Some(capture) = &self.capture {
            capture.validate()?;
            let population = if deterministic && !self.exercised_at_start {
                1
            } else {
                self.estimate.num_simulated_paths
            };
            if capture.tree.is_some()
                || (capture.error.is_none()
                    && (!self.validate_origin(&capture.events)
                        || (population > 0
                            && capture.paths.is_none()
                            && capture.streamed_paths == 0)))
                || (capture.streamed_paths > 0 && capture.streamed_paths != population)
                || capture.paths.as_ref().is_some_and(|paths| {
                    paths.currency != self.estimate.mean.currency()
                        || paths.num_paths_total != population
                        || paths.paths.iter().any(|path| {
                            path.antithetic.is_some()
                                != (self.estimate.sampling == Sampling::Antithetic)
                        })
                })
            {
                return Err(Error::Validation(
                    "LSMC capture is inconsistent with the pricing sample".into(),
                ));
            }
        }
        if self.estimate.mean.amount() < 0.
            || self.exercised_at_start != (self.deterministic_step == Some(0))
            || self.deterministic_step.is_some() != deterministic
            || self
                .deterministic_step
                .is_some_and(|step| step > 100_000 || (step > 0 && groups != 0))
            || self.pricing_start.is_some() == deterministic
            || self.pricing_start.is_some_and(|start| {
                start < groups as u64
                    || start
                        .checked_add(self.estimate.num_paths.saturating_sub(1) as u64)
                        .is_none()
            })
            || matches!(self.estimate.sampling, Sampling::Sobol { .. })
            || (!deterministic
                && groups > 0
                && (self.estimate.sampling == Sampling::Antithetic) != (legs == 2))
        {
            return Err(Error::Validation(
                "inconsistent LSMC pricing sample or exercise decision".into(),
            ));
        }
        let mut previous = (0, 0.);
        for point in &self.exercise_boundary {
            if point.step <= previous.0
                || point.time <= previous.1
                || point.itm_groups > groups
                || point.itm_paths > point.itm_groups * legs
                || point.continue_only != (point.itm_groups < p.max(2))
                || (!point.continue_only && point.continuation_coeffs.len() != p)
                || point.rank_ratio.is_some_and(|r| r <= self.rank_tolerance)
            {
                return Err(Error::Validation(
                    "LSMC exercise dates, coverage or fit disagree with the result".into(),
                ));
            }
            previous = (point.step, point.time);
        }
        Ok(())
    }
}

pub(super) fn validated_columns(degree: usize, tolerance: f64) -> Result<usize> {
    if degree > 4 {
        return Err(Error::Validation(
            "LSMC basis_degree must be in 0..=4".into(),
        ));
    }
    if !(tolerance > 0. && tolerance < 1.) {
        return Err(Error::Validation(
            "LSMC rank_tolerance must be in (0,1)".into(),
        ));
    }
    Ok(degree + 1)
}

pub(super) fn reserve<T>(len: usize) -> Result<Vec<T>> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(len)
        .map_err(|_| Error::Validation("LSMC workspace allocation failed".into()))?;
    Ok(values)
}

impl LsmcSettings {
    /// Settings for a contract with every numerical control at its default.
    ///
    /// # Arguments
    ///
    /// * `time_grid` - Exercise dates as model years from zero to the option's
    ///   expiry. Exercise is allowed at every positive grid time.
    /// * `exercise_at_start` - Whether the holder may exercise immediately at
    ///   the opening spot.
    /// * `currency` - Currency of spot, strike and the reported price.
    #[must_use]
    pub fn new(time_grid: TimeGridSpec, exercise_at_start: bool, currency: Currency) -> Self {
        Self {
            time_grid,
            exercise_at_start,
            training_paths: default_training_paths(),
            num_paths: default_num_paths(),
            seed: default_seed(),
            antithetic: default_antithetic(),
            use_parallel: default_use_parallel(),
            basis_degree: default_basis_degree(),
            rank_tolerance: default_rank_tolerance(),
            max_iterations: default_max_iterations(),
            currency,
        }
    }

    pub(super) fn legs(&self) -> usize {
        if self.antithetic { 2 } else { 1 }
    }

    pub(super) fn validate(&self) -> Result<()> {
        let steps = self.time_grid.num_steps();
        if !(1..=100_000).contains(&steps) {
            return Err(Error::Validation(
                "LSMC num_steps must be in 1..=100000".into(),
            ));
        }
        validated_columns(self.basis_degree, self.rank_tolerance)?;
        if self.max_iterations == 0 {
            return Err(Error::Validation(
                "LSMC requires positive max_iterations".into(),
            ));
        }
        if cfg!(target_arch = "wasm32") && self.use_parallel {
            return Err(Error::Validation(
                "LSMC parallel execution is unavailable on WASM".into(),
            ));
        }
        for groups in [self.training_paths, self.num_paths] {
            crate::monte_carlo::convenience::validate_estimator_count(groups)
                .map_err(|e| Error::Validation(format!("LSMC groups: {e}")))?;
            if groups
                .checked_mul(self.legs())
                .and_then(|n| n.checked_mul(steps + 1))
                .is_none_or(|n| n > MAX_STORED_VALUES)
            {
                return Err(Error::Validation(format!(
                    "LSMC retained path storage exceeds {MAX_STORED_VALUES} values"
                )));
            }
        }
        Ok(())
    }

    pub(super) fn check_workspace(&self, interior: usize) -> Result<()> {
        // All factors have already passed the path and degree limits. Compute
        // bytes in u64 so the same admission applies on 32-bit targets.
        let nodes = self.time_grid.num_steps() as u64 + 1;
        let p = self.basis_degree as u64 + 1;
        let legs = self.legs() as u64;
        let training = self.training_paths as u64 * legs;
        let pricing = self.num_paths as u64 * legs;
        let shared = nodes
            * (4 * 8 + crate::monte_carlo::discretization::exact::ExactGbm::STEP_BYTES as u64);
        // One rule per decision and a copy for published diagnostics.
        let policy = 2 * interior as u64 * (size_of::<ExerciseBoundaryPoint>() as u64 + 2 * p * 8);
        // Two slots per selected (step, cash) plus response storage. Interior
        // dates also retain eligible indices and spots. Only a dense fit needs a
        // design and small square factors. Its allowance of `3p + 6` columns is
        // an upper bound on the `p + 1` columns that the QR reduction works in.
        let mut train = training * 8 * (nodes + 3);
        if interior != 0 {
            train += training * 2 * 8;
            if p > 1 && self.training_paths >= p as usize {
                train += training * 8 * (6 + 3 * p) + 8 * (6 * p * p + 8 * p);
            }
        } else if !self.exercise_at_start {
            train = 0;
        }
        let price = pricing * 8 * (nodes + 1);
        if shared + policy + train.max(price) > MAX_WORKSPACE_BYTES as u64 {
            return Err(Error::Validation(format!(
                "LSMC live workspace exceeds {MAX_WORKSPACE_BYTES} bytes"
            )));
        }
        Ok(())
    }
}
