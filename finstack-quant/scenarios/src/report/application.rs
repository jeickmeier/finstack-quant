//! Report on one scenario application, including its time roll.

use super::changes::{AppliedShock, ScenarioChangeManifest};
use crate::warning::Warning;
use finstack_quant_core::currency::Currency;
use indexmap::IndexMap;

/// Dated qualification of one explicit horizon CDS requote.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HazardRollEvidence {
    /// Requested curve, bound discount, inclusive window end and admission limits.
    pub election: crate::HazardRoll,
    /// Opening evaluator and complete quote, fit and risk recipe history.
    pub source: finstack_quant_core::market_data::term_structures::HazardCurve,
    /// Derived horizon evaluator and dated synthetic quote bindings before subsequent shocks.
    pub replayed: finstack_quant_core::market_data::term_structures::HazardCurve,
    /// Expired zero-based indices in the original spread-risk recipe.
    pub expired_indices: Vec<u32>,
    /// Number of live contracts repriced and refitted.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub live_count: usize,
    /// Largest absolute cumulative-hazard difference across the complete window.
    pub max_abs_error: f64,
    /// First civil date attaining the maximum error.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub worst_date: finstack_quant_core::dates::Date,
}

/// Report from time roll-forward operation.
///
/// # Examples
/// ```rust
/// use finstack_quant_core::market_data::context::MarketContext;
/// use finstack_quant_scenarios::{apply_scenario, CarryStatus, ScenarioSpec};
/// use time::macros::date;
///
/// let scenario = ScenarioSpec::from_json(r#"{
///   "id":"january","operations":[{"kind":"time_roll_forward",
///   "period":"1M","roll_mode":"calendar_days","apply_shocks":false,
///   "policy":{"fixings":"preserve","volatility":"preserve","carry":false,"hazard_rolls":[]}}]
/// }"#)?;
/// let result = apply_scenario(&scenario, MarketContext::new(), date!(2025-01-01),
///                             None, None, None, None)?;
/// let report = result.report.time_roll.expect("January roll");
/// assert_eq!(report.old_date, date!(2025-01-01));
/// assert_eq!(report.new_date, date!(2025-02-01));
/// assert_eq!(report.days, 31);
/// assert_eq!(report.coverage.status, CarryStatus::Skipped);
/// # Ok::<(), finstack_quant_scenarios::Error>(())
/// ```
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RollForwardReport {
    /// Original as-of date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub old_date: finstack_quant_core::dates::Date,

    /// New as-of date after roll.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub new_date: finstack_quant_core::dates::Date,

    /// Calendar days between `old_date` and `new_date`.
    ///
    /// Always a calendar-day span, including under
    /// [`TimeRollMode::ModifiedFollowing`](crate::TimeRollMode::ModifiedFollowing):
    /// the target date is business-day adjusted, but the span back to
    /// `old_date` is still calendar days. Downstream ACT/365F annualization
    /// depends on this.
    #[serde(with = "finstack_quant_core::wire::signed_count")]
    #[schemars(with = "i32")]
    pub days: i64,

    /// Canonical execution calendar for calendar-adjusted tenor rolls.
    /// Exact dates, unadjusted tenors and explicit weekends-only rolls omit it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<String>,

    /// Admitted horizon replay evidence in election order.
    pub hazard_replays: Vec<HazardRollEvidence>,

    /// Coverage, indexed marks, cash and typed failure stages.
    pub coverage: crate::CarryCoverage,

    /// Contributions in successful inventory and currency order.
    /// Each slot adds the mark change and cash through its product payment cut.
    /// Deliverable FX forwards and swaps retain both native exchanges. Other
    /// products supply period cash in mark currency. See `coverage.rows` for details.
    pub instrument_carry: Vec<(String, finstack_quant_core::money::Money)>,

    /// Sum of `instrument_carry` by reported currency, without further conversion.
    pub total_carry: IndexMap<Currency, finstack_quant_core::money::Money>,
    /// Instruments whose carry calculation failed but did not abort the roll.
    pub failed_instruments: Vec<(String, String)>,
}

