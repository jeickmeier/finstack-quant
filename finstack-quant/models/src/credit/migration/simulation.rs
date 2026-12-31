//! CTMC path simulation via Gillespie's competing exponentials algorithm.
//!
//! Simulates individual obligor rating trajectories as continuous-time Markov
//! chains and supports batch simulation with empirical transition matrix
//! estimation.
//!
//! # Algorithm
//!
//! Gillespie's algorithm (competing exponentials):
//!
//! 1. Let λ = −q_ss (exit rate from current state s).
//! 2. If λ = 0 (absorbing state): record and stop.
//! 3. Draw holding time τ ~ Exp(λ), i.e. τ = −log1p(−V) / λ at the open 52-bit midpoint.
//! 4. If t + τ > T: terminate.
//! 5. Draw next state j from Categorical(q_sj / λ) using U₂.
//! 6. Record transition (t + τ, j); advance t.
//!
//! # References
//!
//! - Gillespie, D. T. (1977). "Exact Stochastic Simulation of Coupled
//!   Chemical Reactions." *Journal of Physical Chemistry*, 81(25), 2340-2361. `docs/REFERENCES.md#gillespie-1977`
//! - Lando, D., & Skodeberg, T. M. (2002). "Analyzing Rating Transitions and
//!   Rating Drift with Continuous Observations." *Journal of Banking & Finance*,
//!   26(2-3), 423-444. `docs/REFERENCES.md#lando-skodeberg-2002`

use std::ops::{Deref, Index};
use std::sync::Arc;

use finstack_quant_core::math::{random::Pcg64Rng, summation::NeumaierAccumulator};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::{generator::GeneratorMatrix, matrix::TransitionMatrix, scale::RatingScale};

/// A simulated rating trajectory: sequence of (time, state_index) pairs.
///
/// The path is piecewise-constant and right-continuous: at any time `t`, the
/// state is the most recent transition that occurred at or before `t`.
///
/// The first entry always records the initial state at time 0.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RatingPathWire")]
#[schemars(!try_from)]
pub struct RatingPath {
    /// Transition events as (time, state_index) pairs, starting with (0.0, s₀).
    transitions: Vec<(f64, usize)>,
    /// Total simulation horizon.
    horizon: f64,
    /// Rating scale used for the simulation. Shared via `Arc` so the
    /// hot batch-simulation loops bump a refcount per path instead of
    /// re-allocating the labels `Vec` and rebuilding the index map. The serde
    /// "rc" feature keeps the wire format identical to an inline `RatingScale`.
    scale: Arc<RatingScale>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RatingPathWire {
    transitions: Vec<(f64, usize)>,
    horizon: f64,
    scale: Arc<RatingScale>,
}

impl TryFrom<RatingPathWire> for RatingPath {
    type Error = Error;

    fn try_from(wire: RatingPathWire) -> Result<Self> {
        if !wire.horizon.is_finite() || wire.horizon < 0.0 {
            return Err(Error::Validation(format!(
                "horizon must be nonnegative, got {}",
                wire.horizon
            )));
        }
        if !matches!(wire.transitions.first(), Some((time, _)) if *time == 0.0) {
            return Err(Error::Validation(
                "invalid rating path: the first event must record the initial state at time zero"
                    .to_string(),
            ));
        }
        for (index, &(time, state)) in wire.transitions.iter().enumerate() {
            if state >= wire.scale.n_states() {
                return Err(Error::Validation(format!(
                    "state index {state} is out of range for {} states",
                    wire.scale.n_states()
                )));
            }
            if !time.is_finite() || time < 0.0 || time > wire.horizon {
                return Err(Error::Validation(format!(
                    "invalid rating path: event {index} time {time} must be finite and within [0, {}]",
                    wire.horizon
                )));
            }
            if index > 0 {
                let (previous_time, previous_state) = wire.transitions[index - 1];
                if state == previous_state {
                    return Err(Error::Validation("a rating event must change state".into()));
                }
                if time <= previous_time {
                    return Err(Error::Validation(format!(
                        "invalid rating path: event {index} time must be strictly after the preceding event"
                    )));
                }
                if Some(previous_state) == wire.scale.default_state() {
                    return Err(Error::Validation(format!(
                        "invalid rating path: event {index} occurs after the absorbing default state"
                    )));
                }
            }
        }
        Ok(Self {
            transitions: wire.transitions,
            horizon: wire.horizon,
            scale: wire.scale,
        })
    }
}

impl RatingPath {
    /// State index at time t (piecewise-constant, right-continuous at jumps).
    ///
    /// # Arguments
    ///
    /// * `t` - Finite elapsed years in the closed interval from zero to this path's horizon.
    pub fn state_at(&self, t: f64) -> Result<usize> {
        if !(0.0..=self.horizon).contains(&t) {
            return Err(Error::Validation(
                "lookup time must be within the rating path".into(),
            ));
        }
        let end = self.transitions.partition_point(|&(time, _)| time <= t);
        Ok(self.transitions[end - 1].1)
    }

