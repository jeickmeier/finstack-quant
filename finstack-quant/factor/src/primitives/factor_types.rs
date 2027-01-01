//! Factor identifiers and asset-class type tags.

use finstack_quant_core::market_data::bumps::BumpUnits;
use serde::{Deserialize, Serialize};
use std::fmt;

mod factor_id {
    /// Marker for [`FactorId`].
    #[derive(Debug, Clone, Copy, Default, schemars::JsonSchema)]
    pub struct FactorTag;

    /// Unique identifier for a risk factor.
    ///
    /// Alias of [`finstack_quant_core::types::Id`].
    pub type FactorId = finstack_quant_core::types::Id<FactorTag>;
}

pub use factor_id::FactorId;

/// Broad classification of a risk factor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FactorType {
    /// Interest-rate factor.
    Rates,
    /// Credit-spread or hazard factor.
    Credit,
    /// Equity price factor.
    Equity,
    /// Foreign-exchange factor.
    Fx,
    /// Volatility factor.
    Volatility,
    /// Commodity factor.
    Commodity,
    /// Inflation factor.
    Inflation,
    /// User-defined factor bucket.
    Custom {
        /// Nonblank user-defined risk family.
        #[schemars(regex(pattern = r"\S"))]
        name: String,
        /// Declared additive curve coordinate, independent of rate-factor settings.
        units: BumpUnits,
    },
}

impl FactorType {
    /// Conversion unit used by the core market bump dispatcher.
    ///
    /// The operation supplies the mode. One volatility point is additive
    /// (0.01 in decimal sigma), while one percent on spot is relative.
    /// Use [`crate::FactorCoordinate`] for covariance and sensitivity axes.
    #[must_use]
    pub fn bump_units(&self) -> BumpUnits {
        match self {
            Self::Rates | Self::Credit | Self::Inflation => BumpUnits::RateBp,
            Self::Equity | Self::Commodity | Self::Fx | Self::Volatility => BumpUnits::Percent,
            Self::Custom { units, .. } => *units,
        }
    }
}

impl fmt::Display for FactorType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rates => write!(f, "rates"),
            Self::Credit => write!(f, "credit"),
            Self::Equity => write!(f, "equity"),
            Self::Fx => write!(f, "fx"),
            Self::Volatility => write!(f, "volatility"),
            Self::Commodity => write!(f, "commodity"),
            Self::Inflation => write!(f, "inflation"),
            Self::Custom { name, .. } => write!(f, "custom:{name}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_factor_id_from_string() {
        let id = FactorId::new("USD-Rates");
        assert_eq!(id.as_str(), "USD-Rates");
    }

    #[test]
    fn test_factor_id_equality() {
        let a = FactorId::new("USD-Rates");
        let b = FactorId::new("USD-Rates");
        assert_eq!(a, b);
    }

    #[test]
    fn test_factor_id_display() {
        let id = FactorId::new("NA-Energy-CCC");
        assert_eq!(format!("{id}"), "NA-Energy-CCC");
    }

    #[test]
    fn test_factor_id_serde_roundtrip() {
        let id = FactorId::new("USD-Rates");
        let json_result = serde_json::to_string(&id);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };
        assert_eq!(json, "\"USD-Rates\"");

        let back_result: Result<FactorId, _> = serde_json::from_str(&json);
        assert!(back_result.is_ok());
        let Ok(back) = back_result else {
            return;
        };
        assert_eq!(id, back);
    }

    #[test]
    fn test_factor_type_serde() {
        let ft = FactorType::Credit;
        let json_result = serde_json::to_string(&ft);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        let back_result: Result<FactorType, _> = serde_json::from_str(&json);
        assert!(back_result.is_ok());
        let Ok(back) = back_result else {
            return;
        };
        assert_eq!(ft, back);
    }

    #[test]
    fn test_factor_type_custom() {
        let ft = FactorType::Custom {
            name: "Weather".into(),
            units: BumpUnits::Fraction,
        };
        let json_result = serde_json::to_string(&ft);
        assert!(json_result.is_ok());
        let Ok(json) = json_result else {
            return;
        };

        let back_result: Result<FactorType, _> = serde_json::from_str(&json);
        assert!(back_result.is_ok());
        let Ok(back) = back_result else {
            return;
        };
        assert_eq!(ft, back);
    }
}
