//! Monte Carlo path-count validation, override resolution, and diagnostics helpers.

use crate::metrics::MetricId;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::time_grid::TimeGrid;

/// Bind a dated discount curve to the actual barrier simulation knots.
///
/// Preserve dated factors exactly. Sample numerical knots by log-linear
/// interpolation between adjacent dated factors. The resulting model uses
/// linear log discounts between stored knots, including for interior hits.
///
/// # Arguments
///
/// * `curve` - Settlement or carry curve, queried using its own date basis.
/// * `grid` - Model times in years, from zero through contractual expiry.
/// * `as_of` - Valuation date and common discount origin.
/// * `expiry` - Last simulation date and settlement reference.
/// * `clock` - Day count used to place civil dates on the model grid.
pub fn barrier_discounts(
    curve: &impl finstack_quant_core::market_data::traits::Discounting,
    grid: &TimeGrid,
    as_of: Date,
    expiry: Date,
    clock: finstack_quant_core::dates::DayCount,
) -> finstack_quant_core::Result<Vec<f64>> {
    use finstack_quant_core::{Error, dates::DayCountContext};
    let mut factors = Vec::with_capacity(grid.get_times().len());
    let mut date = as_of;
    let (mut left, mut df_left) = (0.0, 1.0_f64);
    let (mut right, mut df_right) = (0.0, 1.0_f64);
    for &t in grid.get_times() {
        while right < t {
            if date >= expiry {
                return Err(Error::Validation(
                    "barrier grid extends beyond expiry".into(),
                ));
            }
            date = date
                .next_day()
                .ok_or_else(|| Error::Validation("barrier date overflow".into()))?;
            (left, df_left) = (right, df_right);
            right = clock.year_fraction(as_of, date, DayCountContext::default())?;
            df_right = curve.df_between_dates(as_of, date)?;
            if right < left
                || (right.to_bits() == left.to_bits() && df_right.to_bits() != df_left.to_bits())
            {
                return Err(Error::Validation("ambiguous barrier discount clock".into()));
            }
        }
        factors.push(if right.to_bits() == t.to_bits() {
            df_right
        } else {
            let w = (t - left) / (right - left);
            ((1.0 - w) * df_left.ln() + w * df_right.ln()).exp()
        });
    }
    if date != expiry || grid.get_times().last() != Some(&right) {
        return Err(Error::Validation(
            "barrier expiry and discount clock disagree".into(),
        ));
    }
    Ok(factors)
}

/// Project known civil dates onto the actual simulation grid for diagnostics.
///
/// The result is empty for scalar-only exports and ordinary pricing. Otherwise
/// each knot has a date only when the owner provides one. An intermediate
/// knot shared by different civil dates on the model clock is ambiguous.
/// Numerical refinements and ambiguous knots are left undated.
///
/// # Arguments
///
/// * `grid` - Actual pricing grid in model years, including the origin.
/// * `as_of` - Civil date at the origin.
/// * `expiry` - Date of the final simulation knot, which can precede payment.
/// * `observations` - Chronological (model years, civil date) observations.
///   Only exact matches to the supplied grid can label intermediate knots.
pub fn observation_dates(
    grid: &TimeGrid,
    as_of: Date,
    expiry: Date,
    observations: impl IntoIterator<Item = (f64, Date)>,
) -> Vec<Option<Date>> {
    if !finstack_quant_models::capture::path_request()
        .is_some_and(|r| r.states || r.payoffs || r.cashflows || r.events)
    {
        return Vec::new();
    }
    let mut dates = vec![None; grid.get_times().len()];
    let mut previous = None;
    for (time, date) in observations {
        if let Ok(index) = grid.get_index(time) {
            if previous != Some(index) {
                dates[index] = Some(date);
            } else if dates[index] != Some(date) {
                dates[index] = None;
            }
            previous = Some(index);
        }
    }
    dates[0] = Some(as_of);
    dates[grid.get_num_steps()] = Some(expiry);
    dates
}

/// Minimum number of independent Monte Carlo estimators admitted by the shared resolver.
pub const MIN_MC_PATHS: usize = 2;

