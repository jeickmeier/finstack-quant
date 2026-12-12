//! Registry-defaulted construction of the convenience Monte Carlo pricers.
//!
//! Python and WebAssembly use the same Rust defaults for path count, seed,
//! execution mode and currency. Terminal and Asian pricing require an explicit
//! simulation grid. An Asian contract supplies its own fixing schedule.
//!
//! # Examples
//!
//! ```
//! use finstack_quant_models::monte_carlo::convenience;
//! use finstack_quant_models::types::{OptionMarketParams, OptionType};
//!
//! let pricer = convenience::european_pricer(Some(1_000), Some(7), Some(false))
//!     .expect("valid path count");
//! let params = OptionMarketParams {
//!     option_type: OptionType::Call,
//!     spot: 100.0,
//!     strike: 100.0,
//!     rate: 0.05,
//!     dividend_yield: 0.0,
//!     volatility: 0.2,
//!     time_to_expiry: 1.0,
//! };
//! use finstack_quant_models::monte_carlo::simulate::TimeGridSpec;
//! let grid = TimeGridSpec::Uniform { expiry: 1.0, num_steps: 1 };
//! let estimate = pricer.price_gbm(&params, &grid, None).expect("valid inputs");
//! assert!(estimate.mean.amount() > 0.0);
//! ```

use std::str::FromStr;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::{Error, Result};

use super::engine::MAX_NUM_PATHS;
use super::pricer::european::EuropeanPricer;
use super::pricer::path_dependent::{PathDependentPricer, PathDependentPricerConfig};
use super::registry::{self, ConvenienceDefaults};
use super::simulate::{MAX_STORED_VALUES, TimeGridSpec};
use finstack_quant_core::math::time_grid::TimeGrid;

fn defaults() -> Result<&'static ConvenienceDefaults> {
    registry::embedded_defaults().map(|defaults| &defaults.convenience)
}

pub(super) fn validate_estimator_count(groups: usize) -> Result<()> {
    if !(2..=MAX_NUM_PATHS).contains(&groups) {
        return Err(Error::Validation(format!(
            "num_paths must provide at least two independent estimators and at most the maximum {MAX_NUM_PATHS}"
        )));
    }
    Ok(())
}

/// Count complete simulated legs and the actual Philox draw layout. Both
/// members of a pair consume one stream, including one uniform per event
/// when requested. Box–Muller consumes two uniform slots per pair of normals.
/// The shared storage ceiling covers live buffers, never a path-by-time
/// matrix for a streamed run.
pub(in crate::monte_carlo) fn check_pricing_work(
    groups: usize,
    steps: usize,
    paired: bool,
    factors: usize,
    uses_uniform: bool,
    extra_bytes: usize,
) -> Result<usize> {
    validate_estimator_count(groups)?;
    if steps == 0 {
        return Err(Error::Validation(
            "pricing requires at least one simulation step".into(),
        ));
    }
    let overflow = || Error::Validation("Monte Carlo work or draw count overflow".into());
    let nodes = steps.checked_add(1).ok_or_else(overflow)?;
    let legs = groups * if paired { 2 } else { 1 };
    nodes.checked_mul(legs).ok_or_else(overflow)?;
    let normals = steps.checked_mul(factors).ok_or_else(overflow)?;
    normals
        .div_ceil(2)
        .checked_mul(2)
        .and_then(|slots| slots.checked_add(if uses_uniform { nodes } else { 0 }))
        .and_then(|slots| slots.checked_mul(groups))
        .ok_or_else(overflow)?;

    // These entry points prepare only exact GBM (one normal) or QE Heston
    // (two normals). The time knots and intervals are shared across paths.
    let prepared = if factors == 1 {
        crate::monte_carlo::discretization::exact::ExactGbm::STEP_BYTES
    } else {
        crate::monte_carlo::discretization::qe_heston::QeHeston::STEP_BYTES
    };
    let bytes = steps
        .checked_mul(2 * size_of::<f64>() + prepared)
        .and_then(|n| n.checked_add(size_of::<f64>()))
        .and_then(|n| n.checked_add(extra_bytes));
    if bytes.is_none_or(|n| n > MAX_STORED_VALUES * size_of::<f64>()) {
        return Err(Error::Validation(
            "Monte Carlo live storage exceeds the pricing budget".into(),
        ));
    }
    Ok(legs)
}

