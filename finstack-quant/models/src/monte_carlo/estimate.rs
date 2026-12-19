//! Numeric Monte Carlo estimation results without currency tagging.
//!
//! [`Estimate`] is the engine's internal numeric summary for discounted path
//! values. Pricing-facing APIs usually convert it into
//! [`crate::monte_carlo::results::MoneyEstimate`] once the output currency is known.

use serde::{Deserialize, Serialize};

/// Streaming accumulator of independent Monte Carlo path estimators.
///
/// Supports either ungrouped single-path observations or complete adjacent
/// antithetic pairs reduced with `f64::midpoint` so extreme equal payoffs do not
/// overflow. Keeps the physical simulated path count separate from the count
/// of independent estimators.
#[derive(Debug, Clone)]
pub struct IndependentEstimatorAccumulator {
    antithetic: bool,
    pending: Option<f64>,
    simulated_paths: usize,
    stats: finstack_quant_core::math::stats::OnlineStats,
}

impl IndependentEstimatorAccumulator {
    /// Construct an empty accumulator for streaming Monte Carlo estimators.
    ///
    /// # Arguments
    ///
    /// * `antithetic` - When `true`, consecutive observations via [`Self::observe`]
    ///   are paired in groups of two using `f64::midpoint` and [`Self::observe_group`]
    ///   requires a reflected partner.
    #[must_use]
    pub fn new(antithetic: bool) -> Self {
        Self {
            antithetic,
            pending: None,
            simulated_paths: 0,
            stats: finstack_quant_core::math::stats::OnlineStats::new(),
        }
    }

    /// Observe one simulated discounted path leg in physical simulation order.
    ///
    /// When `antithetic` is `true`, odd observations are held until their
    /// adjacent partner arrives and both legs contribute `first.midpoint(second)`
    /// as one independent estimator.
    ///
    /// # Arguments
    ///
    /// * `value` - Finite discounted path value for a single physical path leg.
    ///
    /// # Errors
    ///
    /// Rejects non-finite path values and updates exceeding the exact binary64 count limit (`2^53`).
    pub fn observe(&mut self, value: f64) -> finstack_quant_core::Result<()> {
        if !value.is_finite() {
            return Err(finstack_quant_core::InputError::NonFiniteValue {
                kind: finstack_quant_core::NonFiniteKind::classify(value),
            }
            .into());
        }
        if !self.antithetic {
            self.stats.update(value)?;
            self.simulated_paths = self.simulated_paths.checked_add(1).ok_or_else(|| {
                finstack_quant_core::Error::Validation("simulated path count overflow".into())
            })?;
            return Ok(());
        }
        if let Some(first) = self.pending.take() {
            let next_sim = self.simulated_paths.checked_add(2).ok_or_else(|| {
                finstack_quant_core::Error::Validation("simulated path count overflow".into())
            })?;
            self.stats.update(first.midpoint(value))?;
            self.simulated_paths = next_sim;
        } else {
            self.pending = Some(value);
        }
        Ok(())
    }

