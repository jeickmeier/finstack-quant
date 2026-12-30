//! Covenant engine: validation, effective-term resolution, tracking, and consequence execution.

use super::consequences::{
    ConsequenceApplication, ConsequenceApplicationOutcome, ConsequenceConflictPolicy,
    ConsequenceExecutionReport, ConsequenceFailure, ConsequenceTarget, ConsequenceTargetError,
    CovenantBreach, CovenantConsequence, CureBasis, CureRecord, CureRule, MaturityConflictRule,
    RateConflictRule, SweepConflictRule, TrackedCovenantSnapshot, TrackingRecord, TrackingScope,
    make_episode_id,
};
use super::evaluation::{
    apply_comparison_rounding, evaluate_numeric, satisfies_bound, springing_condition_met,
    validate_metric,
};
use super::types::{CovenantScope, CovenantSpec, CovenantWaiver, CovenantWindow};
use super::value::{CovenantOutcome, CovenantValue, ThresholdSource};
use crate::metric::CovenantMetricSource;
use crate::report::{CovenantReport, ReportCureStatus};
use crate::wire::{parse_strict_json, to_canonical_json_string};
use finstack_quant_core::config::{FinstackConfig, results_meta};
use finstack_quant_core::dates::Date;
use finstack_quant_core::{Error, InputError, Result};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Evidence for an explicitly selected covenant on one observation date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantAssessment {
    /// Stable covenant instance key.
    pub covenant_id: String,
    /// Explicit evaluation outcome.
    pub outcome: CovenantOutcome,
    /// Effective terms selected on the observation date when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terms: Option<CovenantSpec>,
    /// Effective threshold after the active schedule and lender amendments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_threshold: Option<CovenantValue>,
    /// Source that produced `effective_threshold`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_source: Option<ThresholdSource>,
    /// Full self-describing report produced for the test date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<CovenantReport>,
    /// Missing metric identifier when `outcome` is `Incomplete`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_metric: Option<String>,
}

/// Covenant engine for evaluation, chronological breach tracking, and consequence execution.
///
/// Only `specs` is required on the wire; `breach_history`, `windows`, `waivers`,
/// and `tracking_log` default to empty.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantEngine {
    /// Top-level covenant specifications active outside replacement windows.
    pub specs: Vec<CovenantSpec>,
    /// Immutable historical breach episodes with cure evidence and consequence progress.
    #[serde(default)]
    pub breach_history: Vec<CovenantBreach>,
    /// Inclusive, non-overlapping replacement windows (selection is order-independent).
    #[serde(default)]
    pub windows: Vec<CovenantWindow>,
    /// Active lender waivers and threshold amendments.
    #[serde(default)]
    pub waivers: Vec<CovenantWaiver>,
    /// Chronological tracking log supporting replay safety and conflict rejection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracking_log: Vec<TrackingRecord>,
    /// Caller configuration. Its presence opts into producer metadata.
    #[serde(skip)]
    #[schemars(skip)]
    config: Option<FinstackConfig>,
    /// Optional caller-supplied source/run identifier stamped onto reports.
    #[serde(skip)]
    #[schemars(skip)]
    source_id: Option<String>,
}

impl CovenantEngine {
    /// Create an engine with authored specifications and empty history.
    ///
    /// # Arguments
    ///
    /// * `specs` - Covenant specifications in evaluation order.
    #[must_use]
    pub fn new(specs: Vec<CovenantSpec>) -> Self {
        Self {
            specs,
            breach_history: Vec::new(),
            windows: Vec::new(),
            waivers: Vec::new(),
            tracking_log: Vec::new(),
            config: None,
            source_id: None,
        }
    }

    /// Record a request and include known producer facts in evaluated reports.
    ///
    /// When omitted, `CovenantReport::meta` remains `None` rather than stamping
    /// a fabricated default configuration.
    ///
    /// # Arguments
    ///
    /// * `config` - Declared controls. Covenant comparison rounding comes from the authored spec.
    #[must_use]
    pub fn with_config(mut self, config: FinstackConfig) -> Self {
        self.config = Some(config);
        self
    }

    /// Record an explicit source or run identifier to stamp on evaluated reports.
    ///
    /// # Arguments
    ///
    /// * `source_id` - Non-blank identifier for the metric producer or run.
    #[must_use]
    pub fn with_source_id(mut self, source_id: impl Into<String>) -> Self {
        self.source_id = Some(source_id.into());
        self
    }

    /// Build a validated covenant engine from an explicit-terms template.
    ///
    /// # Arguments
    ///
    /// * `template` - Package template carrying all explicit agreement terms.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if any template field or resulting spec is invalid.
    pub fn from_template(template: &crate::templates::CovenantTemplate) -> Result<Self> {
        let engine = Self::new(crate::templates::covenant_template(template)?);
        engine.validate()?;
        Ok(engine)
    }

    /// Parse and validate a `CovenantEngine` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the engine.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, missing
    /// operative terms, invalid windows/waivers, or inconsistent breach history.
    pub fn from_json(json: &str) -> Result<Self> {
        let engine: Self = parse_strict_json(json, "CovenantEngine")?;
        engine.validate()?;
        Ok(engine)
    }

    /// Serialize this validated engine to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }

    /// Validate all specs, non-overlapping windows (order-independent), waiver
    /// effective-interval applicability, breach history, and tracking log.
    ///
    /// Windows may be stored in any order; validation rejects reversed or
    /// overlapping inclusive ranges (including shared endpoints). Each waiver
    /// must target a covenant label effective on at least one date inside the
    /// waiver interval.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when any invariant is violated.
    pub fn validate(&self) -> Result<()> {
        if let Some(id) = &self.source_id
            && id.trim().is_empty()
        {
            return Err(Error::Validation(
                "engine source_id must not be empty when specified".into(),
            ));
        }
        validate_spec_set(&self.specs)?;
        for window in &self.windows {
            if window.start > window.end {
                return Err(Error::Validation(format!(
                    "covenant window start {} must be on or before end {}",
                    window.start, window.end
                )));
            }
            validate_spec_set(&window.covenants)?;
        }
        let mut sorted_windows: Vec<&CovenantWindow> = self.windows.iter().collect();
        sorted_windows.sort_by_key(|w| (w.start, w.end));
        for pair in sorted_windows.windows(2) {
            if pair[0].end >= pair[1].start {
                return Err(Error::Validation(format!(
                    "covenant windows must not overlap: [{}, {}] overlaps [{}, {}]",
                    pair[0].start, pair[0].end, pair[1].start, pair[1].end
                )));
            }
        }
        self.validate_waivers(&sorted_windows)?;
        self.validate_history_and_log()?;
        Ok(())
    }

