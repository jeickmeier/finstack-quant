//! One flat coordinate buffer per retained physical trajectory. Cashflows and
//! events are sparse and never expanded to a dense path-by-time cube.
use super::{
    CaptureBudget, DistributionSummary, PathMode, PathRequest, PathSelection, PricingCapture,
    request::over_budget,
};
use crate::monte_carlo::results::RunMetadata;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::{Error, Result, currency::Currency, money::Money};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use time::Date;

pub(super) const CHUNK_PATHS: usize = 1024;
pub(super) const CHUNK_BYTES: usize = CaptureBudget::MAX_BYTES / 8;

/// Coordinate in the exact order reported by the process.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorDescriptor {
    /// Stable name used as the coordinate's column label.
    pub name: String,
    /// Measurement basis supplied by the engine, or model-native units.
    pub unit: String,
}

/// Economic observation including the alternatives available at that decision.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PricingEvent {
    /// Index of the receiving knot, zero at origin.
    #[schemars(with = "u32")]
    pub step: usize,
    /// Actual observation time in model years, including off-grid events.
    pub time: f64,
    /// Action or observation in the owning engine's vocabulary.
    pub kind: String,
    /// Observed value in the action's units, if present.
    pub value: Option<f64>,
    /// Estimated continuation at the decision, where evaluated.
    pub continuation: Option<f64>,
    /// Intrinsic or immediate exercise value, where evaluated.
    pub exercise: Option<f64>,
}

impl PricingEvent {
    pub(super) fn is_valid(&self) -> bool {
        !self.kind.trim().is_empty()
            && self.time.is_finite()
            && self
                .value
                .iter()
                .chain(&self.continuation)
                .chain(&self.exercise)
                .all(|v| v.is_finite())
    }
}

/// Monetary emission retaining separate observation and payment clocks.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapturedCashflow {
    /// Index of the emitting knot.
    #[schemars(with = "u32")]
    pub step: usize,
    /// Time of emission in model years.
    pub time: f64,
    /// Actual payment in model years, when supplied.
    pub payment_time: Option<f64>,
    /// Contractual payment date, when supplied.
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub payment_date: Option<Date>,
    /// Applied factor from payment back to the valuation instant, including off-grid payments.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discount_factor: Option<f64>,
    /// Signed undiscounted cash and contractual currency.
    pub amount: Money,
    /// Source component of this cashflow.
    pub component: String,
}

/// One priced trajectory. Coordinates are stored in knot-major order.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapturedPath {
    /// Original zero-based physical trajectory ID.
    #[schemars(with = "u32")]
    pub path_id: usize,
    /// Independent simulation group containing this trajectory.
    #[schemars(with = "u32")]
    pub group: usize,
    /// False for the primary leg, true for the reflected leg, absent for unpaired draws.
    pub antithetic: Option<bool>,
    /// Physical ID of the other leg, even when it was not selected.
    #[schemars(with = "Option<u32>")]
    pub partner: Option<usize>,
    /// Zero-based randomized Sobol replicate.
    #[schemars(with = "Option<u32>")]
    pub replicate: Option<usize>,
    /// Point index within the Sobol replicate.
    #[schemars(with = "Option<u32>")]
    pub point_index: Option<usize>,
    /// Final economically active knot if the payoff stopped before the simulation horizon.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<u32>")]
    pub termination_step: Option<usize>,
    /// Exact observed knots in model years, ending at termination.
    pub times: Vec<f64>,
    /// Aligned observations. Numerical knots without a contractual date contain null.
    #[schemars(with = "Vec<Option<finstack_quant_core::wire::DateWire>>")]
    pub dates: Vec<Option<Date>>,
    /// Actual factor values flattened by step then coordinate.
    pub states: Vec<f64>,
    /// Additional simulation knots in model years since the valuation date when
    /// the pricing grid differs from the contractual observation schedule.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub simulation_times: Vec<f64>,
    /// Supplemental grid coordinates in step-major order using the simulation factors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub simulation_states: Vec<f64>,
    /// Optional intermediate payoff snapshots, one per observed step when requested.
    pub payoffs: Vec<Option<f64>>,
    /// Discounted value used in pricing, in dataset currency.
    pub pv: f64,
    /// Signed lender draw spread attribution, when applicable.
    pub draw_spread_attribution: Option<f64>,
    /// Discounted control value on the same innovations as the target payoff.
    pub control: Option<f64>,
    /// Exact pre-discount settlement in dataset currency, when applicable.
    pub settlement: Option<Money>,
    /// Other named economic outcomes calculated by the instrument.
    pub outcomes: BTreeMap<String, f64>,
    /// Decisions and other observations in execution order.
    pub events: Vec<PricingEvent>,
    /// Timed emissions for paths without a product schedule.
    pub cashflows: Vec<CapturedCashflow>,
    /// Full contractual schedule including principal, fixings and day count.
    pub schedule: Option<Box<CashFlowSchedule>>,
    /// Pathwise bank discounts from valuation to dated cash and recoveries.
    #[schemars(with = "Option<Vec<(finstack_quant_core::wire::DateWire,f64)>>")]
    pub bank_discounts: Option<Vec<(Date, f64)>>,
}