    /// Observe one complete simulation unit `(primary, reflected)`.
    ///
    /// # Arguments
    ///
    /// * `primary` - Discounted value of the primary path.
    /// * `reflected` - Discounted value of the antithetic partner (`Some` when
    ///   `antithetic` is enabled, `None` otherwise).
    ///
    /// # Errors
    ///
    /// Rejects dangling unpaired legs, mismatches with `antithetic`, and
    /// non-finite values.
    pub fn observe_group(
        &mut self,
        primary: f64,
        reflected: Option<f64>,
    ) -> finstack_quant_core::Result<()> {
        if self.pending.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo statistics cannot mix unpaired single legs with grouped observations"
                    .into(),
            ));
        }
        match (self.antithetic, reflected) {
            (true, Some(partner)) => {
                if !primary.is_finite() {
                    return Err(finstack_quant_core::InputError::NonFiniteValue {
                        kind: finstack_quant_core::NonFiniteKind::classify(primary),
                    }
                    .into());
                }
                if !partner.is_finite() {
                    return Err(finstack_quant_core::InputError::NonFiniteValue {
                        kind: finstack_quant_core::NonFiniteKind::classify(partner),
                    }
                    .into());
                }
                let next_sim = self.simulated_paths.checked_add(2).ok_or_else(|| {
                    finstack_quant_core::Error::Validation("simulated path count overflow".into())
                })?;
                self.stats.update(primary.midpoint(partner))?;
                self.simulated_paths = next_sim;
                Ok(())
            }
            (false, None) => self.observe(primary),
            _ => Err(finstack_quant_core::Error::Validation(
                "Monte Carlo group observation does not match antithetic configuration".into(),
            )),
        }
    }

    /// Observe an already-averaged independent estimator unit while tracking
    /// `simulated_paths` (`2` per unit when `antithetic`, else `1`).
    ///
    /// # Arguments
    ///
    /// * `unit_mean` - Finite pre-averaged independent estimator observation.
    ///
    /// # Errors
    ///
    /// Rejects dangling unpaired legs and non-finite estimator values.
    pub fn observe_unit_mean(&mut self, unit_mean: f64) -> finstack_quant_core::Result<()> {
        if self.pending.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo statistics require complete antithetic pairs".into(),
            ));
        }
        let step = if self.antithetic { 2 } else { 1 };
        let next_sim = self.simulated_paths.checked_add(step).ok_or_else(|| {
            finstack_quant_core::Error::Validation("simulated path count overflow".into())
        })?;
        self.stats.update(unit_mean)?;
        self.simulated_paths = next_sim;
        Ok(())
    }

    /// Merge another completed accumulator with matching pairing configuration.
    ///
    /// # Arguments
    ///
    /// * `other` - Completed sibling accumulator to combine into `self`.
    ///
    /// # Errors
    ///
    /// Rejects mismatched `antithetic` flags or accumulators with an incomplete pair.
    pub fn merge(&mut self, other: &Self) -> finstack_quant_core::Result<()> {
        if self.antithetic != other.antithetic || self.pending.is_some() || other.pending.is_some()
        {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo statistics require compatible complete antithetic pairs to merge"
                    .into(),
            ));
        }
        let next_sim = self
            .simulated_paths
            .checked_add(other.simulated_paths)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("simulated path count overflow".into())
            })?;
        self.stats.merge(&other.stats)?;
        self.simulated_paths = next_sim;
        Ok(())
    }

    /// Number of independent estimators observed so far.
    #[must_use]
    pub fn get_count(&self) -> usize {
        self.stats.get_count()
    }

    /// Total number of physical sample paths observed so far.
    #[must_use]
    pub fn get_simulated_paths(&self) -> usize {
        self.simulated_paths
    }

    /// Validate pair completion and minimum sample count, returning `(stats, num_simulated_paths)`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if an antithetic pair is incomplete or fewer
    /// than two independent estimators were observed.
    pub fn finish(
        self,
    ) -> finstack_quant_core::Result<(finstack_quant_core::math::stats::OnlineStats, usize)> {
        if self.pending.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo statistics require complete antithetic pairs".into(),
            ));
        }
        if self.stats.get_count() < 2 {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo statistics require at least two independent estimators".into(),
            ));
        }
        Ok((self.stats, self.simulated_paths))
    }

    /// Build a validated [`Estimate`] preserving both independent and physical path counts.
    ///
    /// # Errors
    ///
    /// Rejects incomplete pairs, fewer than two independent estimators, or
    /// unrepresentable confidence intervals.
    pub fn finish_estimate(self) -> finstack_quant_core::Result<Estimate> {
        let (stats, simulated_paths) = self.finish()?;
        Ok(Estimate::from_stats(&stats)?.with_num_simulated_paths(simulated_paths))
    }
}