    /// Right-continuous state label at the requested elapsed time.
    ///
    /// # Arguments
    ///
    /// * `t` - Finite elapsed years in the closed interval from zero to this path's horizon.
    pub fn label_at(&self, t: f64) -> Result<&str> {
        Ok(&self.scale.labels()[self.state_at(t)?])
    }

    /// Whether the obligor defaulted during the simulation horizon.
    #[must_use]
    pub fn defaulted(&self) -> bool {
        self.default_time().is_some()
    }

    /// Time of default, if the obligor reached the default state.
    ///
    /// Returns `None` if no default occurred or if no default state is defined.
    #[must_use]
    pub fn default_time(&self) -> Option<f64> {
        let d = self.scale.default_state()?;
        self.transitions
            .iter()
            .find(|&&(_, s)| s == d)
            .map(|&(t, _)| t)
    }

    /// Number of transitions (excluding the initial state recording at t=0).
    #[must_use]
    pub fn n_transitions(&self) -> usize {
        self.transitions.len().saturating_sub(1)
    }

    /// All transition events as (time, state_index) pairs.
    ///
    /// The first element is always `(0.0, initial_state)`.
    #[must_use]
    pub fn transitions(&self) -> &[(f64, usize)] {
        &self.transitions
    }

    /// The rating scale associated with this path.
    #[must_use]
    pub fn scale(&self) -> &RatingScale {
        self.scale.as_ref()
    }

