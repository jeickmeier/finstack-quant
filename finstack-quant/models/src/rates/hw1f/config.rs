//! Monte Carlo configuration for the HW1F engines.
//!
//! Defines typed runtime settings and derives the simulated path count.
//! Defaults come from the `rust.hw1f` block of the embedded Monte Carlo
//! defaults registry (`crate::monte_carlo::registry`).

use serde::{Deserialize, Serialize};

/// Runtime Monte Carlo configuration shared by the HW1F Monte Carlo and LSMC pricers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Hw1fMcConfig {
    /// Number of independent Monte Carlo estimators (RNG streams).
    ///
    /// With `antithetic = true` each estimator simulates a `(Z, -Z)` pair, so
    /// the engine simulates `2 × num_paths` paths.
    pub num_paths: usize,
    /// Random seed for reproducibility.
    #[serde(with = "finstack_quant_core::wire::seed")]
    pub seed: u64,
    /// Whether to pair each estimator with its sign-flipped mirror path.
    pub antithetic: bool,
    /// Minimum subdivisions between critical dates for the discretized LMM
    /// swaption engine. Exact Hull-White transitions use explicit knots only.
    pub min_steps_between_events: usize,
    /// Polynomial basis degree for LSMC regression (only used by
    /// [`crate::rates::hw1f::Hw1fLsmcPricer`]; see [`crate::rates::hw1f::ShortRateBasis`]).
    pub basis_degree: usize,
    /// Split-sample pricing for holder Bermudan swaption engines.
    /// The callable issuer engine always uses separate training and pricing groups.
    ///
    /// When `true`, paths are partitioned by stream parity: even-indexed
    /// streams are used to fit the continuation-value regression, odd-indexed
    /// streams are used to price under that fitted policy. This removes the
    /// well-known positive in-sample bias of plain Longstaff-Schwartz at the
    /// cost of roughly √2× more standard error (half the paths drive the
    /// estimate). Aggregation reports stats on the pricing half only.
    ///
    /// Default is `false` (in-sample / Longstaff-Schwartz baseline) to keep
    /// existing pricing reproducible; enable for conservative bracketing of
    /// the true callable value.
    pub oos_lsmc: bool,
}

impl Default for Hw1fMcConfig {
    fn default() -> Self {
        let defaults = &crate::monte_carlo::generated_defaults::HW1F_DEFAULTS;
        Self {
            num_paths: defaults.num_paths,
            seed: defaults.seed,
            antithetic: defaults.antithetic,
            min_steps_between_events: defaults.min_steps_between_events,
            basis_degree: defaults.basis_degree,
            oos_lsmc: false,
        }
    }
}

impl Hw1fMcConfig {
    /// Apply instrument-level Monte Carlo overrides and derive the RNG seed.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Instrument identifier hashed with the scenario label
    ///   into the root seed, so two instruments never share a random stream.
    /// * `mc_paths` - Optional override of the number of independent
    ///   estimators; values below `1` are raised to `1`. `None` keeps the
    ///   configured count.
    /// * `mc_seed_scenario` - Optional scenario label mixed into the seed;
    ///   `None` uses `"base"`.
    #[must_use]
    pub fn with_instrument_overrides(
        mut self,
        instrument_id: &finstack_quant_core::types::InstrumentId,
        mc_paths: Option<usize>,
        mc_seed_scenario: Option<&str>,
    ) -> Self {
        if let Some(paths) = mc_paths {
            self.num_paths = paths.max(1);
        }
        self.seed = crate::monte_carlo::seed::derive_seed(
            instrument_id,
            mc_seed_scenario.unwrap_or("base"),
        );
        self
    }

    /// Path-index partition implied by `antithetic` and `oos_lsmc`.
    ///
    /// Antithetic legs of one raw stream occupy consecutive path slots, so
    /// path `p` belongs to raw stream `p / multiplicity`. In split-sample
    /// mode even-indexed streams train the continuation regression and
    /// odd-indexed streams are priced; otherwise every path is both.
    pub fn split(&self) -> SampleSplit {
        SampleSplit {
            multiplicity: if self.antithetic { 2 } else { 1 },
            oos_lsmc: self.oos_lsmc,
        }
    }

    /// Total simulated paths: `num_paths` estimators, each replayed with
    /// negated shocks when `antithetic = true`.
    pub fn simulated_path_count(&self) -> usize {
        self.num_paths * self.split().multiplicity
    }
}

/// Train/price partition of simulated paths (see [`Hw1fMcConfig::split`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleSplit {
    /// Paths per raw RNG stream: 2 with antithetic sampling, else 1.
    pub multiplicity: usize,
    /// Whether the split-sample (out-of-sample) estimator is active.
    pub oos_lsmc: bool,
}

impl SampleSplit {
    /// Whether path `p` contributes to the continuation-value regression.
    #[inline]
    pub fn is_train(&self, p: usize) -> bool {
        !self.oos_lsmc || (p / self.multiplicity).is_multiple_of(2)
    }

    /// Whether path `p` contributes to the reported price estimate.
    #[inline]
    pub fn is_price(&self, p: usize) -> bool {
        !self.oos_lsmc || !(p / self.multiplicity).is_multiple_of(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_partitions_by_stream_parity() {
        let in_sample = Hw1fMcConfig {
            antithetic: true,
            oos_lsmc: false,
            ..Default::default()
        }
        .split();
        assert!((0..8).all(|p| in_sample.is_train(p) && in_sample.is_price(p)));

        let oos = Hw1fMcConfig {
            antithetic: true,
            oos_lsmc: true,
            ..Default::default()
        }
        .split();
        assert_eq!(oos.multiplicity, 2);
        // Stream 0 = paths {0,1} train; stream 1 = paths {2,3} price.
        assert!(oos.is_train(0) && oos.is_train(1));
        assert!(!oos.is_price(0) && !oos.is_price(1));
        assert!(oos.is_price(2) && oos.is_price(3));
        assert!(!oos.is_train(2) && !oos.is_train(3));
    }

    #[test]
    fn default_values() {
        let cfg = Hw1fMcConfig::default();
        assert_eq!(cfg.num_paths, 10_000);
        assert_eq!(cfg.seed, 42);
        assert!(cfg.antithetic);
        assert_eq!(cfg.min_steps_between_events, 4);
        assert_eq!(cfg.basis_degree, 2);
    }

    #[test]
    fn simulated_path_count_doubles_estimators_under_antithetic() {
        let a = Hw1fMcConfig {
            num_paths: 101,
            antithetic: true,
            ..Default::default()
        };
        assert_eq!(a.simulated_path_count(), 202);
        let b = Hw1fMcConfig {
            num_paths: 101,
            antithetic: false,
            ..Default::default()
        };
        assert_eq!(b.simulated_path_count(), 101);
    }

    #[test]
    fn mc_paths_override_counts_independent_estimators() {
        let id = finstack_quant_core::types::InstrumentId::new("X");
        let cfg = Hw1fMcConfig::default().with_instrument_overrides(&id, Some(1), None);
        assert_eq!(cfg.num_paths, 1);
        assert_eq!(cfg.simulated_path_count(), 2);
    }
}
