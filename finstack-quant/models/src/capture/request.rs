//! Admission, exact membership and bounds for captured physical trajectories.

use super::CapturedPath;
use finstack_quant_core::{Error, Result, math::MAX_WORKSPACE_BYTES};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Shared limits for the retained part of a numerical price.
#[derive(Debug, Default)]
pub struct CaptureBudget {
    pub(super) used: usize,
}

impl CaptureBudget {
    /// Maximum number of physical paths in an in-memory dataset.
    pub const MAX_PATHS: usize = 100_000;
    /// Storage budget in bytes, independent of the pricing workspace.
    pub const MAX_BYTES: usize = MAX_WORKSPACE_BYTES;

    /// Budget the retained outcome map, including spare node slots and key storage.
    ///
    /// # Arguments
    ///
    /// * `count` - Number of distinct outcomes retained on one physical path.
    /// * `name_bytes` - Combined byte capacity of their owned names.
    pub fn outcome_bytes(count: usize, name_bytes: usize) -> usize {
        // A nonempty BTreeMap allocates a whole node even for one outcome.
        // Allow 512 bytes (11 string/value slots, links and header) per
        // five entries, the minimum occupancy of a non-root node.
        count
            .div_ceil(5)
            .saturating_mul(512)
            .saturating_add(name_bytes)
    }

    /// Account for an additional diagnostic allocation.
    ///
    /// # Arguments
    ///
    /// * `bytes` - Additional retained capacity in bytes.
    pub fn charge(&mut self, bytes: usize) -> Result<()> {
        self.used = self
            .used
            .checked_add(bytes)
            .filter(|&size| size <= Self::MAX_BYTES)
            .ok_or_else(over_budget)?;
        Ok(())
    }
}

pub(crate) fn over_budget() -> Error {
    Error::Validation("Path capture budget exceeded (maximum 512000000 bytes)".into())
}

/// Claim capacity before growing an observation buffer. Simultaneously live
/// legs and workers debit the same counter without synchronizing their data.
pub(crate) fn charge_capacity(remaining: &AtomicUsize, bytes: usize) -> Result<()> {
    remaining
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
            n.checked_sub(bytes)
        })
        .map(|_| ())
        .map_err(|_| over_budget())
}

/// Allocate an initially empty coordinate column after reserving its byte cost.
fn reserve<T>(remaining: &AtomicUsize, buffer: &mut Vec<T>, count: usize) -> Result<()> {
    let bytes = count.checked_mul(size_of::<T>()).ok_or_else(over_budget)?;
    charge_capacity(remaining, bytes)?;
    buffer.try_reserve_exact(count).map_err(|_| over_budget())
}

/// Physical trajectory membership policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PathMode {
    /// Every trajectory, in simulation order.
    All,
    /// Exactly the requested number of physical trajectories.
    Sample,
}

fn enabled() -> bool {
    true
}

/// Selection and retained contents of priced paths. Outcomes are always kept.
/// Disable states, events and cashflows for a scalar-only export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PathRequest {
    /// All trajectories or a fixed seeded subset.
    pub mode: PathMode,
    /// Exact sample size in physical paths. Omit for all paths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<u32>")]
    pub count: Option<usize>,
    /// Independent, unsigned 64-bit selection seed encoded as a decimal string.
    #[serde(
        default,
        with = "finstack_quant_core::wire::optional_seed",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<finstack_quant_core::wire::SeedWire>")]
    pub seed: Option<u64>,
    /// Retain the model's named state coordinates at the actual knots.
    #[serde(default = "enabled")]
    pub states: bool,
    /// Retain observed decisions, triggers and other economic events.
    #[serde(default = "enabled")]
    pub events: bool,
    /// Retain typed cash emissions, schedules and dated discount factors.
    #[serde(default = "enabled")]
    pub cashflows: bool,
    /// Include available read-only payoff snapshots at observed knots.
    #[serde(default)]
    pub payoffs: bool,
}

