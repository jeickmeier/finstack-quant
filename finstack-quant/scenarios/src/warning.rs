//! Structured warnings emitted during scenario application.
//!
//! [`ApplicationReport`] carries a `Vec<Warning>` so callers can match on
//! warning categories without parsing free-text strings.

use serde::{Deserialize, Serialize};
use std::fmt;

use finstack_quant_valuations::pricer::InstrumentType;

/// A single warning emitted by an adapter, the engine, or a downstream helper.
///
/// New variants will be added over time; pattern matches on `Warning` should
/// always include a wildcard arm.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Warning {
    /// A discount curve was resolved heuristically (currency-prefix or single-
    /// curve fallback) instead of via an explicit `discount_curve_id`.
    DiscountCurveHeuristic {
        /// Curve identifier the heuristic was applied to.
        for_curve: String,
        /// The discount curve selected by the heuristic.
        chosen_discount: String,
        /// Reason text describing the heuristic path.
        reason: String,
    },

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
    /// no explicit forecast values.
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

    /// Model evaluator emitted a warning during re-evaluation.
    ModelEvaluation {
        /// Free-text detail from the evaluator (already includes context).
        detail: String,
    },

    /// Model re-evaluation failed.
    ModelReevaluationFailed {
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

    /// Correlation bump clamped one or more correlation parameters.
    CorrelationClamped {
        /// Instrument identifier.
        instrument_id: String,
        /// Detail string describing what was clamped.
        detail: String,
    },

    /// A shock targeting a curve node by tenor had to extrapolate beyond the
    /// curve's pillar range.
    TenorExtrapolated {
        /// Curve identifier.
        curve_id: String,
        /// Free-text describing the tenor and the gap.
        detail: String,
    },

    /// An interpolated node bump split its shock across two pillars of a
    /// par-CDS curve that is rebuilt by solve-to-par recalibration. On that
    /// path the 1/Σw² delivery correction is only first-order — the weighted
    /// targets are snapped to the nearest calibration quotes before
    /// re-solving, so the realized shock at the requested tenor may differ
    /// from the requested size. Direct-shift curves (discount, inflation,
    /// forward, commodity) calibrate onto the native interpolant and do not
    /// emit this warning. Use `TenorMatchMode::Exact` at pillar tenors for
    /// pillar-accurate par-CDS bucket risk.
    InterpolatedNodeBumpFirstOrder {
        /// Curve identifier.
        curve_id: String,
        /// Free-text describing the tenor and adjacent pillars.
        detail: String,
    },

    /// A shocked volatility surface has calendar arbitrage on its stored grid:
    /// in one column, total variance `σ²·t` falls from an expiry to the next.
    /// The shock still applies. The check is a fixed-strike heuristic
    /// (see `VolSurface::calendar_violations`); one warning per adjacent pair.
    VolSurfaceCalendarArbitrage {
        /// Volatility-surface identifier.
        vol_surface_id: String,
        /// Secondary-axis coordinate of the column (strike or underlying tenor).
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum UnresolvedTargetKind {
    /// An equity price id absent from the market.
    Equity,
    /// An instrument-type filter; the target lists the types, comma separated.
    InstrumentTypes,
    /// An instrument-attribute filter; the target lists `key=value` pairs.
    InstrumentAttrs,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::DiscountCurveHeuristic { reason, .. } => f.write_str(reason),
            Warning::FxTriangulationInconsistent { detail }
            | Warning::TenorExtrapolated { detail, .. }
            | Warning::InterpolatedNodeBumpFirstOrder { detail, .. } => f.write_str(detail),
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
                "Rate binding {node_id}->{curve_id}: node has no forecast values to assign"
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
            Warning::ModelEvaluation { detail } => write!(f, "Model evaluation: {detail}"),
            Warning::ModelReevaluationFailed { reason } => {
                write!(f, "Model re-evaluation: {reason}")
            }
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
                "Vol surface '{vol_surface_id}': calendar arbitrage at secondary \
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
}
