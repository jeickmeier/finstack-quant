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

/// Defaults used by Rust Monte Carlo APIs.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RustDefaults {
    /// Generic engine defaults.
    pub engine: EngineDefaults,
    /// European pricer defaults.
    pub european_pricer: PricerRuntimeDefaults,
    /// Path-dependent pricer defaults.
    pub path_dependent_pricer: PathDependentPricerDefaults,
    /// LSMC configuration defaults.
    pub lsmc: LsmcRuntimeDefaults,
    /// Hull-White one-factor Monte Carlo / LSMC engine defaults.
    pub hw1f: Hw1fRuntimeDefaults,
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
    /// LSMC pricer defaults.
    pub lsmc: ConvenienceLsmcDefaults,
    /// Greek estimator defaults.
    pub greeks: ConvenienceGreekDefaults,
}

/// Common path-count, seed, and parallel-execution defaults.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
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
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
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
    /// Whether Sobol QMC is enabled by default.
    pub use_sobol: bool,
    /// Whether antithetic variance reduction is enabled by default.
    pub antithetic: bool,
    /// Whether Brownian-bridge ordering is enabled by default.
    pub use_brownian_bridge: bool,
}

/// LSMC runtime defaults.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LsmcRuntimeDefaults {
    /// Root RNG seed.
    pub seed: u64,
    /// Whether parallel execution is requested by default.
    pub use_parallel: bool,
    /// Whether antithetic variance reduction is enabled by default.
    pub antithetic: bool,
}

/// Hull-White one-factor Monte Carlo and LSMC engine defaults
/// ([`crate::rates::hw1f::Hw1fMcConfig`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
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

/// Pricer defaults with default time-grid step count.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConveniencePricerDefaults {
    /// Number of Monte Carlo paths.
    pub num_paths: usize,
    /// Root RNG seed.
    pub seed: u64,
    /// Whether parallel execution is requested by default.
    pub use_parallel: bool,
    /// Default number of time steps for GBM convenience pricing methods.
    pub num_steps: usize,
}

/// LSMC pricer defaults.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConvenienceLsmcDefaults {
    /// Number of Monte Carlo paths.
    pub num_paths: usize,
    /// Root RNG seed.
    pub seed: u64,
    /// Whether parallel execution is requested by default.
    pub use_parallel: bool,
    /// Default regression basis name.
    pub basis: String,
    /// Default regression basis degree.
    pub basis_degree: usize,
    /// Default number of time steps for American option methods.
    pub num_steps: usize,
    /// Whether antithetic variance reduction is enabled by default.
    pub antithetic: bool,
}

/// Finite-difference Greek estimator defaults.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConvenienceGreekDefaults {
    /// Number of Monte Carlo paths.
    pub num_paths: usize,
    /// Root RNG seed.
    pub seed: u64,
    /// Default number of time steps.
    pub num_steps: usize,
    /// Default number of time steps (and averaging dates) of the
    /// likelihood-ratio Greeks convenience. That estimator keeps every path
    /// in memory, so the default must satisfy
    /// `path_dependent_pricer.num_paths x (lrm_num_steps + 1) <= 4_000_000`.
    pub lrm_num_steps: usize,
    /// Relative spot bump used as an MC finite-difference shock (e.g. `0.01`
    /// for a 1% of spot bump). This is a Monte Carlo differentiation step, not
    /// a closed-form local Greek step and not a desk reporting shock.
    pub bump_size: f64,
    /// Whether parallel execution is requested by default.
    pub use_parallel: bool,
    /// Parallel chunk size.
    pub chunk_size: usize,
    /// Whether antithetic variance reduction is enabled by default.
    pub antithetic: bool,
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
    validate_runtime("rust.european_pricer", &file.rust.european_pricer)?;
    validate_runtime(
        "rust.path_dependent_pricer",
        &PricerRuntimeDefaults {
            num_paths: file.rust.path_dependent_pricer.num_paths,
            seed: file.rust.path_dependent_pricer.seed,
            use_parallel: file.rust.path_dependent_pricer.use_parallel,
        },
    )?;
    validate_positive_usize(
        "rust.path_dependent_pricer.chunk_size",
        file.rust.path_dependent_pricer.chunk_size,
    )?;
    finstack_quant_core::validation::validate_f64_positive(
        file.rust.path_dependent_pricer.steps_per_year,
        "rust.path_dependent_pricer.steps_per_year",
    )?;
    validate_positive_usize(
        "rust.path_dependent_pricer.min_steps",
        file.rust.path_dependent_pricer.min_steps,
    )?;
    validate_positive_usize("rust.hw1f.num_paths", file.rust.hw1f.num_paths)?;
    validate_positive_usize(
        "rust.hw1f.min_steps_between_events",
        file.rust.hw1f.min_steps_between_events,
    )?;
    validate_positive_usize("rust.hw1f.basis_degree", file.rust.hw1f.basis_degree)?;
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
    validate_python_lsmc("convenience.lsmc", &file.convenience.lsmc)?;
    validate_python_greeks("convenience.greeks", &file.convenience.greeks)?;
    Ok(())
}