/// Hard ceiling on the number of MC paths a single pricer call may allocate.
pub const MAX_MC_PATHS: usize = 10_000_000;

/// Resolve the effective Monte Carlo path count for a pricer call.
///
/// Enforces the inclusive `2..=10_000_000` domain on both explicit overrides
/// and caller-supplied defaults:
/// - If `override_paths` is `Some(n)`, validates `n` in `MIN_MC_PATHS..=MAX_MC_PATHS`.
/// - If `override_paths` is `None`, validates `default` in `MIN_MC_PATHS..=MAX_MC_PATHS`.
///
/// # Arguments
///
/// * `override_paths` - Optional instrument-level override (`mc_paths`).
/// * `default` - Model fallback path count used when `override_paths` is `None`.
///
/// # Errors
///
/// Returns `Validation` when the resolved count is below `MIN_MC_PATHS` or
/// exceeds `MAX_MC_PATHS`.
#[inline]
pub fn resolve_mc_paths(
    override_paths: Option<usize>,
    default: usize,
) -> finstack_quant_core::Result<usize> {
    let n = override_paths.unwrap_or(default);
    if n < MIN_MC_PATHS {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Monte Carlo path count must be in {MIN_MC_PATHS}..={MAX_MC_PATHS} (got {n})"
        )));
    }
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
/// * `owner_scenario` - Scenario explicitly selected by the Philox product.
///   Pass `None` to preserve the literal configured key when no instrument
///   scenario overrides it. Sobol always preserves the profile key.
///
/// # Errors
///
/// Returns a validation error when the merged run is invalid or conflicts with a Sobol profile.
#[inline]
pub fn merged_path_config(
    base: &finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig,
    overrides: &crate::instruments::pricing_overrides::InstrumentPricingOverrides,
    instrument_id: &finstack_quant_core::types::InstrumentId,
    owner_scenario: Option<&str>,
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
        if let Some(scenario) = overrides
            .model_config
            .mc_seed_scenario
            .as_deref()
            .or(owner_scenario)
        {
            c.seed = finstack_quant_models::monte_carlo::seed::derive_seed(instrument_id, scenario);
        }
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
///
/// # Errors
///
/// A non-finite diagnostic rejects the entire update and leaves the result unchanged.
pub fn attach_mc_diagnostics(
    result: &mut crate::results::ValuationResult,
    estimate: &finstack_quant_models::monte_carlo::results::MoneyEstimate,
) -> finstack_quant_core::Result<()> {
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
    let diagnostics = [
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
    ];
    result.update_measures(diagnostics.map(|(id, value)| (MetricId::custom(id), value)))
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

/// Summary of a paired common-random-number Monte Carlo finite-difference
/// sensitivity estimate with exact Student-t 95% confidence bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairedFdEstimate {
    /// Sample mean of paired per-group finite-difference observations.
    pub mean: f64,
    /// Unbiased sample standard deviation across independent groups (divisor `N - 1`).
    pub std_dev: f64,
    /// Standard error of the group mean (`std_dev / sqrt(N)`).
    pub stderr: f64,
    /// Two-sided 95% Student-t confidence interval with `N - 1` degrees of freedom.
    pub ci_95: (f64, f64),
    /// Number of independent estimator groups.
    pub num_groups: usize,
}

/// Reduce paired per-group finite-difference stencil observations into a
/// [`PairedFdEstimate`] with exact Student-t 95% confidence bounds.
///
/// # Arguments
///
/// * `observations` - Slice of at least two finite paired stencil observations
///   (one per independent Monte Carlo estimator group).
///
/// # Errors
///
/// Returns a validation error when fewer than two observations are supplied or
/// any observation or derived statistic is non-finite.
pub fn paired_fd_from_group_observations(
    observations: &[f64],
) -> finstack_quant_core::Result<PairedFdEstimate> {
    use finstack_quant_core::Error;
    use finstack_quant_core::math::special_functions::student_t_inv_cdf;
    use finstack_quant_core::math::stats::OnlineStats;

    if observations.len() < MIN_MC_PATHS {
        return Err(Error::Validation(format!(
            "paired finite-difference uncertainty requires at least {MIN_MC_PATHS} independent groups, got {}",
            observations.len()
        )));
    }
    let mut stats = OnlineStats::new();
    for &obs in observations {
        if !obs.is_finite() {
            return Err(Error::Validation(format!(
                "paired finite-difference observation must be finite, got {obs}"
            )));
        }
        stats.update(obs)?;
    }
    let mean = stats
        .get_mean()?
        .ok_or_else(|| Error::Validation("paired finite-difference mean unavailable".into()))?;
    let std_dev = stats
        .get_std_dev()?
        .ok_or_else(|| Error::Validation("paired finite-difference std_dev unavailable".into()))?;
    let stderr = stats
        .get_stderr()?
        .ok_or_else(|| Error::Validation("paired finite-difference stderr unavailable".into()))?;
    let n = observations.len();
    let half_width = if stderr > 0.0 {
        -student_t_inv_cdf(0.025, (n - 1) as f64)? * stderr
    } else {
        0.0
    };
    let ci_95 = (mean - half_width, mean + half_width);
    if !mean.is_finite()
        || !std_dev.is_finite()
        || !stderr.is_finite()
        || !ci_95.0.is_finite()
        || !ci_95.1.is_finite()
    {
        return Err(Error::Validation(
            "paired finite-difference uncertainty produced non-finite statistics".into(),
        ));
    }
    Ok(PairedFdEstimate {
        mean,
        std_dev,
        stderr,
        ci_95,
        num_groups: n,
    })
}

/// Record paired Monte Carlo spot finite-difference uncertainty diagnostics from
/// a [`FiniteDiffEstimate`](finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate)
/// into a [`MetricContext`](crate::metrics::MetricContext).
///
/// Publishes `<prefix>_mc_stderr`, `<prefix>_mc_ci_95_low`, `<prefix>_mc_ci_95_high`,
/// and `<prefix>_mc_independent_stderr`.
///
/// # Arguments
///
/// * `context` - Metric context receiving the paired uncertainty diagnostics.
/// * `prefix` - Metric identifier prefix (for example `"delta"` or `"gamma"`).
/// * `estimate` - Completed paired finite-difference estimate.
///
/// # Errors
///
/// Propagates non-finite or duplicate metric insertion errors.
pub fn attach_paired_fd_diagnostics(
    context: &mut crate::metrics::MetricContext,
    prefix: &str,
    estimate: &finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffEstimate,
) -> finstack_quant_core::Result<()> {
    context.insert_computed(
        MetricId::custom(format!("{prefix}_mc_stderr")),
        estimate.stderr,
    )?;
    context.insert_computed(
        MetricId::custom(format!("{prefix}_mc_ci_95_low")),
        estimate.ci_95.0,
    )?;
    context.insert_computed(
        MetricId::custom(format!("{prefix}_mc_ci_95_high")),
        estimate.ci_95.1,
    )?;
    context.insert_computed(
        MetricId::custom(format!("{prefix}_mc_independent_stderr")),
        estimate.independent_stderr,
    )?;
    Ok(())
}

/// Record paired finite-difference uncertainty diagnostics from a
/// [`PairedFdEstimate`] into a [`MetricContext`](crate::metrics::MetricContext).
///
/// Publishes `<prefix>_mc_stderr`, `<prefix>_mc_ci_95_low`, and `<prefix>_mc_ci_95_high`.
///
/// # Arguments
///
/// * `context` - Metric context receiving the paired uncertainty diagnostics.
/// * `prefix` - Metric identifier prefix (for example `"dv01"` or `"gamma"`).
/// * `estimate` - Completed paired finite-difference summary.
///
/// # Errors
///
/// Propagates non-finite or duplicate metric insertion errors.
pub fn attach_paired_fd_summary(
    context: &mut crate::metrics::MetricContext,
    prefix: &str,
    estimate: &PairedFdEstimate,
) -> finstack_quant_core::Result<()> {
    context.insert_computed(
        MetricId::custom(format!("{prefix}_mc_stderr")),
        estimate.stderr,
    )?;
    context.insert_computed(
        MetricId::custom(format!("{prefix}_mc_ci_95_low")),
        estimate.ci_95.0,
    )?;
    context.insert_computed(
        MetricId::custom(format!("{prefix}_mc_ci_95_high")),
        estimate.ci_95.1,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barrier_discount_clock_respects_actual_dates_and_numerical_knots() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use time::macros::date;
        let start = date!(2025 - 01 - 01);
        let end = date!(2026 - 01 - 01);
        let curve = DiscountCurve::flat("USD-OIS", start, 0.05, DayCount::Act365F).unwrap();
        let grid = TimeGrid::uniform(1.0, 2).unwrap();
        let factors = barrier_discounts(&curve, &grid, start, end, DayCount::Act365F).unwrap();
        // Continuous 5% annual yield. The middle knot lies halfway
        // between July 2 and July 3, with no single civil-date label.
        assert_eq!(factors[0], 1.0);
        assert!((factors[1] - 0.9753099120283326).abs() < 1e-14);
        assert!((factors[2] - 0.951229424500714).abs() < 1e-14);
        assert!(barrier_discounts(&curve, &grid, start, end, DayCount::Act360).is_err());
    }

    #[test]
    fn capture_dates_require_exact_knots_and_unambiguous_civil_dates() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        use time::macros::date;
        let grid = TimeGrid::from_times(vec![0.0, 0.25, 0.5_f64.next_down(), 0.5, 1.0]).unwrap();
        let start = date!(2025 - 01 - 01);
        let end = date!(2026 - 01 - 01);
        let fixing = date!(2025 - 07 - 01);
        let calendar = || {
            observation_dates(
                &grid,
                start,
                end,
                [
                    (0.25, date!(2025 - 03 - 30)),
                    (0.25, date!(2025 - 03 - 31)),
                    (0.5, fixing),
                ],
            )
        };
        assert!(calendar().is_empty());
        let request = CaptureRequest {
            paths: Some(PathRequest::all()),
            tree: None,
        };
        let (dates, _) = with_capture(Some(&request), || {
            finstack_quant_core::Result::Ok(calendar())
        })
        .unwrap();
        assert_eq!(dates, [Some(start), None, None, Some(fixing), Some(end)]);
    }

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
    fn philox_preserves_literal_seed_without_an_explicit_scenario() {
        use crate::instruments::pricing_overrides::InstrumentPricingOverrides;
        use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
        let id = "TEST-001".into();
        let overrides = InstrumentPricingOverrides::default();
        let base = PathDependentPricerConfig::new(2, 0, false, false);
        let literal = merged_path_config(&base, &overrides, &id, None).unwrap();
        assert_eq!(literal.seed, 0);
        let named = merged_path_config(&base, &overrides, &id, Some("base")).unwrap();
        // FNV-1a-64 over TEST-001, 0xff and base, record 02.
        assert_eq!(named.seed, 0xf4f7_d33f_ea0c_2ce9);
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
        let merged =
            merged_path_config(&base, &overrides.clone().with_mc_paths(24), &id, None).unwrap();
        assert_eq!((merged.seed, merged.num_paths), (0, 24));
        assert!(
            merged_path_config(&base, &overrides.clone().with_mc_paths(17), &id, None).is_err()
        );
        assert!(
            merged_path_config(&base, &overrides.with_mc_seed_scenario("stress"), &id, None)
                .is_err()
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
            attach_mc_diagnostics(&mut result, &estimate).expect("finite diagnostics");
            let restored: ValuationResult =
                serde_json::from_str(&serde_json::to_string(&result).unwrap()).unwrap();
            assert_eq!(
                restored.get_measures().get(&MetricId::custom("mc_stderr")),
                Some(&1e-13)
            );
            assert_eq!(
                restored
                    .get_measures()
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
    fn resolve_mc_paths_rejects_zero_and_one_and_zero_default() {
        for (override_paths, default) in
            [(Some(0), 50_000), (Some(1), 50_000), (None, 0), (None, 1)]
        {
            let err = resolve_mc_paths(override_paths, default)
                .expect_err("out-of-domain count must error");
            assert!(err.to_string().contains("2..=10000000"), "{err}");
        }
        assert_eq!(resolve_mc_paths(Some(2), 50_000).expect("min bound"), 2);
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