// The private remote derive admits no unchecked public constructor.
#[derive(serde::Deserialize)]
#[serde(remote = "RollForwardReport", deny_unknown_fields)]
struct RollFields {
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    old_date: finstack_quant_core::dates::Date,
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    new_date: finstack_quant_core::dates::Date,
    #[serde(with = "finstack_quant_core::wire::signed_count")]
    days: i64,
    calendar_id: Option<String>,
    hazard_replays: Vec<HazardRollEvidence>,
    coverage: crate::CarryCoverage,
    instrument_carry: Vec<(String, finstack_quant_core::money::Money)>,
    total_carry: IndexMap<Currency, finstack_quant_core::money::Money>,
    failed_instruments: Vec<(String, String)>,
}

impl<'de> serde::Deserialize<'de> for RollForwardReport {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = crate::wire::checked_document(deserializer, [("/coverage/rows", "carry rows")])?;
        let report = RollFields::deserialize(&mut serde_json::Deserializer::from_str(raw.get()))
            .map_err(serde::de::Error::custom)?;
        report
            .validate_evidence()
            .map_err(serde::de::Error::custom)?;
        Ok(report)
    }
}

/// One compatible hierarchy candidate, including those suppressed by precedence.
///
/// Candidates are ordered by authored operation and then by source placement in
/// the opening hierarchy. Direct operations have no selection entry.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct HierarchySelection {
    /// Zero-based position in the authored scenario, before expansion.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub operation_index: usize,
    /// Authored path and effective predicates. An empty filter is unfiltered.
    pub selector: finstack_quant_core::market_data::hierarchy::HierarchyTarget,
    /// Exact namespace, subkind and source identifier selected on the opening tree.
    pub target: finstack_quant_core::market_data::bumps::MarketDataTarget,
    /// Deepest matching ancestor, or the selector path for an unfiltered operation.
    #[schemars(length(min = 1), inner(regex(pattern = r"^[^/]*[^/\s][^/]*$")))]
    pub matched_path: Vec<String>,
    /// Number of segments in the matched path, counting the root as one.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32", range(min = 1))]
    pub matched_depth: usize,
    /// True if retained as an action, false if suppressed by a deeper match.
    pub retained: bool,
}