/// Accumulate independent estimators from simulated path values.
///
/// # Arguments
///
/// * `values` - Discounted path values in one common numeric unit, ordered with
///   adjacent antithetic partners when pairing is enabled.
/// * `antithetic` - Whether each adjacent pair contributes its mean as one
///   independent observation. Otherwise each path is one observation.
///
/// # Errors
///
/// Returns a validation error for incomplete pairs or fewer than two independent
/// observations, which cannot support a sample standard error.
pub fn independent_estimator_stats(
    values: &[f64],
    antithetic: bool,
) -> finstack_quant_core::Result<finstack_quant_core::math::stats::OnlineStats> {
    if antithetic && !values.len().is_multiple_of(2) {
        return Err(finstack_quant_core::Error::Validation(
            "Monte Carlo statistics require complete antithetic pairs".into(),
        ));
    }
    let mut acc = IndependentEstimatorAccumulator::new(antithetic);
    for &value in values {
        acc.observe(value)?;
    }
    acc.finish().map(|(stats, _)| stats)
}

finstack_quant_core::wire_fields! {
    /// Numeric Monte Carlo estimate for discounted path values.
    ///
    /// All fields are unitless `f64` values in the same numeric unit as the
    /// simulated discounted payoff. Pricing APIs usually wrap the mean and
    /// confidence interval in [`finstack_quant_core::money::Money`] after choosing a
    /// currency.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct Estimate {
        /// Mean of the discounted path values.
        pub mean: f64,
        /// Standard error of the discounted mean.
        pub stderr: f64,
        /// 95% confidence interval for the discounted mean.
        pub ci_95: (f64, f64),
        /// Number of independent path estimators contributing to the estimate.
        ///
        /// With variance reduction disabled (`antithetic = false`), this equals the
        /// number of simulated sample paths. With antithetic variates enabled each
        /// estimator is the mean of an antithetic pair, so
        /// `num_simulated_paths == 2 * num_paths`. The engine records both so
        /// downstream consumers can distinguish statistical sample size from
        /// simulation work.
        pub num_paths: usize,
        /// Total number of simulated sample paths driving the estimator.
        ///
        /// Equal to `num_paths` without variance reduction. When
        /// [`crate::monte_carlo::engine::McEngineConfig::antithetic`] is enabled this is twice
        /// `num_paths` because each estimator averages an antithetic pair of
        /// paths.
        pub num_simulated_paths: usize,
        /// Optional sample standard deviation of independent discounted estimates
        /// (pair averages when antithetic sampling is enabled).
        pub std_dev: Option<f64>,
    }

    #[serde(remote = "Estimate", deny_unknown_fields)]
    struct EstimateWire;
}

/// Test endpoint resolution after rounding in the actual storage type.
pub(super) fn interval_is_resolved<T: PartialOrd>(mean: T, stderr: f64, (lo, hi): (T, T)) -> bool {
    if stderr == 0.0 {
        lo == mean && hi == mean
    } else {
        stderr.is_finite() && stderr > 0.0 && lo < mean && mean < hi
    }
}

/// OnlineStats takes the square root after dividing the scaled variance by
/// the group count. Rebuilding from rounded SD rounds sqrt(N), the quotient
/// and potentially a subnormal. A constant sample still requires exact zero.
pub(super) fn standard_error_matches(groups: usize, sd: f64, se: f64) -> bool {
    if groups < 2 || !sd.is_finite() || !se.is_finite() || sd < 0.0 || se < 0.0 || se > sd {
        return false;
    }
    if sd == 0.0 || se == 0.0 {
        return sd == 0.0 && se == 0.0;
    }
    let root = (groups as f64).sqrt();
    let expected = sd / root;
    if expected.is_normal() {
        return expected.to_bits().abs_diff(se.to_bits()) <= 4;
    }
    // Compare in units of the smallest subnormal, before rounding the
    // quotient. Both stored inputs may have rounded by half a unit.
    let unit = f64::from_bits(1);
    let scaled = (sd / unit) / root;
    let rounding = 0.5 + 0.5 / root + 4.0 * f64::EPSILON * scaled;
    (scaled - se / unit).abs() <= rounding
}

/// Verify uncertainty against the spread of the independent estimator groups.
pub(super) fn validate_spread(
    num_paths: usize,
    std_dev: Option<f64>,
    stderr: Option<f64>,
) -> finstack_quant_core::Result<()> {
    if let Some(sd) = std_dev
        && stderr.is_none_or(|se| !standard_error_matches(num_paths, sd, se))
    {
        return Err(finstack_quant_core::Error::Validation(
            "inconsistent Monte Carlo standard error, sample deviation or independent group count"
                .into(),
        ));
    }
    Ok(())
}

