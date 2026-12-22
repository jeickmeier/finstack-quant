//! Embedded Monte Carlo defaults registry.
//!
//! Runtime defaults are versioned JSON data so path counts, seeds, parallel
//! defaults, and convenience-layer defaults can be reviewed and changed
//! without hunting through constructor bodies.

use finstack_quant_core::contract::ContractDescriptor;
use finstack_quant_core::embedded_registry::EmbeddedJsonRegistry;
use finstack_quant_core::{Error, Result};
use serde::Deserialize;

const PRICER_DEFAULTS: &str = include_str!("../../data/defaults/pricer_defaults.v1.json");
const MONTE_CARLO_DEFAULTS_CONTRACT: ContractDescriptor =
    ContractDescriptor::new("finstack_quant.models.monte_carlo_defaults");

static EMBEDDED_DEFAULTS: EmbeddedJsonRegistry<MonteCarloDefaults, DefaultsFile> =
    EmbeddedJsonRegistry::new(PRICER_DEFAULTS, "Monte Carlo defaults");

/// Resolved Monte Carlo defaults.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct MonteCarloDefaults {
    /// Rust API defaults.
    pub rust: RustDefaults,
    /// Convenience-layer defaults shared by hosts and Rust convenience pricers.
    pub convenience: ConvenienceDefaults,
}

/// Defaults used by Rust Monte Carlo APIs and read at runtime.
///
/// The `rust.european_pricer`, `rust.path_dependent_pricer`, `rust.hw1f` and
/// `rust.lsmc` sections of the same JSON file are not read here: they are compiled into
/// the constants of `generated_defaults.rs`, and
/// `scripts/codegen/generate_embedded_defaults.py` validates their keys and ranges.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RustDefaults {
    /// Generic engine defaults.
    pub engine: EngineDefaults,
}

/// Defaults shared by the host bindings and the Rust convenience pricers.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConvenienceDefaults {
    /// Default currency code for convenience entry points.
    pub default_currency: String,
    /// European pricer defaults.
    pub european_pricer: ConveniencePricerDefaults,
    /// Path-dependent pricer defaults.
    pub path_dependent_pricer: ConveniencePricerDefaults,
}

/// Common path-count, seed, and parallel-execution defaults (generated constants).
#[derive(Debug, Clone)]
pub(crate) struct PricerRuntimeDefaults {
    /// Number of Monte Carlo paths.
    pub num_paths: usize,
    /// Root RNG seed.
    pub seed: u64,
    /// Whether parallel execution is requested by default.
    pub use_parallel: bool,
}

/// Generic engine runtime defaults.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EngineDefaults {
    /// Whether parallel execution is requested by default.
    pub use_parallel: bool,
    /// Whether antithetic variance reduction is enabled by default.
    pub antithetic: bool,
}

/// Path-dependent pricer runtime defaults.
#[derive(Debug, Clone)]
pub(crate) struct PathDependentPricerDefaults {
    /// Number of Monte Carlo paths.
    pub num_paths: usize,
    /// Root RNG seed.
    pub seed: u64,
    /// Whether parallel execution is requested by default.
    pub use_parallel: bool,
    /// Parallel chunk size.
    pub chunk_size: usize,
    /// Steps per year for automatic time-grid construction.
    pub steps_per_year: f64,
    /// Minimum number of time-grid steps.
    pub min_steps: usize,
    /// Whether antithetic variance reduction is enabled by default.
    pub antithetic: bool,
}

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

/// Pricer defaults shared by the explicit-grid convenience routes.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConveniencePricerDefaults {
    /// Number of Monte Carlo paths.
    pub num_paths: usize,
    /// Root RNG seed.
    #[serde(with = "finstack_quant_core::wire::seed")]
    pub seed: u64,
    /// Whether parallel execution is requested by default.
    pub use_parallel: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DefaultsFile {
    schema: String,
    version: u32,
    rust: RustDefaults,
    convenience: ConvenienceDefaults,
}

/// Return the validated, process-wide Monte Carlo defaults embedded in the crate.
///
/// The defaults are parsed from the compile-time `PRICER_DEFAULTS` asset on the
/// first call and then cached. The returned reference is shared and must be
/// treated as read-only; callers that need to modify settings should clone it.
///
/// # Errors
///
/// Returns an error when the embedded JSON cannot be deserialized or when its
/// numeric and structural defaults fail the same validation applied to external
/// configuration. A cached initialization error is cloned for later calls.
pub(crate) fn embedded_defaults() -> Result<&'static MonteCarloDefaults> {
    EMBEDDED_DEFAULTS.load(defaults_from_file)
}

fn defaults_from_file(file: DefaultsFile) -> Result<MonteCarloDefaults> {
    validate_file(&file)?;
    Ok(MonteCarloDefaults {
        rust: file.rust,
        convenience: file.convenience,
    })
}

fn validate_file(file: &DefaultsFile) -> Result<()> {
    MONTE_CARLO_DEFAULTS_CONTRACT
        .parse_schema(&file.schema)
        .map_err(|error| Error::Validation(error.to_string()))?;
    MONTE_CARLO_DEFAULTS_CONTRACT
        .resolve(Some(file.version))
        .map_err(|error| Error::Validation(error.to_string()))?;
    validate_convenience_pricer(
        "convenience.european_pricer",
        &file.convenience.european_pricer,
    )?;
    finstack_quant_core::validation::validate_non_blank(
        &file.convenience.default_currency,
        "convenience.default_currency",
    )?;
    validate_convenience_pricer(
        "convenience.path_dependent_pricer",
        &file.convenience.path_dependent_pricer,
    )?;
    Ok(())
}

fn validate_convenience_pricer(label: &str, defaults: &ConveniencePricerDefaults) -> Result<()> {
    if !(2..=super::engine::MAX_NUM_PATHS).contains(&defaults.num_paths) {
        return Err(Error::Validation(format!(
            "{label}.num_paths must specify 2 through {} independent estimators",
            super::engine::MAX_NUM_PATHS
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_contract_marker_is_required_and_versioned() {
        let mut value: serde_json::Value =
            serde_json::from_str(PRICER_DEFAULTS).expect("embedded defaults JSON");
        value["schema"] = serde_json::json!("finstack_quant.models.monte_carlo_defaults/2");
        let file: DefaultsFile =
            serde_json::from_value(value).expect("structurally valid defaults");
        assert!(defaults_from_file(file).is_err());

        let mut missing: serde_json::Value =
            serde_json::from_str(PRICER_DEFAULTS).expect("embedded defaults JSON");
        missing.as_object_mut().expect("object").remove("schema");
        assert!(serde_json::from_value::<DefaultsFile>(missing).is_err());
    }

    #[test]
    fn generated_engine_defaults_match_embedded_json() {
        use super::super::generated_defaults;

        let parsed = &embedded_defaults().expect("embedded defaults").rust;
        assert_eq!(
            generated_defaults::ENGINE_DEFAULTS.use_parallel,
            parsed.engine.use_parallel
        );
        assert_eq!(
            generated_defaults::ENGINE_DEFAULTS.antithetic,
            parsed.engine.antithetic
        );
    }
}