impl CapturedPath {
    /// Start a retained physical trajectory.
    ///
    /// # Arguments
    ///
    /// * `path_id` - Original zero-based physical ID in the full simulation.
    pub fn new(path_id: usize) -> Self {
        Self {
            path_id,
            group: path_id,
            ..Default::default()
        }
    }

    /// Attach the primary or reflected leg identity.
    ///
    /// # Arguments
    ///
    /// * `group` - Zero-based antithetic estimator group.
    /// * `reflected` - True for the reflected trajectory in the pair.
    pub fn pair(&mut self, group: usize, reflected: bool) {
        self.group = group;
        self.antithetic = Some(reflected);
        self.partner = Some(self.path_id ^ 1);
    }

    /// Append an observed state and read-only payoff projection.
    ///
    /// # Arguments
    ///
    /// * `time` - Original model knot in years.
    /// * `state` - Factor coordinates in descriptor order.
    /// * `payoff` - Optional payoff snapshot. Missing observations remain distinct from zero.
    pub fn point(&mut self, time: f64, state: &[f64], payoff: Option<f64>) {
        self.times.push(time);
        self.states.extend_from_slice(state);
        if payoff.is_some() || !self.payoffs.is_empty() {
            if self.payoffs.is_empty() {
                self.payoffs.resize(self.times.len() - 1, None);
            }
            self.payoffs.push(payoff);
        }
    }

    /// Borrow one step's factor coordinates, if observed.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based knot index, including the origin.
    /// * `dimension` - Number of coordinates in the dataset's factor list.
    pub fn state(&self, step: usize, dimension: usize) -> Option<&[f64]> {
        if dimension == 0 || self.times.len().checked_mul(dimension)? != self.states.len() {
            return None;
        }
        let start = step.checked_mul(dimension)?;
        self.states.get(start..start.checked_add(dimension)?)
    }

    pub(crate) fn filter(&mut self, request: &PathRequest) {
        if !request.states {
            self.states = Vec::new();
            self.simulation_times = Vec::new();
            self.simulation_states = Vec::new();
        }
        if !request.payoffs {
            self.payoffs = Vec::new();
        } else if self.payoffs.is_empty() {
            self.payoffs.resize(self.times.len(), None);
        }
        if !request.states && !request.payoffs {
            self.times = Vec::new();
            self.dates = Vec::new();
        }
        if !request.events {
            self.events = Vec::new();
        }
        if !request.cashflows {
            self.schedule = None;
            self.cashflows = Vec::new();
            if !request.states {
                self.bank_discounts = None;
            }
        }
    }

