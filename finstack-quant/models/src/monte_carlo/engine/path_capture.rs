//! Fixed-size capture policy and deterministic path selection.

use super::config::MAX_CAPTURED_PATHS;
use crate::monte_carlo::paths::{PathPoint, SimulatedPath};
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::{Error, Result};
use std::ops::Range;

/// Selects how simulated paths are captured for diagnostics.
///
/// Use [`PathCaptureMode::All`] when every path should be retained. Use
/// [`PathCaptureMode::Sample`] when you only need a deterministic subset for
/// plotting or debugging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathCaptureMode {
    /// Capture every simulated path.
    All,
    /// Capture a deterministic sample of paths.
    ///
    /// Rank physical path IDs by their seeded integer score and then by
    /// ID, retaining exactly the lowest scores independently of pricing draws.
    Sample {
        /// Exact number of paths to retain.
        count: usize,
        /// Seed controlling the deterministic sampling decision.
        seed: u64,
    },
}

/// Configures optional path capture during Monte Carlo pricing.
///
/// Captured paths include state vectors and optionally available payoff
/// snapshots at each time step. The engine validates that sampled capture counts
/// are between `1` and `num_paths`, and that capture is not combined with
/// antithetic pricing.
#[derive(Debug, Clone)]
pub struct PathCaptureConfig {
    /// Whether path capture is enabled
    pub enabled: bool,
    /// Capture mode (all paths or sample)
    pub capture_mode: PathCaptureMode,
    /// Whether to capture payoff values at each timestep
    pub capture_payoffs: bool,
}

impl PathCaptureConfig {
    /// Create a disabled path-capture configuration.
    ///
    /// # Returns
    ///
    /// A configuration with capture disabled and no payoff snapshots.
    pub fn new() -> Self {
        Self {
            enabled: false,
            capture_mode: PathCaptureMode::All,
            capture_payoffs: false,
        }
    }

    /// Enable capture for every simulated path.
    ///
    /// # Returns
    ///
    /// A configuration that records all paths but does not capture intermediate
    /// payoff values unless [`Self::with_payoffs`] is called.
    pub fn all() -> Self {
        Self {
            enabled: true,
            capture_mode: PathCaptureMode::All,
            capture_payoffs: false,
        }
    }

    /// Enable capture for a deterministic sample of paths.
    ///
    /// # Arguments
    ///
    /// * `count` - Exact number of captured paths. Runtime
    ///   validation requires `1 <= count <= min(num_paths, 100_000)`.
    /// * `seed` - Sampling seed used in the hash-based selection rule.
    ///
    /// # Returns
    ///
    /// A configuration that ranks all path IDs once and retains exactly `count`.
    pub fn sample(count: usize, seed: u64) -> Self {
        Self {
            enabled: true,
            capture_mode: PathCaptureMode::Sample { count, seed },
            capture_payoffs: false,
        }
    }

    /// Record payoff snapshots at each captured time step.
    ///
    /// # Returns
    ///
    /// The same configuration with `capture_payoffs` enabled.
    pub fn with_payoffs(mut self) -> Self {
        self.capture_payoffs = true;
        self
    }

    /// Validate the requested count without allocating or ranking any IDs.
    pub(in crate::monte_carlo) fn retained_count(&self, num_paths: usize) -> Result<usize> {
        if !self.enabled {
            return Ok(0);
        }
        let count = match self.capture_mode {
            PathCaptureMode::All => num_paths,
            PathCaptureMode::Sample { count, .. } => count,
        };
        if count == 0 || count > num_paths {
            return Err(Error::Validation(format!(
                "Path capture sample count must be between 1 and num_paths (got {count})"
            )));
        }
        if count > MAX_CAPTURED_PATHS {
            return Err(Error::Validation(format!(
                "Path capture budget exceeded (maximum {MAX_CAPTURED_PATHS} paths)"
            )));
        }
        Ok(count)
    }

    /// Budget the selected paths, including origin points, spilled state,
    /// ranked IDs and one retained PV per path for quantile computation.
    pub(in crate::monte_carlo) fn storage_bytes(
        &self,
        num_paths: usize,
        steps: usize,
        state_dim: usize,
        use_parallel: bool,
    ) -> Result<usize> {
        let requested = self.retained_count(num_paths)?;
        if requested == 0 {
            return Ok(0);
        }
        let over_budget = || {
            Error::Validation(format!(
                "Path capture budget exceeded (maximum {MAX_WORKSPACE_BYTES} bytes)"
            ))
        };
        let selection = if requested < num_paths {
            size_of::<(u64, usize)>()
        } else {
            0
        };
        // While native workers hold per-chunk path headers, the final
        // vector has also reserved its headers. The points are only moved.
        // The chunk buffers are gone before quantile computation. Ranking
        // storage may still be live (e.g. in the Sobol pricer).
        let chunk_header = if use_parallel && !cfg!(target_arch = "wasm32") {
            size_of::<SimulatedPath>()
        } else {
            0
        };
        let scratch = selection + chunk_header.max(size_of::<f64>());
        let spilled = if state_dim > PathPoint::new(0, 0.0).state.inline_size() {
            state_dim
                .checked_mul(size_of::<f64>())
                .ok_or_else(over_budget)?
        } else {
            0
        };
        size_of::<PathPoint>()
            .checked_add(spilled)
            .and_then(|n| n.checked_mul(steps.checked_add(1)?))
            .and_then(|n| n.checked_add(size_of::<SimulatedPath>() + scratch))
            .and_then(|n| n.checked_mul(requested))
            .filter(|&bytes| bytes <= MAX_WORKSPACE_BYTES)
            .ok_or_else(over_budget)
    }

