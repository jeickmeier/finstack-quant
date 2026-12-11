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
//! 2. If λ ≈ 0 (absorbing state): record and stop.
//! 3. Draw holding time τ ~ Exp(λ), i.e. τ = −ln(U₁) / λ.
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

use finstack_quant_core::math::random::Pcg64Rng;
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
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "RatingPathWire")]
#[cfg_attr(feature = "json-schema", schemars(!try_from))]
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
        if !wire.horizon.is_finite() || wire.horizon <= 0.0 {
            return Err(Error::Validation(format!(
                "horizon must be positive, got {}",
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
    /// Returns the initial state if `t < 0` and the terminal state if `t > horizon`.
    #[must_use]
    pub fn state_at(&self, t: f64) -> usize {
        // Find the last transition at or before t.
        let mut state = self.transitions[0].1;
        for &(time, s) in &self.transitions {
            if time <= t {
                state = s;
            } else {
                break;
            }
        }
        state
    }

    /// State label at time t.
    ///
    /// Returns `"UNKNOWN"` if the index is out of range (should never happen
    /// for well-formed paths).
    #[must_use]
    pub fn label_at(&self, t: f64) -> &str {
        let idx = self.state_at(t);
        self.scale.label_of(idx).unwrap_or("UNKNOWN")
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
    n_states: usize,
    exit_rates: Vec<f64>,
    absorbing: Vec<bool>,
    row_offsets: Vec<usize>,
    entries: Vec<(f64, usize)>,
}

impl JumpTable {
    fn from_generator(generator: &GeneratorMatrix) -> Self {
        let n = generator.n_states();
        let mut exit_rates = Vec::with_capacity(n);
        let mut absorbing = Vec::with_capacity(n);
        let mut row_offsets = Vec::with_capacity(n + 1);
        let mut entries = Vec::new();
        row_offsets.push(0);

        for state in 0..n {
            let lambda: f64 = (0..n)
                .filter(|&j| j != state)
                .map(|j| generator.data[(state, j)].max(0.0))
                .sum();
            absorbing.push(-generator.data[(state, state)] < 1e-15);
            if lambda < 1e-15 {
                exit_rates.push(0.0);
                row_offsets.push(entries.len());
                continue;
            }
            exit_rates.push(lambda);
            let mut cumulative = 0.0;
            for j in 0..n {
                if j != state {
                    let rate = generator.data[(state, j)];
                    if rate > 0.0 {
                        cumulative += rate / lambda;
                        entries.push((cumulative, j));
                    }
                }
            }
            row_offsets.push(entries.len());
        }

        Self {
            n_states: n,
            exit_rates,
            absorbing,
            row_offsets,
            entries,
        }
    }
}

/// Simulator for generating rating paths from a generator matrix.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::credit::migration::{RatingScale, GeneratorMatrix, MigrationSimulator};
///
/// let scale = RatingScale::custom(vec!["AAA".to_string(), "D".to_string()], None)
///     .expect("valid scale");
/// let generator = GeneratorMatrix::new(scale, &[-0.1, 0.1, 0.0, 0.0])
///     .expect("valid generator");
/// let sim = MigrationSimulator::new(generator, 5.0).expect("valid simulator");
///
/// let paths = sim.simulate(0, 1000, 42).expect("valid simulation inputs");
/// assert_eq!(paths.len(), 1000);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "MigrationSimulatorWire")]
pub struct MigrationSimulator {
    /// The generator matrix.
    generator: GeneratorMatrix,
    /// Simulation horizon in years.
    horizon: f64,
    /// Precomputed competing-exponentials jump table (not serialized).
    #[serde(skip)]
    #[cfg_attr(feature = "json-schema", schemars(skip))]
    jump_table: JumpTable,
}

#[derive(Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
/// summary statistics (`default_rate`) and canonical tabular export (`to_table`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RatingPaths {
    /// Simulated rating paths in simulation order.
    pub paths: Vec<RatingPath>,
}

impl RatingPaths {
    /// Wrap a vector of simulated paths into a [`RatingPaths`] batch.
    ///
    /// # Arguments
    ///
    /// * `paths` - Simulated rating trajectories in simulation order.
    #[must_use]
    pub fn new(paths: Vec<RatingPath>) -> Self {
        Self { paths }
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

    /// Fraction of simulated paths that end in default (`0.0` when empty).
    #[must_use]
    pub fn default_rate(&self) -> f64 {
        default_rate(&self.paths)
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
                TableColumn::new("time", TableColumnData::Float64(time_col)),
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

/// Fraction of simulated paths that end in default.
///
/// # Arguments
///
/// * `paths` - Simulated rating paths; an empty slice has a default rate of
///   zero.
#[must_use]
pub fn default_rate(paths: &[RatingPath]) -> f64 {
    if paths.is_empty() {
        return 0.0;
    }
    let defaulted = paths.iter().filter(|path| path.defaulted()).count();
    defaulted as f64 / paths.len() as f64
}

impl MigrationSimulator {
    /// Create a new simulator.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `horizon <= 0`.
    pub fn new(generator: GeneratorMatrix, horizon: f64) -> Result<Self> {
        if !horizon.is_finite() || horizon <= 0.0 {
            return Err(Error::Validation(format!(
                "horizon must be positive, got {horizon}"
            )));
        }
        let jump_table = JumpTable::from_generator(&generator);
        Ok(Self {
            generator,
            horizon,
            jump_table,
        })
    }

    /// Simulate `n_paths` independent rating paths from `initial_state` with
    /// a seeded PCG64 generator.
    ///
    /// The generator is owned here, so equal seeds give equal paths in every
    /// host language.
    ///
    /// # Arguments
    ///
    /// * `initial_state` - Zero-based starting state index in scale order.
    /// * `n_paths` - Number of independent paths to generate.
    /// * `seed` - Seed of the PCG64 generator.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `initial_state` is outside the scale.
    pub fn simulate(&self, initial_state: usize, n_paths: usize, seed: u64) -> Result<RatingPaths> {
        let n_states = self.generator.n_states();
        if initial_state >= n_states {
            return Err(Error::Validation(format!(
                "state index {initial_state} is out of range for {n_states} states"
            )));
        }
        let mut rng = Pcg64Rng::new(seed, 0);
        let scale = Arc::new(self.generator.scale.clone());
        Ok(RatingPaths::new(
            (0..n_paths)
                .map(|_| {
                    simulate_path(
                        &self.jump_table,
                        &scale,
                        initial_state,
                        self.horizon,
                        &mut rng,
                    )
                })
                .collect(),
        ))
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
    ///
    /// # Errors
    ///
    /// Returns a validation error if `n_paths_per_state` is zero.
    pub fn empirical_matrix(
        &self,
        n_paths_per_state: usize,
        seed: u64,
    ) -> Result<TransitionMatrix> {
        if n_paths_per_state == 0 {
            return Err(Error::Validation(
                "paths per state must be positive".to_string(),
            ));
        }
        let mut rng = Pcg64Rng::new(seed, 0);
        let n = self.generator.n_states();
        // Flat row-major counts (index `from * n + to`) for cache-friendly
        // accumulation and a single allocation.
        let mut counts = vec![0usize; n * n];

        for from in 0..n {
            if self.jump_table.exit_rates[from] == 0.0 {
                counts[from * n + from] = n_paths_per_state;
                continue;
            }
            for _ in 0..n_paths_per_state {
                let to = simulate_terminal_state(&self.jump_table, from, self.horizon, &mut rng);
                counts[from * n + to] += 1;
            }
        }

        // Normalize each row to sum to 1.0 in place.
        let mut data = vec![0.0f64; n * n];
        for from in 0..n {
            let row = &counts[from * n..(from + 1) * n];
            let row_sum: usize = row.iter().sum();
            let divisor = row_sum as f64;
            for to in 0..n {
                data[from * n + to] = row[to] as f64 / divisor;
            }
        }

        TransitionMatrix::new(self.generator.scale.clone(), &data, self.horizon)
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

/// Run Gillespie's competing-exponentials scheme and return the terminal state.
///
/// `on_transition` receives each `(time, new_state)` transition. Both path
/// recording and terminal-only simulation use this loop and RNG draw order.
fn simulate_gillespie(
    jump_table: &JumpTable,
    initial_state: usize,
    horizon: f64,
    rng: &mut Pcg64Rng,
    mut on_transition: impl FnMut(f64, usize),
) -> usize {
    let mut t = 0.0;
    let mut state = initial_state;

    while let Some((jump_time, next_state)) = next_jump(jump_table, state, t, horizon, rng) {
        t = jump_time;
        state = next_state;
        on_transition(t, state);

        // Absorbing state (e.g., default): stop immediately.
        if jump_table.absorbing[state] {
            break;
        }
    }

    state
}

/// Draw the next `(time, state)` jump out of `state` at time `t`.
///
/// Returns `None` when `state` has no positive exit intensity or when the
/// Exp(lambda) holding time would carry the path past `horizon`. Draws one
/// uniform for the holding time and, when the jump lands inside the horizon,
/// one for the destination.
fn next_jump(
    jump_table: &JumpTable,
    state: usize,
    t: f64,
    horizon: f64,
    rng: &mut Pcg64Rng,
) -> Option<(f64, usize)> {
    debug_assert!(state < jump_table.n_states);
    let lambda = jump_table.exit_rates[state];
    if lambda == 0.0 {
        return None;
    }

    let u1: f64 = rng.uniform();
    let holding = -u1.ln() / lambda;
    if t + holding > horizon {
        return None;
    }

    // Draw the destination from precomputed cumulative Categorical(q_sj / lambda).
    let u2: f64 = rng.uniform();
    let row = &jump_table.entries[jump_table.row_offsets[state]..jump_table.row_offsets[state + 1]];
    let next_state = row
        .iter()
        .find(|&&(cum, _)| u2 < cum)
        .or_else(|| row.last())
        .map_or(state, |&(_, dest)| dest);
    Some((t + holding, next_state))
}

/// Simulate a single rating path using Gillespie's competing exponentials.
fn simulate_path(
    jump_table: &JumpTable,
    scale: &Arc<RatingScale>,
    initial_state: usize,
    horizon: f64,
    rng: &mut Pcg64Rng,
) -> RatingPath {
    let mut transitions = Vec::with_capacity(8);
    transitions.push((0.0, initial_state));
    simulate_gillespie(jump_table, initial_state, horizon, rng, |t, state| {
        transitions.push((t, state));
    });

    RatingPath {
        transitions,
        horizon,
        scale: Arc::clone(scale),
    }
}

/// Simulate one path without allocating a transition history.
fn simulate_terminal_state(
    jump_table: &JumpTable,
    initial_state: usize,
    horizon: f64,
    rng: &mut Pcg64Rng,
) -> usize {
    simulate_gillespie(jump_table, initial_state, horizon, rng, |_, _| {})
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

        let orig_paths = original.simulate(0, 32, 42)?;
        let round_paths = deserialized.simulate(0, 32, 42)?;
        assert_eq!(orig_paths.len(), round_paths.len());
        for (a, b) in orig_paths.iter().zip(round_paths.iter()) {
            assert_eq!(a.transitions(), b.transitions());
        }
        Ok(())
    }
}