    fn validate_settlement(&self, discount: Option<f64>, currency: Currency) -> Result<()> {
        // These payments are the terminal payoff itself. Timed rebates and
        // autocall payments retain their own cash amounts and discount clocks.
        let terminal = self.cashflows.iter().find(|flow| {
            matches!(
                flow.component.as_str(),
                "option"
                    | "digital"
                    | "forward"
                    | "asian"
                    | "lookback"
                    | "cliquet"
                    | "range_coupon"
            )
        });
        let mismatch = || {
            Error::Validation(format!(
                "inconsistent settlement, discounted PV or terminal cash on physical path {}",
                self.path_id
            ))
        };
        if self
            .settlement
            .is_some_and(|cash| cash.currency() != currency)
        {
            return Err(mismatch());
        }
        if discount.is_none() && terminal.is_none() {
            return Ok(());
        }
        // Replay the checked decimal discount on the actual settlement. A
        // binary64 snapshot can lose precision, especially on multi-date legs.
        let df = discount.ok_or_else(mismatch)?;
        let value = self.settlement.ok_or_else(mismatch)?;
        if df <= 0.0
            || terminal.is_some_and(|flow| {
                self.cashflows.len() != 1
                    || flow.discount_factor != Some(df)
                    || flow.amount != value
            })
            || value
                .checked_mul(finstack_quant_core::decimal::f64_to_decimal(df)?)?
                .amount()
                .to_bits()
                != self.pv.to_bits()
            || self
                .payoffs
                .last()
                .is_some_and(|last| *last != Some(value.amount()))
        {
            return Err(mismatch());
        }
        Ok(())
    }

    pub(crate) fn bytes(&self) -> usize {
        fn cost<T>(v: &Vec<T>) -> usize {
            v.capacity().saturating_mul(size_of::<T>())
        }
        let mut size = size_of::<Self>()
            + size_of::<f64>()
            + cost(&self.times)
            + cost(&self.states)
            + cost(&self.simulation_states)
            + cost(&self.simulation_times)
            + cost(&self.dates)
            + cost(&self.payoffs)
            + cost(&self.events)
            + cost(&self.cashflows)
            + self.bank_discounts.as_ref().map_or(0, cost);
        for event in &self.events {
            size = size.saturating_add(event.kind.capacity());
        }
        for row in &self.cashflows {
            size = size.saturating_add(row.component.capacity());
        }
        size = size.saturating_add(CaptureBudget::outcome_bytes(
            self.outcomes.len(),
            self.outcomes.keys().map(String::capacity).sum(),
        ));
        if let Some(schedule) = &self.schedule {
            size = size.saturating_add(schedule.retained_bytes());
        }
        size
    }
}

finstack_quant_core::wire_fields! {
    /// Sample, full population or bounded export block of actual pricing paths.
    #[derive(Debug, Clone, JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct PathDataset {
        /// Physical trajectories in original ascending ID order.
        pub paths: Vec<CapturedPath>,
        /// Entire physical population before selection.
        #[schemars(with = "u32")]
        #[serde(with = "finstack_quant_core::wire::count")]
        pub num_paths_total: usize,
        /// Reporting currency of all discounted path values.
        pub currency: Currency,
        /// Name of the engine responsible for the observed states.
        pub model: String,
        /// Quote convention for the recorded outcomes when they require position scaling.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub basis: Option<String>,
        /// Valuation anchor for the simulation clock, when supplied by the instrument.
        #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
        #[serde(skip_serializing_if = "Option::is_none")]
        pub as_of: Option<Date>,
        /// State layout at each knot.
        pub factors: Vec<FactorDescriptor>,
        /// Coordinates on the additional simulation grid, absent for a single-grid price.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub simulation_factors: Vec<FactorDescriptor>,
        /// Selection policy independent of the pricing random stream.
        pub request: PathRequest,
        /// Discounted PV distribution of these retained records.
        pub distribution: Option<DistributionSummary>,
        /// Effective named process parameters.
        pub parameters: BTreeMap<String, f64>,
        /// Row-major correlation matrix in the engine's innovation order.
        pub correlation: Option<Vec<f64>>,
        /// Execution metadata when known to the pricing owner.
        pub run: Option<RunMetadata>,
        /// Size of each randomized Sobol replicate.
        #[schemars(with = "Option<u32>")]
        pub points_per_replicate: Option<usize>,
        /// First physical path ID of a streamed block, absent for in-memory results.
        #[schemars(with = "Option<u32>")]
        pub chunk_start: Option<usize>,
    }
    #[serde(remote = "PathDataset", deny_unknown_fields)]
    struct PathDatasetWire;
}
finstack_quant_core::checked_wire!(PathDataset, PathDatasetWire, PathDataset::validate);