    /// The simulation horizon.
    #[must_use]
    pub fn horizon(&self) -> f64 {
        self.horizon
    }
}

#[derive(Debug, Clone)]
struct JumpTable {
    exit_rates: Vec<f64>,
    row_offsets: Vec<usize>,
    entries: Vec<(f64, usize)>,
}

impl JumpTable {
    fn from_generator(generator: &GeneratorMatrix) -> Result<Self> {
        let n = generator.n_states();
        let mut exit_rates = Vec::with_capacity(n);
        let mut row_offsets = Vec::with_capacity(n + 1);
        let mut entries = Vec::new();
        row_offsets.push(0);
        for i in 0..n {
            let lambda = -generator.data[(i, i)];
            exit_rates.push(lambda);
            let mut total = NeumaierAccumulator::new();
            let mut previous = 0.0;
            let mut destinations = (0..n)
                .filter(|&j| j != i && generator.data[(i, j)] > 0.0)
                .peekable();
            while let Some(j) = destinations.next() {
                total.add(generator.data[(i, j)])?;
                let more = destinations.peek().is_some();
                let endpoint = if more {
                    total.get_total()? / lambda
                } else {
                    1.0
                };
                if endpoint <= previous || (more && endpoint >= 1.0) {
                    return Err(Error::Computation(format!(
                        "collapsed migration interval in row {i}"
                    )));
                }
                entries.try_reserve(1).map_err(allocation_error)?;
                entries.push((endpoint, j));
                previous = endpoint;
            }
            row_offsets.push(entries.len());
        }
        Ok(Self {
            exit_rates,
            row_offsets,
            entries,
        })
    }
}

/// Simulator for generating rating paths from a generator matrix.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::credit::migration::{RatingScale, GeneratorMatrix, MigrationSimulator};
///
/// let scale = RatingScale::custom(vec!["AAA".to_string(), "D".to_string()], Some("D"))
///     .expect("valid scale");
/// let generator = GeneratorMatrix::new(scale, &[-0.1, 0.1, 0.0, 0.0])
///     .expect("valid generator");
/// let sim = MigrationSimulator::new(generator, 5.0).expect("valid simulator");
///
/// let paths = sim.simulate(0, 1000, 42, 0, 1000000).expect("valid simulation inputs");
/// assert_eq!(paths.len(), 1000);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "MigrationSimulatorWire")]
pub struct MigrationSimulator {
    /// The generator matrix.
    generator: GeneratorMatrix,
    /// Simulation horizon in years.
    horizon: f64,
    /// Precomputed competing-exponentials jump table (not serialized).
    #[serde(skip)]
    #[schemars(skip)]
    jump_table: JumpTable,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct MigrationSimulatorWire {
    generator: GeneratorMatrix,
    horizon: f64,
}

impl TryFrom<MigrationSimulatorWire> for MigrationSimulator {
    type Error = Error;

    fn try_from(wire: MigrationSimulatorWire) -> Result<Self> {
        Self::new(wire.generator, wire.horizon)
    }
}

/// Batch of simulated rating trajectories produced by [`MigrationSimulator::simulate`].
///
/// Wraps the simulated [`RatingPath`] values in simulation order and exposes
/// summary statistics (`default_frequency`) and canonical tabular export (`to_table`).
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RatingPathsWire")]
#[schemars(!try_from,deny_unknown_fields)]
pub struct RatingPaths {
    /// Simulated rating paths in simulation order.
    paths: Vec<RatingPath>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RatingPathsWire {
    paths: Vec<RatingPath>,
}

impl TryFrom<RatingPathsWire> for RatingPaths {
    type Error = Error;
    fn try_from(wire: RatingPathsWire) -> Result<Self> {
        Self::new(wire.paths)
    }
}

impl RatingPaths {
    /// Wrap a vector of simulated paths into a [`RatingPaths`] batch.
    ///
    /// # Arguments
    ///
    /// * `paths` - Simulated rating trajectories in simulation order.
    pub fn new(paths: Vec<RatingPath>) -> Result<Self> {
        validate_population(&paths)?;
        Ok(Self { paths })
    }

    /// Borrow the underlying slice of simulated paths.
    #[must_use]
    pub fn paths(&self) -> &[RatingPath] {
        &self.paths
    }

    /// Number of simulated paths in the batch.
    #[must_use]
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    /// Whether the batch contains no paths.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// Return the path at zero-based `index`, or `None` if out of bounds.
    ///
    /// # Arguments
    ///
    /// * `index` - Zero-based path index in simulation order.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&RatingPath> {
        self.paths.get(index)
    }

    /// Iterate over the simulated paths in simulation order.
    pub fn iter(&self) -> std::slice::Iter<'_, RatingPath> {
        self.paths.iter()
    }

    /// Fraction reaching designated default, absent for empty or undesignated samples.
    #[must_use]
    pub fn default_frequency(&self) -> Option<f64> {
        frequency(&self.paths)
    }

