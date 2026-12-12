//! Execution, configuration, and diagnostics for Monte Carlo pricing.
//!
/// Selects how simulated paths are captured for diagnostics.
///
/// Use [`PathCaptureMode::All`] when every path should be retained. Use
/// [`PathCaptureMode::Sample`] when you only need a representative subset for
/// plotting or debugging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathCaptureMode {
    /// Capture every simulated path.
    All,
    /// Capture a deterministic sample of paths.
    ///
    /// The sample is selected by hashing `path_id` together with `seed` and
    /// comparing the result against the implied sampling probability
    /// `count / num_paths`. This makes the capture decision reproducible across
    /// serial and parallel runs, but the realized number of captured paths is
    /// generally close to `count`, not guaranteed to equal it exactly.
    Sample {
        /// Target number of paths to capture on average.
        count: usize,
        /// Seed controlling the deterministic sampling decision.
        seed: u64,
    },
}

/// Configures optional path capture during Monte Carlo pricing.
///
/// Captured paths can include state vectors, cashflows, and optionally payoff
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
    /// * `count` - Target number of captured paths on average. Runtime
    ///   validation requires `1 <= count <= num_paths`.
    /// * `seed` - Sampling seed used in the hash-based selection rule.
    ///
    /// # Returns
    ///
    /// A configuration that records an expected sample of paths. The realized
    /// number of captured paths can differ from `count`.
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

    /// Budget the actual deterministic sample, including the initial point
    /// and any state vector that spills beyond the inline capacity.
    pub(in crate::monte_carlo) fn storage_bytes(
        &self,
        num_paths: usize,
        steps: usize,
        state_dim: usize,
    ) -> finstack_quant_core::Result<usize> {
        use super::config::MAX_CAPTURED_PATHS;
        use crate::monte_carlo::paths::{PathPoint, SimulatedPath};
        use crate::monte_carlo::simulate::MAX_STORED_VALUES;
        use finstack_quant_core::Error;

        if !self.enabled {
            return Ok(0);
        }
        let requested = match self.capture_mode {
            PathCaptureMode::All => num_paths,
            PathCaptureMode::Sample { count, .. } if count == 0 || count > num_paths => {
                return Err(Error::Validation(format!(
                    "Path capture sample count must be between 1 and num_paths (got {count})"
                )));
            }
            PathCaptureMode::Sample { count, .. } => count,
        };
        let over_budget = || {
            Error::Validation(format!(
                "Path capture budget exceeded (maximum {MAX_CAPTURED_PATHS} paths and {MAX_STORED_VALUES} stored f64 equivalents)"
            ))
        };
        if requested > MAX_CAPTURED_PATHS {
            return Err(over_budget());
        }
        let retained = match self.capture_mode {
            PathCaptureMode::All => num_paths,
            PathCaptureMode::Sample { .. } => (0..num_paths)
                .filter(|&id| self.should_capture(id, num_paths))
                .count(),
        };
        if retained > MAX_CAPTURED_PATHS {
            return Err(over_budget());
        }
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
            .and_then(|n| n.checked_add(size_of::<SimulatedPath>()))
            .and_then(|n| n.checked_mul(retained))
            .filter(|&bytes| bytes <= MAX_STORED_VALUES * size_of::<f64>())
            .ok_or_else(over_budget)
    }

    /// Decide whether a particular path should be captured.
    ///
    /// # Arguments
    ///
    /// * `path_id` - Zero-based Monte Carlo path identifier.
    /// * `num_paths` - Total number of simulated paths in the run.
    ///
    /// # Returns
    ///
    /// `true` if the path should be recorded under the configured capture mode.
    /// For sampled capture this uses deterministic Bernoulli sampling, so the
    /// total number of `true` results is approximate.
    #[inline]
    pub fn should_capture(&self, path_id: usize, num_paths: usize) -> bool {
        if !self.enabled {
            return false;
        }

        match self.capture_mode {
            PathCaptureMode::All => true,
            PathCaptureMode::Sample { count, seed } => {
                let mut hash = path_id as u64;
                hash = hash.wrapping_mul(0x9e3779b97f4a7c15); // Multiplicative hash constant
                hash ^= seed;
                hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
                hash ^= hash >> 16;
                hash = hash.wrapping_mul(0x85ebca6b);
                hash ^= hash >> 13;
                hash = hash.wrapping_mul(0xc2b2ae35);
                hash ^= hash >> 16;

                let sample_prob = count as f64 / num_paths as f64;
                let threshold = (u64::MAX as f64 * sample_prob) as u64;
                hash < threshold
            }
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
    fn capture_storage_is_charged_only_for_the_retained_paths() {
        let steps = 252;
        let paths = 100_000;
        assert_eq!(
            PathCaptureConfig::default()
                .storage_bytes(paths, steps, 1)
                .unwrap(),
            0
        );
        assert!(
            PathCaptureConfig::all()
                .storage_bytes(paths, steps, 1)
                .is_err()
        );
        assert!(
            PathCaptureConfig::all()
                .storage_bytes(2, usize::MAX, 1)
                .is_err()
        );
        let sampled = PathCaptureConfig::sample(100, 7);
        let retained = (0..paths)
            .filter(|&id| sampled.should_capture(id, paths))
            .count();
        let full = PathCaptureConfig::all();
        assert_eq!(
            sampled.storage_bytes(paths, steps, 1).unwrap(),
            full.storage_bytes(retained, steps, 1).unwrap()
        );
        assert!(
            full.storage_bytes(retained, steps, 16).unwrap()
                > full.storage_bytes(retained, steps, 1).unwrap()
        );
    }

    #[test]
    fn capture_modes_cover_disabled_all_and_deterministic_sampling() {
        let disabled = PathCaptureConfig::default();
        assert!(!disabled.enabled);
        assert!(!(0..100).any(|path_id| disabled.should_capture(path_id, 100)));

        let all = PathCaptureConfig::all();
        assert!(all.enabled);
        assert_eq!(all.capture_mode, PathCaptureMode::All);
        assert!((0..100).all(|path_id| all.should_capture(path_id, 100)));

        let sampled = PathCaptureConfig::sample(100, 42);
        let selected: Vec<usize> = (0..1_000)
            .filter(|&path_id| sampled.should_capture(path_id, 1_000))
            .collect();
        let repeated: Vec<usize> = (0..1_000)
            .filter(|&path_id| sampled.should_capture(path_id, 1_000))
            .collect();

        assert_eq!(selected, repeated, "sample selection must be deterministic");
        assert!(
            (70..=130).contains(&selected.len()),
            "target sample size 100 should yield an approximate sample, got {}",
            selected.len()
        );
    }
}