impl PathDataset {
    // Storage common to every trajectory. A streamed delivery owns a copy
    // of this header while the recorder retains its template for later blocks.
    fn header_bytes(&self) -> usize {
        let numeric = self
            .run
            .as_ref()
            .map_or(0, |run| run.times.capacity())
            .saturating_add(self.correlation.as_ref().map_or(0, Vec::capacity));
        let mut bytes = size_of::<Self>()
            .saturating_add(numeric.saturating_mul(size_of::<f64>()))
            .saturating_add(self.model.capacity())
            .saturating_add(self.basis.as_ref().map_or(0, String::capacity))
            .saturating_add(CaptureBudget::outcome_bytes(
                self.parameters.len(),
                self.parameters.keys().map(String::capacity).sum(),
            ));
        for factors in [&self.factors, &self.simulation_factors] {
            bytes = bytes.saturating_add(
                factors
                    .capacity()
                    .saturating_mul(size_of::<FactorDescriptor>()),
            );
            for factor in factors {
                bytes = bytes
                    .saturating_add(factor.name.capacity())
                    .saturating_add(factor.unit.capacity());
            }
        }
        bytes
    }

    /// Find a retained trajectory by its physical ID.
    ///
    /// # Arguments
    ///
    /// * `id` - Original zero-based ID, independent of the sample's row order.
    pub fn path(&self, id: usize) -> Option<&CapturedPath> {
        self.paths
            .binary_search_by_key(&id, |p| p.path_id)
            .ok()
            .and_then(|i| self.paths.get(i))
    }

    /// Whether every trajectory in the priced population is present in order.
    pub fn is_complete(&self) -> bool {
        self.num_paths_total > 0
            && self.paths.len() == self.num_paths_total
            && self.paths.iter().enumerate().all(|(i, p)| i == p.path_id)
    }

    /// Return the last observed value of a named coordinate on each retained path.
    ///
    /// # Arguments
    ///
    /// * `factor` - Zero-based coordinate in the dataset factor list.
    pub fn terminal_values(&self, factor: usize) -> Result<Vec<f64>> {
        if factor >= self.factors.len() || !self.request.states {
            return Err(Error::Validation(
                "unknown or omitted state coordinate".into(),
            ));
        }
        self.paths
            .iter()
            .map(|path| {
                path.times
                    .len()
                    .checked_sub(1)
                    .and_then(|i| path.state(i, self.factors.len()))
                    .and_then(|v| v.get(factor))
                    .copied()
                    .ok_or_else(|| Error::Validation("terminal state is unavailable".into()))
            })
            .collect()
    }

    /// Return row-major path/step/factor values, a path/step presence mask and
    /// the padded step count. Missing coordinates use NaN only in this projection.
    pub fn dense(&self) -> Result<(Vec<f64>, Vec<bool>, usize)> {
        if !self.request.states || self.factors.is_empty() {
            return Err(Error::Validation("states were not retained".into()));
        }
        let steps = self
            .paths
            .iter()
            .map(|p| p.times.len())
            .max()
            .unwrap_or_default();
        let rows = steps
            .checked_mul(self.paths.len())
            .ok_or_else(over_budget)?;
        let width = self.factors.len();
        let count = rows.checked_mul(width).ok_or_else(over_budget)?;
        if count.saturating_mul(8).saturating_add(rows) > CaptureBudget::MAX_BYTES {
            return Err(over_budget());
        }
        let mut values = Vec::new();
        let mut mask = Vec::new();
        values.try_reserve_exact(count).map_err(|_| over_budget())?;
        mask.try_reserve_exact(rows).map_err(|_| over_budget())?;
        for path in &self.paths {
            if path.times.len().checked_mul(width) != Some(path.states.len()) {
                return Err(Error::Validation("state layout mismatch".into()));
            }
            values.extend_from_slice(&path.states);
            values.resize(values.len() + (steps - path.times.len()) * width, f64::NAN);
            mask.extend(std::iter::repeat_n(true, path.times.len()));
            mask.resize(mask.len() + steps - path.times.len(), false);
        }
        Ok((values, mask, steps))
    }

