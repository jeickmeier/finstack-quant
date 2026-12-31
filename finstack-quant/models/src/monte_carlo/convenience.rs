//! Checked pricing budgets and explicit path-dependent sampling modes.

use super::engine::MAX_NUM_PATHS;
use super::pricer::path_dependent::{PathDependentPricer, PathDependentPricerConfig};
use super::simulate::TimeGridSpec;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};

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
    if bytes.is_none_or(|n| n > MAX_WORKSPACE_BYTES) {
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
        spec.get_num_steps(),
        paired,
        factors,
        false,
        extra_bytes,
    )?;
    spec.build()
}

/// Build a path-dependent (Asian) pricer with Philox or serial Sobol sampling.
///
/// # Arguments
///
/// * `num_paths` - Independent Philox estimators (pairs count once) or total
///   Sobol points in `2..=10_000_000`. Required unless supplied by the profile.
/// * `seed` - Effective stream seed. Required unless supplied by the profile.
/// * `use_parallel` - Request native thread-pool execution. Required for Philox.
///   Sobol and WASM require serial execution.
/// * `antithetic` - Request antithetic pairs. Required for Philox.
///   Sobol rejects true.
/// * `sobol` - Complete serial equal-block design, including the seed. None uses Philox.
///   A supplied path count or seed must agree with the Sobol design.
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
    sobol: Option<super::pricer::path_dependent::SobolProfile>,
) -> Result<PathDependentPricer> {
    let mut config = if let Some(profile) = sobol {
        PathDependentPricerConfig::sobol(profile)?
    } else {
        let (Some(count), Some(key), Some(parallel), Some(paired)) =
            (num_paths, seed, use_parallel, antithetic)
        else {
            return Err(Error::Validation(
                "Philox requires explicit num_paths, seed, use_parallel and antithetic controls"
                    .into(),
            ));
        };
        PathDependentPricerConfig::new(count, key, parallel, paired)
    };
    config.num_paths = num_paths.unwrap_or(config.num_paths);
    config.seed = seed.unwrap_or(config.seed);
    config.use_parallel = use_parallel.unwrap_or(config.use_parallel);
    config.antithetic = antithetic.unwrap_or(config.antithetic);
    config.validate()?;
    Ok(PathDependentPricer::new(config))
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
    fn philox_requires_all_controls() {
        assert!(path_dependent_pricer(None, None, None, None, None).is_err());
        assert!(path_dependent_pricer(Some(2), Some(0), Some(false), None, None).is_err());
        assert!(
            path_dependent_pricer(
                Some(MAX_NUM_PATHS + 1),
                Some(9),
                Some(false),
                Some(false),
                None
            )
            .is_err()
        );
        let asian =
            path_dependent_pricer(Some(123), Some(9), Some(false), Some(true), None).unwrap();
        assert_eq!(asian.config().num_paths, 123);
        assert_eq!(asian.config().seed, 9);
        assert!(!asian.config().use_parallel);
        assert!(asian.config().antithetic);
    }
}
