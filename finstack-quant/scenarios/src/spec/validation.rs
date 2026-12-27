//! Pre-execution [`ScenarioSpec`] and [`OperationSpec`] validation.

use super::operations::OperationSpec;
use super::scenario::ScenarioSpec;
use super::types::*;
use serde::{Deserialize, Serialize};

/// Structural validation diagnostics for a scenario specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScenarioValidationReport {
    /// Whether the specification passed all structural checks.
    pub valid: bool,
    /// Failures in specification and operation order.
    pub errors: Vec<String>,
    /// Whether at least one operation needs an instrument inventory.
    pub requires_instruments: bool,
    /// Whether applying the scenario can modify instrument state.
    pub mutates_instruments: bool,
    /// Number of operations in the submitted specification.
    pub operation_count: usize,
}

/// Report structural diagnostics for a scenario without applying shocks.
///
/// # Arguments
///
/// * `json` - Canonical ScenarioSpec JSON whose identifiers, timing and
///   operations are checked. Market and instrument lookups occur on application.
///
/// # Errors
///
/// Returns a validation error if the JSON is malformed or does not match the
/// wire shape. Structural violations appear in the returned report.
pub fn validate_scenario_spec_json(json: &str) -> crate::error::Result<ScenarioValidationReport> {
    decode_spec(json).map(|spec| spec.validation_report())
}

fn decode_spec(json: &str) -> crate::error::Result<ScenarioSpec> {
    let value = finstack_quant_core::contract::parse_json_value(
        json.as_bytes(),
        &finstack_quant_core::contract::LoadLimits::default(),
    )
    .map_err(|error| {
        crate::error::Error::Validation(format!("Failed to parse ScenarioSpec JSON: {error}"))
    })?;
    serde_json::from_value(value).map_err(|error| {
        crate::error::Error::Validation(format!("Failed to parse ScenarioSpec JSON: {error}"))
    })
}

impl ScenarioSpec {
    pub(crate) fn validation_report(&self) -> ScenarioValidationReport {
        let errors: Vec<_> = self
            .validation_errors()
            .map(|error| error.to_string())
            .collect();
        ScenarioValidationReport {
            valid: errors.is_empty(),
            errors,
            requires_instruments: self.requires_instruments(),
            mutates_instruments: self.mutates_instruments(),
            operation_count: self.operations.len(),
        }
    }

    /// Parse a scenario specification from JSON and validate it.
    ///
    /// The single ingest path for host bindings: strict serde decoding
    /// (unknown fields are rejected) followed by [`ScenarioSpec::validate`].
    ///
    /// # Arguments
    ///
    /// * `json` - Canonical `ScenarioSpec` JSON document.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`](crate::Error::Validation) prefixed with
    /// `Failed to parse ScenarioSpec JSON:` when `json` does not decode, or
    /// the error [`ScenarioSpec::validate`] returns for an inconsistent spec.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_scenarios::ScenarioSpec;
    ///
    /// let spec = ScenarioSpec::from_json(r#"{"id":"base","operations":[]}"#)?;
    /// assert_eq!(spec.id, "base");
    /// # Ok::<(), finstack_quant_scenarios::Error>(())
    /// ```
    pub fn from_json(json: &str) -> crate::error::Result<Self> {
        let spec = decode_spec(json)?;
        spec.validate()?;
        Ok(spec)
    }

    /// Validate the scenario specification for consistency.
    ///
    /// Checks for:
    /// - Non-empty ID
    /// - Valid operations (recursively)
    ///
    /// # Returns
    ///
    /// `Ok(())` when the scenario has a non-empty identifier, contains at most
    /// one [`OperationSpec::TimeRollForward`], does not pair a roll-only
    /// operation (`apply_shocks = false`) with other operations, and every
    /// contained operation passes [`OperationSpec::validate`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::Error::Validation`] if the scenario ID is empty,
    /// more than one time-roll operation is present, a roll-only operation is
    /// combined with other operations, or any contained operation is invalid.
    pub fn validate(&self) -> crate::error::Result<()> {
        self.validation_errors().next().map_or(Ok(()), Err)
    }

