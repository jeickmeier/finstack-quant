//! Report on one scenario application, including its time roll.

use super::changes::{AppliedShock, ScenarioChangeManifest};
use crate::warning::Warning;
use finstack_quant_core::currency::Currency;
use indexmap::IndexMap;

/// Report from time roll-forward operation.
///
/// # Examples
/// ```rust
/// use finstack_quant_scenarios::RollForwardReport;
/// use indexmap::IndexMap;
/// use time::macros::date;
///
/// let report = RollForwardReport {
///     old_date: date!(2025 - 01 - 01),
///     new_date: date!(2025 - 02 - 01),
///     days: 31,
///     instrument_carry: vec![],
///     total_carry: IndexMap::new(),
///     failed_instruments: vec![],
/// };
/// assert_eq!(report.days, 31);
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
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
    /// [`TimeRollMode::BusinessDays`](crate::TimeRollMode::BusinessDays):
    /// the target date is business-day adjusted, but the span back to
    /// `old_date` is still calendar days. Downstream ACT/365F annualization
    /// depends on this.
    #[serde(with = "finstack_quant_core::wire::signed_count")]
    #[schemars(with = "i32")]
    pub days: i64,

    /// Carry of each instrument over the roll, as `(instrument id, amount)`
    /// in input order, when instruments were supplied.
    ///
    /// One amount per instrument, in that instrument's PV currency:
    /// `PV(new_date) - PV(old_date) + period cash`, the valuations theta over
    /// the same window. Cash paid in another currency is converted at its
    /// payment-date FX rate. An instrument whose last payment falls inside
    /// the roll is valued at that date. The roll records crossed coupon
    /// fixings with existing observations taking priority, where theta keeps
    /// the opening projection; that is the one input in which the two differ.
    pub instrument_carry: Vec<(String, finstack_quant_core::money::Money)>,

    /// Sum of `instrument_carry` per PV currency, with no cross-currency
    /// conversion.
    pub total_carry: IndexMap<Currency, finstack_quant_core::money::Money>,
    /// Instruments whose carry calculation failed but did not abort the roll.
    pub failed_instruments: Vec<(String, String)>,
}

/// Report describing what happened during [`crate::ScenarioEngine::apply`].
///
/// # Examples
/// ```rust
/// use finstack_quant_scenarios::ApplicationReport;
///
/// let report = ApplicationReport {
///     operations_applied: 3,
///     user_operations: 1,
///     expanded_operations: 3,
///     changes: Default::default(),
///     applied_shocks: vec![],
///     warnings: vec![],
///     meta: None,
///     time_roll: None,
/// };
///
/// assert_eq!(report.operations_applied, 3);
/// assert_eq!(report.user_operations, 1);
/// assert_eq!(report.expanded_operations, 3);
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplicationReport {
    /// Number of effects successfully applied to the execution context.
    ///
    /// One user-level operation can produce zero, one, or many effects after
    /// hierarchy expansion and target resolution. This low-level effect count
    /// is therefore not an operation-coverage ratio; inspect `changes` and
    /// `warnings` to determine which targets changed or were skipped.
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

    /// Authoritative metadata describing the state changed by applied effects.
    pub changes: ScenarioChangeManifest,

    /// Size of every market and instrument shock applied, in application
    /// order: one entry per accepted effect, so the entries reconcile with
    /// [`changes`](Self::changes) (every market target named there appears
    /// here at least once, and the instrument indices here union to
    /// `changes.changed_instrument_indices`).
    ///
    /// Statement-forecast operations, rate bindings and the time roll are not
    /// listed. Empty when the scenario applied no market or instrument shock,
    /// and on reports deserialized from JSON written before this field
    /// existed.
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

impl ApplicationReport {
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
    use super::*;

    #[test]
    fn effective_as_of_is_the_rolled_date_only_when_the_scenario_rolled() {
        let requested = time::macros::date!(2025 - 01 - 01);
        let mut report = ApplicationReport {
            operations_applied: 0,
            user_operations: 0,
            expanded_operations: 0,
            changes: Default::default(),
            applied_shocks: vec![],
            warnings: vec![],
            meta: None,
            time_roll: None,
        };
        assert_eq!(report.effective_as_of(requested), requested);
        report.time_roll = Some(RollForwardReport {
            old_date: requested,
            new_date: time::macros::date!(2025 - 02 - 03),
            days: 33,
            instrument_carry: vec![],
            total_carry: IndexMap::new(),
            failed_instruments: vec![],
        });
        assert_eq!(
            report.effective_as_of(requested),
            time::macros::date!(2025 - 02 - 03)
        );
    }
}
