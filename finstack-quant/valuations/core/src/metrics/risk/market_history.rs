//! Market history storage for Historical VaR scenarios.
//!
//! Stores historical shift scenarios (`MarketScenario`, `RiskFactorShift`) and
//! `MarketHistory` series as wire-compatible data inputs. Scenario application
//! and tabular export live in `finstack_quant_valuations::metrics::risk`.

use crate::metrics::risk::RiskFactorType;
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::CurveId;
use std::collections::BTreeMap;

/// Historical shift for a single risk factor on a single date.
///
/// Represents the change in a market variable from its base value.
/// For example, a +15bp shift in 5Y USD rates.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskFactorShift {
    /// Risk factor being shifted
    pub factor: RiskFactorType,
    /// Absolute change in the factor
    /// - For rates/spreads: change in basis points as decimal (e.g., 0.0015 = 15bp)
    /// - For equity/FX spot: relative change (e.g., -0.025 = -2.5%)
    /// - For volatility: absolute vol change (e.g., 0.02 = +2 vol points)
    pub shift: f64,
}

/// Treatment of a hazard source whose calibration discount curve moves.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum UnshiftedHazardPolicy {
    /// Hold the source's original intensity while the rate scenario moves.
    FrozenIntensity,
    /// Refit to unchanged original credit observations on the shocked discount curve.
    RefitOriginalQuotes,
}

fn deserialize_unique_hazard_policies<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<CurveId, UnshiftedHazardPolicy>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct UniqueMapVisitor;

    impl<'de> serde::de::Visitor<'de> for UniqueMapVisitor {
        type Value = BTreeMap<CurveId, UnshiftedHazardPolicy>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a map of unique hazard curve ids to UnshiftedHazardPolicy values")
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            let mut result = BTreeMap::new();
            while let Some((key, value)) = map.next_entry::<CurveId, UnshiftedHazardPolicy>()? {
                if result.contains_key(&key) {
                    return Err(serde::de::Error::custom(format!(
                        "duplicate unshifted_hazard_policies key '{key}'"
                    )));
                }
                result.insert(key, value);
            }
            Ok(result)
        }
    }

    deserializer.deserialize_map(UniqueMapVisitor)
}

/// Collection of all risk factor shifts for a single historical date.
///
/// Represents a complete market scenario that can be applied to revalue
/// a portfolio. Each scenario contains shifts for all relevant risk factors.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarketScenario {
    /// Historical date this scenario represents
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Optional unique identifier for this scenario within a `MarketHistory`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Optional observation interval start date (must be paired with `interval_end`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub interval_start: Option<Date>,
    /// Optional observation interval end date (must be paired with `interval_start` and satisfy `<= date` and `<= as_of`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub interval_end: Option<Date>,
    /// Optional valuation/publication phase label for the observed movement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// Optional provenance label describing the source of the observed movement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<String>,
    /// All risk factor shifts on this date (relative to base date)
    pub shifts: Vec<RiskFactorShift>,
    /// Required treatments for unshifted calibrated hazards whose discount dependencies move.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "deserialize_unique_hazard_policies"
    )]
    pub unshifted_hazard_policies: BTreeMap<CurveId, UnshiftedHazardPolicy>,
}

impl MarketScenario {
    /// Create a new market scenario.
    ///
    /// # Arguments
    ///
    /// * `date` - Historical observation date for the scenario (must be `<= as_of`
    ///   when evaluated in VaR).
    /// * `shifts` - Risk factor moves applied jointly as part of this scenario.
    pub fn new(date: Date, shifts: Vec<RiskFactorShift>) -> Self {
        Self {
            date,
            id: None,
            interval_start: None,
            interval_end: None,
            phase: None,
            provenance: None,
            shifts,
            unshifted_hazard_policies: BTreeMap::new(),
        }
    }

    /// Attach a unique scenario identifier.
    ///
    /// # Arguments
    ///
    /// * `id` - Non-blank scenario identifier unique within its [`MarketHistory`].
    #[must_use]
    pub fn with_id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Attach observation interval endpoints for this scenario.
    ///
    /// # Arguments
    ///
    /// * `start` - Start date of the observed interval (`<= end`).
    /// * `end` - End date of the observed interval (`<= self.date` and `<= as_of`).
    #[must_use]
    pub fn with_interval(mut self, start: Date, end: Date) -> Self {
        self.interval_start = Some(start);
        self.interval_end = Some(end);
        self
    }

    /// Attach the valuation or publication phase label for this scenario.
    ///
    /// # Arguments
    ///
    /// * `phase` - Non-blank phase label (for example, `"close_eod"`).
    #[must_use]
    pub fn with_phase(mut self, phase: impl Into<String>) -> Self {
        self.phase = Some(phase.into());
        self
    }