    fn validation_errors(&self) -> impl Iterator<Item = crate::error::Error> + '_ {
        use crate::error::Error;

        let id_error = self
            .id
            .trim()
            .is_empty()
            .then(|| Error::Validation("Scenario ID cannot be empty".into()));
        let time_roll_count = self
            .operations
            .iter()
            .filter(|op| matches!(op, OperationSpec::TimeRollForward { .. }))
            .count();
        let roll_error = (time_roll_count > 1).then(|| {
            Error::Validation(format!(
                "Scenario contains {time_roll_count} TimeRollForward operations; at most one is allowed"
            ))
        });
        let has_roll_only = self.operations.iter().any(|op| {
            matches!(
                op,
                OperationSpec::TimeRollForward {
                    apply_shocks: false,
                    ..
                }
            )
        });
        let roll_only_error = (has_roll_only && self.operations.len() > 1).then(|| {
            Error::Validation(format!(
                "TimeRollForward with apply_shocks = false must be the sole operation in a scenario (found {} operations)",
                self.operations.len()
            ))
        });
        let operation_errors = self.operations.iter().enumerate().filter_map(|(i, op)| {
            op.validate()
                .err()
                .map(|error| Error::Validation(format!("Operation {i}: {error}")))
        });
        id_error
            .into_iter()
            .chain(roll_error)
            .chain(roll_only_error)
            .chain(operation_errors)
    }
}