    /// Export every transition event across all paths as a canonical long table.
    ///
    /// Columns: `path` (`Int64`, zero-based path index), `time` (`Float64`,
    /// transition time in years), `state` (`Int64`, zero-based state index),
    /// and `label` (`Utf8`, rating label on the path's scale).
    ///
    /// # Errors
    ///
    /// Returns an error if any path or state index exceeds `i64::MAX` or if
    /// table construction fails.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let mut path_col: Vec<i64> = Vec::new();
        let mut time_col: Vec<f64> = Vec::new();
        let mut state_col: Vec<i64> = Vec::new();
        let mut label_col: Vec<String> = Vec::new();
        for (index, path) in self.paths.iter().enumerate() {
            let path_i64 = i64::try_from(index).map_err(|err| {
                finstack_quant_core::Error::Validation(format!("path index overflow: {err}"))
            })?;
            for &(time, state) in path.transitions() {
                let state_i64 = i64::try_from(state).map_err(|err| {
                    finstack_quant_core::Error::Validation(format!("state index overflow: {err}"))
                })?;
                path_col.push(path_i64);
                time_col.push(time);
                state_col.push(state_i64);
                label_col.push(path.scale().label_of(state).unwrap_or_default().to_owned());
            }
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("path", TableColumnData::Int64(path_col)),
                TableColumn::float64("time", time_col),
                TableColumn::new("state", TableColumnData::Int64(state_col)),
                TableColumn::new("label", TableColumnData::String(label_col)),
            ],
            Default::default(),
        )
    }
}

impl Deref for RatingPaths {
    type Target = [RatingPath];

    fn deref(&self) -> &Self::Target {
        &self.paths
    }
}

impl AsRef<[RatingPath]> for RatingPaths {
    fn as_ref(&self) -> &[RatingPath] {
        &self.paths
    }
}

impl Index<usize> for RatingPaths {
    type Output = RatingPath;

    fn index(&self, index: usize) -> &Self::Output {
        &self.paths[index]
    }
}

impl IntoIterator for RatingPaths {
    type Item = RatingPath;
    type IntoIter = std::vec::IntoIter<RatingPath>;

    fn into_iter(self) -> Self::IntoIter {
        self.paths.into_iter()
    }
}

impl<'a> IntoIterator for &'a RatingPaths {
    type Item = &'a RatingPath;
    type IntoIter = std::slice::Iter<'a, RatingPath>;

    fn into_iter(self) -> Self::IntoIter {
        self.paths.iter()
    }
}

fn validate_population(paths: &[RatingPath]) -> Result<()> {
    if let Some(first) = paths.first()
        && paths.iter().any(|path| {
            path.horizon.partial_cmp(&first.horizon) != Some(std::cmp::Ordering::Equal)
                || path.transitions[0].1 != first.transitions[0].1
                || path.scale != first.scale
        })
    {
        return Err(Error::Validation(
            "default frequency requires one scale, horizon and starting state".into(),
        ));
    }
    Ok(())
}

fn frequency(paths: &[RatingPath]) -> Option<f64> {
    paths.first()?.scale.default_state()?;
    Some(paths.iter().filter(|path| path.defaulted()).count() as f64 / paths.len() as f64)
}

/// Conditional fraction reaching designated default, unavailable for empty or undesignated samples.
///
/// # Arguments
///
/// * `paths` - Valid histories sharing a scale, starting state and elapsed duration.
pub fn default_frequency(paths: &[RatingPath]) -> Result<Option<f64>> {
    validate_population(paths)?;
    Ok(frequency(paths))
}

fn allocation_error(err: std::collections::TryReserveError) -> Error {
    Error::Computation(format!("migration allocation failed: {err}"))
}

fn check_work(paths: usize, budget: u64) -> Result<()> {
    if paths == 0 || budget == 0 || paths as u64 > budget {
        return Err(Error::Validation(
            "positive path count and work budget covering all starts required".into(),
        ));
    }
    Ok(())
}