fn validate_runtime(label: &str, defaults: &PricerRuntimeDefaults) -> Result<()> {
    validate_positive_usize(&format!("{label}.num_paths"), defaults.num_paths)?;
    let _seed = defaults.seed;
    let _parallel = defaults.use_parallel;
    Ok(())
}

fn validate_convenience_pricer(label: &str, defaults: &ConveniencePricerDefaults) -> Result<()> {
    validate_positive_usize(&format!("{label}.num_paths"), defaults.num_paths)?;
    validate_positive_usize(&format!("{label}.num_steps"), defaults.num_steps)?;
    let _seed = defaults.seed;
    let _parallel = defaults.use_parallel;
    Ok(())
}

fn validate_python_lsmc(label: &str, defaults: &ConvenienceLsmcDefaults) -> Result<()> {
    validate_positive_usize(&format!("{label}.num_paths"), defaults.num_paths)?;
    validate_positive_usize(&format!("{label}.basis_degree"), defaults.basis_degree)?;
    validate_positive_usize(&format!("{label}.num_steps"), defaults.num_steps)?;
    if defaults.basis.trim().is_empty() {
        return Err(Error::Validation(format!(
            "{label}.basis must not be blank"
        )));
    }
    let _seed = defaults.seed;
    let _parallel = defaults.use_parallel;
    let _antithetic = defaults.antithetic;
    Ok(())
}

fn validate_python_greeks(label: &str, defaults: &ConvenienceGreekDefaults) -> Result<()> {
    validate_positive_usize(&format!("{label}.num_paths"), defaults.num_paths)?;
    validate_positive_usize(&format!("{label}.num_steps"), defaults.num_steps)?;
    validate_positive_usize(&format!("{label}.lrm_num_steps"), defaults.lrm_num_steps)?;
    finstack_quant_core::validation::validate_f64_positive(
        defaults.bump_size,
        &format!("{label}.bump_size"),
    )?;
    validate_positive_usize(&format!("{label}.chunk_size"), defaults.chunk_size)?;
    let _seed = defaults.seed;
    let _parallel = defaults.use_parallel;
    let _antithetic = defaults.antithetic;
    Ok(())
}

fn validate_positive_usize(label: &str, value: usize) -> Result<()> {
    if value == 0 {
        return Err(Error::Validation(format!("{label} must be positive")));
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
    fn generated_compile_time_defaults_match_embedded_json() {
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
        assert_eq!(
            generated_defaults::EUROPEAN_PRICER_DEFAULTS.num_paths,
            parsed.european_pricer.num_paths
        );
        assert_eq!(
            generated_defaults::EUROPEAN_PRICER_DEFAULTS.seed,
            parsed.european_pricer.seed
        );
        assert_eq!(
            generated_defaults::EUROPEAN_PRICER_DEFAULTS.use_parallel,
            parsed.european_pricer.use_parallel
        );
        assert_eq!(
            generated_defaults::PATH_DEPENDENT_PRICER_DEFAULTS.num_paths,
            parsed.path_dependent_pricer.num_paths
        );
        assert_eq!(
            generated_defaults::PATH_DEPENDENT_PRICER_DEFAULTS.seed,
            parsed.path_dependent_pricer.seed
        );
        assert_eq!(
            generated_defaults::PATH_DEPENDENT_PRICER_DEFAULTS.use_parallel,
            parsed.path_dependent_pricer.use_parallel
        );
        assert_eq!(
            generated_defaults::PATH_DEPENDENT_PRICER_DEFAULTS.chunk_size,
            parsed.path_dependent_pricer.chunk_size
        );
        assert_eq!(
            generated_defaults::PATH_DEPENDENT_PRICER_DEFAULTS.steps_per_year,
            parsed.path_dependent_pricer.steps_per_year
        );
        assert_eq!(
            generated_defaults::PATH_DEPENDENT_PRICER_DEFAULTS.min_steps,
            parsed.path_dependent_pricer.min_steps
        );
        assert_eq!(
            generated_defaults::PATH_DEPENDENT_PRICER_DEFAULTS.use_sobol,
            parsed.path_dependent_pricer.use_sobol
        );
        assert_eq!(
            generated_defaults::PATH_DEPENDENT_PRICER_DEFAULTS.antithetic,
            parsed.path_dependent_pricer.antithetic
        );
        assert_eq!(
            generated_defaults::PATH_DEPENDENT_PRICER_DEFAULTS.use_brownian_bridge,
            parsed.path_dependent_pricer.use_brownian_bridge
        );
        assert_eq!(
            generated_defaults::HW1F_DEFAULTS.num_paths,
            parsed.hw1f.num_paths
        );
        assert_eq!(generated_defaults::HW1F_DEFAULTS.seed, parsed.hw1f.seed);
        assert_eq!(
            generated_defaults::HW1F_DEFAULTS.antithetic,
            parsed.hw1f.antithetic
        );
        assert_eq!(
            generated_defaults::HW1F_DEFAULTS.min_steps_between_events,
            parsed.hw1f.min_steps_between_events
        );
        assert_eq!(
            generated_defaults::HW1F_DEFAULTS.basis_degree,
            parsed.hw1f.basis_degree
        );
    }
}