impl OperationSpec {
    /// Validate the operation specification.
    ///
    /// Checks for:
    /// - Non-NaN numeric values
    /// - Non-empty identifiers and target lists
    /// - Parseable tenors
    /// - Logical consistency (e.g. valid currency pairs)
    ///
    /// # Returns
    ///
    /// `Ok(())` when the operation's identifiers, numeric inputs, and variant-
    /// specific invariants are valid.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::Error::Validation`] if any identifier is empty,
    /// any numeric field is non-finite, or the variant violates its own
    /// structural rules, which include an empty list of equity ids or
    /// instrument types, and an equity id or instrument type listed twice. Returns
    /// [`crate::error::Error::InvalidTenor`] or
    /// [`crate::error::Error::InvalidPeriod`] for a node, bucket, binding or
    /// roll tenor that [`Tenor::parse`](finstack_quant_core::dates::Tenor::parse)
    /// rejects. FX shocks reject `pct <= -100` because driving a spot
    /// rate to zero would propagate NaNs through triangulation. Equity and
    /// instrument price shocks reject `pct < -100`; an exact -100% wipeout is
    /// allowed, but a negative post-shock price is not.
    pub fn validate(&self) -> crate::error::Result<()> {
        match self {
            OperationSpec::MarketFxPct { base, quote, pct } => {
                if base == quote {
                    return Err(crate::error::Error::Validation(
                        "Base and quote currencies must be different".into(),
                    ));
                }
                check_finite(*pct, "pct")?;
                // FX cannot be driven to zero or negative; a -100% shock would
                // collapse the spot rate and propagate NaNs through triangulation
                // and valuation downstream.
                check_pct_floor(*pct, "pct")?;
            }
            OperationSpec::EquityPricePct { ids, pct } => {
                if ids.is_empty() {
                    return Err(crate::error::Error::Validation(
                        "Equity IDs cannot be empty".into(),
                    ));
                }
                let mut seen = finstack_quant_core::FxHashSet::default();
                for id in ids {
                    check_id(id, "equity id")?;
                    if !seen.insert(id) {
                        return Err(crate::error::Error::Validation(format!(
                            "duplicate equity id '{id}': one operation shocks each id once"
                        )));
                    }
                }
                check_finite(*pct, "pct")?;
                check_price_pct_floor(*pct, "pct")?;
            }
            OperationSpec::InstrumentPricePctByAttr { attrs, pct } => {
                if attrs.is_empty() {
                    return Err(crate::error::Error::Validation(
                        "InstrumentPricePctByAttr.attrs must not be empty; an empty map would \
                         silently apply the shock to every instrument. Use \
                         InstrumentPricePctByType to target by instrument type."
                            .into(),
                    ));
                }
                check_finite(*pct, "pct")?;
                check_price_pct_floor(*pct, "pct")?;
            }
            OperationSpec::CurveParallelBp {
                curve_id,
                discount_curve_id,
                bp,
                curve_kind,
            } => {
                check_rate_curve_kind(*curve_kind)?;
                check_id(curve_id.as_str(), "curve_id")?;
                check_discount_curve_id(*curve_kind, discount_curve_id.as_ref())?;
                check_finite(*bp, "bp")?;
            }
            OperationSpec::CurveNodeBp {
                curve_id,
                discount_curve_id,
                nodes,
                curve_kind,
                ..
            } => {
                check_rate_curve_kind(*curve_kind)?;
                check_id(curve_id.as_str(), "curve_id")?;
                check_discount_curve_id(*curve_kind, discount_curve_id.as_ref())?;
                check_nodes(nodes)?;
            }
            OperationSpec::CommodityCurveParallelPct { curve_id, pct } => {
                check_id(curve_id.as_str(), "curve_id")?;
                check_finite(*pct, "pct")?;
            }
            OperationSpec::VolIndexParallelPts { curve_id, points } => {
                check_id(curve_id.as_str(), "curve_id")?;
                check_finite(*points, "points")?;
            }
            OperationSpec::VolIndexNodePts {
                curve_id, nodes, ..
            }
            | OperationSpec::CommodityCurveNodePct {
                curve_id, nodes, ..
            } => {
                check_id(curve_id.as_str(), "curve_id")?;
                check_nodes(nodes)?;
            }
            OperationSpec::BaseCorrParallelPts { surface_id, points }
            | OperationSpec::BaseCorrBucketPts {
                surface_id, points, ..
            } => {
                check_id(surface_id.as_str(), "surface_id")?;
                check_corr_delta(*points, "points")?;
                if let OperationSpec::BaseCorrBucketPts {
                    detachment_bp: Some(buckets),
                    ..
                } = self
                {
                    let mut seen = finstack_quant_core::FxHashSet::default();
                    for &bp in buckets {
                        finstack_quant_core::types::TrancheStrike::from_bp(bp)
                            .map_err(map_core_validation)?;
                        if !seen.insert(bp) {
                            return Err(crate::error::Error::Validation(format!(
                                "duplicate detachment_bp coordinate {bp}"
                            )));
                        }
                    }
                }
            }
            OperationSpec::VolSurfaceParallelPct {
                vol_surface_id,
                pct,
                ..
            }
            | OperationSpec::VolSurfaceBucketPct {
                vol_surface_id,
                pct,
                ..
            } => {
                check_id(vol_surface_id.as_str(), "vol_surface_id")?;
                check_finite(*pct, "pct")?;
                check_price_pct_floor(*pct, "pct")?;
                if let OperationSpec::VolSurfaceBucketPct {
                    tenors: Some(tenors),
                    ..
                } = self
                {
                    for tenor in tenors {
                        check_tenor(tenor)?;
                    }
                }
            }
            OperationSpec::StmtForecastPercent { node_id, pct } => {
                check_id(node_id.as_str(), "node_id")?;
                check_finite(*pct, "pct")?;
            }
            OperationSpec::StmtForecastAssign { node_id, value } => {
                check_id(node_id.as_str(), "node_id")?;
                check_finite(*value, "value")?;
            }
            OperationSpec::RateBinding { binding } => {
                binding.validate()?;
            }
            OperationSpec::InstrumentSpreadBpByAttr { attrs, bp } => {
                if attrs.is_empty() {
                    return Err(crate::error::Error::Validation(
                        "InstrumentSpreadBpByAttr.attrs must not be empty; an empty map would \
                         silently apply the shock to every instrument. Use \
                         InstrumentSpreadBpByType to target by instrument type."
                            .into(),
                    ));
                }
                check_finite(*bp, "bp")?;
            }
            OperationSpec::InstrumentPricePctByType {
                instrument_types,
                pct,
            } => {
                check_instrument_types(instrument_types)?;
                check_finite(*pct, "pct")?;
                check_price_pct_floor(*pct, "pct")?;
            }
            OperationSpec::InstrumentSpreadBpByType {
                instrument_types,
                bp,
            } => {
                check_instrument_types(instrument_types)?;
                check_finite(*bp, "bp")?;
            }
            OperationSpec::AssetCorrelationPts { delta_pts } => {
                check_corr_delta(*delta_pts, "delta_pts")?;
            }
            OperationSpec::StructuredCreditAssumptions {
                prepayment_spec,
                default_spec,
                recovery_spec,
            } => {
                if prepayment_spec.is_none() && default_spec.is_none() && recovery_spec.is_none() {
                    return Err(crate::error::Error::Validation(
                        "structured_credit_assumptions needs at least one of prepayment_spec, \
                         default_spec or recovery_spec"
                            .into(),
                    ));
                }
                let invalid = |error: finstack_quant_core::Error| {
                    crate::error::Error::Validation(error.to_string())
                };
                if let Some(spec) = prepayment_spec {
                    spec.validate().map_err(invalid)?;
                }
                if let Some(spec) = default_spec {
                    spec.validate().map_err(invalid)?;
                }
                if let Some(spec) = recovery_spec {
                    spec.validate().map_err(invalid)?;
                }
            }
            OperationSpec::HierarchyCurveParallelBp {
                target,
                bp,
                discount_curve_id,
                curve_kind,
            } => {
                check_rate_curve_kind(*curve_kind)?;
                target
                    .validate()
                    .map_err(|err| crate::error::Error::Validation(err.to_string()))?;
                check_finite(*bp, "bp")?;
                check_discount_curve_id(*curve_kind, discount_curve_id.as_ref())?;
            }
            OperationSpec::HierarchyCommodityCurveParallelPct { target, pct } => {
                target
                    .validate()
                    .map_err(|err| crate::error::Error::Validation(err.to_string()))?;
                check_finite(*pct, "pct")?;
            }
            OperationSpec::HierarchyVolSurfaceParallelPct { target, pct, .. }
            | OperationSpec::HierarchyEquityPricePct { target, pct } => {
                target
                    .validate()
                    .map_err(|err| crate::error::Error::Validation(err.to_string()))?;
                check_finite(*pct, "pct")?;
                check_price_pct_floor(*pct, "pct")?;
            }
            OperationSpec::HierarchyBaseCorrParallelPts { target, points } => {
                target
                    .validate()
                    .map_err(|err| crate::error::Error::Validation(err.to_string()))?;
                check_corr_delta(*points, "points")?;
            }
            OperationSpec::TimeRollForward { period, .. } => {
                if period.trim().is_empty() {
                    return Err(crate::error::Error::Validation(
                        "Time roll period cannot be empty".into(),
                    ));
                }
                finstack_quant_core::dates::Tenor::parse(period.trim()).map_err(|error| {
                    crate::error::Error::InvalidPeriod(format!(
                        "Time roll period {period:?} is not a valid tenor: {error}"
                    ))
                })?;
            }
        }
        Ok(())
    }
}

