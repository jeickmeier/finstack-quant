//! Numeric Monte Carlo estimation results without currency tagging.
//!
//! [`Estimate`] is the engine's internal numeric summary for discounted path
//! values. Pricing-facing APIs usually convert it into
//! [`crate::monte_carlo::results::MoneyEstimate`] once the output currency is known.

use serde::{Deserialize, Serialize};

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
    let mut stats = finstack_quant_core::math::stats::OnlineStats::new();
    if antithetic {
        for pair in values.chunks_exact(2) {
            stats.update(0.5 * pair[0] + 0.5 * pair[1])?;
        }
    } else {
        for &value in values {
            stats.update(value)?;
        }
    }
    if stats.get_count() < 2 {
        return Err(finstack_quant_core::Error::Validation(
            "Monte Carlo statistics require at least two independent estimators".into(),
        ));
    }
    Ok(stats)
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
        /// Optional median of captured discounted path values.
        pub median: Option<f64>,
        /// Optional 25th percentile of captured discounted path values.
        pub percentile_25: Option<f64>,
        /// Optional 75th percentile of captured discounted path values.
        pub percentile_75: Option<f64>,
        /// Optional minimum of captured discounted path values.
        pub min: Option<f64>,
        /// Optional maximum of captured discounted path values.
        pub max: Option<f64>,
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

/// Captured quantiles describe a subset of paths, so only their internal
/// ordering (not their relation to the full-sample mean) is constrained.
pub(super) fn validate_distribution(
    num_paths: usize,
    std_dev: Option<f64>,
    stderr: Option<f64>,
    ordered: [Option<f64>; 5],
) -> finstack_quant_core::Result<()> {
    if let Some(sd) = std_dev
        && stderr.is_none_or(|se| !standard_error_matches(num_paths, sd, se))
    {
        return Err(finstack_quant_core::Error::Validation(
            "inconsistent Monte Carlo standard error, sample deviation or independent group count"
                .into(),
        ));
    }
    let values = ordered.into_iter().flatten();
    if (num_paths == 0 && values.clone().next().is_some())
        || !values.clone().all(f64::is_finite)
        || !values.is_sorted()
    {
        return Err(finstack_quant_core::Error::Validation(
            "invalid Monte Carlo distribution statistics".into(),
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
        validate_distribution(
            self.num_paths,
            self.std_dev,
            Some(self.stderr),
            [
                self.min,
                self.percentile_25,
                self.median,
                self.percentile_75,
                self.max,
            ],
        )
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
    /// An estimate without optional distribution diagnostics populated.
    pub fn new(mean: f64, stderr: f64, ci_95: (f64, f64), num_paths: usize) -> Self {
        Self {
            mean,
            stderr,
            ci_95,
            num_paths,
            num_simulated_paths: num_paths,
            std_dev: None,
            median: None,
            percentile_25: None,
            percentile_75: None,
            min: None,
            max: None,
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
    /// An estimate with `std_dev` set and no captured-path diagnostics.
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

    /// Attach the median of captured discounted path values.
    pub fn with_median(mut self, median: f64) -> Self {
        self.median = Some(median);
        self
    }

    /// Attach the 25th and 75th percentiles of captured discounted path values.
    pub fn with_percentiles(mut self, p25: f64, p75: f64) -> Self {
        self.percentile_25 = Some(p25);
        self.percentile_75 = Some(p75);
        self
    }

    /// Attach the minimum and maximum of captured discounted path values.
    pub fn with_range(mut self, min: f64, max: f64) -> Self {
        self.min = Some(min);
        self.max = Some(max);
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
        for sd in [0.0, 8.0_f64.sqrt(), 2.1] {
            let mut invalid = wire.clone();
            invalid["std_dev"] = serde_json::json!(sd);
            assert!(serde_json::from_value::<Estimate>(invalid).is_err());
            assert!(serde_json::to_value(estimate.clone().with_std_dev(sd)).is_err());
        }
        // ULP-based tolerance must not conflate zero and positive uncertainty.
        let tiny = f64::from_bits(1);
        let tiny_se = Estimate::new(0.0, tiny, (-tiny, tiny), 4);
        assert!(tiny_se.clone().with_std_dev(tiny * 2.0).validate().is_ok());
        assert!(tiny_se.with_std_dev(0.0).validate().is_err());
        // A blanket four-ulp allowance would accept SE four times larger
        // than the sample SD, or a positive SE when it must round to zero.
        for (groups, se) in [(4, 4.0 * tiny), (100, tiny)] {
            let invalid =
                Estimate::new(0.0, se, (-10.0 * tiny, 10.0 * tiny), groups).with_std_dev(tiny);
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
        assert!(serde_json::to_value(base.clone().with_std_dev(f64::NAN)).is_err());
        assert!(serde_json::to_value(base.clone().with_range(3.0, 1.0)).is_err());
        assert!(serde_json::to_value(base.with_median(f64::INFINITY)).is_err());
    }

    #[test]
    fn test_estimate_creation() {
        let est = Estimate::new(100.0, 1.0, (98.0, 102.0), 10000);
        assert_eq!(est.mean, 100.0);
        assert_eq!(est.stderr, 1.0);
        assert_eq!(est.num_paths, 10000);
        assert_eq!(est.ci_95, (98.0, 102.0));
    }

    #[test]
    fn test_relative_stderr() {
        let est = Estimate::new(100.0, 1.0, (98.0, 102.0), 10000);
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