    fn validate_waivers(&self, sorted_windows: &[&CovenantWindow]) -> Result<()> {
        for waiver in &self.waivers {
            waiver.validate()?;
            let w_start = waiver.effective_date;
            let w_end = waiver.expiry_date.unwrap_or(Date::MAX);
            let mut effective_specs: Vec<&CovenantSpec> = Vec::new();
            let mut cursor = Some(w_start);
            let mut base_applies = false;

            for window in sorted_windows {
                if window.end < w_start || window.start > w_end {
                    continue;
                }
                if let Some(c) = cursor
                    && window.start > c
                {
                    base_applies = true;
                }
                if let Some(spec) = window
                    .covenants
                    .iter()
                    .find(|s| s.covenant.label == waiver.covenant_id)
                {
                    effective_specs.push(spec);
                }
                cursor = window.end.next_day();
                if cursor.is_none_or(|c| c > w_end) {
                    cursor = None;
                }
            }
            if cursor.is_some_and(|c| c <= w_end) {
                base_applies = true;
            }
            if base_applies
                && let Some(spec) = self
                    .specs
                    .iter()
                    .find(|s| s.covenant.label == waiver.covenant_id)
            {
                effective_specs.push(spec);
            }
            if effective_specs.is_empty() {
                return Err(Error::Validation(format!(
                    "waiver '{}' is not effective during any part of [{w_start}, {w_end}]",
                    waiver.covenant_id
                )));
            }
            if let Some(amended) = waiver.amended_threshold {
                for spec in effective_specs {
                    let Some(static_thr) = spec.covenant.covenant_type.get_threshold() else {
                        return Err(Error::Validation(format!(
                            "waiver '{}' cannot amend threshold of non-numeric covenant",
                            waiver.covenant_id
                        )));
                    };
                    if !static_thr.same_domain(&amended) {
                        return Err(Error::Validation(format!(
                            "waiver '{}' amended_threshold domain/currency does not match covenant",
                            waiver.covenant_id
                        )));
                    }
                    if !spec.covenant.covenant_type.allows_negative_threshold()
                        && amended.is_negative()
                    {
                        return Err(Error::Validation(format!(
                            "waiver '{}' amended_threshold must be non-negative",
                            waiver.covenant_id
                        )));
                    }
                }
            }
        }
        for (i, waiver) in self.waivers.iter().enumerate() {
            for other in &self.waivers[i + 1..] {
                if waiver.covenant_id == other.covenant_id
                    && waiver.effective_date <= other.expiry_date.unwrap_or(Date::MAX)
                    && other.effective_date <= waiver.expiry_date.unwrap_or(Date::MAX)
                {
                    return Err(Error::Validation(format!(
                        "overlapping waivers for covenant '{}'",
                        waiver.covenant_id
                    )));
                }
            }
        }
        Ok(())
    }

    fn validate_history_and_log(&self) -> Result<()> {
        let mut episode_ids = BTreeSet::new();
        let mut maint_dates = BTreeSet::new();
        let mut open_maint = BTreeSet::new();
        let mut incurrence_keys = BTreeSet::new();
        for breach in &self.breach_history {
            breach.validate()?;
            if !episode_ids.insert(&breach.episode_id) {
                return Err(Error::Validation(format!(
                    "duplicate breach episode_id '{}'",
                    breach.episode_id
                )));
            }
            match (breach.scope, &breach.action_id) {
                (CovenantScope::Maintenance, _) => {
                    if !maint_dates.insert((&breach.covenant_id, breach.breach_date)) {
                        return Err(Error::Validation(format!(
                            "duplicate maintenance breach for '{}' on {}",
                            breach.covenant_id, breach.breach_date
                        )));
                    }
                    if !breach.is_cured() && !open_maint.insert(&breach.covenant_id) {
                        return Err(Error::Validation(format!(
                            "multiple uncured maintenance breaches for covenant '{}'",
                            breach.covenant_id
                        )));
                    }
                }
                (CovenantScope::Incurrence, Some(action_id)) => {
                    if !incurrence_keys.insert((&breach.covenant_id, action_id)) {
                        return Err(Error::Validation(format!(
                            "duplicate incurrence breach for '{}' and action '{action_id}'",
                            breach.covenant_id
                        )));
                    }
                }
                (CovenantScope::Incurrence, None) => {}
            }
        }

        let mut seen_log = BTreeSet::new();
        let mut seen_actions: BTreeMap<&str, (Date, Date)> = BTreeMap::new();
        let mut prev_date: Option<Date> = None;
        for record in &self.tracking_log {
            if prev_date.is_some_and(|prev| record.test_date < prev) {
                return Err(Error::Validation(
                    "tracking_log entries must be in non-decreasing test_date order".into(),
                ));
            }
            prev_date = Some(record.test_date);
            let scope_key = match &record.tracking {
                TrackingScope::Maintenance => (record.test_date, CovenantScope::Maintenance, None),
                TrackingScope::Incurrence(action) => {
                    action.validate()?;
                    if action.occurrence_date > record.test_date {
                        return Err(Error::Validation(format!(
                            "incurrence action '{}' occurrence_date {} exceeds test_date {}",
                            action.action_id, action.occurrence_date, record.test_date
                        )));
                    }
                    if let Some((prev_test, prev_occ)) = seen_actions.get(action.action_id.as_str())
                        && (*prev_test != record.test_date || *prev_occ != action.occurrence_date)
                    {
                        return Err(Error::Validation(format!(
                            "incurrence action '{}' appears with conflicting dates in tracking_log",
                            action.action_id
                        )));
                    }
                    seen_actions.insert(
                        action.action_id.as_str(),
                        (record.test_date, action.occurrence_date),
                    );
                    (
                        record.test_date,
                        CovenantScope::Incurrence,
                        Some(action.action_id.as_str()),
                    )
                }
            };
            if !seen_log.insert(scope_key) {
                return Err(Error::Validation(
                    "duplicate tracking_log entry for same test_date and scope/action".into(),
                ));
            }
        }
        Ok(())
    }