/// Report describing what happened during [`crate::ScenarioEngine::apply`].
///
/// # Examples
/// ```rust
/// use finstack_quant_scenarios::{ExecutionContext, ScenarioEngine, ScenarioSpec};
/// use finstack_quant_core::market_data::context::MarketContext;
/// let spec = ScenarioSpec::from_json(r#"{"id":"base","operations":[]}"#)?;
/// let mut market = MarketContext::new();
/// let mut ctx = ExecutionContext {
///     market: &mut market, model: None, instruments: None, calendar: None,
///     as_of: time::macros::date!(2025-01-01),
/// };
/// let report = ScenarioEngine::default().apply(&spec, &mut ctx)?;
/// assert_eq!(report.changed_actions, 0);
/// # Ok::<(), finstack_quant_scenarios::Error>(())
/// ```
///
/// One authored stock shock expands into three retained actions, each
/// delivering one changed price.
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::market_data::{context::MarketContext, scalars::MarketScalar};
/// use finstack_quant_scenarios::{apply_scenario, ScenarioSpec};
/// let mut market = MarketContext::new();
/// for id in ["A", "B", "C"] {
///     market.insert_price_mut(id, MarketScalar::equity_quote(100.0, Currency::USD)?);
/// }
/// market.set_hierarchy(serde_json::from_str(r#"{"roots":[{"name":"Stocks","node":{"targets":[
///     {"kind":"price_scalar","id":"A"},{"kind":"price_scalar","id":"B"},
///     {"kind":"price_scalar","id":"C"}]}}]}"#)?);
/// let spec = ScenarioSpec::from_json(r#"{"id":"stocks","operations":[
///     {"kind":"hierarchy_equity_price_pct","target":{"path":["Stocks"]},"pct":-25}
/// ]}"#)?;
/// let report = apply_scenario(&spec, market, time::macros::date!(2025-01-01),
///                             None, None, None, None)?.report;
/// assert_eq!(report.user_operations, 1);
/// assert_eq!(report.expanded_operations, 3);
/// assert_eq!(report.operations_applied, 3);
/// assert_eq!(report.changed_actions, 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplicationReport {
    /// Exact resulting scenario identifier, including for retargeted and composed blocks.
    pub scenario_id: String,
    /// Active actions in phase order. Configured bindings are listed separately.
    pub actions: Vec<crate::ActionReport>,
    /// Active actions that changed at least one native input.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub changed_actions: usize,
    /// Admitted active identities, including intentional empty selections.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub unchanged_actions: usize,
    /// Individual represented changes, including changes later reversed.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub changed_effects: usize,
    /// Ordered stored-input effects and checked evaluation for an active statement phase.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statements: Option<super::statements::StatementReport>,
    /// Number of effects successfully applied to the execution context.
    ///
    /// One user-level operation can produce zero, one, or many effects after
    /// hierarchy expansion and target resolution. Inspect the ordered
    /// actions for unchanged targets and hierarchy suppression. A missing
    /// mandatory target aborts execution.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub operations_applied: usize,
    /// Number of user-provided `OperationSpec` entries in the scenario
    /// (before hierarchy expansion and deduplication).
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub user_operations: usize,
    /// Number of direct (non-hierarchy) operations produced after hierarchy
    /// expansion and resolution-mode deduplication. Deduplication can make
    /// this smaller than `user_operations`. Because
    /// `operations_applied` counts effects rather than operations, the two
    /// counters are not directly comparable.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub expanded_operations: usize,

    /// Validated source documents, components and bindings in authored operation order.
    /// Empty for a scenario without built-in template provenance. Confirming
    /// instrument attributes such as SVB sector membership requires the
    /// execution inventory in addition to this standalone report.
    pub template_lineage: Vec<crate::TemplateLineage>,

    /// Ordered compatible candidates, including suppressed matches. Empty for
    /// scenarios without hierarchy selectors.
    pub hierarchy_selections: Vec<HierarchySelection>,

    /// Authoritative metadata describing the state changed by applied effects.
    pub changes: ScenarioChangeManifest,

    /// Size of every market and instrument shock applied, in application
    /// order. Includes intermediate moves, offsetting moves and delivered
    /// identities. [`changes`](Self::changes) describes final invalidation.
    ///
    /// Statement actions and the time roll have separate evidence. Empty
    /// when no market or instrument shock was emitted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applied_shocks: Vec<AppliedShock>,

    /// Structured warnings generated during application (non-fatal).
    pub warnings: Vec<Warning>,

    /// Audit stamp describing the numeric mode, rounding context, and FX
    /// policy under which the scenario was applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<finstack_quant_core::config::ResultsMeta>,

    /// Roll-forward report from the Phase 0 `TimeRollForward` operation,
    /// when the scenario contained one. Carries the per-instrument carry
    /// decomposition and the new valuation date; instruments whose valuation
    /// failed during the roll are also surfaced as
    /// [`Warning::TimeRollInstrumentFailed`] entries in `warnings`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_roll: Option<RollForwardReport>,
}

// Keep serde's unchecked remote constructor private. A remote derive on
// the public report itself would expose an inherent deserialize method.
#[derive(serde::Deserialize)]
#[serde(remote = "ApplicationReport", deny_unknown_fields)]
struct ReportFields {
    scenario_id: String,
    actions: Vec<crate::ActionReport>,
    #[serde(with = "finstack_quant_core::wire::count")]
    changed_actions: usize,
    #[serde(with = "finstack_quant_core::wire::count")]
    unchanged_actions: usize,
    #[serde(with = "finstack_quant_core::wire::count")]
    changed_effects: usize,
    statements: Option<super::statements::StatementReport>,
    #[serde(with = "finstack_quant_core::wire::count")]
    operations_applied: usize,
    #[serde(with = "finstack_quant_core::wire::count")]
    user_operations: usize,
    #[serde(with = "finstack_quant_core::wire::count")]
    expanded_operations: usize,
    template_lineage: Vec<crate::TemplateLineage>,
    hierarchy_selections: Vec<HierarchySelection>,
    changes: ScenarioChangeManifest,
    #[serde(default)]
    applied_shocks: Vec<AppliedShock>,
    warnings: Vec<Warning>,
    meta: Option<finstack_quant_core::config::ResultsMeta>,
    #[serde(default, deserialize_with = "roll_in_document")]
    time_roll: Option<RollForwardReport>,
}

