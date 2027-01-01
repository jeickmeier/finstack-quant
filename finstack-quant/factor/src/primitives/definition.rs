//! Factor definitions and market-data bump mappings.

use super::{FactorId, FactorType};
use crate::FactorCoordinate;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// How a factor movement translates to market-data perturbations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum MarketMapping {
    /// Issuer loadings applied to CDS par-spread exposures, in bp.
    /// The matcher supplies each position's issuer curve and loading.
    AssignmentCredit,
    /// Parallel CDS par-spread quote shift in bp followed by recalibration.
    CreditSpread {
        /// Exact hazard-curve IDs with qualified CDS quote replay inputs.
        #[schemars(with = "Vec<String>", length(min = 1), extend("uniqueItems" = true), inner(regex(pattern = r"\S")))]
        curve_ids: Vec<CurveId>,
    },
    /// Parallel shift to one or more curves. For credit factors the shock
    /// moves native annual hazard intensity in bp and holds recovery fixed.
    CurveParallel {
        /// Curves bumped by the factor.
        #[schemars(with = "Vec<String>", length(min = 1), extend("uniqueItems" = true), inner(regex(pattern = r"\S")))]
        curve_ids: Vec<CurveId>,
        /// Rate and credit factors use additive basis points. Commodity price
        /// curves use relative percent (`5` moves a price of `80` to `84`).
        units: BumpUnits,
    },
    /// Bucketed curve shift with tenor weights. For credit factors the
    /// coordinate is native annual hazard intensity in bp.
    CurveBucketed {
        /// Curve receiving the bucketed bump.
        #[schemars(with = "String", regex(pattern = r"\S"))]
        curve_id: CurveId,
        /// `(tenor_years, weight)` pairs describing the bucketed shift.
        ///
        /// Supply strictly increasing finite source coordinates and finite
        /// signed weights, with at least one nonzero weight. The engine
        /// preserves the supplied weights, including any net slope exposure.
        #[schemars(length(min = 1))]
        tenor_weights: Vec<(f64, f64)>,
    },
    /// Equity spot move.
    EquitySpot {
        /// Tickers moved by the factor.
        #[schemars(length(min = 1), extend("uniqueItems" = true), inner(regex(pattern = r"\S")))]
        tickers: Vec<String>,
    },
    /// FX rate move.
    FxRate {
        /// Currency pair moved by the factor.
        pair: (Currency, Currency),
    },
    /// Additive annual volatility points (1 adds 0.01 to decimal sigma).
    VolShift {
        /// Volatility surfaces moved by the factor.
        #[schemars(length(min = 1), extend("uniqueItems" = true), inner(regex(pattern = r"\S")))]
        vol_surface_ids: Vec<String>,
    },
}

/// Complete definition of a risk factor.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorDefinition {
    /// Unique factor identifier.
    #[schemars(with = "String", regex(pattern = r"\S"))]
    pub id: FactorId,
    /// Broad factor classification.
    pub factor_type: FactorType,
    /// Mapping from factor move to market-data perturbation.
    pub market_mapping: MarketMapping,
    /// Optional free-form description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl<'de> Deserialize<'de> for FactorDefinition {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            id: FactorId,
            factor_type: FactorType,
            market_mapping: MarketMapping,
            description: Option<String>,
        }
        let wire = Wire::deserialize(deserializer)?;
        let definition = Self {
            id: wire.id,
            factor_type: wire.factor_type,
            market_mapping: wire.market_mapping,
            description: wire.description,
        };
        definition
            .validate_mapping()
            .map_err(serde::de::Error::custom)?;
        Ok(definition)
    }
}

impl FactorDefinition {
    /// Whether an issuer assignment supplies the exposure.
    #[must_use]
    pub fn is_assignment_driven(&self) -> bool {
        matches!(self.market_mapping, MarketMapping::AssignmentCredit)
    }

    /// Financial coordinate shared by covariance and monetary deltas.
    #[must_use]
    pub fn coordinate(&self) -> FactorCoordinate {
        FactorCoordinate::from(self)
    }

    /// Require a nonblank identifier and a compatible, unambiguous shock.
    ///
    /// # Errors
    ///
    /// Rejects blank or repeated targets within one shock, unsupported units,
    /// invalid tenor grids, and incompatible mappings. Different factors may
    /// deliberately reference the same curve at different tenors.
    pub fn validate_mapping(&self) -> Result<()> {
        use FactorType as T;
        use MarketMapping as M;
        let invalid = |reason: &str| Error::Validation(format!("factor '{}': {reason}", self.id));
        if self.id.as_str().trim().is_empty() {
            return Err(invalid("factor ID must be nonblank"));
        }
        self.coordinate().validate()?;
        let valid = match (&self.factor_type, &self.market_mapping) {
            (T::Credit, M::AssignmentCredit) => true,
            (T::Credit, M::CreditSpread { curve_ids }) => {
                valid_targets(curve_ids.iter().map(CurveId::as_str))
            }
            (
                T::Rates | T::Credit | T::Inflation | T::Commodity | T::Custom { .. },
                M::CurveParallel { curve_ids, units },
            ) => {
                *units == self.factor_type.bump_units()
                    && valid_targets(curve_ids.iter().map(CurveId::as_str))
            }
            (
                T::Rates
                | T::Credit
                | T::Inflation
                | T::Custom {
                    units: BumpUnits::RateBp,
                    ..
                },
                M::CurveBucketed {
                    curve_id,
                    tenor_weights,
                },
            ) => {
                !curve_id.as_str().trim().is_empty()
                    && tenor_weights.iter().any(|&(_, weight)| weight != 0.0)
                    && tenor_weights
                        .iter()
                        .all(|&(t, w)| t.is_finite() && w.is_finite())
                    && tenor_weights.windows(2).all(|pair| {
                        let width = pair[1].0 - pair[0].0;
                        width > 0.0 && width.is_finite()
                    })
            }
            (T::Equity, M::EquitySpot { tickers }) => {
                valid_targets(tickers.iter().map(String::as_str))
            }
            (T::Volatility, M::VolShift { vol_surface_ids }) => {
                valid_targets(vol_surface_ids.iter().map(String::as_str))
            }
            (T::Fx, M::FxRate { pair }) => pair.0 != pair.1,
            _ => false,
        };
        if !valid {
            return Err(invalid(
                "incompatible mapping, invalid or duplicate targets, or invalid tenor weights",
            ));
        }
        Ok(())
    }
}

fn valid_targets<'a>(targets: impl Iterator<Item = &'a str>) -> bool {
    let mut seen = BTreeSet::new();
    for target in targets {
        if target.trim().is_empty() || !seen.insert(target) {
            return false;
        }
    }
    !seen.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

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

        let back_result: std::result::Result<MarketMapping, _> = serde_json::from_str(&json);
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

        let back_result: std::result::Result<MarketMapping, _> = serde_json::from_str(&json);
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