    /// Append a top-level covenant specification.
    ///
    /// # Arguments
    ///
    /// * `spec` - Covenant specification to append.
    pub fn add_spec(&mut self, spec: CovenantSpec) -> &mut Self {
        self.specs.push(spec);
        self
    }

    /// Append an inclusive replacement window.
    ///
    /// # Arguments
    ///
    /// * `window` - Inclusive date range and replacement covenant specs.
    pub fn add_window(&mut self, window: CovenantWindow) -> &mut Self {
        self.windows.push(window);
        self
    }

    /// Append a lender waiver or threshold amendment.
    ///
    /// # Arguments
    ///
    /// * `waiver` - Waiver or amendment targeting an effective covenant label.
    pub fn add_waiver(&mut self, waiver: CovenantWaiver) -> &mut Self {
        self.waivers.push(waiver);
        self
    }

    /// Return every currently uncured breach in `breach_history`, in history order.
    #[must_use]
    pub fn active_breaches(&self) -> Vec<&CovenantBreach> {
        self.breach_history
            .iter()
            .filter(|breach| !breach.is_cured())
            .collect()
    }

    /// Return the latest recorded history date (chronological mutation watermark).
    fn history_watermark(&self) -> Option<Date> {
        let mut max_date: Option<Date> = None;
        let bump = |cur: &mut Option<Date>, d: Date| {
            if cur.is_none_or(|existing| d > existing) {
                *cur = Some(d);
            }
        };
        for breach in &self.breach_history {
            bump(&mut max_date, breach.breach_date);
            if let Some(cure) = &breach.cure {
                bump(&mut max_date, cure.cured_date);
            }
            for app in &breach.consequence_applications {
                bump(&mut max_date, app.applied_date);
            }
        }
        for record in &self.tracking_log {
            bump(&mut max_date, record.test_date);
        }
        max_date
    }

    /// Record dated cure evidence against an uncured breach episode.
    ///
    /// # Arguments
    ///
    /// * `episode_id` - Stable episode identifier to close.
    /// * `record` - Validated cure date, basis, optional observed value, and evidence.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the episode is unknown or already cured,
    /// the cure date precedes the chronological watermark or breach date, or the
    /// cure record violates the captured cure rule.
    pub fn record_cure(&mut self, episode_id: &str, record: CureRecord) -> Result<()> {
        self.validate()?;
        record.validate()?;
        if let Some(watermark) = self.history_watermark()
            && record.cured_date < watermark
        {
            return Err(Error::Validation(format!(
                "cannot record cure on {}: precedes history watermark {watermark}",
                record.cured_date
            )));
        }
        let mut staged = self.clone();
        let breach = staged
            .breach_history
            .iter_mut()
            .find(|b| b.episode_id == episode_id)
            .ok_or_else(|| Error::Validation(format!("unknown breach episode '{episode_id}'")))?;
        if breach.is_cured() {
            return Err(Error::Validation(format!(
                "breach episode '{episode_id}' is already cured"
            )));
        }
        breach.cure = Some(record);
        staged.validate()?;
        self.breach_history = staged.breach_history;
        Ok(())
    }

    /// Record a dated consequence application for `episode_id` in prefix order.
    ///
    /// Returns `Ok(true)` if newly appended, or `Ok(false)` if an identical
    /// consequence already appears in the applied prefix when not the next expected entry.
    /// All recorded applications for an episode must reference the same `instrument_id`.
    ///
    /// # Arguments
    ///
    /// * `episode_id` - Stable episode identifier.
    /// * `instrument_id` - Target instrument or facility identifier bound to the episode.
    /// * `applied_date` - Calendar date on which the consequence was applied.
    /// * `consequence` - Next consequence in `breach.consequences` that executed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the engine is invalid, the episode is
    /// missing or already cured (for new applications), `applied_date` is before
    /// breach, within the inclusive cure window, or precedes the history
    /// watermark, `instrument_id` changes from an earlier application on the same
    /// episode, or order is violated.
    pub fn record_applied_consequence(
        &mut self,
        episode_id: &str,
        instrument_id: &str,
        applied_date: Date,
        consequence: CovenantConsequence,
    ) -> Result<bool> {
        self.validate()?;
        consequence.validate()?;
        if instrument_id.trim().is_empty() {
            return Err(Error::Validation(
                "consequence application instrument_id must not be empty".into(),
            ));
        }
        let watermark = self.history_watermark();
        let breach = self
            .breach_history
            .iter_mut()
            .find(|b| b.episode_id == episode_id)
            .ok_or_else(|| {
                Error::Validation(format!("no covenant breach recorded for '{episode_id}'"))
            })?;
        if applied_date < breach.breach_date {
            return Err(Error::Validation(format!(
                "consequence application date {applied_date} precedes breach_date {}",
                breach.breach_date
            )));
        }
        if breach
            .cure_deadline()
            .is_some_and(|deadline| applied_date <= deadline)
        {
            return Err(Error::Validation(format!(
                "consequence application date {applied_date} must be strictly after cure deadline"
            )));
        }
        if let Some(first) = breach.consequence_applications.first()
            && first.instrument_id != instrument_id
        {
            return Err(Error::Validation(format!(
                "breach '{episode_id}' consequences are already bound to target '{}', cannot apply to '{instrument_id}'",
                first.instrument_id
            )));
        }
        let applied_len = breach.consequence_applications.len();
        match breach.consequences.get(applied_len) {
            Some(expected) if expected == &consequence => {
                if breach.is_cured() {
                    return Err(Error::Validation(format!(
                        "breach '{episode_id}' is already cured and cannot record new consequences"
                    )));
                }
                if let Some(wm) = watermark
                    && applied_date < wm
                {
                    return Err(Error::Validation(format!(
                        "cannot record consequence on {applied_date}: precedes history watermark {wm}"
                    )));
                }
                breach
                    .consequence_applications
                    .push(ConsequenceApplication {
                        episode_id: episode_id.to_owned(),
                        action_index: applied_len,
                        instrument_id: instrument_id.to_owned(),
                        applied_date,
                        consequence,
                        outcome: ConsequenceApplicationOutcome::Applied,
                    });
                Ok(true)
            }
            _ if breach
                .consequence_applications
                .iter()
                .any(|a| a.consequence == consequence) =>
            {
                Ok(false)
            }
            Some(_) => {
                if breach.is_cured() {
                    Err(Error::Validation(format!(
                        "breach '{episode_id}' is already cured and cannot record new consequences"
                    )))
                } else {
                    Err(Error::Validation(format!(
                        "consequence for breach '{episode_id}' must be recorded in contractual prefix order"
                    )))
                }
            }
            None => {
                if breach.is_cured() {
                    Err(Error::Validation(format!(
                        "breach '{episode_id}' is already cured and cannot record new consequences"
                    )))
                } else {
                    Err(Error::Validation(format!(
                        "all consequences for breach '{episode_id}' have already been recorded"
                    )))
                }
            }
        }
    }