pub(super) fn check_rate_curve_kind(kind: CurveKind) -> crate::error::Result<()> {
    if kind == CurveKind::Commodity {
        return Err(crate::error::Error::Validation(
            "Commodity price curves use commodity_curve_parallel_pct, commodity_curve_node_pct or hierarchy_commodity_curve_parallel_pct".into(),
        ));
    }
    Ok(())
}

/// A discount curve pairs only with a par-CDS bump, whose hazard curve is
/// re-bootstrapped against it; discount, forward and inflation bumps shift
/// their own curve directly and would silently ignore one.
fn check_discount_curve_id(
    kind: CurveKind,
    discount_curve_id: Option<&finstack_quant_core::types::CurveId>,
) -> crate::error::Result<()> {
    let Some(discount_curve_id) = discount_curve_id else {
        if kind == CurveKind::ParCDS {
            return Err(crate::error::Error::Validation(
                "par_cds curve bumps require discount_curve_id: set it to the discount curve \
                 the hazard curve is re-bootstrapped against"
                    .into(),
            ));
        }
        return Ok(());
    };
    if kind != CurveKind::ParCDS {
        return Err(crate::error::Error::Validation(format!(
            "discount_curve_id applies only to par_cds curve bumps, not {kind:?}; remove it"
        )));
    }
    check_id(discount_curve_id.as_str(), "discount_curve_id")
}

