//! Structured warnings emitted during scenario application.
//!
//! [`ApplicationReport`](crate::ApplicationReport) carries a `Vec<Warning>` so callers can match on
//! warning categories without parsing free-text strings.

use serde::{Deserialize, Serialize};
use std::fmt;

use finstack_quant_valuations::pricer::InstrumentType;

/// A single warning emitted by an adapter, the engine, or a downstream helper.
///
/// New variants will be added over time; pattern matches on `Warning` should
/// always include a wildcard arm.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Warning {
    /// A shock named a target that resolved to nothing, so it was not applied
    /// and is not counted in `operations_applied`: an equity id absent from
    /// the market, or an instrument filter that matched no instrument.
    /// Unknown curves, surfaces, statement nodes and rate-binding curves are
    /// errors instead.
    UnresolvedTarget {
        /// What kind of target failed to resolve.
        target_kind: UnresolvedTargetKind,
        /// The unresolved identifier or filter, as written in the operation.
        target: String,
    },

    /// Rate binding produced no statement update because the target node has
    /// no forecast period to assign: no explicit forecast value and no
    /// forecast spec. The binding is not counted as applied.
    RateBindingNoForecastValues {
        /// Statement node identifier.
        node_id: String,
        /// Curve identifier from which the rate would have been extracted.
        curve_id: String,
    },

    /// Rate binding evaluation failed.
    RateBindingFailed {
        /// Statement node identifier.
        node_id: String,
        /// Curve identifier.
        curve_id: String,
        /// Underlying error message.
        reason: String,
    },

    /// Statement operation failed.
    StatementOpFailed {
        /// Statement node identifier.
        node_id: String,
        /// Operation name.
        op: String,
        /// Underlying error message.
        reason: String,
    },

    /// FX shock left a non-pivot direct quote inconsistent with the pivot-
    /// triangulated cross.
    FxTriangulationInconsistent {
        /// Free-text detail naming the inconsistent pair and computed values.
        detail: String,
    },

    /// A matched instrument's pricer cannot honour the shock, so it was left
    /// unchanged: not counted in `operations_applied` and not listed in
    /// `changed_instrument_indices`. A price shock needs scenario pricing
    /// overrides; a spread shock also needs the pricer to read the scenario
    /// spread (today only bonds with no options, no credit curve and no
    /// price-pinning quote do).
    InstrumentShockNotApplied {
        /// Whether the shock is a price (`"price"`) or spread (`"spread"`).
        shock_kind: String,
        /// Canonical type of the instrument that could not take the shock.
        inst_type: InstrumentType,
        /// Identifier of the instrument left unchanged.
        instrument_id: String,
    },

    /// Correlation shock found no `StructuredCredit` instruments with a
    /// correlation structure.
    CorrelationShockNoMatch,

    /// Structured-credit assumption change found no structured-credit deal or
    /// note in the instrument inventory.
    StructuredCreditAssumptionsNoMatch,

    /// Correlation bump clamped one or more correlation parameters.
    CorrelationClamped {
        /// Instrument identifier.
        instrument_id: String,
        /// Detail string describing what was clamped.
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

    /// A shocked strike volatility surface has calendar arbitrage on its
    /// stored grid: in one strike column, total variance `σ²·t` falls from an
    /// expiry to the next. The shock still applies. The check is a
    /// fixed-strike heuristic (see `VolSurface::calendar_violations`), run
    /// only on unshifted strike surfaces; one warning per adjacent pair.
    VolSurfaceCalendarArbitrage {
        /// Volatility-surface identifier.
        vol_surface_id: String,
        /// Strike of the column.
        secondary_value: f64,
        /// Earlier expiry, in years.
        earlier_expiry: f64,
        /// Later expiry, in years.
        later_expiry: f64,
        /// Total variance at the earlier expiry.
        earlier_total_variance: f64,
        /// Total variance at the later expiry, below the earlier one.
        later_total_variance: f64,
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

/// Kind of target named by a [`Warning::UnresolvedTarget`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnresolvedTargetKind {
    /// An equity price id absent from the market.
    Equity,
    /// An instrument-type filter; the target lists the types, comma separated.
    InstrumentTypes,
    /// An instrument-attribute filter; the target lists `key=value` pairs.
    InstrumentAttrs,
}

impl Warning {
    /// The warning's wire tag, the `kind` field of its JSON form
    /// (for example `"unresolved_target"`).
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Warning::UnresolvedTarget { .. } => "unresolved_target",
            Warning::RateBindingNoForecastValues { .. } => "rate_binding_no_forecast_values",
            Warning::RateBindingFailed { .. } => "rate_binding_failed",
            Warning::StatementOpFailed { .. } => "statement_op_failed",
            Warning::FxTriangulationInconsistent { .. } => "fx_triangulation_inconsistent",
            Warning::InstrumentShockNotApplied { .. } => "instrument_shock_not_applied",
            Warning::CorrelationShockNoMatch => "correlation_shock_no_match",
            Warning::StructuredCreditAssumptionsNoMatch => "structured_credit_assumptions_no_match",
            Warning::CorrelationClamped { .. } => "correlation_clamped",
            Warning::TenorExtrapolated { .. } => "tenor_extrapolated",
            Warning::VolSurfaceCalendarArbitrage { .. } => "vol_surface_calendar_arbitrage",
            Warning::VolSurfaceBucketEmptySelection { .. } => "vol_surface_bucket_empty_selection",
            Warning::TimeRollInstrumentFailed { .. } => "time_roll_instrument_failed",
        }
    }

    /// The identifier the warning is about: the unresolved target, the
    /// statement node, the curve, surface or instrument. `None` for warnings
    /// that name no single object (an FX triangulation inconsistency, a
    /// correlation or structured-credit operation that matched nothing).
    #[must_use]
    pub fn target(&self) -> Option<&str> {
        match self {
            Warning::UnresolvedTarget { target, .. } => Some(target),
            Warning::RateBindingNoForecastValues { node_id, .. }
            | Warning::RateBindingFailed { node_id, .. }
            | Warning::StatementOpFailed { node_id, .. } => Some(node_id),
            Warning::InstrumentShockNotApplied { instrument_id, .. }
            | Warning::CorrelationClamped { instrument_id, .. }
            | Warning::TimeRollInstrumentFailed { instrument_id, .. } => Some(instrument_id),
            Warning::TenorExtrapolated { curve_id, .. } => Some(curve_id),
            Warning::VolSurfaceCalendarArbitrage { vol_surface_id, .. }
            | Warning::VolSurfaceBucketEmptySelection { vol_surface_id } => Some(vol_surface_id),
            Warning::FxTriangulationInconsistent { .. }
            | Warning::CorrelationShockNoMatch
            | Warning::StructuredCreditAssumptionsNoMatch => None,
        }
    }
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::FxTriangulationInconsistent { detail }
            | Warning::TenorExtrapolated { detail, .. } => f.write_str(detail),
            Warning::UnresolvedTarget {
                target_kind,
                target,
            } => match target_kind {
                UnresolvedTargetKind::Equity => {
                    write!(f, "Equity '{target}' not found in market data; shock not applied")
                }
                UnresolvedTargetKind::InstrumentTypes => {
                    write!(f, "No instruments matched instrument types [{target}]")
                }
                UnresolvedTargetKind::InstrumentAttrs => {
                    write!(f, "No instruments matched attribute filter {{{target}}}")
                }
            },
            Warning::RateBindingNoForecastValues { node_id, curve_id } => write!(
                f,
                "Rate binding {node_id}->{curve_id}: node has no forecast period to assign"
            ),
            Warning::RateBindingFailed {
                node_id,
                curve_id,
                reason,
            } => write!(f, "Rate binding {node_id}->{curve_id}: {reason}"),
            Warning::StatementOpFailed {
                node_id,
                op,
                reason,
            } => write!(f, "Statement {op} for node {node_id}: {reason}"),
            Warning::InstrumentShockNotApplied {
                shock_kind,
                inst_type,
                instrument_id,
            } => write!(
                f,
                "Instrument {shock_kind} shock not applied to '{instrument_id}' (type \
                 {inst_type}): its pricer cannot honour a scenario {shock_kind} shock, so the \
                 instrument is unchanged."
            ),
            Warning::CorrelationShockNoMatch => f.write_str(
                "Correlation shock: no StructuredCredit instruments with correlation structure found",
            ),
            Warning::StructuredCreditAssumptionsNoMatch => f.write_str(
                "Structured-credit assumption change: no structured-credit deal or note found",
            ),
            Warning::CorrelationClamped {
                instrument_id,
                detail,
            } => write!(f, "Correlation bump for '{instrument_id}': {detail}"),
            Warning::VolSurfaceCalendarArbitrage {
                vol_surface_id,
                secondary_value,
                earlier_expiry,
                later_expiry,
                earlier_total_variance,
                later_total_variance,
            } => write!(
                f,
                "Vol surface '{vol_surface_id}': calendar arbitrage at strike \
                 {secondary_value}: total variance falls from {earlier_total_variance:.6} at \
                 {earlier_expiry:.4}y to {later_total_variance:.6} at {later_expiry:.4}y"
            ),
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
    fn instrument_not_applied_serializes_canonical_instrument_type() {
        let warning = Warning::InstrumentShockNotApplied {
            shock_kind: "spread".to_string(),
            inst_type: InstrumentType::Bond,
            instrument_id: "BOND-1".to_string(),
        };

        let json = serde_json::to_value(warning).expect("warning should serialize");
        assert_eq!(json["kind"], "instrument_shock_not_applied");
        assert_eq!(json["inst_type"], "bond");
    }

    #[test]
    fn kind_matches_the_serialized_tag() {
        let warnings = [
            Warning::UnresolvedTarget {
                target_kind: UnresolvedTargetKind::Equity,
                target: "RTY".to_string(),
            },
            Warning::RateBindingNoForecastValues {
                node_id: "interest".to_string(),
                curve_id: "USD-OIS".to_string(),
            },
            Warning::RateBindingFailed {
                node_id: "interest".to_string(),
                curve_id: "USD-OIS".to_string(),
                reason: "missing".to_string(),
            },
            Warning::StatementOpFailed {
                node_id: "revenue".to_string(),
                op: "forecast_percent".to_string(),
                reason: "missing".to_string(),
            },
            Warning::FxTriangulationInconsistent {
                detail: "EUR/GBP".to_string(),
            },
            Warning::InstrumentShockNotApplied {
                shock_kind: "price".to_string(),
                inst_type: InstrumentType::Bond,
                instrument_id: "BOND-1".to_string(),
            },
            Warning::CorrelationShockNoMatch,
            Warning::StructuredCreditAssumptionsNoMatch,
            Warning::CorrelationClamped {
                instrument_id: "CLO-1".to_string(),
                detail: "clamped".to_string(),
            },
            Warning::TenorExtrapolated {
                curve_id: "USD-OIS".to_string(),
                detail: "30Y".to_string(),
            },
            Warning::VolSurfaceCalendarArbitrage {
                vol_surface_id: "SPX-VOL".to_string(),
                secondary_value: 100.0,
                earlier_expiry: 0.5,
                later_expiry: 1.0,
                earlier_total_variance: 0.02,
                later_total_variance: 0.01,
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