    /// Execute outstanding consequences across `episode_ids` against a clone-isolated target.
    ///
    /// Resolves all `episode_ids` upfront, skips cured/pre-breach/in-cure-period
    /// episodes, orders independent episodes oldest-first with `episode_id`
    /// tie-breaking, enforces single-target binding per episode, chronological
    /// watermark (for pending actions), and `conflict_policy` before any mutation,
    /// and commits each action individually with a dated record.
    ///
    /// # Arguments
    ///
    /// * `episode_ids` - Distinct stable episode identifiers to process.
    /// * `target` - Clone-isolated instrument/facility target.
    /// * `execution_date` - Calendar date on which execution is attempted.
    /// * `conflict_policy` - Agreement policy governing competing actions.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if validation, target ID, episode lookup,
    /// uniqueness, episode target consistency, history watermark (when pending
    /// actions exist), or `RejectConflict` policy fails before mutation begins.
    /// Target-level failures or missing typed inputs return
    /// `Ok(ConsequenceExecutionReport)` with all prior commits retained and `failure`
    /// populated.
    pub fn apply_consequences<T: ConsequenceTarget>(
        &mut self,
        episode_ids: &[String],
        target: &mut T,
        execution_date: Date,
        conflict_policy: ConsequenceConflictPolicy,
    ) -> Result<ConsequenceExecutionReport> {
        self.validate()?;
        let target_id = target.target_id().to_owned();
        if target_id.trim().is_empty() {
            return Err(Error::Validation(
                "consequence target instrument_id must not be empty".into(),
            ));
        }
        let mut seen = BTreeSet::new();
        let mut eligible_indices: Vec<(Date, String, usize)> = Vec::new();
        for id in episode_ids {
            if !seen.insert(id.as_str()) {
                return Err(Error::Validation(format!(
                    "duplicate episode_id '{id}' supplied to apply_consequences"
                )));
            }
            let idx = self
                .breach_history
                .iter()
                .position(|b| b.episode_id == *id)
                .ok_or_else(|| Error::Validation(format!("unknown breach episode '{id}'")))?;
            let breach = &self.breach_history[idx];
            if breach.is_cured()
                || execution_date < breach.breach_date
                || breach.cure_deadline().is_some_and(|d| execution_date <= d)
            {
                continue;
            }
            eligible_indices.push((breach.breach_date, breach.episode_id.clone(), idx));
        }
        eligible_indices.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        for (_, ep_id, idx) in &eligible_indices {
            if let Some(first) = self.breach_history[*idx].consequence_applications.first()
                && first.instrument_id != target_id
            {
                return Err(Error::Validation(format!(
                    "breach '{ep_id}' consequences are already bound to target '{}', cannot apply to '{target_id}'",
                    first.instrument_id
                )));
            }
        }
        let has_pending = eligible_indices.iter().any(|(_, _, idx)| {
            let breach = &self.breach_history[*idx];
            breach.consequence_applications.len() < breach.consequences.len()
        });
        if has_pending
            && let Some(watermark) = self.history_watermark()
            && execution_date < watermark
        {
            return Err(Error::Validation(format!(
                "cannot apply consequences on {execution_date}: precedes history watermark {watermark}"
            )));
        }
        self.check_pending_conflicts(&eligible_indices, &target_id, conflict_policy)?;

        let mut committed = Vec::new();
        let mut applied_max_rate: Option<rust_decimal::Decimal> = None;
        let mut applied_max_sweep: Option<rust_decimal::Decimal> = None;
        let mut applied_max_trap: BTreeMap<Option<String>, rust_decimal::Decimal> = BTreeMap::new();
        let mut applied_earliest_mat: Option<Date> = None;
        for breach in &self.breach_history {
            if breach.is_cured() {
                continue;
            }
            for app in &breach.consequence_applications {
                if app.instrument_id != target_id {
                    continue;
                }
                match &app.consequence {
                    CovenantConsequence::RateIncrease { bp_increase } => {
                        applied_max_rate =
                            Some(applied_max_rate.map_or(*bp_increase, |m| m.max(*bp_increase)));
                    }
                    CovenantConsequence::CashSweep { sweep_fraction } => {
                        applied_max_sweep = Some(
                            applied_max_sweep.map_or(*sweep_fraction, |m| m.max(*sweep_fraction)),
                        );
                    }
                    CovenantConsequence::CashTrap {
                        reserve_id,
                        trap_fraction,
                    } => {
                        let entry = applied_max_trap
                            .entry(reserve_id.clone())
                            .or_insert(*trap_fraction);
                        *entry = (*entry).max(*trap_fraction);
                    }
                    CovenantConsequence::AccelerateMaturity { new_maturity } => {
                        applied_earliest_mat = Some(
                            applied_earliest_mat.map_or(*new_maturity, |m| m.min(*new_maturity)),
                        );
                    }
                    _ => {}
                }
            }
        }
        for (_, ep_id, idx) in eligible_indices {
            let start = self.breach_history[idx].consequence_applications.len();
            let pending = self.breach_history[idx].consequences[start..].to_vec();
            for (offset, consequence) in pending.into_iter().enumerate() {
                let action_index = start + offset;
                if let CovenantConsequence::AccelerateMaturity { new_maturity } = consequence
                    && new_maturity < execution_date
                {
                    return Ok(ConsequenceExecutionReport {
                        committed,
                        failure: Some(ConsequenceFailure {
                            episode_id: ep_id,
                            action_index,
                            instrument_id: target_id,
                            attempted_date: execution_date,
                            consequence,
                            outcome: ConsequenceApplicationOutcome::Failed,
                            reason: format!(
                                "accelerated maturity {new_maturity} precedes execution_date {execution_date}"
                            ),
                        }),
                    });
                }
                let dominated = match &consequence {
                    CovenantConsequence::RateIncrease { bp_increase }
                        if conflict_policy.rate_increase == RateConflictRule::MaxRate =>
                    {
                        applied_max_rate.is_some_and(|m| *bp_increase <= m)
                    }
                    CovenantConsequence::CashSweep { sweep_fraction }
                        if conflict_policy.cash_sweep == SweepConflictRule::MaxFraction =>
                    {
                        applied_max_sweep.is_some_and(|m| *sweep_fraction <= m)
                    }
                    CovenantConsequence::CashTrap {
                        reserve_id,
                        trap_fraction,
                    } if conflict_policy.cash_trap == SweepConflictRule::MaxFraction => {
                        applied_max_trap
                            .get(reserve_id)
                            .is_some_and(|m| *trap_fraction <= *m)
                    }
                    CovenantConsequence::AccelerateMaturity { new_maturity }
                        if conflict_policy.accelerate_maturity
                            == MaturityConflictRule::EarliestDate =>
                    {
                        applied_earliest_mat.is_some_and(|m| *new_maturity >= m)
                    }
                    _ => false,
                };
                if !dominated
                    && let CovenantConsequence::AccelerateMaturity { new_maturity } = consequence
                    && target
                        .current_maturity()
                        .is_some_and(|current| new_maturity >= current)
                {
                    return Ok(ConsequenceExecutionReport {
                        committed,
                        failure: Some(ConsequenceFailure {
                            episode_id: ep_id,
                            action_index,
                            instrument_id: target_id,
                            attempted_date: execution_date,
                            consequence,
                            outcome: ConsequenceApplicationOutcome::Failed,
                            reason: format!(
                                "accelerated maturity {new_maturity} must be earlier than current maturity"
                            ),
                        }),
                    });
                }
                if !dominated {
                    let target_action = match &consequence {
                        CovenantConsequence::RateIncrease { bp_increase }
                            if conflict_policy.rate_increase == RateConflictRule::MaxRate =>
                        {
                            let delta = match applied_max_rate {
                                Some(prev) => bp_increase.checked_sub(prev).ok_or_else(|| {
                                    Error::Computation(
                                        "rate_increase max-rate delta overflowed".into(),
                                    )
                                })?,
                                None => *bp_increase,
                            };
                            CovenantConsequence::RateIncrease { bp_increase: delta }
                        }
                        other => other.clone(),
                    };
                    let mut candidate = target.clone();
                    match candidate.apply_consequence(&target_action, execution_date) {
                        Ok(()) => {
                            *target = candidate;
                        }
                        Err(ConsequenceTargetError::MissingTypedInput(reason)) => {
                            return Ok(ConsequenceExecutionReport {
                                committed,
                                failure: Some(ConsequenceFailure {
                                    episode_id: ep_id,
                                    action_index,
                                    instrument_id: target_id,
                                    attempted_date: execution_date,
                                    consequence,
                                    outcome: ConsequenceApplicationOutcome::DeferredMissingInput,
                                    reason,
                                }),
                            });
                        }
                        Err(ConsequenceTargetError::Failed(reason)) => {
                            return Ok(ConsequenceExecutionReport {
                                committed,
                                failure: Some(ConsequenceFailure {
                                    episode_id: ep_id,
                                    action_index,
                                    instrument_id: target_id,
                                    attempted_date: execution_date,
                                    consequence,
                                    outcome: ConsequenceApplicationOutcome::Failed,
                                    reason,
                                }),
                            });
                        }
                    }
                }
                match &consequence {
                    CovenantConsequence::RateIncrease { bp_increase } => {
                        applied_max_rate =
                            Some(applied_max_rate.map_or(*bp_increase, |m| m.max(*bp_increase)));
                    }
                    CovenantConsequence::CashSweep { sweep_fraction } => {
                        applied_max_sweep = Some(
                            applied_max_sweep.map_or(*sweep_fraction, |m| m.max(*sweep_fraction)),
                        );
                    }
                    CovenantConsequence::CashTrap {
                        reserve_id,
                        trap_fraction,
                    } => {
                        let entry = applied_max_trap
                            .entry(reserve_id.clone())
                            .or_insert(*trap_fraction);
                        *entry = (*entry).max(*trap_fraction);
                    }
                    CovenantConsequence::AccelerateMaturity { new_maturity } => {
                        applied_earliest_mat = Some(
                            applied_earliest_mat.map_or(*new_maturity, |m| m.min(*new_maturity)),
                        );
                    }
                    _ => {}
                }
                let app = ConsequenceApplication {
                    episode_id: ep_id.clone(),
                    action_index,
                    instrument_id: target_id.clone(),
                    applied_date: execution_date,
                    consequence,
                    outcome: ConsequenceApplicationOutcome::Applied,
                };
                self.breach_history[idx]
                    .consequence_applications
                    .push(app.clone());
                committed.push(app);
            }
        }
        Ok(ConsequenceExecutionReport {
            committed,
            failure: None,
        })
    }