    /// Select once before drawing paths. The heap never holds more than k IDs.
    pub(crate) fn selection(&self, num_paths: usize) -> Result<PathSelection> {
        let count = self.retained_count(num_paths)?;
        if count == 0 {
            return Ok(PathSelection::None);
        }
        let PathCaptureMode::Sample { seed, .. } = self.capture_mode else {
            return Ok(PathSelection::All);
        };
        if count == num_paths {
            return Ok(PathSelection::All);
        }
        let mut heap = std::collections::BinaryHeap::new();
        heap.try_reserve_exact(count)
            .map_err(|_| Error::Validation("cannot reserve path selection".into()))?;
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

pub(crate) enum PathSelection {
    None,
    All,
    Ranked(Vec<(u64, usize)>),
}

impl PathSelection {
    fn count(&self, range: Range<usize>) -> usize {
        match self {
            Self::None => 0,
            Self::All => range.len(),
            Self::Ranked(keys) => {
                keys.partition_point(|&(_, i)| i < range.end)
                    - keys.partition_point(|&(_, i)| i < range.start)
            }
        }
    }
    pub(crate) fn reserve(&self, range: Range<usize>) -> Result<Vec<SimulatedPath>> {
        let mut paths = Vec::new();
        paths
            .try_reserve_exact(self.count(range))
            .map_err(|_| Error::Validation("cannot reserve captured paths".into()))?;
        Ok(paths)
    }

    pub(crate) fn contains(&self, id: usize) -> bool {
        match self {
            Self::None => false,
            Self::All => true,
            Self::Ranked(keys) => keys.binary_search_by_key(&id, |&(_, i)| i).is_ok(),
        }
    }
}

impl Default for PathCaptureConfig {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn parallel_capture_charges_the_merge_buffer_before_allocation() {
        let capture = PathCaptureConfig::all();
        let steps = 64;
        let serial = capture.storage_bytes(1, steps, 1, false).unwrap();
        let count = MAX_WORKSPACE_BYTES / serial;
        assert!(count <= MAX_CAPTURED_PATHS);
        assert!(capture.storage_bytes(count, steps, 1, false).is_ok());
        assert!(capture.storage_bytes(count, steps, 1, true).is_err());

        // Both copies of the headers coexist, but the path points stay put.
        let per_path = (steps + 1) * size_of::<PathPoint>() + 2 * size_of::<SimulatedPath>();
        let admitted = MAX_WORKSPACE_BYTES / per_path;
        assert_eq!(
            capture.storage_bytes(admitted, steps, 1, true).unwrap(),
            admitted * per_path
        );
        assert!(capture.storage_bytes(admitted + 1, steps, 1, true).is_err());
    }

    #[test]
    fn capture_storage_is_charged_only_for_the_retained_paths() {
        let steps = 252;
        let paths = 100_000;
        assert_eq!(
            PathCaptureConfig::default()
                .storage_bytes(paths, steps, 1, false)
                .unwrap(),
            0
        );
        assert!(
            PathCaptureConfig::all()
                .storage_bytes(paths, steps, 1, false)
                .is_err()
        );
        assert!(
            PathCaptureConfig::all()
                .storage_bytes(2, usize::MAX, 1, false)
                .is_err()
        );
        let sampled = PathCaptureConfig::sample(100, 7);
        let retained = 100;
        let full = PathCaptureConfig::all();
        assert_eq!(
            full.storage_bytes(1, 1, 1, false).unwrap(),
            size_of::<SimulatedPath>() + 2 * size_of::<PathPoint>() + size_of::<f64>()
        );

        assert_eq!(
            sampled.storage_bytes(retained, steps, 1, false).unwrap(),
            full.storage_bytes(retained, steps, 1, false).unwrap()
        );
        assert!(
            sampled.storage_bytes(paths, steps, 1, false).unwrap()
                > full.storage_bytes(retained, steps, 1, false).unwrap()
        );
        assert!(
            full.storage_bytes(retained, steps, 16, false).unwrap()
                > full.storage_bytes(retained, steps, 1, false).unwrap()
        );
    }

    #[test]
    fn exact_capture_is_bounded_and_preserves_id_order() {
        let ids = |config: PathCaptureConfig, n| {
            let selection = config.selection(n).unwrap();
            (0..n)
                .filter(|&id| selection.contains(id))
                .collect::<Vec<_>>()
        };
        assert!(ids(PathCaptureConfig::default(), 10).is_empty());
        assert_eq!(ids(PathCaptureConfig::sample(3, 17), 10), [2, 3, 5]);
        assert_eq!(
            ids(PathCaptureConfig::sample(10, 42), 10),
            ids(PathCaptureConfig::all(), 10)
        );
        assert_eq!(
            ids(PathCaptureConfig::sample(100_000, 42), 1_000_000).len(),
            100_000
        );
        assert!(
            PathCaptureConfig::sample(100_001, 42)
                .selection(1_000_000)
                .is_err()
        );
    }
}
