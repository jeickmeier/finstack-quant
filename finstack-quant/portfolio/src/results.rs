//! Portfolio results and output types.

use crate::metrics::{PortfolioMetrics, aggregate_metrics};
use crate::valuation::PortfolioValuation;
use finstack_quant_core::config::{ResultsMeta, results_meta};
use finstack_quant_core::wire::SchemaVersion;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// Complete results from portfolio evaluation.
///
/// Contains valuation, metrics, and metadata about the calculation.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PortfolioResult {
    /// Required wire-format schema version. Only numeric `1` is accepted.
    pub schema_version: SchemaVersion,

    /// Portfolio valuation results
    pub valuation: PortfolioValuation,

    /// Aggregated metrics
    pub metrics: PortfolioMetrics,

    /// Metadata about the calculation
    pub meta: ResultsMeta,
}

impl PortfolioResult {
    /// Assemble a result envelope and stamp its metadata from the valuation.
    ///
    /// The `meta` stamp is derived here rather than supplied by the caller:
    /// the numeric mode and library version come from the producer, and `fx_policy_applied` records the valuation's
    /// [`fx_collapse_policy`](PortfolioValuation::fx_collapse_policy), so the
    /// envelope always names the FX strategy that produced its base-currency
    /// totals.
    ///
    /// # Arguments
    ///
    /// * `valuation` - Portfolio valuation component; its FX collapse policy is
    ///   stamped into `meta.fx_policy_applied` (e.g. `"cashflow_date"`).
    /// * `timestamp` - Optional UTC audit timestamp for `meta.timestamp`. Pass
    ///   `None` for deterministic output: identical inputs then serialize
    ///   identically.
    ///
    /// # Returns
    ///
    /// Combined result with metrics derived once from the supplied valuation.
    ///
    /// # Errors
    ///
    /// Returns the aggregation error when the valuation lacks required FX evidence
    /// or contains a monetary response that cannot be reported.
    pub fn new(
        valuation: PortfolioValuation,
        timestamp: Option<OffsetDateTime>,
    ) -> crate::Result<Self> {
        let metrics = aggregate_metrics(&valuation)?;
        let mut meta = results_meta();
        if let Some(stamp) = timestamp {
            meta.set_timestamp(stamp)?;
        }
        meta.set_fx_policy_applied(valuation.fx_collapse_policy.to_string())?;
        Ok(Self {
            schema_version: SchemaVersion::CURRENT,
            valuation,
            metrics,
            meta,
        })
    }
}

// Serialized reports are a public input. Rebuild in valuation order so edited
// totals, coverage or financial bases cannot bypass constructor invariants.
impl<'de> Deserialize<'de> for PortfolioResult {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            schema_version: SchemaVersion,
            valuation: PortfolioValuation,
            metrics: PortfolioMetrics,
            meta: ResultsMeta,
        }
        let wire = Wire::deserialize(deserializer)?;
        let policy = wire.valuation.fx_collapse_policy.to_string();
        if wire.meta.get_fx_policy_applied() != Some(policy.as_str()) {
            return Err(serde::de::Error::custom(
                "portfolio reporting FX policy differs from valuation",
            ));
        }
        let metrics = aggregate_metrics(&wire.valuation).map_err(serde::de::Error::custom)?;
        if metrics != wire.metrics {
            return Err(serde::de::Error::custom(
                "portfolio metrics differ from valuation",
            ));
        }
        Ok(Self {
            schema_version: wire.schema_version,
            valuation: wire.valuation,
            metrics,
            meta: wire.meta,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Portfolio;
    use crate::position::{Position, PositionUnit};
    use crate::test_utils::market_with_usd;
    use crate::types::Entity;
    use crate::valuation::value_portfolio;
    use finstack_quant_core::config::FinstackConfig;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn test_portfolio_results() {
        let as_of = date!(2024 - 01 - 01);

        let deposit = Deposit::builder()
            .id("DEP_1M".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .start_date(as_of)
            .maturity(date!(2024 - 02 - 01))
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .discount_curve_id("USD".into())
            .fixed_rate_opt(Some(
                rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
            ))
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("test should succeed");

        let position = Position::new(
            "POS_001",
            "ENTITY_A",
            "DEP_1M",
            Arc::new(deposit),
            1.0,
            PositionUnit::Units,
        )
        .expect("test should succeed");

        let portfolio = Portfolio::builder("TEST")
            .base_currency(Currency::USD)
            .as_of(as_of)
            .entity(Entity::new("ENTITY_A"))
            .position(position)
            .build()
            .expect("test should succeed");

        let market = market_with_usd();
        let config = FinstackConfig::default();

        let valuation = value_portfolio(&portfolio, &market, &config, &Default::default())
            .expect("test should succeed");
        let results = PortfolioResult::new(valuation.clone(), None).unwrap();

        // The meta stamp names the valuation's FX policy and, without a
        // timestamp, two envelopes from identical inputs serialize identically.
        assert_eq!(
            results.meta.get_fx_policy_applied(),
            Some(valuation.fx_collapse_policy.to_string().as_str())
        );
        assert_eq!(results.meta.get_timestamp(), None);
        let again = PortfolioResult::new(valuation.clone(), None).unwrap();
        assert_eq!(
            serde_json::to_string(&results).expect("serialize"),
            serde_json::to_string(&again).expect("serialize")
        );
        let stamp = time::macros::datetime!(2024-01-01 12:00 UTC);
        let stamped = PortfolioResult::new(valuation, Some(stamp)).unwrap();
        assert_eq!(stamped.meta.get_timestamp(), Some(stamp));

        let mut persisted = serde_json::to_value(&results).unwrap();
        let restored: PortfolioResult = serde_json::from_value(persisted.clone()).unwrap();
        assert_eq!(restored.metrics, results.metrics);
        persisted["metrics"]["aggregated"]["dv01"]["total"] = serde_json::json!(123456.0);
        assert!(serde_json::from_value::<PortfolioResult>(persisted).is_err());
        let mut mismatched_fx = serde_json::to_value(&results).unwrap();
        mismatched_fx["meta"]["fx_policy_applied"] = serde_json::json!("different_policy");
        assert!(serde_json::from_value::<PortfolioResult>(mismatched_fx).is_err());
        // The envelope carries the valuation it was built from, unchanged.
        // Flat unit discount factors and 31 days at 4.5% Act/360.
        assert_eq!(results.valuation.total_base_currency.amount(), 1_003_875.);
        assert_eq!(
            results.valuation.position_values["POS_001"]
                .value_base
                .amount(),
            1_003_875.
        );

        assert_eq!(results.metrics.get_total("absent"), None);
        let missing = results
            .metrics
            .require_total("absent")
            .expect_err("an absent metric is an error");
        assert_eq!(missing.kind(), finstack_quant_core::ErrorKind::NotFound);
        assert!(missing.to_string().contains("metric 'absent'"));
        for (metric_id, aggregate) in &results.metrics.aggregated {
            let required = results
                .metrics
                .require_total(metric_id.as_str())
                .expect("present metric");
            assert_eq!(required.to_bits(), aggregate.total.to_bits());
        }
    }
}