    fn check_pending_conflicts(
        &self,
        eligible: &[(Date, String, usize)],
        target_id: &str,
        policy: ConsequenceConflictPolicy,
    ) -> Result<()> {
        let mut rate_count = 0usize;
        let mut sweep_count = 0usize;
        let mut accel_count = 0usize;
        let mut trap_counts: BTreeMap<Option<&str>, usize> = BTreeMap::new();
        fn count_consequence<'a>(
            consequence: &'a CovenantConsequence,
            rate_count: &mut usize,
            sweep_count: &mut usize,
            accel_count: &mut usize,
            trap_counts: &mut BTreeMap<Option<&'a str>, usize>,
        ) {
            match consequence {
                CovenantConsequence::RateIncrease { .. } => *rate_count += 1,
                CovenantConsequence::CashSweep { .. } => *sweep_count += 1,
                CovenantConsequence::CashTrap { reserve_id, .. } => {
                    *trap_counts.entry(reserve_id.as_deref()).or_insert(0) += 1;
                }
                CovenantConsequence::AccelerateMaturity { .. } => *accel_count += 1,
                _ => {}
            }
        }
        for breach in &self.breach_history {
            if breach.is_cured() {
                continue;
            }
            for app in &breach.consequence_applications {
                if app.instrument_id == target_id {
                    count_consequence(
                        &app.consequence,
                        &mut rate_count,
                        &mut sweep_count,
                        &mut accel_count,
                        &mut trap_counts,
                    );
                }
            }
        }
        for (_, _, idx) in eligible {
            let breach = &self.breach_history[*idx];
            let start = breach.consequence_applications.len();
            for consequence in &breach.consequences[start..] {
                count_consequence(
                    consequence,
                    &mut rate_count,
                    &mut sweep_count,
                    &mut accel_count,
                    &mut trap_counts,
                );
            }
        }
        if policy.rate_increase == RateConflictRule::RejectConflict && rate_count > 1 {
            return Err(Error::Validation(
                "conflicting rate_increase consequences rejected by conflict_policy".into(),
            ));
        }
        if policy.cash_sweep == SweepConflictRule::RejectConflict && sweep_count > 1 {
            return Err(Error::Validation(
                "conflicting cash_sweep consequences rejected by conflict_policy".into(),
            ));
        }
        if policy.cash_trap == SweepConflictRule::RejectConflict
            && trap_counts.values().any(|&c| c > 1)
        {
            return Err(Error::Validation(
                "conflicting cash_trap consequences for the same reserve rejected by conflict_policy".into(),
            ));
        }
        if policy.accelerate_maturity == MaturityConflictRule::RejectConflict && accel_count > 1 {
            return Err(Error::Validation(
                "conflicting accelerate_maturity consequences rejected by conflict_policy".into(),
            ));
        }
        Ok(())
    }

    /// Evaluate every applicable covenant in `scope` on `test_date` (read-only).
    ///
    /// Gate order: `Inactive -> Full Waiver -> Springing Trigger -> Assessment`.
    /// Missing required inputs produce `CovenantOutcome::Incomplete` rather than
    /// aborting sibling tests. Invalid supplied values return [`Error::Validation`].
    ///
    /// # Arguments
    ///
    /// * `context` - Typed metric source providing observation values.
    /// * `test_date` - Date selecting windows, waivers, schedules, and cure context.
    /// * `scope` - Explicit `Maintenance` or `Incurrence` testing scope.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for invalid engine terms or invalid metric values.
    pub fn evaluate(
        &self,
        context: &dyn CovenantMetricSource,
        test_date: Date,
        scope: CovenantScope,
    ) -> Result<IndexMap<String, CovenantReport>> {
        self.validate()?;
        let specs: Vec<_> = self
            .applicable_specs(test_date)
            .iter()
            .filter(|spec| spec.covenant.scope == scope)
            .collect();
        self.evaluate_specs(specs.into_iter(), context, test_date, None)
    }

    pub(crate) fn evaluate_specs<'a>(
        &self,
        specs: impl Iterator<Item = &'a CovenantSpec>,
        context: &dyn CovenantMetricSource,
        test_date: Date,
        is_actual: Option<bool>,
    ) -> Result<IndexMap<String, CovenantReport>> {
        let mut reports = IndexMap::new();
        for spec in specs {
            let report = self.assess_spec_at(spec, context, test_date, is_actual)?;
            reports.insert(spec.covenant.label.clone(), report);
        }
        Ok(reports)
    }

    pub(crate) fn assess_spec_at(
        &self,
        spec: &CovenantSpec,
        context: &dyn CovenantMetricSource,
        test_date: Date,
        is_actual: Option<bool>,
    ) -> Result<CovenantReport> {
        let cid = spec.covenant.label.as_str();
        let meta = self.config.as_ref().map(|_| results_meta());
        let source_id = self.source_id.clone();
        let cure_status = self.report_cure_status(cid, spec.covenant.scope, test_date);
        let base_report = |outcome, description: String, details: Option<String>| CovenantReport {
            covenant_id: cid.to_owned(),
            covenant_type: description,
            as_of: test_date,
            scope: spec.covenant.scope,
            outcome,
            is_actual,
            actual_value: None,
            threshold: None,
            threshold_source: None,
            headroom: None,
            headroom_raw: None,
            headroom_overflow: None,
            indeterminate_reason: None,
            missing_metric: None,
            cure_status: cure_status.clone(),
            applied_rounding: None,
            source_id: source_id.clone(),
            meta: meta.clone(),
            details,
        };

        if !spec.covenant.is_active {
            return Ok(base_report(
                CovenantOutcome::Inactive,
                spec.covenant.description(),
                Some("Covenant inactive".into()),
            ));
        }
        if self
            .active_waiver(cid, test_date)
            .is_some_and(|w| w.amended_threshold.is_none())
        {
            return Ok(base_report(
                CovenantOutcome::Waived,
                spec.covenant.description(),
                Some("Waived by lender agreement".into()),
            ));
        }
        if let Some(condition) = &spec.covenant.springing_condition {
            let trigger_val = match context.get_metric(&condition.metric_id) {
                Ok(v) => v,
                Err(Error::Input(InputError::NotFound { id })) => {
                    let mut report = base_report(
                        CovenantOutcome::Incomplete,
                        spec.covenant.description(),
                        Some(format!("Missing springing trigger metric '{id}'")),
                    );
                    report.missing_metric = Some(id);
                    return Ok(report);
                }
                Err(err) => return Err(err),
            };
            validate_metric(condition.metric_id.as_str(), trigger_val)?;
            if !springing_condition_met(trigger_val, condition.test)? {
                return Ok(base_report(
                    CovenantOutcome::Untriggered,
                    spec.covenant.description(),
                    Some("Springing condition not met".into()),
                ));
            }
        }

        let Some((threshold, threshold_source)) =
            self.effective_threshold_with_source(spec, test_date)
        else {
            return Ok(base_report(
                CovenantOutcome::RequiresExternalAssessment,
                spec.covenant.description(),
                Some("Requires external assessment".into()),
            ));
        };
        let description = spec.covenant.description_with_threshold(Some(threshold));
        let Some(metric_id) = &spec.metric_id else {
            return Err(Error::Validation(format!(
                "numeric covenant '{cid}' requires an explicit metric_id"
            )));
        };
        let raw_value = match context.get_metric(metric_id) {
            Ok(v) => v,
            Err(Error::Input(InputError::NotFound { id })) => {
                let mut report = base_report(
                    CovenantOutcome::Incomplete,
                    description,
                    Some(format!("Missing metric '{id}'")),
                );
                report.threshold = Some(threshold);
                report.threshold_source = Some(threshold_source);
                report.missing_metric = Some(id);
                return Ok(report);
            }
            Err(err) => return Err(err),
        };
        validate_metric(metric_id.as_str(), raw_value)?;
        let denominator = match &spec.denominator_metric_id {
            Some(denom_id) => {
                let value = match context.get_metric(denom_id) {
                    Ok(v) => v,
                    Err(Error::Input(InputError::NotFound { id })) => {
                        let mut report = base_report(
                            CovenantOutcome::Incomplete,
                            description,
                            Some(format!("Missing denominator metric '{id}'")),
                        );
                        report.threshold = Some(threshold);
                        report.threshold_source = Some(threshold_source);
                        report.missing_metric = Some(id);
                        return Ok(report);
                    }
                    Err(err) => return Err(err),
                };
                validate_metric(denom_id.as_str(), value)?;
                Some(value)
            }
            None => None,
        };

        let eval = evaluate_numeric(spec, raw_value, denominator, threshold, threshold_source)?;
        let mut report = base_report(eval.outcome, description, eval.detail);
        report.actual_value = eval.actual_value;
        report.threshold = eval.threshold;
        report.threshold_source = eval.threshold_source;
        report.headroom = eval.headroom;
        report.headroom_raw = eval.headroom_raw;
        report.headroom_overflow = eval.headroom_overflow;
        report.indeterminate_reason = eval.indeterminate_reason;
        report.applied_rounding = eval
            .indeterminate_reason
            .is_none()
            .then_some(spec.covenant.comparison_rounding)
            .flatten();
        Ok(report)
    }

    /// Assess an explicitly selected set of tests without updating breach history.
    ///
    /// # Arguments
    ///
    /// * `context` - Source of typed observations.
    /// * `test_date` - Date selecting applicable terms, waivers, and schedules.
    /// * `scope` - Elected maintenance or incurrence testing scope.
    /// * `selected` - Non-empty distinct covenant instance keys from the engine.
    ///
    /// # Errors
    ///
    /// Rejects invalid terms, unknown/duplicate keys, or invalid observations.
    pub fn assess_selected(
        &self,
        context: &dyn CovenantMetricSource,
        test_date: Date,
        scope: CovenantScope,
        selected: &[String],
    ) -> Result<Vec<CovenantAssessment>> {
        self.validate()?;
        let mut distinct = BTreeSet::new();
        if selected.is_empty() || selected.iter().any(|key| !distinct.insert(key)) {
            return Err(Error::Validation(
                "Covenant assessment requires distinct selected test identities".into(),
            ));
        }
        let effective = self.applicable_specs(test_date);
        let known: BTreeSet<&str> = self
            .specs
            .iter()
            .chain(self.windows.iter().flat_map(|w| w.covenants.iter()))
            .filter(|s| s.covenant.scope == scope)
            .map(|s| s.covenant.label.as_str())
            .collect();
        selected
            .iter()
            .map(|key| {
                if !known.contains(key.as_str()) {
                    return Err(Error::Validation(format!(
                        "Unknown selected covenant '{key}' in the elected scope"
                    )));
                }
                let terms = effective
                    .iter()
                    .find(|s| s.covenant.scope == scope && s.covenant.label == *key);
                let Some(terms) = terms else {
                    return Ok(CovenantAssessment {
                        covenant_id: key.clone(),
                        outcome: CovenantOutcome::Inactive,
                        terms: None,
                        effective_threshold: None,
                        threshold_source: None,
                        report: None,
                        missing_metric: None,
                    });
                };
                let report = self.assess_spec_at(terms, context, test_date, None)?;
                Ok(CovenantAssessment {
                    covenant_id: key.clone(),
                    outcome: report.outcome,
                    terms: Some(terms.clone()),
                    effective_threshold: report.threshold,
                    threshold_source: report.threshold_source,
                    missing_metric: report.missing_metric.clone(),
                    report: Some(report),
                })
            })
            .collect()
    }

    /// Evaluate covenants in `tracking` scope and atomically update breach history.
    ///
    /// Identical replays are idempotent no-ops. Conflicting repeats and new
    /// backdated mutations return validation errors without mutating state.
    /// Numerical cure checks the captured breach threshold (not later waivers or
    /// amendments) within the captured inclusive cure deadline.
    ///
    /// # Arguments
    ///
    /// * `context` - Typed metric source providing observations.
    /// * `test_date` - Calendar test date.
    /// * `tracking` - `Maintenance` or `Incurrence(IncurrenceAction)` evidence.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on invalid terms/inputs, conflicting replay,
    /// backdated mutation, cure-deadline overflow, or failed staged validation.
    pub fn evaluate_and_track(
        &mut self,
        context: &dyn CovenantMetricSource,
        test_date: Date,
        tracking: TrackingScope,
    ) -> Result<IndexMap<String, CovenantReport>> {
        self.validate()?;
        if let Some(action) = tracking.action() {
            action.validate()?;
            if action.occurrence_date > test_date {
                return Err(Error::Validation(format!(
                    "incurrence action '{}' occurrence_date {} exceeds test_date {test_date}",
                    action.action_id, action.occurrence_date
                )));
            }
        }
        let scope = tracking.covenant_scope();
        let specs: Vec<_> = self
            .applicable_specs(test_date)
            .iter()
            .filter(|spec| spec.covenant.scope == scope)
            .collect();
        let reports = self.evaluate_specs(specs.iter().copied(), context, test_date, None)?;
        let snapshots = snapshot_reports(&reports);

        if let Some(existing) = self
            .tracking_log
            .iter()
            .find(|r| r.test_date == test_date && r.tracking == tracking)
        {
            if existing.snapshots == snapshots {
                return Ok(reports);
            }
            return Err(Error::Validation(format!(
                "conflicting replay for {scope:?} tracking on {test_date}"
            )));
        }
        if let Some(action) = tracking.action()
            && self.tracking_log.iter().any(|r| {
                r.tracking
                    .action()
                    .is_some_and(|a| a.action_id == action.action_id)
            })
        {
            return Err(Error::Validation(format!(
                "incurrence action '{}' already recorded with different date",
                action.action_id
            )));
        }
        if let Some(watermark) = self.history_watermark()
            && test_date < watermark
        {
            return Err(Error::Validation(format!(
                "cannot evaluate_and_track on {test_date}: precedes history watermark {watermark}"
            )));
        }

        let mut staged = self.clone();
        for spec in specs {
            let cid = &spec.covenant.label;
            let report = &reports[cid];
            if report.outcome == CovenantOutcome::Breached {
                let action_id = tracking.action().map(|a| a.action_id.as_str());
                let already_open = match scope {
                    CovenantScope::Maintenance => staged
                        .find_active_maint_breach_idx(cid, test_date)
                        .is_some(),
                    CovenantScope::Incurrence => false,
                };
                if already_open {
                    continue;
                }
                if scope == CovenantScope::Maintenance
                    && staged.breach_history.iter().any(|b| {
                        b.scope == scope && b.covenant_id == *cid && b.breach_date == test_date
                    })
                {
                    return Err(Error::Validation(format!(
                        "conflicting breach for covenant '{cid}' on {test_date}: a cured episode already exists on that date"
                    )));
                }
                let cure_rule = match spec.covenant.cure_period_days {
                    None => CureRule::NoCurePeriod,
                    Some(days) => {
                        let deadline = test_date
                            .checked_add(time::Duration::days(i64::from(days)))
                            .ok_or_else(|| {
                                Error::Validation(
                                    "cure deadline exceeds supported date range".into(),
                                )
                            })?;
                        CureRule::NumericalRecovery {
                            cure_period_days: days,
                            deadline,
                        }
                    }
                };
                let episode_id = make_episode_id(cid, scope, test_date, action_id);
                staged.breach_history.push(CovenantBreach {
                    episode_id,
                    covenant_id: cid.clone(),
                    scope,
                    action_id: action_id.map(str::to_owned),
                    covenant_type: report.covenant_type.clone(),
                    bound_kind: spec.covenant.covenant_type.bound_kind(),
                    breach_date: test_date,
                    actual_value: report.actual_value,
                    threshold: report.threshold,
                    threshold_source: report.threshold_source,
                    indeterminate_reason: report.indeterminate_reason,
                    applied_rounding: spec.covenant.comparison_rounding,
                    cure_rule,
                    cure: None,
                    consequences: spec.covenant.consequences.clone(),
                    consequence_applications: Vec::new(),
                });
            } else if scope == CovenantScope::Maintenance
                && report.outcome == CovenantOutcome::Passed
                && let Some(actual) = report.actual_value
                && let Some(idx) = staged.find_active_maint_breach_idx(cid, test_date)
            {
                let breach = &staged.breach_history[idx];
                if let CureRule::NumericalRecovery { deadline, .. } = breach.cure_rule
                    && test_date <= deadline
                    && let (Some(bound), Some(captured_thr)) = (breach.bound_kind, breach.threshold)
                    && actual.same_domain(&captured_thr)
                {
                    let (cmp_actual, cmp_thr) =
                        apply_comparison_rounding(actual, captured_thr, breach.applied_rounding)?;
                    if satisfies_bound(bound, cmp_actual, cmp_thr)? {
                        staged.breach_history[idx].cure = Some(CureRecord {
                            cured_date: test_date,
                            basis: CureBasis::NumericalRecovery,
                            observed_value: Some(actual),
                            evidence: format!(
                                "Numerical recovery against captured threshold {captured_thr}"
                            ),
                        });
                    }
                }
            }
        }
        staged.tracking_log.push(TrackingRecord {
            test_date,
            tracking,
            snapshots,
        });
        staged.validate()?;
        self.breach_history = staged.breach_history;
        self.tracking_log = staged.tracking_log;
        Ok(reports)
    }

    pub(crate) fn applicable_specs(&self, test_date: Date) -> &[CovenantSpec] {
        for window in &self.windows {
            if test_date >= window.start && test_date <= window.end {
                return &window.covenants;
            }
        }
        &self.specs
    }

    pub(crate) fn effective_threshold_with_source(
        &self,
        spec: &CovenantSpec,
        date: Date,
    ) -> Option<(CovenantValue, ThresholdSource)> {
        if let Some(amended) = self
            .active_waiver(&spec.covenant.label, date)
            .and_then(|w| w.amended_threshold)
        {
            return Some((amended, ThresholdSource::Amendment));
        }
        if let Some(scheduled) = spec
            .threshold_schedule
            .as_ref()
            .and_then(|s| s.threshold_for(date))
        {
            return Some((scheduled, ThresholdSource::Schedule));
        }
        spec.covenant
            .covenant_type
            .get_threshold()
            .map(|static_thr| (static_thr, ThresholdSource::Static))
    }

    pub(crate) fn active_waiver(&self, covenant_id: &str, as_of: Date) -> Option<&CovenantWaiver> {
        self.waivers.iter().find(|w| {
            w.covenant_id == covenant_id
                && w.effective_date <= as_of
                && w.expiry_date.is_none_or(|exp| as_of <= exp)
        })
    }

    fn find_active_maint_breach_idx(&self, cid: &str, as_of: Date) -> Option<usize> {
        self.breach_history
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.scope == CovenantScope::Maintenance
                    && b.covenant_id == cid
                    && !b.is_cured()
                    && b.breach_date <= as_of
            })
            .max_by_key(|(_, b)| b.breach_date)
            .map(|(idx, _)| idx)
    }

    fn report_cure_status(
        &self,
        cid: &str,
        scope: CovenantScope,
        as_of: Date,
    ) -> Option<ReportCureStatus> {
        if scope != CovenantScope::Maintenance {
            return None;
        }
        let idx = self.find_active_maint_breach_idx(cid, as_of)?;
        let breach = &self.breach_history[idx];
        let cure_deadline = breach.cure_deadline();
        Some(ReportCureStatus {
            episode_id: breach.episode_id.clone(),
            breach_date: breach.breach_date,
            cure_deadline,
            in_cure_period: cure_deadline.is_some_and(|d| as_of <= d),
        })
    }
}

fn validate_spec_set(specs: &[CovenantSpec]) -> Result<()> {
    let mut keys = BTreeSet::new();
    for spec in specs {
        spec.validate()?;
        if !keys.insert(&spec.covenant.label) {
            return Err(Error::Validation(format!(
                "duplicate covenant instance key '{}'",
                spec.covenant.label
            )));
        }
    }
    Ok(())
}

fn snapshot_reports(reports: &IndexMap<String, CovenantReport>) -> Vec<TrackedCovenantSnapshot> {
    reports
        .values()
        .map(|r| TrackedCovenantSnapshot {
            covenant_id: r.covenant_id.clone(),
            outcome: r.outcome,
            actual_value: r.actual_value,
            threshold: r.threshold,
            threshold_source: r.threshold_source,
            indeterminate_reason: r.indeterminate_reason,
            missing_metric: r.missing_metric.clone(),
        })
        .collect()
}