impl Serialize for Estimate {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        EstimateWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for Estimate {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let estimate = EstimateWire::deserialize(deserializer)?;
        estimate.validate().map_err(serde::de::Error::custom)?;
        Ok(estimate)
    }
}

/// Checked dimensionless standard error relative to a nonzero mean.
pub(crate) fn relative_stderr(mean: f64, stderr: f64) -> Option<f64> {
    if !mean.is_finite() || mean == 0.0 || !stderr.is_finite() || stderr < 0.0 {
        return None;
    }
    let ratio = stderr / mean.abs();
    (ratio.is_finite() && (ratio != 0.0 || stderr == 0.0)).then_some(ratio)
}

impl Estimate {
    pub(super) fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.num_paths < 2
            || (self.num_simulated_paths != self.num_paths
                && self.num_paths.checked_mul(2) != Some(self.num_simulated_paths))
        {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo estimates require at least two observations and one or two paths per observation".into(),
            ));
        }
        if !self.mean.is_finite()
            || !self.ci_95.0.is_finite()
            || !self.ci_95.1.is_finite()
            || !interval_is_resolved(self.mean, self.stderr, self.ci_95)
        {
            return Err(finstack_quant_core::Error::Validation(
                "Monte Carlo 95% interval must strictly bracket the mean for positive standard error and equal it for zero standard error".into(),
            ));
        }
        validate_spread(self.num_paths, self.std_dev, Some(self.stderr))
    }

    /// Create a new estimate from aggregate simulation statistics.
    ///
    /// # Arguments
    ///
    /// * `mean` - Discounted sample mean.
    /// * `stderr` - Standard error of the discounted mean.
    /// * `ci_95` - Lower and upper bounds of the 95% confidence interval.
    /// * `num_paths` - Independent estimator count, counting an antithetic pair once.
    ///
    /// # Returns
    ///
    /// An estimate with the standard deviation left unspecified.
    pub fn new(mean: f64, stderr: f64, ci_95: (f64, f64), num_paths: usize) -> Self {
        Self {
            mean,
            stderr,
            ci_95,
            num_paths,
            num_simulated_paths: num_paths,
            std_dev: None,
        }
    }

    /// Summarize an accumulator of independent estimators.
    ///
    /// Takes the sample mean, standard error, Student-t 95% confidence
    /// interval from `get_ci_half_width(0.05)`, observation count and sample
    /// standard deviation. `num_simulated_paths` defaults to the count; chain
    /// [`Self::with_num_simulated_paths`] for antithetic runs.
    ///
    /// # Arguments
    ///
    /// * `stats` - Accumulator updated once per independent estimator (a
    ///   discounted path value, or the mean of one antithetic pair), in the
    ///   numeric unit of the reported estimate.
    ///
    /// # Returns
    ///
    /// An estimate with `std_dev` set.
    ///
    /// # Errors
    ///
    /// Rejects fewer than two groups, non-finite moments, or a positive
    /// uncertainty whose interval loses either endpoint to rounding.
    pub fn from_stats(
        stats: &finstack_quant_core::math::stats::OnlineStats,
    ) -> finstack_quant_core::Result<Self> {
        let insufficient = || {
            finstack_quant_core::Error::Validation(
                "Monte Carlo uncertainty requires at least two independent estimators".into(),
            )
        };
        let mean = stats.get_mean()?.ok_or_else(insufficient)?;
        let stderr = stats.get_stderr()?.ok_or_else(insufficient)?;
        let h = stats.get_ci_half_width(0.05)?.ok_or_else(insufficient)?;
        let std_dev = stats.get_std_dev()?.ok_or_else(insufficient)?;
        let estimate =
            Self::new(mean, stderr, (mean - h, mean + h), stats.get_count()).with_std_dev(std_dev);
        estimate.validate()?;
        Ok(estimate)
    }

    /// Record the total number of simulated sample paths.
    ///
    /// Callers should set this to `2 * num_paths` when antithetic variates
    /// are enabled, and leave it at `num_paths` (the default) otherwise.
    ///
    /// # Arguments
    ///
    /// * `num_simulated_paths` - Count of sample paths actually simulated,
    ///   antithetic partners included; reported as-is in the estimate.
    pub fn with_num_simulated_paths(mut self, num_simulated_paths: usize) -> Self {
        self.num_simulated_paths = num_simulated_paths;
        self
    }

    /// Attach the sample standard deviation across independent estimator groups.
    ///
    /// # Arguments
    ///
    /// * `std_dev` - Nonnegative sample spread in discounted payoff units.
    ///   Dividing it by the square root of the group count must recover the
    ///   stored standard error within floating-point roundoff.
    pub fn with_std_dev(mut self, std_dev: f64) -> Self {
        self.std_dev = Some(std_dev);
        self
    }

    /// Return `stderr / abs(mean)`.
    ///
    /// Returns None for zero means or unrepresentable ratios.
    pub fn relative_stderr(&self) -> Option<f64> {
        relative_stderr(self.mean, self.stderr)
    }
}

