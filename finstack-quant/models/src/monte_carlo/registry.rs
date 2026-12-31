//! Product-owned defaults for Hull–White and American LSMC.

/// Hull-White one-factor Monte Carlo and LSMC engine defaults
/// ([`crate::rates::hw1f::Hw1fMcConfig`]).
#[derive(Debug, Clone)]
pub(crate) struct Hw1fRuntimeDefaults {
    /// Number of independent Monte Carlo estimators (RNG streams).
    pub num_paths: usize,
    /// Root RNG seed.
    pub seed: u64,
    /// Whether antithetic variance reduction is enabled by default.
    pub antithetic: bool,
    /// Minimum number of simulation sub-steps between consecutive events.
    pub min_steps_between_events: usize,
    /// Polynomial basis degree for the LSMC continuation regression.
    pub basis_degree: usize,
}

/// American-option LSMC numerical defaults
/// ([`crate::monte_carlo::pricer::lsmc::LsmcSettings`]).
#[derive(Debug, Clone)]
pub(crate) struct LsmcRuntimeDefaults {
    /// Independent groups that fit the exercise policy.
    pub training_paths: usize,
    /// Independent groups that price the frozen policy.
    pub num_paths: usize,
    /// Root RNG seed.
    pub seed: u64,
    /// Whether antithetic variance reduction is enabled by default.
    pub antithetic: bool,
    /// Whether native targets generate paths in parallel by default.
    pub use_parallel: bool,
    /// Highest power of the regression polynomial.
    pub basis_degree: usize,
    /// Strict lower bound on the scaled singular-value ratio.
    pub rank_tolerance: f64,
    /// Iteration budget of the singular value decomposition.
    pub max_iterations: usize,
}