impl MigrationSimulator {
    /// Create a new simulator.
    ///
    /// # Errors
    ///
    /// Rejects an invalid duration or a collapsed destination interval.
    ///
    /// # Arguments
    ///
    /// * `generator` - Validated annual transition intensities in canonical scale order.
    /// * `horizon` - Finite nonnegative elapsed model years.
    pub fn new(generator: GeneratorMatrix, horizon: f64) -> Result<Self> {
        if !horizon.is_finite() || horizon < 0.0 {
            return Err(Error::Validation(format!(
                "horizon must be nonnegative, got {horizon}"
            )));
        }
        let jump_table = JumpTable::from_generator(&generator)?;
        Ok(Self {
            generator,
            horizon,
            jump_table,
        })
    }

    /// Simulate `n_paths` independent rating paths from `initial_state` with
    /// a seeded PCG64 generator.
    ///
    /// Replay uses the same seed, stream, job order and target math implementation.
    ///
    /// # Arguments
    ///
    /// * `initial_state` - Zero-based starting state index in scale order.
    /// * `n_paths` - Number of independent paths to generate.
    /// * `seed` - Seed of the PCG64 generator.
    /// * `stream` - PCG64 stream selector shared across paths in this call.
    /// * `work_budget` - Positive limit on path starts plus attempted holding draws, including censored draws.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `initial_state` is outside the scale.
    pub fn simulate(
        &self,
        initial_state: usize,
        n_paths: usize,
        seed: u64,
        stream: u64,
        work_budget: u64,
    ) -> Result<RatingPaths> {
        let n_states = self.generator.n_states();
        if initial_state >= n_states {
            return Err(Error::Validation(format!(
                "state index {initial_state} is out of range for {n_states} states"
            )));
        }
        check_work(n_paths, work_budget)?;
        let mut paths = Vec::new();
        paths.try_reserve_exact(n_paths).map_err(allocation_error)?;
        let mut rng = Pcg64Rng::new(seed, stream);
        let mut remaining = work_budget;
        let scale = Arc::new(self.generator.scale.clone());
        for _ in 0..n_paths {
            let mut transitions = Vec::new();
            self.draw(
                initial_state,
                &mut rng,
                &mut remaining,
                Some(&mut transitions),
            )?;
            paths.push(RatingPath {
                transitions,
                scale: Arc::clone(&scale),
                horizon: self.horizon,
            });
        }
        RatingPaths::new(paths)
    }

    /// Estimate the transition matrix by simulation with a seeded PCG64
    /// generator.
    ///
    /// Runs `n_paths_per_state` paths from every state and records the terminal
    /// state at `self.horizon` to build the empirical transition matrix.
    ///
    /// # Arguments
    ///
    /// * `n_paths_per_state` - Paths simulated from every starting state;
    ///   must be positive.
    /// * `seed` - Seed of the PCG64 generator.
    /// * `stream` - PCG64 stream selector shared across paths in this call.
    /// * `work_budget` - Positive limit on path starts plus attempted holding draws, including censored draws.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `n_paths_per_state` is zero.
    pub fn simulated_transition_matrix(
        &self,
        n_paths_per_state: usize,
        seed: u64,
        stream: u64,
        work_budget: u64,
    ) -> Result<TransitionMatrix> {
        use super::matrix::MigrationSample;
        let n = self.generator.n_states();
        let paths = n_paths_per_state
            .checked_mul(n)
            .ok_or_else(|| Error::Validation("migration path count overflow".into()))?;
        check_work(paths, work_budget)?;
        let mut rng = Pcg64Rng::new(seed, stream);
        let mut remaining = work_budget;
        let mut counts = Vec::new();
        counts.try_reserve_exact(n).map_err(allocation_error)?;
        let mut data = Vec::new();
        data.try_reserve_exact(self.generator.data.len())
            .map_err(allocation_error)?;
        for from in 0..n {
            let mut row = Vec::new();
            row.try_reserve_exact(n).map_err(allocation_error)?;
            row.resize(n, 0usize);
            for _ in 0..n_paths_per_state {
                let to = self.draw(from, &mut rng, &mut remaining, None)?;
                row[to] += 1;
            }
            data.extend(
                row.iter()
                    .map(|&count| count as f64 / n_paths_per_state as f64),
            );
            counts.push(row);
        }
        let mut matrix = TransitionMatrix::computed(
            self.generator.scale.clone(),
            nalgebra::DMatrix::from_row_slice(n, n, &data),
            self.horizon,
            |i| self.jump_table.exit_rates[i] == 0.0,
        )?;
        matrix.sample = Some(MigrationSample {
            terminal_counts: counts,
            paths_per_state: n_paths_per_state,
            seed,
            stream,
            work_budget,
        });
        Ok(matrix)
    }