impl std::fmt::Display for Estimate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:.6} ± {:.6} [{:.6}, {:.6}] (n={}",
            self.mean, self.stderr, self.ci_95.0, self.ci_95.1, self.num_paths
        )?;
        write!(f, ")")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_pair_statistics() {
        let stats =
            independent_estimator_stats(&[10.0, 14.0, 20.0, 24.0], true).expect("complete pairs");
        assert_eq!(stats.get_count(), 2);
        assert_eq!(stats.get_mean().expect("finite mean"), Some(17.0));
        let stderr = stats
            .get_stderr()
            .expect("finite stderr")
            .expect("two pairs yield stderr");
        assert!((stderr - 5.0).abs() < 1e-12);
        assert!(independent_estimator_stats(&[1.0, 2.0, 3.0], true).is_err());
        assert!(independent_estimator_stats(&[1.0, 2.0], true).is_err());
        assert!(independent_estimator_stats(&[1.0], false).is_err());
        let large = independent_estimator_stats(&[f64::MAX, f64::MAX, f64::MAX, f64::MAX], true)
            .expect("finite pairs");
        assert!(
            large
                .get_mean()
                .expect("finite mean")
                .expect("non-empty")
                .is_finite()
        );

        // Slice 42 acceptance vector: [0, 2, 2, 4] -> unit means 1 and 3, mean 2, stderr 1, sim 4.
        let mut acc = IndependentEstimatorAccumulator::new(true);
        for v in [0.0, 2.0, 2.0, 4.0] {
            acc.observe(v).unwrap();
        }
        let est = acc.finish_estimate().unwrap();
        assert_eq!(est.mean, 2.0);
        assert_eq!(est.stderr, 1.0);
        assert_eq!(est.num_paths, 2);
        assert_eq!(est.num_simulated_paths, 4);

        // Streamed vs slice vs merged parity and MAX-pair stability.
        let mut left = IndependentEstimatorAccumulator::new(true);
        left.observe_group(f64::MAX, Some(f64::MAX)).unwrap();
        let mut right = IndependentEstimatorAccumulator::new(true);
        right.observe(f64::MAX).unwrap();
        right.observe(f64::MAX).unwrap();
        left.merge(&right).unwrap();
        let max_est = left.finish_estimate().unwrap();
        assert_eq!(max_est.mean, f64::MAX);
        assert_eq!(max_est.stderr, 0.0);
        assert_eq!(max_est.num_simulated_paths, 4);
    }

    #[test]
    fn positive_sampling_error_cannot_round_to_a_point_interval() {
        let mut sample = [1.0_f64; 100];
        let constant = independent_estimator_stats(&sample, false).unwrap();
        let exact = Estimate::from_stats(&constant).unwrap();
        assert_eq!(exact.stderr, 0.0);
        assert_eq!(exact.ci_95, (1.0, 1.0));

        sample[99] = 1.0_f64.next_up();
        let varying = independent_estimator_stats(&sample, false).unwrap();
        assert!(varying.get_stderr().unwrap().unwrap() > 0.0);
        assert!(Estimate::from_stats(&varying).is_err());

        let mut wire = serde_json::to_value(exact).unwrap();
        wire["stderr"] = serde_json::json!(1e-18);
        assert!(serde_json::from_value::<Estimate>(wire).is_err());
    }

    #[test]
    fn sample_spread_matches_independent_groups_even_with_paired_paths() {
        let estimate = Estimate::new(0.0, 1.0, (-2.0, 2.0), 4)
            .with_num_simulated_paths(8)
            .with_std_dev(2.0);
        let wire = serde_json::to_value(&estimate).unwrap();
        assert!(serde_json::from_value::<Estimate>(wire.clone()).is_ok());
        for sd in [0.0, 2.8284271247461903, 2.1] {
            let mut invalid = wire.clone();
            invalid["std_dev"] = serde_json::json!(sd);
            assert!(serde_json::from_value::<Estimate>(invalid).is_err());
            assert!(serde_json::to_value(estimate.clone().with_std_dev(sd)).is_err());
        }
        // ULP-based tolerance must not conflate zero and positive uncertainty.
        let tiny = f64::from_bits(1);
        let tiny_se = Estimate::new(0.0, tiny, (-tiny, tiny), 4);
        assert!(
            tiny_se
                .clone()
                .with_std_dev(f64::from_bits(2))
                .validate()
                .is_ok()
        );
        assert!(tiny_se.with_std_dev(0.0).validate().is_err());
        // A blanket four-ulp allowance would accept SE four times larger
        // than the sample SD, or a positive SE when it must round to zero.
        for (groups, se) in [(4, f64::from_bits(4)), (100, tiny)] {
            let invalid = Estimate::new(0.0, se, (-f64::from_bits(10), f64::from_bits(10)), groups)
                .with_std_dev(tiny);
            assert!(serde_json::to_string(&invalid).is_err());
            let mut wire = serde_json::to_value(&estimate).unwrap();
            wire["num_paths"] = groups.into();
            wire["num_simulated_paths"] = groups.into();
            wire["std_dev"] = tiny.into();
            wire["stderr"] = se.into();
            assert!(serde_json::from_value::<Estimate>(wire).is_err());
        }
    }

    #[test]
    fn numeric_wire_rejects_impossible_counts_and_diagnostics() {
        let base = Estimate::new(0.0, 1.0, (-2.0, 2.0), 4).with_num_simulated_paths(8);
        let wire = serde_json::to_value(&base).unwrap();
        assert!(serde_json::from_value::<Estimate>(wire.clone()).is_ok());
        for field in ["num_paths", "num_simulated_paths"] {
            let mut bad = wire.clone();
            bad[field] = serde_json::json!(1);
            assert!(serde_json::from_value::<Estimate>(bad).is_err());
        }
        assert!(serde_json::to_value(base.with_std_dev(f64::NAN)).is_err());
        let mut obsolete = wire;
        obsolete["median"] = serde_json::json!(1.0);
        assert!(serde_json::from_value::<Estimate>(obsolete).is_err());
    }

    #[test]
    fn test_relative_stderr() {
        let est = Estimate::new(100.0, 1.0, (98.0, 102.0), 10000);
        assert_eq!(est.mean, 100.0);
        assert_eq!(est.stderr, 1.0);
        assert_eq!(est.num_paths, 10000);
        assert_eq!(est.ci_95, (98.0, 102.0));
        assert_eq!(est.relative_stderr(), Some(0.01));
        for (mean, stderr, expected) in [
            (0.0, 0.0, None),
            (-1e-12, 5e-13, Some(0.5)),
            (f64::MIN_POSITIVE, 10.0, None),
        ] {
            assert_eq!(
                Estimate::new(mean, stderr, (mean, mean), 2).relative_stderr(),
                expected
            );
        }
    }

    // MoneyEstimate tests moved with pricing module

    #[test]
    fn test_display() {
        let est = Estimate::new(100.0, 1.0, (98.0, 102.0), 10000);
        let s = format!("{}", est);
        assert!(s.contains("100."));
        assert!(s.contains("n=10000"));
    }

    // MonteCarloResult tests moved with pricing module
}