impl PathRequest {
    /// Reserve only the requested columns before generating any observations.
    /// Both antithetic legs draw against the same remaining capacity.
    pub(crate) fn reserve_points(
        &self,
        path: &mut CapturedPath,
        remaining: &AtomicUsize,
        knots: usize,
        dimension: usize,
    ) -> Result<()> {
        // A summary needs one sortable PV per retained trajectory.
        charge_capacity(remaining, size_of::<f64>())?;
        if self.states || self.payoffs {
            reserve(remaining, &mut path.times, knots)?;
        }
        if self.states {
            let coordinates = knots.checked_mul(dimension).ok_or_else(over_budget)?;
            reserve(remaining, &mut path.states, coordinates)?;
        }
        if self.payoffs {
            reserve(remaining, &mut path.payoffs, knots)?;
        }
        Ok(())
    }

    /// Request all trajectories, including states, events and cashflows.
    pub fn all() -> Self {
        Self {
            mode: PathMode::All,
            count: None,
            seed: None,
            states: true,
            events: true,
            cashflows: true,
            payoffs: false,
        }
    }

    /// Select exactly the lowest ranked physical IDs by seeded unsigned score.
    ///
    /// # Arguments
    ///
    /// * `count` - Number of paths, from one to the smaller of 100,000 and the population.
    /// * `seed` - Selection seed, independent of the pricing stream.
    pub fn sample(count: usize, seed: u64) -> Self {
        Self {
            mode: PathMode::Sample,
            count: Some(count),
            seed: Some(seed),
            ..Self::all()
        }
    }

    /// Request available read-only payoff snapshots in addition to settlements.
    pub fn with_payoffs(mut self) -> Self {
        self.payoffs = true;
        self
    }

    /// Validate the mode, seed and count independently of any pricing model.
    pub fn validate(&self) -> Result<()> {
        match (self.mode, self.count, self.seed) {
            (PathMode::All, None, None)
            | (PathMode::Sample, Some(1..=CaptureBudget::MAX_PATHS), Some(_)) => Ok(()),
            _ => Err(Error::Validation(
                "sample requires a count from 1 to 100000 and a seed, all accepts neither".into(),
            )),
        }
    }

    /// Check selection against the actual physical population before pricing.
    ///
    /// # Arguments
    ///
    /// * `num_paths` - Number of physical trajectories including antithetic legs.
    pub fn retained_count(&self, num_paths: usize) -> Result<usize> {
        self.validate()?;
        let count = self.count.unwrap_or(num_paths);
        if count == 0 || count > num_paths || num_paths > u32::MAX as usize {
            return Err(Error::Validation(
                "Path capture sample count must be between 1 and num_paths".into(),
            ));
        }
        // Replaying sample membership visits every physical ID. Limit work
        // on restored input to the engine's largest paired population.
        if self.mode == PathMode::Sample
            && num_paths > 2 * crate::monte_carlo::engine::MAX_NUM_PATHS
        {
            return Err(Error::Validation(
                "sample population exceeds the maximum paired run".into(),
            ));
        }
        if count > CaptureBudget::MAX_PATHS && !super::streaming() {
            return Err(Error::Validation(
                "Path capture budget exceeded (maximum 100000 paths), use with_path_chunks".into(),
            ));
        }
        Ok(count)
    }

    /// Preflight fixed-size state, time, optional payoff and merge buffers.
    ///
    /// # Arguments
    ///
    /// * `num_paths` - Physical population of the pricing run.
    /// * `steps` - Maximum number of intervals, excluding the origin.
    /// * `state_dim` - Number of state coordinates at each knot.
    /// * `use_parallel` - Whether chunk headers can coexist with the merge buffer.
    pub fn storage_bytes(
        &self,
        num_paths: usize,
        steps: usize,
        state_dim: usize,
        use_parallel: bool,
    ) -> Result<usize> {
        // Owners that do not specify the sampling design can stage two legs.
        self.storage_bytes_for_run(num_paths, steps, state_dim, use_parallel, true)
    }

