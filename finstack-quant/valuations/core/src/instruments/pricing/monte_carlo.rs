//! Monte Carlo path-count validation, override resolution, and diagnostics helpers.

use crate::metrics::MetricId;

/// Hard ceiling on the number of MC paths a single pricer call may allocate.
pub const MAX_MC_PATHS: usize = 5_000_000;

/// Resolve the effective Monte Carlo path count for a pricer call.
///
/// - If `override_paths` is `Some(0)`, returns a validation error matching
///   `ModelConfig::validate`.
/// - If `override_paths` is `Some(n)` with `0 < n <= MAX_MC_PATHS`, returns `n`.
/// - If `override_paths` is `None`, returns `default` (subject to `<= MAX_MC_PATHS`).
///
/// # Arguments
///
/// * `override_paths` - Optional instrument-level override (`mc_paths`).
/// * `default` - Model fallback path count used when `override_paths` is `None`.
///
/// # Errors
///
/// Returns `Validation` when an explicit override is `0` or the resolved count
/// exceeds the workspace cap.
#[inline]
pub fn resolve_mc_paths(
    override_paths: Option<usize>,
    default: usize,
) -> finstack_quant_core::Result<usize> {
    let n = match override_paths {
        Some(0) => {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo path count must be positive (got 0)".to_string(),
            ));
        }
        Some(n) => n,
        None => default,
    };
    if n > MAX_MC_PATHS {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Monte Carlo path count {n} exceeds workspace cap MAX_MC_PATHS = {MAX_MC_PATHS}; \
             reduce `instrument_pricing_overrides.model_config.mc_paths` or raise the cap."
        )));
    }
    Ok(n)
}

/// Apply per-instrument seed, path count and antithetic overrides to a base
/// `PathDependentPricerConfig`, enforcing the workspace path-count cap.
///
/// # Arguments
///
/// * `base` - Default pricer configuration cloned as the starting point.
/// * `overrides` - Instrument pricing overrides providing optional `mc_paths`
///   and `mc_antithetic`. Sobol requires a matching point budget, no antithetic
///   pairing and no seed scenario override.
/// * `instrument_id` - Identifier used to derive Philox streams with the scenario
///   label. A Sobol profile always supplies its own effective seed.
///
/// # Errors
///
/// Returns a validation error when the merged run is invalid or conflicts with a Sobol profile.
#[inline]
pub fn merged_path_config(
    base: &finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig,
    overrides: &crate::instruments::pricing_overrides::InstrumentPricingOverrides,
    instrument_id: &finstack_quant_core::types::InstrumentId,
) -> finstack_quant_core::Result<
    finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig,
> {
    let mut c = base.clone();
    if let Some(profile) = c.sobol {
        if overrides.model_config.mc_seed_scenario.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "Sobol uses an explicit root seed and cannot accept mc_seed_scenario".into(),
            ));
        }
        let total = profile.total_points()?;
        if overrides
            .model_config
            .mc_paths
            .is_some_and(|paths| paths != total)
        {
            return Err(finstack_quant_core::Error::Validation(
                "Sobol total conflicts with mc_paths".into(),
            ));
        }
    } else {
        c.seed = overrides.model_config.mc_seed(instrument_id);
        c.num_paths = resolve_mc_paths(overrides.model_config.mc_paths, c.num_paths)?;
    }
    if let Some(antithetic) = overrides.model_config.mc_antithetic {
        c.antithetic = antithetic;
    }
    c.validate()?;
    Ok(c)
}

/// Publish a Monte Carlo estimate's standard error, 95% confidence bounds and
/// path counts as `mc_*` custom measures on `result`. Undefined relative
/// errors are absent. Sobol adds the block size and descriptive standard
/// deviation of replicate means and omits inferential error measures.
///
/// # Arguments
///
/// * `result` - Target valuation result whose `measures` map receives the `mc_*` keys.
/// * `estimate` - Monte Carlo estimate carrying standard error, confidence bounds, and path counts.
pub fn attach_mc_diagnostics(
    result: &mut crate::results::ValuationResult,
    estimate: &finstack_quant_models::monte_carlo::results::MoneyEstimate,
) {
    use finstack_quant_models::monte_carlo::results::Sampling;
    let (spread, block_size) = match &estimate.sampling {
        Sampling::Sobol {
            profile,
            replicate_std_dev,
            ..
        } => (
            Some(*replicate_std_dev),
            Some(profile.points_per_replicate as f64),
        ),
        _ => (None, None),
    };
    for (id, value) in [
        ("mc_stderr", estimate.stderr),
        ("mc_ci_95_low", estimate.ci_95.map(|(lo, _)| lo.amount())),
        ("mc_ci_95_high", estimate.ci_95.map(|(_, hi)| hi.amount())),
        ("mc_num_paths", Some(estimate.num_paths as f64)),
        (
            "mc_num_simulated_paths",
            Some(estimate.num_simulated_paths as f64),
        ),
        ("mc_relative_stderr", estimate.relative_stderr()),
        ("mc_replicate_std_dev", spread),
        ("mc_points_per_replicate", block_size),
    ] {
        let key = MetricId::custom(id);
        if let Some(value) = value.filter(|v| v.is_finite()) {
            result.measures.insert(key, value);
        } else {
            result.measures.shift_remove(&key);
        }
    }
}

