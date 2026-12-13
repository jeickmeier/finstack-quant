//! Factor definitions and market-data bump mappings.

use super::{FactorId, FactorType};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::types::CurveId;
use serde::{Deserialize, Serialize};

/// How a factor movement translates to market-data perturbations.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum MarketMapping {
    /// Parallel shift to one or more curves.
    CurveParallel {
        /// Curves bumped by the factor.
        curve_ids: Vec<CurveId>,
        /// Rate and credit factors use additive basis points. Commodity price
        /// curves use relative percent (`5` moves a price of `80` to `84`).
        units: BumpUnits,
    },
    /// Bucketed curve shift with tenor weights.
    CurveBucketed {
        /// Curve receiving the bucketed bump.
        curve_id: CurveId,
        /// `(tenor_years, weight)` pairs describing the bucketed shift.
        ///
        /// Weights are typically chosen to sum to `1.0` across the buckets used
        /// by the factor so that the factor move preserves the intended overall
        /// shock size while localizing it along the tenor axis.
        tenor_weights: Vec<(f64, f64)>,
    },
    /// Equity spot move.
    EquitySpot {
        /// Tickers moved by the factor.
        tickers: Vec<String>,
    },
    /// FX rate move.
    FxRate {
        /// Currency pair moved by the factor.
        pair: (Currency, Currency),
    },
    /// Volatility shift.
    VolShift {
        /// Volatility surfaces moved by the factor.
        vol_surface_ids: Vec<String>,
        /// Volatility factors use `Percent` as absolute percentage points
        /// (`1` shifts decimal volatility from `0.20` to `0.21`).
        units: BumpUnits,
    },
}

/// Complete definition of a risk factor.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorDefinition {
    /// Unique factor identifier.
    pub id: FactorId,
    /// Broad factor classification.
    pub factor_type: FactorType,
    /// Mapping from factor move to market-data perturbation.
    pub market_mapping: MarketMapping,
    /// Optional free-form description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl FactorDefinition {
    /// Whether the factor's exposure comes from the factor assignment rather
    /// than its own mapping: a credit hierarchy factor, written as a
    /// [`FactorType::Credit`] factor whose [`MarketMapping::CurveParallel`]
    /// names no curve. The matcher supplies each position's issuer curve and
    /// loading.
    #[must_use]
    pub fn is_assignment_driven(&self) -> bool {
        matches!(self.factor_type, FactorType::Credit)
            && matches!(
                &self.market_mapping,
                MarketMapping::CurveParallel { curve_ids, .. } if curve_ids.is_empty()
            )
    }

    /// Check that the mapping names at least one market object to bump.
    ///
    /// A mapping with an empty curve, ticker, surface or tenor-weight list
    /// bumps nothing, so every position's exposure to the factor would be a
    /// silent zero. Assignment-driven credit factors
    /// ([`Self::is_assignment_driven`]) are exempt.
    ///
    /// # Errors
    ///
    /// Returns a validation error naming the factor when its mapping names no
    /// market object.
    pub fn validate_mapping(&self) -> finstack_quant_core::Result<()> {
        let empty = match &self.market_mapping {
            MarketMapping::CurveParallel { curve_ids, .. } => {
                curve_ids.is_empty() && !self.is_assignment_driven()
            }
            MarketMapping::CurveBucketed { tenor_weights, .. } => tenor_weights.is_empty(),
            MarketMapping::EquitySpot { tickers } => tickers.is_empty(),
            MarketMapping::VolShift {
                vol_surface_ids, ..
            } => vol_surface_ids.is_empty(),
            MarketMapping::FxRate { .. } => false,
        };
        if empty {
            return Err(finstack_quant_core::Error::Validation(format!(
                "factor '{}' maps to no market object (empty list in {:?}); its exposure \
                 would be zero for every position",
                self.id, self.market_mapping
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_factor_definition_construction() {
        let definition = FactorDefinition {
            id: FactorId::new("USD-Rates"),
            factor_type: FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("USD-OIS")],
                units: BumpUnits::RateBp,
            },
            description: Some("US dollar rates factor".into()),
        };

        assert_eq!(definition.id.as_str(), "USD-Rates");
        assert_eq!(definition.factor_type, FactorType::Rates);
    }

    #[test]
    fn test_market_mapping_curve_parallel_serde() {
        let mapping = MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS"), CurveId::new("USD-3M")],
            units: BumpUnits::RateBp,
        };

        let json_result = serde_json::to_string(&mapping);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        let back_result: Result<MarketMapping, _> = serde_json::from_str(&json);
        assert!(back_result.is_ok());
        let Ok(back) = back_result else {
            return;
        };

        let back_json_result = serde_json::to_string(&back);
        assert!(back_json_result.is_ok());
        let Ok(back_json) = back_json_result else {
            return;
        };
        assert_eq!(json, back_json);
    }

    #[test]
    fn test_market_mapping_equity_spot() {
        let mapping = MarketMapping::EquitySpot {
            tickers: vec!["AAPL".into(), "MSFT".into()],
        };

        let json_result = serde_json::to_string(&mapping);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };
        assert!(json.contains("AAPL"));
        assert!(json.contains("MSFT"));
    }

    #[test]
    fn test_market_mapping_fx_rate_serde() {
        let mapping = MarketMapping::FxRate {
            pair: (Currency::USD, Currency::JPY),
        };

        let json_result = serde_json::to_string(&mapping);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        let back_result: Result<MarketMapping, _> = serde_json::from_str(&json);
        assert!(back_result.is_ok());
        let Ok(back) = back_result else {
            return;
        };

        let back_json_result = serde_json::to_string(&back);
        assert!(back_json_result.is_ok());
        let Ok(back_json) = back_json_result else {
            return;
        };
        assert_eq!(json, back_json);
    }
}