    pub(crate) fn storage_bytes_for_run(
        &self,
        num_paths: usize,
        steps: usize,
        state_dim: usize,
        use_parallel: bool,
        antithetic: bool,
    ) -> Result<usize> {
        let count = self.retained_count(num_paths)?;
        let streamed = super::streaming() && self.mode == PathMode::All;
        let selected = if count < num_paths {
            size_of::<(u64, usize)>()
        } else {
            0
        };
        let worker = if use_parallel && !streamed && !cfg!(target_arch = "wasm32") {
            size_of::<CapturedPath>()
        } else {
            0
        };
        let mut point = if self.states || self.payoffs {
            8usize
        } else {
            0
        };
        if self.states {
            point = point
                .checked_add(state_dim.checked_mul(8).ok_or_else(over_budget)?)
                .ok_or_else(over_budget)?;
        }
        if self.payoffs {
            point = point
                .checked_add(size_of::<Option<f64>>())
                .ok_or_else(over_budget)?;
        }
        let unit = steps
            .checked_add(1)
            .and_then(|n| n.checked_mul(point))
            .and_then(|bytes| {
                bytes.checked_add(size_of::<CapturedPath>() + size_of::<f64>() + worker + selected)
            })
            .ok_or_else(over_budget)?;
        let (retained, unused_headers) = if streamed {
            use super::paths::{CHUNK_BYTES, CHUNK_PATHS};
            // A full block can still be live when the next group begins.
            // Both new legs coexist until the payoff has been evaluated.
            let incoming = count.min(1 + usize::from(antithetic));
            let buffered = (count - incoming).min(CHUNK_PATHS).min(CHUNK_BYTES / unit);
            let live = buffered + incoming;
            (live, count.min(CHUNK_PATHS).saturating_sub(live))
        } else {
            (count, 0)
        };
        unit.checked_mul(retained)
            .and_then(|n| n.checked_add(unused_headers * size_of::<CapturedPath>()))
            .filter(|&b| b <= CaptureBudget::MAX_BYTES)
            .ok_or_else(over_budget)
    }

    /// Rank physical IDs without consuming pricing draws or allocating the full population.
    ///
    /// # Arguments
    ///
    /// * `num_paths` - Number of physical paths in the price.
    pub fn selection(&self, num_paths: usize) -> Result<PathSelection> {
        let count = self.retained_count(num_paths)?;
        if count == num_paths {
            return Ok(PathSelection::All);
        }
        let seed = self
            .seed
            .ok_or_else(|| Error::Validation("sample seed required".into()))?;
        let mut heap = std::collections::BinaryHeap::new();
        heap.try_reserve_exact(count).map_err(|_| over_budget())?;
        for id in 0..num_paths {
            let candidate = (score(id, seed), id);
            if heap.len() < count {
                heap.push(candidate);
            } else if let Some(mut largest) = heap.peek_mut()
                && candidate < *largest
            {
                *largest = candidate;
            }
        }
        let mut keys = heap.into_vec();
        keys.sort_unstable_by_key(|&(_, id)| id);
        Ok(PathSelection::Ranked(keys))
    }
}

fn score(id: usize, seed: u64) -> u64 {
    const M: u64 = 0x9e3779b97f4a7c15;
    let mut h = ((id as u64).wrapping_mul(M) ^ seed).wrapping_mul(M);
    h = (h ^ (h >> 16)).wrapping_mul(0x85ebca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2ae35);
    h ^ (h >> 16)
}

/// Immutable selection shared by workers. Ranked entries are ordered by ID.
#[derive(Debug, Clone)]
pub enum PathSelection {
    /// Capture disabled.
    None,
    /// Full population.
    All,
    /// Pinned score and physical ID.
    Ranked(Vec<(u64, usize)>),
}
impl PathSelection {
    /// Whether this path should allocate diagnostics.
    ///
    /// # Arguments
    ///
    /// * `id` - Zero-based physical trajectory ID.
    pub fn contains(&self, id: usize) -> bool {
        match self {
            Self::None => false,
            Self::All => true,
            Self::Ranked(ids) => ids.binary_search_by_key(&id, |&(_, i)| i).is_ok(),
        }
    }
    /// Reserve only the diagnostic headers selected in a worker's range.
    ///
    /// # Arguments
    ///
    /// * `range` - Half-open physical path interval owned by this worker.
    pub fn reserve(&self, range: std::ops::Range<usize>) -> Result<Vec<CapturedPath>> {
        if range.is_empty() {
            return Ok(Vec::new());
        }
        let size = match self {
            Self::None => 0,
            Self::All => range.len(),
            Self::Ranked(ids) => {
                ids.partition_point(|&(_, i)| i < range.end)
                    - ids.partition_point(|&(_, i)| i < range.start)
            }
        };
        let mut out = Vec::new();
        out.try_reserve_exact(size).map_err(|_| over_budget())?;
        Ok(out)
    }
}