    /// Attach movement provenance metadata for this scenario.
    ///
    /// # Arguments
    ///
    /// * `provenance` - Non-blank description of the source dataset or process.
    #[must_use]
    pub fn with_provenance(mut self, provenance: impl Into<String>) -> Self {
        self.provenance = Some(provenance.into());
        self
    }

    /// Re-date this scenario so its shifts apply as of `date`.
    ///
    /// Historical VaR replays a past day's shifts on today's market. FX spot
    /// shifts are quoted as of `self.date`, so they must be applied at the
    /// valuation date, not the historical date the shifts were observed on.
    ///
    /// # Arguments
    ///
    /// * `date` - Valuation date the shifts are applied on; replaces the
    ///   historical observation date. The shifts themselves are unchanged.
    #[must_use]
    pub fn at_date(mut self, date: Date) -> Self {
        self.date = date;
        self
    }
}

/// Collection of historical market scenarios for VaR calculation.
///
/// Stores a time series of market scenarios representing historical market
/// shifts. The supplied scenarios define the sample. Each has equal weight.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarketHistory {
    /// Base date (current market state reference point)
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub base_date: Date,
    /// Historical scenarios (one per day in lookback window)
    /// Ordered chronologically from oldest to newest
    pub scenarios: Vec<MarketScenario>,
}

impl MarketHistory {
    /// Create a new market history.
    ///
    /// # Arguments
    ///
    /// * `base_date` - Current date (reference point for shifts)
    /// * `scenarios` - Historical market scenarios
    pub fn new(base_date: Date, scenarios: Vec<MarketScenario>) -> Self {
        Self {
            base_date,
            scenarios,
        }
    }

    /// Number of scenarios in the history.
    pub fn len(&self) -> usize {
        self.scenarios.len()
    }

    /// Check if history is empty.
    pub fn is_empty(&self) -> bool {
        self.scenarios.is_empty()
    }

    /// Get scenario at index.
    pub fn get(&self, index: usize) -> Option<&MarketScenario> {
        self.scenarios.get(index)
    }

    /// Iterator over scenarios.
    pub fn iter(&self) -> impl Iterator<Item = &MarketScenario> {
        self.scenarios.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn test_market_scenario_creation() {
        let scenario_date = date!(2024 - 01 - 02);
        let shifts = vec![
            RiskFactorShift {
                factor: RiskFactorType::DiscountRate {
                    curve_id: CurveId::from("USD-OIS"),
                    tenor_years: 5.0,
                    grid_years: crate::metrics::STANDARD_BUCKETS_YEARS.to_vec(),
                },
                shift: 0.0015, // +15bp
            },
            RiskFactorShift {
                factor: RiskFactorType::CreditSpread {
                    curve_id: CurveId::from("AAPL"),
                    tenor_years: 5.0,
                },
                shift: -0.0010, // -10bp
            },
        ];

        let scenario = MarketScenario::new(scenario_date, shifts);

        assert_eq!(scenario.date, scenario_date);
        assert_eq!(scenario.shifts.len(), 2);
    }

    #[test]
    fn test_market_history_creation() {
        let base_date = date!(2024 - 01 - 01);
        let scenarios = vec![
            MarketScenario::new(date!(2023 - 12 - 31), vec![]),
            MarketScenario::new(date!(2023 - 12 - 30), vec![]),
        ];

        let history = MarketHistory::new(base_date, scenarios);

        assert_eq!(history.base_date, base_date);
        assert_eq!(history.len(), 2);
        assert!(!history.is_empty());
    }

    #[test]
    fn test_market_history_iteration() {
        let scenarios = vec![
            MarketScenario::new(date!(2024 - 01 - 01), vec![]),
            MarketScenario::new(date!(2024 - 01 - 02), vec![]),
            MarketScenario::new(date!(2024 - 01 - 03), vec![]),
        ];

        let history = MarketHistory::new(date!(2024 - 01 - 01), scenarios);

        let count = history.iter().count();
        assert_eq!(count, 3);

        // Verify order
        let dates: Vec<_> = history.iter().map(|s| s.date).collect();
        assert_eq!(dates[0], date!(2024 - 01 - 01));
        assert_eq!(dates[2], date!(2024 - 01 - 03));
    }

    #[test]
    fn test_empty_market_history() {
        let history = MarketHistory::new(date!(2024 - 01 - 01), vec![]);

        assert!(history.is_empty());
        assert_eq!(history.len(), 0);
        assert!(history.get(0).is_none());
    }
}