/// Check the completed fixed-budget run against the owner's precision requirement.
///
/// # Arguments
///
/// * `estimate` - Full-run PV estimate and its 95% confidence bounds in the same currency.
/// * `target` - Optional positive finite absolute half-width in that currency.
///   An absent tolerance leaves the completed estimate unrestricted.
///
/// # Errors
///
/// Returns a validation error for invalid tolerances, unavailable bounds, or a missed target.
pub fn check_mc_precision(
    estimate: &finstack_quant_models::monte_carlo::results::MoneyEstimate,
    target: Option<f64>,
) -> finstack_quant_core::Result<()> {
    use finstack_quant_core::Error;
    let Some(target) = target else { return Ok(()) };
    if !target.is_finite() || target <= 0.0 {
        return Err(Error::Validation(
            "mc_target_ci_half_width must be finite and positive".into(),
        ));
    }
    let (lo, hi) = estimate.ci_95.ok_or_else(|| {
        Error::Validation("precision requires a fixed-sample 95% confidence interval".into())
    })?;
    let actual = (hi.amount() - lo.amount()) * 0.5;
    if !actual.is_finite() || actual < 0.0 || actual > target {
        return Err(Error::Validation(format!(
            "fixed budget of {} estimators yielded 95% CI half-width {actual}, target {target}",
            estimate.num_paths
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_budget_precision_admits_equality_and_rejects_tighter_or_invalid_targets() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_models::monte_carlo::{estimate::Estimate, results::MoneyEstimate};
        let estimate =
            MoneyEstimate::from_estimate(Estimate::new(10.0, 0.2, (9.5, 10.5), 32), Currency::USD)
                .unwrap();
        assert!(check_mc_precision(&estimate, None).is_ok());
        assert!(check_mc_precision(&estimate, Some(0.5)).is_ok());
        for target in [0.5_f64.next_down(), 0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(check_mc_precision(&estimate, Some(target)).is_err());
        }
    }

    #[test]
    fn sobol_preserves_profile_seed_and_rejects_conflicting_overrides() {
        use crate::instruments::pricing_overrides::InstrumentPricingOverrides;
        use finstack_quant_models::monte_carlo::pricer::path_dependent::{
            PathDependentPricerConfig, SobolConstruction, SobolProfile,
        };
        let profile = SobolProfile {
            seed: 0,
            replicates: 3,
            points_per_replicate: 8,
            construction: SobolConstruction::BrownianBridge,
        };
        let base = PathDependentPricerConfig::sobol(profile).unwrap();
        let id = "MC".into();
        let overrides = InstrumentPricingOverrides::default();
        let merged = merged_path_config(&base, &overrides.clone().with_mc_paths(24), &id).unwrap();
        assert_eq!((merged.seed, merged.num_paths), (0, 24));
        assert!(merged_path_config(&base, &overrides.clone().with_mc_paths(17), &id).is_err());
        assert!(
            merged_path_config(&base, &overrides.with_mc_seed_scenario("stress"), &id).is_err()
        );
    }

    #[test]
    fn zero_mean_round_trips_without_relative_error() {
        use crate::results::ValuationResult;
        use finstack_quant_core::{currency::Currency, dates::Date};
        use finstack_quant_models::monte_carlo::{estimate::Estimate, results::MoneyEstimate};
        for mean in [0.0, 1e-12] {
            let estimate = MoneyEstimate::from_estimate(
                Estimate::new(mean, 1e-13, (mean - 2e-13, mean + 2e-13), 8),
                Currency::USD,
            )
            .unwrap();
            let mut result = ValuationResult::stamped(
                "MC",
                Date::from_ordinal_date(2026, 1).unwrap(),
                estimate.mean,
            );
            attach_mc_diagnostics(&mut result, &estimate);
            let restored: ValuationResult =
                serde_json::from_str(&serde_json::to_string(&result).unwrap()).unwrap();
            assert_eq!(
                restored.measures.get(&MetricId::custom("mc_stderr")),
                Some(&1e-13)
            );
            assert_eq!(
                restored
                    .measures
                    .get(&MetricId::custom("mc_relative_stderr"))
                    .copied(),
                estimate.relative_stderr()
            );
            assert_eq!(estimate.relative_stderr().is_some(), mean != 0.0);
        }
    }

    #[test]
    fn resolve_mc_paths_uses_default_when_override_missing() {
        let n = resolve_mc_paths(None, 50_000).expect("default returned");
        assert_eq!(n, 50_000);
    }

    #[test]
    fn resolve_mc_paths_rejects_zero_override() {
        let err = resolve_mc_paths(Some(0), 50_000).expect_err("zero override must error");
        assert!(err.to_string().contains("positive"), "{err}");
    }

    #[test]
    fn resolve_mc_paths_honours_positive_override() {
        let n = resolve_mc_paths(Some(123_456), 50_000).expect("override honoured");
        assert_eq!(n, 123_456);
    }

    #[test]
    fn resolve_mc_paths_rejects_override_above_cap() {
        let too_many = MAX_MC_PATHS + 1;
        let err =
            resolve_mc_paths(Some(too_many), 50_000).expect_err("override above cap must error");
        let msg = err.to_string();
        assert!(msg.contains("MAX_MC_PATHS"));
        assert!(msg.contains(&too_many.to_string()));
    }

    #[test]
    fn resolve_mc_paths_accepts_override_at_cap() {
        let at_cap = MAX_MC_PATHS;
        let n = resolve_mc_paths(Some(at_cap), 50_000).expect("exact cap is allowed");
        assert_eq!(n, at_cap);
    }

    #[test]
    fn resolve_mc_paths_rejects_default_above_cap() {
        let too_many = MAX_MC_PATHS + 1;
        let err = resolve_mc_paths(None, too_many).expect_err("default above cap must error");
        assert!(err.to_string().contains("MAX_MC_PATHS"));
    }
}