    fn summary(&self) -> Result<DistributionSummary> {
        let mut observations = Vec::new();
        observations
            .try_reserve_exact(self.paths.len())
            .map_err(|_| over_budget())?;
        observations.extend(self.paths.iter().map(|p| p.pv));
        DistributionSummary::from_values(
            &mut observations,
            self.currency,
            if self.chunk_start.is_some() {
                "export_chunk"
            } else {
                "retained_paths"
            },
        )
    }

    /// Check membership, observed dimensions, currency, pairing and statistics
    /// before restoring data from a wire representation.
    pub fn validate(&self) -> Result<()> {
        let selection = if self.chunk_start.is_some() {
            PathSelection::All
        } else {
            if self.request.retained_count(self.num_paths_total)? != self.paths.len() {
                return Err(Error::Validation("incomplete path selection".into()));
            }
            self.request.selection(self.num_paths_total)?
        };
        self.validate_rows(&selection)?;
        if self.distribution.as_ref() != Some(&self.summary()?) {
            return Err(Error::Validation(
                "retained distribution disagrees with path outcomes".into(),
            ));
        }
        Ok(())
    }

    // The recorder already knows the exact selected IDs. Only an external
    // dataset needs to derive them again from the sampling policy.
    fn validate_rows(&self, selection: &PathSelection) -> Result<()> {
        self.request.validate()?;
        let count = self.paths.len();
        let total = self.num_paths_total;
        if count == 0
            || count > CaptureBudget::MAX_PATHS
            || count > total
            || total > u32::MAX as usize
            || self.model.trim().is_empty()
            || self.basis.as_ref().is_some_and(|s| s.trim().is_empty())
            || self.parameters.values().any(|v| !v.is_finite())
            || (self.request.states && self.factors.is_empty())
            || !valid_factors(
                &self.factors,
                &["path_id", "step", "time", "date", "payoff"],
            )
            || !valid_factors(&self.simulation_factors, &["path_id", "step", "time"])
            || self
                .points_per_replicate
                .is_some_and(|n| n == 0 || !total.is_multiple_of(n))
        {
            return Err(Error::Validation(
                "invalid capture population, model or factor layout".into(),
            ));
        }
        if let Some(correlation) = &self.correlation {
            if correlation.is_empty() {
                return Err(Error::Validation("empty path correlation matrix".into()));
            }
            finstack_quant_core::math::linalg::validate_correlation_matrix(
                correlation,
                correlation.len().isqrt(),
                1e-10,
            )
            .map_err(|e| Error::Validation(format!("invalid path correlation matrix: {e}")))?;
        }
        if let Some(start) = self.chunk_start {
            if self.request.mode != PathMode::All || start > total - count || count > CHUNK_PATHS {
                return Err(Error::Validation("invalid path export range".into()));
            }
        } else if self.request.retained_count(total)? != count {
            return Err(Error::Validation("incomplete path selection".into()));
        }
        let mut previous = None;
        let mut budget = CaptureBudget::default();
        budget.charge(self.header_bytes())?;
        let discount = self.parameters.get("settlement_discount_factor").copied();
        for (row, path) in self.paths.iter().enumerate() {
            budget.charge(path.bytes())?;
            let id = path.path_id;
            let pairing = match path.antithetic {
                Some(leg) => {
                    self.points_per_replicate.is_none()
                        && total.is_multiple_of(2)
                        && path.partner == Some(id ^ 1)
                        && (id ^ 1) < total
                        && path.group == id / 2
                        && leg == (id % 2 == 1)
                }
                None => path.partner.is_none() && path.group == path.replicate.unwrap_or(id),
            };
            let sobol = match self.points_per_replicate {
                Some(size) => {
                    size > 0
                        && path.replicate == Some(id / size)
                        && path.point_index == Some(id % size)
                }
                None => path.replicate.is_none() && path.point_index.is_none(),
            };
            if id >= total
                || previous.is_some_and(|prev| prev >= id)
                || !selection.contains(id)
                || self.chunk_start.is_some_and(|s| s + row != id)
                || !pairing
                || !sobol
                || self
                    .run
                    .as_ref()
                    .is_some_and(|run| run.antithetic != path.antithetic.is_some())
            {
                return Err(Error::Validation(format!(
                    "invalid selection or leg identity for physical path {id}"
                )));
            }
            previous = Some(id);
            let knots = path.times.len();
            let bad_step = |step: usize| {
                u32::try_from(step).is_err()
                    || (knots > 0 && step >= knots)
                    || path.termination_step.is_some_and(|last| step > last)
            };
            let simulation = &path.simulation_times;
            if (self.request.states
                && (knots == 0 || knots.checked_mul(self.factors.len()) != Some(path.states.len())))
                || (!self.request.states && (!path.states.is_empty() || !simulation.is_empty()))
                || (!simulation.is_empty() && self.simulation_factors.is_empty())
                || simulation.len().checked_mul(self.simulation_factors.len())
                    != Some(path.simulation_states.len())
                || simulation.windows(2).any(|pair| pair[0] >= pair[1])
                || path
                    .termination_step
                    .is_some_and(|last| bad_step(last) || (knots > 0 && last != knots - 1))
                || path.outcomes.keys().any(|name| {
                    name.trim().is_empty()
                        || matches!(
                            name.as_str(),
                            "path_id"
                                | "group"
                                | "antithetic"
                                | "partner"
                                | "replicate"
                                | "point_index"
                                | "termination_step"
                                | "pv"
                                | "draw_spread_attribution"
                                | "control"
                                | "settlement"
                        )
                })
                || (!self.request.events && !path.events.is_empty())
                || (!self.request.cashflows
                    && (path.schedule.is_some() || !path.cashflows.is_empty()))
                || (!self.request.states && !self.request.payoffs && !path.times.is_empty())
                || (!self.request.states
                    && !self.request.cashflows
                    && path.bank_discounts.is_some())
                || (!path.dates.is_empty() && path.dates.len() != knots)
                || !path.dates.iter().flatten().is_sorted_by(|a, b| a < b)
                || path
                    .bank_discounts
                    .as_ref()
                    .is_some_and(|d| d.windows(2).any(|pair| pair[0].0 >= pair[1].0))
                || path.payoffs.len() != if self.request.payoffs { knots } else { 0 }
                || path.times.windows(2).any(|pair| pair[0] >= pair[1])
                || path
                    .times
                    .iter()
                    .chain(&path.states)
                    .chain(simulation)
                    .chain(&path.simulation_states)
                    .chain(path.payoffs.iter().flatten())
                    .chain(path.outcomes.values())
                    .chain(&path.draw_spread_attribution)
                    .chain(&path.control)
                    .chain(std::iter::once(&path.pv))
                    .any(|v| !v.is_finite())
                || path
                    .events
                    .iter()
                    .any(|event| bad_step(event.step) || !event.is_valid())
                || path.cashflows.iter().any(|c| {
                    bad_step(c.step)
                        || !c.time.is_finite()
                        || c.amount.currency() != self.currency
                        || c.discount_factor
                            .is_some_and(|df| !df.is_finite() || df < 0.0)
                        || c.payment_time.is_some_and(|t| !t.is_finite())
                        || c.component.is_empty()
                })
                || path
                    .bank_discounts
                    .iter()
                    .flatten()
                    .any(|(_, df)| !df.is_finite() || *df <= 0.)
            {
                return Err(Error::Validation(format!(
                    "invalid observations on physical path {id}"
                )));
            }
            path.validate_settlement(discount, self.currency)?;
            if let Some(schedule) = &path.schedule {
                schedule.validate()?;
                if schedule
                    .get_flows()
                    .iter()
                    .any(|flow| flow.get_amount().currency() != self.currency)
                {
                    return Err(Error::Validation(
                        "schedule currency differs from path PV".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

fn valid_factors(factors: &[FactorDescriptor], reserved: &[&str]) -> bool {
    let mut names = std::collections::BTreeSet::new();
    factors.iter().all(|factor| {
        !factor.name.trim().is_empty()
            && !factor.unit.trim().is_empty()
            && !reserved.contains(&factor.name.as_str())
            && names.insert(factor.name.as_str())
    })
}

/// Bounded retention and ordered delivery of physical paths. Workers can
/// consult the selection without locks and hand observations to the caller.
#[derive(Debug)]
pub struct PathRecorder {
    data: PathDataset,
    selection: PathSelection,
    budget: CaptureBudget,
    header_bytes: std::sync::OnceLock<usize>,
    error: Option<String>,
    sent: usize,
    streaming: bool,
}

impl PathRecorder {
    /// Allocate a selection before the engine consumes pricing draws.
    ///
    /// # Arguments
    ///
    /// * `request` - Payload options and exact selection rule.
    /// * `num_paths_total` - Physical population including reflected trajectories.
    /// * `currency` - Reporting currency for path PV and related outcomes.
    /// * `model` - Name of the numerical process used to price.
    /// * `factors` - Ordered names of the reported coordinates.
    pub fn new(
        request: PathRequest,
        num_paths_total: usize,
        currency: Currency,
        model: impl Into<String>,
        factors: &[&str],
    ) -> Result<Self> {
        let streaming = super::streaming() && request.mode == PathMode::All;
        let selection = request.selection(num_paths_total)?;
        let count = request.retained_count(num_paths_total)?;
        let mut paths = Vec::new();
        paths
            .try_reserve_exact(if streaming {
                count.min(CHUNK_PATHS)
            } else {
                count
            })
            .map_err(|_| over_budget())?;
        let data = PathDataset {
            paths,
            num_paths_total,
            currency,
            model: model.into(),
            basis: None,
            as_of: None,
            simulation_factors: Vec::new(),
            request,
            factors: factors
                .iter()
                .map(|&name| FactorDescriptor {
                    name: name.to_owned(),
                    unit: "model_native".into(),
                })
                .collect(),
            distribution: None,
            parameters: BTreeMap::new(),
            correlation: None,
            run: None,
            points_per_replicate: None,
            chunk_start: streaming.then_some(0),
        };
        Ok(Self {
            data,
            selection,
            budget: CaptureBudget::default(),
            header_bytes: std::sync::OnceLock::new(),
            error: None,
            sent: 0,
            streaming,
        })
    }

    /// Borrow the effective options for optional state and event projections.
    pub fn request(&self) -> &PathRequest {
        &self.data.request
    }

    /// Borrow the shared membership lookup for use by simulation workers.
    pub fn selection(&self) -> &PathSelection {
        &self.selection
    }

    /// Reserve the requested grid columns for one selected path before recording it.
    /// Submit that path before reserving another so both use the same storage limit.
    ///
    /// # Arguments
    ///
    /// * `path` - Fresh trajectory whose times, states and optional snapshots will be filled.
    /// * `knots` - Number of observations including the origin, up to the stopping step.
    /// * `extra_bytes` - Additional live storage for this observation, including policy
    ///   buffers and any sparse records that will accompany the points.
    pub fn reserve_points(
        &self,
        path: &mut CapturedPath,
        knots: usize,
        extra_bytes: usize,
    ) -> Result<()> {
        let available = self
            .remaining_bytes()
            .checked_sub(extra_bytes)
            .ok_or_else(over_budget)?;
        self.data.request.reserve_points(
            path,
            &std::sync::atomic::AtomicUsize::new(available),
            knots,
            self.data.factors.len(),
        )
    }

    fn shared_bytes(&self) -> usize {
        *self.header_bytes.get_or_init(|| {
            self.data
                .header_bytes()
                .saturating_mul(1 + usize::from(self.streaming))
        })
    }

    pub(crate) fn storage_with_header(&self, rows: usize) -> Result<usize> {
        rows.checked_add(self.shared_bytes())
            .filter(|&bytes| bytes <= CaptureBudget::MAX_BYTES)
            .ok_or_else(over_budget)
    }

    pub(crate) fn remaining_bytes(&self) -> usize {
        let spare = self.data.paths.capacity() - self.data.paths.len();
        let ranked = match &self.selection {
            PathSelection::Ranked(keys) => {
                keys.capacity().saturating_mul(size_of::<(u64, usize)>())
            }
            PathSelection::All => 0,
        };
        CaptureBudget::MAX_BYTES
            .saturating_sub(self.budget.used)
            .saturating_sub(self.shared_bytes())
            .saturating_sub(spare.saturating_mul(size_of::<CapturedPath>()))
            .saturating_sub(ranked)
    }

    /// Whether the recorder still needs this trajectory.
    ///
    /// # Arguments
    ///
    /// * `id` - Physical trajectory ID before selection.
    pub fn includes(&self, id: usize) -> bool {
        self.error.is_none() && id < self.data.num_paths_total && self.selection.contains(id)
    }

    pub(crate) fn get_dataset(&self) -> &PathDataset {
        &self.data
    }

    /// Attach process metadata once before the first path is submitted.
    pub fn dataset_mut(&mut self) -> &mut PathDataset {
        self.header_bytes = std::sync::OnceLock::new();
        &mut self.data
    }

    /// Stop collecting diagnostics while allowing pricing to finish.
    ///
    /// # Arguments
    ///
    /// * `message` - Explanation of the first diagnostic failure.
    pub fn fail(&mut self, message: String) {
        self.error.get_or_insert(message);
        self.data.paths.clear();
    }

    /// Submit a completed path in physical ID order. Unselected paths are ignored.
    ///
    /// # Arguments
    ///
    /// * `path` - Settled trajectory, including the actual discounted contribution.
    pub fn push(&mut self, mut path: CapturedPath) {
        if !self.includes(path.path_id) {
            return;
        }
        path.filter(&self.data.request);
        let bytes = path.bytes();
        if self.streaming
            && !self.data.paths.is_empty()
            && (self.data.paths.len() >= CHUNK_PATHS
                || self.budget.used.saturating_add(bytes) > CHUNK_BYTES)
            && let Err(error) = self.flush()
        {
            self.fail(error.to_string());
            return;
        }
        let reserved = if self.data.paths.capacity() > self.data.paths.len() {
            size_of::<CapturedPath>()
        } else {
            0
        };
        if bytes.saturating_sub(reserved) > self.remaining_bytes() {
            self.fail(over_budget().to_string());
            return;
        }
        if let Err(error) = self.budget.charge(bytes) {
            self.fail(error.to_string());
            return;
        }
        if self.data.paths.len() >= self.data.paths.capacity() {
            self.fail(over_budget().to_string());
            return;
        }
        self.data.paths.push(path);
        if self.streaming
            && (self.budget.used >= CHUNK_BYTES || self.data.paths.len() >= CHUNK_PATHS)
            && let Err(error) = self.flush()
        {
            self.fail(error.to_string());
        }
    }

    fn flush(&mut self) -> Result<()> {
        if self.data.paths.is_empty() {
            return Ok(());
        }
        self.data.validate_rows(&self.selection)?;
        self.data.distribution = Some(self.data.summary()?);
        let paths = std::mem::take(&mut self.data.paths);
        let next = self.sent + paths.len();
        let chunk = PathDataset {
            paths,
            ..self.data.clone()
        };
        super::scope::deliver(chunk)?;
        self.sent = next;
        self.data.chunk_start = Some(next);
        self.budget = CaptureBudget::default();
        // The consumer now owns the previous block, including its allocation.
        // Reserve the next headers before accepting any more variable buffers.
        let remaining = self.data.num_paths_total - next;
        self.data
            .paths
            .try_reserve_exact(remaining.min(CHUNK_PATHS))
            .map_err(|_| over_budget())?;
        Ok(())
    }

    /// Complete and check the observation set or return a separate diagnostic
    /// failure with no partial in-memory dataset.
    pub fn finish(mut self) -> PricingCapture {
        if let Some(error) = self.error.take() {
            return PricingCapture::failed(error);
        }
        if self.streaming {
            if let Err(error) = self.flush() {
                return PricingCapture::failed(error.to_string());
            }
            if self.sent != self.data.num_paths_total {
                return PricingCapture::failed("incomplete path export");
            }
            return PricingCapture {
                streamed_paths: self.sent,
                ..Default::default()
            };
        }
        if let Err(error) = self.data.validate_rows(&self.selection) {
            return PricingCapture::failed(error.to_string());
        }
        match self.data.summary() {
            Ok(stats) => self.data.distribution = Some(stats),
            Err(e) => return PricingCapture::failed(e.to_string()),
        }
        PricingCapture {
            paths: Some(self.data),
            ..Default::default()
        }
    }
}