    fn draw(
        &self,
        initial: usize,
        rng: &mut Pcg64Rng,
        remaining: &mut u64,
        mut history: Option<&mut Vec<(f64, usize)>>,
    ) -> Result<usize> {
        let mut t = 0.0;
        let mut state = initial;
        charge(remaining)?;
        loop {
            if let Some(ref mut events) = history {
                events.try_reserve(1).map_err(allocation_error)?;
                events.push((t, state));
            }
            let lambda = self.jump_table.exit_rates[state];
            if t.partial_cmp(&self.horizon) == Some(std::cmp::Ordering::Equal) || lambda == 0.0 {
                return Ok(state);
            }
            charge(remaining)?;
            let k = (rng.uniform() * 4_503_599_627_370_496.0).floor();
            let v = (2.0 * k + 1.0) / 9_007_199_254_740_992.0;
            let exponential = -(-v).ln_1p();
            let available = self.horizon - t;
            // The scaled comparison handles tiny exit rates without overflowing a hold.
            if lambda < 1.0 && exponential > lambda * f64::MAX {
                return Ok(state);
            }
            let hold = exponential / lambda;
            if hold > available {
                return Ok(state);
            }
            let time = t + hold;
            if !time.is_finite() || time <= t || time > self.horizon {
                return Err(Error::Computation(
                    "migration clock cannot represent an in-horizon event".into(),
                ));
            }
            let u = rng.uniform();
            let offsets = &self.jump_table.row_offsets;
            let row = &self.jump_table.entries[offsets[state]..offsets[state + 1]];
            let index = row.partition_point(|&(end, _)| end <= u);
            state = row
                .get(index)
                .ok_or_else(|| Error::Computation("unresolved migration destination".into()))?
                .1;
            t = time;
        }
    }

    /// The generator matrix.
    #[must_use]
    pub fn generator(&self) -> &GeneratorMatrix {
        &self.generator
    }

    /// The simulation horizon.
    #[must_use]
    pub fn horizon(&self) -> f64 {
        self.horizon
    }
}

fn charge(remaining: &mut u64) -> Result<()> {
    *remaining = remaining
        .checked_sub(1)
        .ok_or_else(|| Error::Computation("migration work budget exhausted".into()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_round_trip_rebuilds_jump_table_and_preserves_paths() -> Result<()> {
        let scale = RatingScale::custom(
            vec!["A".to_string(), "B".to_string(), "D".to_string()],
            Some("D"),
        )?;
        let generator =
            GeneratorMatrix::new(scale, &[-0.2, 0.15, 0.05, 0.04, -0.14, 0.1, 0.0, 0.0, 0.0])?;
        let original = MigrationSimulator::new(generator, 5.0)?;
        let json =
            serde_json::to_string(&original).map_err(|e| Error::Validation(e.to_string()))?;
        let deserialized: MigrationSimulator =
            serde_json::from_str(&json).map_err(|e| Error::Validation(e.to_string()))?;

        let orig_paths = original.simulate(0, 32, 42, 0, 1000000)?;
        let round_paths = deserialized.simulate(0, 32, 42, 0, 1000000)?;
        assert_eq!(orig_paths.len(), round_paths.len());
        for (a, b) in orig_paths.iter().zip(round_paths.iter()) {
            assert_eq!(a.transitions(), b.transitions());
        }
        Ok(())
    }
}