/// Validate the requested horizon and resources before creating a time grid.
pub(in crate::monte_carlo) fn pricing_grid(
    spec: &TimeGridSpec,
    expiry: f64,
    groups: usize,
    paired: bool,
    factors: usize,
    extra_bytes: usize,
) -> Result<TimeGrid> {
    let horizon = match spec {
        TimeGridSpec::Uniform { expiry, .. } => Some(*expiry),
        TimeGridSpec::Times { times } => times.last().copied(),
    };
    if !expiry.is_finite() || expiry <= 0.0 || horizon != Some(expiry) {
        return Err(Error::Validation(
            "pricing time_grid must end at a finite, strictly positive time_to_expiry".into(),
        ));
    }
    // An explicit grid owns its caller-provided knots alongside the engine copy.
    let extra_bytes = match spec {
        TimeGridSpec::Uniform { .. } => extra_bytes,
        TimeGridSpec::Times { times } => extra_bytes
            .checked_add(size_of_val(times.as_slice()))
            .ok_or_else(|| Error::Validation("Monte Carlo grid storage overflow".into()))?,
    };
    check_pricing_work(
        groups,
        spec.num_steps(),
        paired,
        factors,
        false,
        extra_bytes,
    )?;
    spec.build()
}

/// Resolve the currency stamped on a convenience estimate.
///
/// # Arguments
///
/// * `currency` - Currency chosen by the caller; `None` selects the registry
///   default currency (`convenience.default_currency`).
///
/// # Errors
///
/// Returns [`Error::Validation`] if the registry default is not a valid
/// currency code.
pub(crate) fn resolve_currency(currency: Option<Currency>) -> Result<Currency> {
    match currency {
        Some(currency) => Ok(currency),
        None => {
            let code = &defaults()?.default_currency;
            Currency::from_str(code).map_err(|err| {
                Error::Validation(format!("invalid registry default currency '{code}': {err}"))
            })
        }
    }
}

/// Build a GBM European pricer, taking omitted settings from the registry.
///
/// # Arguments
///
/// * `num_paths` - Number of Monte Carlo paths; `None` uses the registry
///   default.
/// * `seed` - Seed of the path-indexed random streams; `None` uses the
///   registry default.
/// * `use_parallel` - Whether paths run on the thread pool (ignored on
///   `wasm32`); `None` uses the registry default.
///
/// # Errors
///
/// Returns an error for an independent estimator count outside `2..=10_000_000`.
pub fn european_pricer(
    num_paths: Option<usize>,
    seed: Option<u64>,
    use_parallel: Option<bool>,
) -> Result<EuropeanPricer> {
    let defaults = &defaults()?.european_pricer;
    Ok(
        EuropeanPricer::new(num_paths.unwrap_or(defaults.num_paths))?
            .with_seed(seed.unwrap_or(defaults.seed))
            .with_parallel(use_parallel.unwrap_or(defaults.use_parallel)),
    )
}

