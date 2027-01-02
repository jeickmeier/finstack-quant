//! Structured warnings emitted during scenario application.
//!
//! [`ApplicationReport`](crate::ApplicationReport) carries a `Vec<Warning>` so callers can match on
//! warning categories without parsing free-text strings.

use serde::{Deserialize, Serialize};
use std::fmt;

/// A single warning emitted by an adapter, the engine, or a downstream helper.
///
/// New variants will be added over time; pattern matches on `Warning` should
/// always include a wildcard arm.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Warning {
    /// FX shock left a non-pivot direct quote inconsistent with the pivot-
    /// triangulated cross.
    FxTriangulationInconsistent {
        /// Free-text detail naming the inconsistent pair and computed values.
        detail: String,
    },

    /// A node shock names a tenor outside the curve's pillar range. Pillars
    /// beyond the nearest requested tenor take its size flat; the change
    /// delivered at the requested tenor itself depends on the curve's
    /// extrapolation.
    TenorExtrapolated {
        /// Curve identifier.
        curve_id: String,
        /// Free-text describing the tenor and the gap.
        detail: String,
    },

    /// Vol-surface bucket shock selected zero grid points (no-op).
    VolSurfaceBucketEmptySelection {
        /// Volatility-surface identifier.
        vol_surface_id: String,
    },

    /// An instrument's valuation failed while computing carry during a
    /// `TimeRollForward` operation. The instrument is excluded from the
    /// roll-forward carry aggregation but the roll itself proceeds.
    TimeRollInstrumentFailed {
        /// Instrument identifier.
        instrument_id: String,
        /// Underlying valuation error message.
        reason: String,
    },
}

impl Warning {
    /// The warning's wire tag, the `kind` field of its JSON form
    /// (for example `"tenor_extrapolated"`).
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Warning::FxTriangulationInconsistent { .. } => "fx_triangulation_inconsistent",
            Warning::TenorExtrapolated { .. } => "tenor_extrapolated",
            Warning::VolSurfaceBucketEmptySelection { .. } => "vol_surface_bucket_empty_selection",
            Warning::TimeRollInstrumentFailed { .. } => "time_roll_instrument_failed",
        }
    }

    /// Curve, surface or instrument identifier, absent for an FX cross diagnostic.
    #[must_use]
    pub fn target(&self) -> Option<&str> {
        match self {
            Warning::TimeRollInstrumentFailed { instrument_id, .. } => Some(instrument_id),
            Warning::TenorExtrapolated { curve_id, .. } => Some(curve_id),
            Warning::VolSurfaceBucketEmptySelection { vol_surface_id } => Some(vol_surface_id),
            Warning::FxTriangulationInconsistent { .. } => None,
        }
    }
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::FxTriangulationInconsistent { detail }
            | Warning::TenorExtrapolated { detail, .. } => f.write_str(detail),
            Warning::VolSurfaceBucketEmptySelection { vol_surface_id } => write!(
                f,
                "Vol surface '{vol_surface_id}': bucket shock matched zero grid points (empty selector)"
            ),
            Warning::TimeRollInstrumentFailed {
                instrument_id,
                reason,
            } => write!(
                f,
                "Time roll-forward: valuation of instrument '{instrument_id}' failed ({reason}); \
                 it was excluded from the roll-forward carry aggregation."
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_shock_serializes_canonical_instrument_type() {
        let error = crate::Error::UnsupportedInstrumentShock {
            shock_kind: "spread".to_string(),
            inst_type: finstack_quant_valuations::pricer::InstrumentType::Bond,
            instrument_id: "BOND-1".to_string(),
        };

        let json = serde_json::to_value(error).expect("error should serialize");
        assert_eq!(json["unsupported_instrument_shock"]["inst_type"], "bond");
        assert_eq!(
            json["unsupported_instrument_shock"]["instrument_id"],
            "BOND-1"
        );
        assert_eq!(json["unsupported_instrument_shock"]["shock_kind"], "spread");
    }

    #[test]
    fn kind_matches_the_serialized_tag() {
        let warnings = [
            Warning::FxTriangulationInconsistent {
                detail: "EUR/GBP".to_string(),
            },
            Warning::TenorExtrapolated {
                curve_id: "USD-OIS".to_string(),
                detail: "30Y".to_string(),
            },
            Warning::VolSurfaceBucketEmptySelection {
                vol_surface_id: "SPX-VOL".to_string(),
            },
            Warning::TimeRollInstrumentFailed {
                instrument_id: "SWAP-1".to_string(),
                reason: "missing curve".to_string(),
            },
        ];
        for warning in warnings {
            let json = serde_json::to_value(&warning).expect("warning should serialize");
            assert_eq!(json["kind"], warning.kind());
        }
    }
}