// The enclosing report already checked the full document, including roll
// keys and bounds. Its evidence validator checks this roll before returning.
fn roll_in_document<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<RollForwardReport>, D::Error> {
    #[derive(serde::Deserialize)]
    struct NestedRoll(#[serde(deserialize_with = "RollFields::deserialize")] RollForwardReport);
    let roll = <Option<NestedRoll> as serde::Deserialize>::deserialize(deserializer)?;
    Ok(roll.map(|nested| nested.0))
}

impl<'de> serde::Deserialize<'de> for ApplicationReport {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = crate::wire::checked_document(
            deserializer,
            [
                ("/actions", "actions"),
                ("/applied_shocks", "applied shocks"),
                ("/hierarchy_selections", "hierarchy selections"),
                ("/statements/actions", "statement actions"),
                ("/time_roll/coverage/rows", "carry rows"),
            ],
        )?;
        Self::in_document(&mut serde_json::Deserializer::from_str(raw.get()))
            .map_err(serde::de::Error::custom)
    }
}

impl ApplicationReport {
    // Only use after the enclosing report or snapshot has checked original
    // JSON tokens and collection bounds.
    pub(super) fn in_document<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        let report = ReportFields::deserialize(deserializer)?;
        report
            .validate_evidence()
            .map_err(serde::de::Error::custom)?;
        Ok(report)
    }

    /// Number of nonfatal warnings emitted while applying the scenario.
    #[must_use]
    pub fn warning_count(&self) -> usize {
        self.warnings.len()
    }

    /// The valuation date that holds after this scenario.
    ///
    /// A `TimeRollForward` operation rebases the market, so a re-valuation of the
    /// shocked market must use [`RollForwardReport::new_date`]; a scenario without
    /// a roll leaves the valuation date alone.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date the scenario was applied at, returned unchanged
    ///   when the scenario contained no time roll.
    #[must_use]
    pub fn effective_as_of(
        &self,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::dates::Date {
        self.time_roll.as_ref().map_or(as_of, |roll| roll.new_date)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn direct_deserialize_checks_action_evidence() {
        use super::ApplicationReport;
        use serde::Deserialize as _;

        let scenario = crate::ScenarioSpec::from_json(r#"{"id":"base","operations":[]}"#)
            .expect("valid empty scenario");
        let applied = crate::apply_scenario(
            &scenario,
            finstack_quant_core::market_data::context::MarketContext::new(),
            time::macros::date!(2025 - 01 - 01),
            None,
            None,
            None,
            None,
        )
        .expect("admitted base scenario");
        let mut value = serde_json::to_value(applied.report).expect("report evidence");
        assert_eq!(value["changed_actions"], 0);
        value["changed_actions"] = serde_json::json!(1);
        // Calling through the public type must not resolve to the unchecked
        // inherent function generated by serde's remote derive.
        let error = ApplicationReport::deserialize(&value)
            .expect_err("empty scenario cannot have a changed action");
        assert!(error.to_string().contains("action"), "{error}");
    }

    #[test]
    fn effective_as_of_is_the_rolled_date_only_when_the_scenario_rolled() {
        let requested = time::macros::date!(2025 - 01 - 01);
        let apply = |json: &str| {
            let spec = crate::ScenarioSpec::from_json(json).expect("valid scenario");
            crate::apply_scenario(
                &spec,
                finstack_quant_core::market_data::context::MarketContext::new(),
                requested,
                None,
                None,
                None,
                None,
            )
            .expect("valid application")
            .report
        };
        let report = apply(r#"{"id":"unchanged","operations":[]}"#);
        assert_eq!(report.effective_as_of(requested), requested);
        // January has 31 days. A 33-day roll from 1 January ends on 3 February.
        let report = apply(
            r#"{"id":"rolled","operations":[{
            "kind":"time_roll_forward","period":"33D","apply_shocks":false,
            "roll_mode":"calendar_days","policy":{
                "fixings":"preserve","volatility":"preserve","carry":false,"hazard_rolls":[]
            }
        }]}"#,
        );
        assert_eq!(report.time_roll.as_ref().expect("roll").days, 33);
        assert_eq!(
            report.effective_as_of(requested),
            time::macros::date!(2025 - 02 - 03)
        );
    }
}