/// Build a path-dependent (Asian) pricer, taking omitted settings from the
/// registry and from [`PathDependentPricerConfig`].
///
/// # Arguments
///
/// * `num_paths` - Number of Monte Carlo paths; `None` uses the registry
///   default.
/// * `seed` - Seed of the random streams; `None` uses the registry default.
/// * `use_parallel` - Whether paths run on the thread pool (ignored on
///   `wasm32`); `None` uses the registry default.
/// * `antithetic` - Whether antithetic variates are used; `None` keeps the
///   configuration default.
/// * `use_sobol` - Whether Sobol quasi-random numbers replace the
///   pseudo-random stream; `None` keeps the configuration default.
/// * `use_brownian_bridge` - Build paths by Brownian bridge. Requires
///   Sobol sampling and defaults to true with Sobol and false otherwise.
///
/// # Errors
///
/// Returns an error if the resulting configuration is invalid (for example a
/// zero path count, or Sobol combined with antithetic variates).
pub fn path_dependent_pricer(
    num_paths: Option<usize>,
    seed: Option<u64>,
    use_parallel: Option<bool>,
    antithetic: Option<bool>,
    use_sobol: Option<bool>,
    use_brownian_bridge: Option<bool>,
) -> Result<PathDependentPricer> {
    let defaults = &defaults()?.path_dependent_pricer;
    let mut config = PathDependentPricerConfig::new(num_paths.unwrap_or(defaults.num_paths))
        .with_seed(seed.unwrap_or(defaults.seed))
        .with_parallel(use_parallel.unwrap_or(defaults.use_parallel));
    if let Some(antithetic) = antithetic {
        config = config.with_antithetic(antithetic);
    }
    if let Some(use_sobol) = use_sobol {
        config = config.with_sobol(use_sobol);
    }
    if let Some(use_brownian_bridge) = use_brownian_bridge {
        config = config.with_brownian_bridge(use_brownian_bridge);
    }
    config.validate()?;
    Ok(PathDependentPricer::new(config))
}

/// Reject a non-finite or non-positive volatility before a convenience pricer runs.
///
/// This restriction applies only to the calling estimator. Plain exact GBM
/// prices also admit deterministic carry.
///
/// # Arguments
///
/// * `vol` - Annualized lognormal volatility as a decimal; must be finite and
///   strictly positive.
pub(crate) fn require_positive_vol(vol: f64) -> finstack_quant_core::Result<()> {
    if !vol.is_finite() || vol <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Monte Carlo convenience pricers require a finite, strictly positive volatility, got {vol}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pricing_work_counts_streams_and_live_storage_separately() {
        assert_eq!(
            check_pricing_work(10_000_000, 1, true, 1, true, 0).unwrap(),
            20_000_000
        );
        assert_eq!(
            check_pricing_work(100_001, 64, false, 1, false, 0).unwrap(),
            100_001
        );
        assert!(check_pricing_work(10_000_001, 1, false, 1, false, 0).is_err());
        assert!(check_pricing_work(2, usize::MAX, false, 1, false, 0).is_err());
        assert!(check_pricing_work(2, usize::MAX / 3, false, 2, true, 0).is_err());
        assert!(check_pricing_work(2, 1, false, 1, false, usize::MAX).is_err());
    }

    #[test]
    fn omitted_settings_resolve_to_the_registry_defaults() {
        let defaults = defaults().expect("embedded registry");
        let european = european_pricer(None, None, None).expect("defaults are valid");
        assert_eq!(european.num_paths(), defaults.european_pricer.num_paths);
        assert_eq!(european.seed(), defaults.european_pricer.seed);

        let asian =
            path_dependent_pricer(None, None, None, None, None, None).expect("defaults are valid");
        assert_eq!(
            asian.config().num_paths,
            defaults.path_dependent_pricer.num_paths
        );
        assert_eq!(
            resolve_currency(None).expect("default").to_string(),
            defaults.default_currency
        );
        assert_eq!(
            resolve_currency(Some(Currency::EUR)).expect("explicit"),
            Currency::EUR
        );
    }

    #[test]
    fn explicit_settings_override_the_registry() {
        let european = european_pricer(Some(123), Some(9), Some(false)).expect("valid");
        assert_eq!(european.num_paths(), 123);
        assert_eq!(european.seed(), 9);
        assert!(!european.use_parallel());
        assert!(european_pricer(Some(0), None, None).is_err());
        assert!(european_pricer(Some(MAX_NUM_PATHS + 1), None, None).is_err());
        assert!(
            path_dependent_pricer(Some(MAX_NUM_PATHS + 1), None, None, None, None, None).is_err()
        );
    }
}
