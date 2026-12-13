//! Descriptive statistics with an explicit observation population and currency.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::stats::quantile_sorted;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

finstack_quant_core::wire_fields! {
    /// Five-number summary of one population of discounted monetary values.
    ///
    /// Quantiles use linear interpolation at zero-based rank `(count - 1) * p`
    /// (R7). The range of a captured subset need not contain the full price.
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct DistributionSummary {
        /// Which observations were summarized, such as retained paths or independent estimator groups.
        pub population: String,
        /// Reporting currency for all five statistics.
        pub currency: Currency,
        /// Number of observations contributing to the quantiles.
        #[schemars(with = "u32", range(min = 1))]
        #[serde(with = "finstack_quant_core::wire::count")]
        pub count: usize,
        /// Smallest discounted value.
        pub min: f64,
        /// Lower quartile of discounted values.
        pub percentile_25: f64,
        /// Median discounted value.
        pub median: f64,
        /// Upper quartile of discounted values.
        pub percentile_75: f64,
        /// Largest discounted value.
        pub max: f64,
    }

    #[serde(remote = "DistributionSummary", deny_unknown_fields)]
    struct DistributionSummaryWire;
}

impl DistributionSummary {
    /// Summarize finite monetary observations without changing their order.
    ///
    /// # Arguments
    ///
    /// * `values` - Nonempty sample of discounted amounts in reporting currency units.
    /// * `currency` - Reporting currency shared by every observation.
    /// * `population` - Nonempty description of the observation unit and selection.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid observations, an empty label, or
    /// insufficient space for the sorting buffer.
    pub fn from_values(values: &[f64], currency: Currency, population: &str) -> Result<Self> {
        let mut copy = Vec::new();
        copy.try_reserve_exact(values.len()).map_err(|_| {
            Error::Validation("cannot allocate distribution statistics buffer".into())
        })?;
        copy.extend_from_slice(values);
        Self::from_buffer(&mut copy, currency, population)
    }

    pub(crate) fn from_buffer(
        values: &mut [f64],
        currency: Currency,
        population: &str,
    ) -> Result<Self> {
        if values.is_empty() || values.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "distribution requires nonempty finite observations".into(),
            ));
        }
        values.sort_unstable_by(f64::total_cmp);
        let quantile = |probability| {
            quantile_sorted(values, probability)?
                .ok_or_else(|| Error::Validation("missing distribution quantile".into()))
        };
        let summary = Self {
            population: population.to_owned(),
            currency,
            count: values.len(),
            min: values[0],
            percentile_25: quantile(0.25)?,
            median: quantile(0.5)?,
            percentile_75: quantile(0.75)?,
            max: values[values.len() - 1],
        };
        summary.validate()?;
        Ok(summary)
    }

    /// Require a known, nonempty population and finite, ordered statistics.
    pub fn validate(&self) -> Result<()> {
        let values = [
            self.min,
            self.percentile_25,
            self.median,
            self.percentile_75,
            self.max,
        ];
        if self.population.trim().is_empty()
            || self.count == 0
            || (self.count == 1 && self.min < self.max)
            || !values.iter().all(|value| value.is_finite())
            || !values.is_sorted()
        {
            return Err(Error::Validation("invalid distribution summary".into()));
        }
        Ok(())
    }
}

impl Serialize for DistributionSummary {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        DistributionSummaryWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for DistributionSummary {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let summary = DistributionSummaryWire::deserialize(deserializer)?;
        summary.validate().map_err(serde::de::Error::custom)?;
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_quantiles_keep_population_order_and_units() {
        let values = [0.625, 0.125, 0.375, 0.5, 0.25];
        let summary =
            DistributionSummary::from_values(&values, Currency::USD, "retained_paths").unwrap();
        assert_eq!(summary.population, "retained_paths");
        assert_eq!(summary.currency, Currency::USD);
        assert_eq!(summary.count, values.len());
        assert_eq!(summary.min, 0.125);
        assert_eq!(summary.percentile_25, 0.25);
        assert_eq!(summary.median, 0.375);
        assert_eq!(summary.percentile_75, 0.5);
        assert_eq!(summary.max, 0.625);
        assert_eq!(values[0], 0.625);
    }

    #[test]
    fn captured_quantiles_interpolate_even_populations() {
        let summary =
            DistributionSummary::from_values(&[4., 1., 3., 2.], Currency::CAD, "estimator_groups")
                .unwrap();
        assert_eq!(summary.median, 2.5);
        assert_eq!(summary.percentile_25, 1.75);
        assert_eq!(summary.percentile_75, 3.25);
        let wire = serde_json::to_value(&summary).unwrap();
        assert_eq!(
            serde_json::from_value::<DistributionSummary>(wire.clone()).unwrap(),
            summary
        );
        for (field, invalid) in [
            ("percentile_75", serde_json::json!(5.0)),
            ("count", serde_json::json!(0)),
            ("population", serde_json::json!(" ")),
        ] {
            let mut bad = wire.clone();
            bad[field] = invalid;
            assert!(serde_json::from_value::<DistributionSummary>(bad).is_err());
        }
    }

    #[test]
    fn unavailable_and_zero_are_distinct() {
        let summarize =
            |values: &[f64]| DistributionSummary::from_values(values, Currency::USD, "paths");
        assert!(summarize(&[]).is_err());
        assert!(summarize(&[1., f64::NAN]).is_err());
        let mut summary = summarize(&[0.]).unwrap();
        assert_eq!(summary.median, 0.);
        summary.median = f64::INFINITY;
        assert!(serde_json::to_value(summary).is_err());
    }
}
