//! Stable identifiers for convention lookups.
//!
//! This module provides type-safe identifiers for all convention types. These identifiers
//! prevent accidental mismatches between different ID types and ensure conventions are looked
//! up correctly.

use finstack_quant_core::currency::Currency;
use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! define_convention_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
        pub struct $name(String);

        impl $name {
            /// Create a new identifier from a string.
            ///
            /// # Arguments
            ///
            /// * `s` - String identifier stored in the wrapper without normalization.
            pub fn new(s: impl Into<String>) -> Self { Self(s.into()) }

            /// View the inner string representation.
            pub fn as_str(&self) -> &str { &self.0 }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", self.0) }
        }

        impl From<&str> for $name {
            fn from(s: &str) -> Self { Self::new(s) }
        }
    };
}

define_convention_id!(
    /// Stable identifier for an Interest Rate Future contract (e.g., "CME:SR3").
    ///
    /// Used to look up [`IrFutureConventions`](crate::market::conventions::IrFutureConventions)
    /// from the convention registry.
    IrFutureContractId
);

define_convention_id!(
    /// Identifier for Swaption market conventions (e.g., "USD", "EUR").
    ///
    /// Used to look up [`SwaptionConventions`](crate::market::conventions::SwaptionConventions)
    /// from the convention registry.
    SwaptionConventionId
);

define_convention_id!(
    /// Identifier for Inflation Swap market conventions (e.g., "USD-CPI", "UK-RPI").
    ///
    /// Used to look up [`InflationSwapConventions`](crate::market::conventions::InflationSwapConventions)
    /// from the convention registry.
    InflationSwapConventionId
);

define_convention_id!(
    /// Identifier for cross-currency swap market conventions (e.g., "EUR/USD-XCCY").
    XccyConventionId
);

/// CDS market standard documentation clauses.
///
/// Represents the ISDA documentation clause used for CDS contracts. Different clauses
/// define different restructuring events and settlement procedures. Used as part of
/// [`CdsConventionKey`] to look up CDS conventions.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_core::market::conventions::ids::CdsDocClause;
///
/// let clause = CdsDocClause::Cr14; // Cum-Restructuring 2014
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CdsDocClause {
    /// Cum-Restructuring 2014 (CR14)
    Cr14,
    /// Modified-Restructuring 2014 (MR14)
    Mr14,
    /// Modified-Modified-Restructuring 2014 (MM14)
    Mm14,
    /// No-Restructuring 2014 (XR14)
    Xr14,
    /// ISDA North American Corporate (IsdaNa)
    IsdaNa,
    /// ISDA European Corporate (IsdaEu)
    IsdaEu,
    /// ISDA Asia Corporate (IsdaAs)
    IsdaAs,
    /// ISDA Australia Corporate (IsdaAu)
    IsdaAu,
    /// ISDA New Zealand Corporate (IsdaNz)
    IsdaNz,
    /// Custom / Other
    Custom,
}

impl std::str::FromStr for CdsDocClause {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "cr14" => Ok(CdsDocClause::Cr14),
            "mr14" => Ok(CdsDocClause::Mr14),
            "mm14" => Ok(CdsDocClause::Mm14),
            "xr14" => Ok(CdsDocClause::Xr14),
            "isda_na" => Ok(CdsDocClause::IsdaNa),
            "isda_eu" => Ok(CdsDocClause::IsdaEu),
            "isda_as" => Ok(CdsDocClause::IsdaAs),
            "isda_au" => Ok(CdsDocClause::IsdaAu),
            "isda_nz" => Ok(CdsDocClause::IsdaNz),
            "custom" => Ok(CdsDocClause::Custom),
            _ => Err(format!("Unknown CDS doc clause: {s}")),
        }
    }
}

/// Key to look up CDS conventions (Currency + DocClause).
///
/// CDS conventions are identified by both currency and documentation clause, as different
/// clauses have different market conventions. Used to look up [`CdsConventionSpec`](crate::market::conventions::CdsConventionSpec)
/// from the convention registry.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
/// use finstack_quant_core::currency::Currency;
///
/// let key = CdsConventionKey {
///     currency: Currency::USD,
///     doc_clause: CdsDocClause::Cr14,
/// };
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CdsConventionKey {
    /// The currency of the CDS.
    pub currency: Currency,
    /// The documentation clause (e.g. CR14, MM14).
    pub doc_clause: CdsDocClause,
}

impl fmt::Display for CdsConventionKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.currency, self.doc_clause.as_str())
    }
}

impl CdsDocClause {
    /// Resolve a regional standard to its contractual ISDA restructuring clause.
    ///
    /// North American, Asian, Australian and New Zealand standard corporate
    /// contracts exclude restructuring (XR14). The European standard uses
    /// modified-modified restructuring (MM14). Explicit clauses and `Custom`
    /// retain their authored meaning.
    #[must_use]
    pub fn effective(self) -> Self {
        match self {
            Self::IsdaNa | Self::IsdaAs | Self::IsdaAu | Self::IsdaNz => Self::Xr14,
            Self::IsdaEu => Self::Mm14,
            other => other,
        }
    }

    /// Returns the canonical snake_case string representation for registry lookups.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Cr14 => "cr14",
            Self::Mr14 => "mr14",
            Self::Mm14 => "mm14",
            Self::Xr14 => "xr14",
            Self::IsdaNa => "isda_na",
            Self::IsdaEu => "isda_eu",
            Self::IsdaAs => "isda_as",
            Self::IsdaAu => "isda_au",
            Self::IsdaNz => "isda_nz",
            Self::Custom => "custom",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // schema-rejection-test
    fn cds_convention_key_rejects_unknown_fields() {
        let mut json = serde_json::to_value(CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        })
        .expect("serialize");
        json["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<CdsConventionKey>(json).is_err());
    }
}