fn map_core_validation(err: finstack_quant_core::Error) -> crate::error::Error {
    match err {
        finstack_quant_core::Error::Validation(msg) => crate::error::Error::Validation(msg),
        other => crate::error::Error::Core(other),
    }
}

pub(super) fn check_finite(val: f64, name: &str) -> crate::error::Result<()> {
    finstack_quant_core::validation::validate_f64_finite(val, name).map_err(map_core_validation)
}

/// Reject a blank identifier, or one with leading or trailing whitespace: a
/// padded id such as `"SPX "` names nothing in the market.
pub(super) fn check_id(id: &str, name: &str) -> crate::error::Result<()> {
    finstack_quant_core::validation::validate_non_blank(id, name).map_err(map_core_validation)?;
    if id.trim() != id {
        return Err(crate::error::Error::Validation(format!(
            "Invalid {name}: {id:?} has leading or trailing whitespace"
        )));
    }
    Ok(())
}

pub(super) fn check_pct_floor(val: f64, name: &str) -> crate::error::Result<()> {
    if val <= -100.0 {
        Err(crate::error::Error::Validation(format!(
            "Percentage '{name}' must be greater than -100% (got {val:.1}%)"
        )))
    } else {
        Ok(())
    }
}

pub(super) fn check_price_pct_floor(val: f64, name: &str) -> crate::error::Result<()> {
    if val < -100.0 {
        Err(crate::error::Error::Validation(format!(
            "Price percentage '{name}' must be at least -100% (got {val:.1}%)"
        )))
    } else {
        Ok(())
    }
}

pub(super) fn check_nodes(nodes: &[(String, f64)]) -> crate::error::Result<()> {
    if nodes.is_empty() {
        return Err(crate::error::Error::Validation(
            "Curve nodes cannot be empty".into(),
        ));
    }
    for (tenor, bp) in nodes {
        if tenor.trim().is_empty() {
            return Err(crate::error::Error::Validation(
                "Curve node tenor cannot be empty".into(),
            ));
        }
        // Node resolution reads `0Y` as the curve origin, which is not a tenor.
        if tenor != "0Y" {
            check_tenor(tenor)?;
        }
        check_finite(*bp, "bp")?;
    }
    Ok(())
}

/// Parse `tenor` exactly as application does, so a malformed label fails
/// before the scenario runs.
pub(super) fn check_tenor(tenor: &str) -> crate::error::Result<()> {
    finstack_quant_core::dates::Tenor::parse(tenor)
        .map(|_| ())
        .map_err(|error| crate::error::Error::InvalidTenor(error.to_string()))
}

/// Reject an empty or duplicate type filter.
fn check_instrument_types(
    types: &[finstack_quant_valuations::pricer::InstrumentType],
) -> crate::error::Result<()> {
    if types.is_empty() {
        return Err(crate::error::Error::Validation(
            "instrument_types cannot be empty".into(),
        ));
    }
    let mut seen = finstack_quant_core::FxHashSet::default();
    for &instrument_type in types {
        if !seen.insert(instrument_type) {
            return Err(crate::error::Error::Validation(format!(
                "duplicate instrument_type '{instrument_type:?}': one operation targets each type once"
            )));
        }
    }
    Ok(())
}

/// Correlation shocks are quoted as additive points (1.0 = +100 pts). A Δρ
/// outside `[-2, 2]` cannot produce a valid correlation regardless of base
/// level (since ρ ∈ [-1, 1] implies |Δρ| ≤ 2). Reject such inputs at
/// validation time to surface obvious unit-confusion (e.g. 25 meaning
/// "0.25") before the adapter silently clamps the outcome.
pub(super) fn check_corr_delta(val: f64, name: &str) -> crate::error::Result<()> {
    check_finite(val, name)?;
    if !(-2.0..=2.0).contains(&val) {
        return Err(crate::error::Error::Validation(format!(
            "Correlation delta '{name}' must lie in [-2, 2] points (got {val:.4}); \
             inputs are additive correlation points where 1.0 = +100 pts"
        )));
    }
    Ok(())
}
