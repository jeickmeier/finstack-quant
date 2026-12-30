//! Retrospective checks of binary event forecasts and capacity-limited review policies.
//!
//! Calibration and ranking answer different questions. See Basel Committee,
//! *Studies on the Validation of Internal Rating Systems* (2005), WP 14.
//! The probability scores use the binary Brier loss and natural logarithms.

use crate::check_workspace;
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result, dates::Date, math::summation::neumaier_sum, wire::DateWire,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Frozen forecasts of one event definition, evaluated through a calendar cutoff.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventEvaluationSpec {
    /// Inclusive date when outcomes must be mature and available.
    #[schemars(with = "DateWire")]
    pub as_of: Date,
    /// Positive limit per queue on each decision date, shared across segments.
    /// A pending or censored review occupies a slot even when excluded from scoring.
    pub capacity: u32,
    /// Shared, nonempty name of the event being predicted, such as default.
    pub outcome: String,
    /// Nonempty list of forecasts, at most one per entity and decision
    /// date. Preserve source order for the returned allocation records.
    pub rows: Vec<EventObservation>,
}

/// A dated binary forecast, policy information and subsequent observation.
/// Each decision is a separate trial, even for a previously evaluated entity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventObservation {
    /// Stable entity identifier. This breaks ranking ties in ascending lexical order.
    pub entity: String,
    /// Date when the probability, flags, grade and group labels were frozen.
    #[schemars(with = "DateWire")]
    pub decision: Date,
    /// Inclusive last date in the forecast window, strictly after the decision.
    #[schemars(with = "DateWire")]
    pub maturity: Date,
    /// Last training observation date, when applicable. Must precede the decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<DateWire>")]
    pub trained_through: Option<Date>,
    /// Nonblank segment known at the decision. Review capacity is shared
    /// across segments, so each segment's results use the overall ranking.
    pub segment: String,
    /// Nonblank vintage label known at decision time, used to group scores.
    pub vintage: String,
    /// Optional nonblank incumbent grade known at decision time. An
    /// ungraded trial remains eligible for overall, segment and vintage scores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<String>,
    /// Forecast event probability as a fraction in the closed interval [0, 1].
    pub probability: f64,
    /// Original policy signal before any override.
    pub policy_flag: bool,
    /// Optional replacement for `policy_flag` in the override queue only.
    /// Omit to carry forward the original policy flag in that queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_flag: Option<bool>,
    /// Nonblank contemporaneous rationale required exactly when an override is supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_reason: Option<String>,
    /// First event in (decision, maturity]. An absent event means no event
    /// only once a complete, uncensored outcome window is available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<DateWire>")]
    pub event_date: Option<Date>,
    /// Earliest date the label was available, defaulting to maturity. Must
    /// be on or after the event, or on or after maturity for a negative label.
    /// Even an early event is held out until the whole window matures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<DateWire>")]
    pub outcome_available: Option<Date>,
    /// Set to true when observation ended before the window was resolved.
    /// Censored trials cannot carry an event date or enter the scores.
    /// Defaults to false.
    #[serde(default)]
    pub censored: bool,
}

/// Review outcomes among scored trials, with no capacity reassignment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewMetrics {
    /// Reviews with a mature, observed outcome.
    pub reviewed: usize,
    /// Reviews followed by the target event.
    pub hits: usize,
    /// Reviews with no event during the observation window.
    pub false_alerts: usize,
    /// Events among entities outside this queue.
    pub missed: usize,
    /// Hits divided by reviews, absent without reviews.
    pub precision: Option<f64>,
    /// Hits divided by events, absent without events.
    pub recall: Option<f64>,
    /// Mean calendar days from decision to event among hits, absent without hits.
    pub mean_lead_days: Option<f64>,
}

/// Calibration, discrimination and review counts on the same mature sample.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventMetrics {
    /// Number of mature, available and uncensored entity decisions.
    pub count: usize,
    /// Number of scored decisions followed by an event in their own window.
    pub observed: usize,
    /// Expected event count, the sum of forecast probabilities.
    pub expected: f64,
    /// Realized fraction, absent on an empty sample.
    pub observed_rate: Option<f64>,
    /// Mean forecast probability, absent on an empty sample.
    pub mean_probability: Option<f64>,
    /// Realized over expected event count, absent with zero expected events.
    pub observed_to_expected: Option<f64>,
    /// Mean squared probability error, absent on an empty sample.
    pub brier: Option<f64>,
    /// Mean negative log likelihood in nats. Absent on an empty sample or
    /// when a realized outcome had zero assigned probability (infinite loss).
    pub log_loss: Option<f64>,
    /// Number of observations with infinite log loss. Probabilities are never clipped.
    pub impossible: usize,
    /// ROC area with half credit for equal scores. Absent unless both classes occur.
    pub auc: Option<f64>,
    /// Highest predicted probabilities up to the per-date limit.
    pub model: ReviewMetrics,
    /// Original policy flags up to the per-date limit.
    pub policy: ReviewMetrics,
    /// Policy flags after documented overrides, at the same limit.
    pub overridden: ReviewMetrics,
    /// Number of evaluated rows with an override instruction.
    pub overrides: usize,
}

/// One decision's allocation and scoring status, indexed to the source row.
/// All selection flags are false for future decisions. Pending and censored
/// decisions retain the flags assigned before the outcome was examined.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventDecision {
    /// Zero-based index into the original observations before queue ranking.
    pub row: usize,
    /// Ranked within the daily limit by probability, breaking ties by entity.
    pub model: bool,
    /// Originally flagged and within capacity in lexical entity order.
    pub policy: bool,
    /// Flagged after any override and within the independently filled review limit.
    pub overridden: bool,
    /// Calendar days to a realized event, only for scored events.
    pub lead_days: Option<u32>,
    /// Reason for exclusion from scoring: future, pending or censored.
    /// Absent for a mature observed outcome.
    pub exclusion: Option<String>,
}

/// Probability evaluation and comparison of frozen review decisions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventEvaluation {
    /// Inclusive date used to check window maturity and label availability.
    #[schemars(with = "DateWire")]
    pub as_of: Date,
    /// Event definition supplied by the caller.
    pub outcome: String,
    /// Review limit applied independently on each decision date.
    pub capacity: u32,
    /// Combined statistics for all scored decisions.
    pub overall: EventMetrics,
    /// Statistics by segment for scored decisions.
    pub segments: BTreeMap<String, EventMetrics>,
    /// Statistics by vintage for scored decisions.
    pub vintages: BTreeMap<String, EventMetrics>,
    /// Statistics by incumbent grade for scored decisions with a grade.
    pub grades: BTreeMap<String, EventMetrics>,
    /// Allocation and exclusion status in input order, including pending rows.
    pub decisions: Vec<EventDecision>,
}

fn validate(spec: &EventEvaluationSpec) -> Result<()> {
    if spec.rows.is_empty() || spec.capacity == 0 || spec.outcome.trim().is_empty() {
        return Err(Error::Validation(
            "event evaluation requires forecasts, a named outcome and positive capacity".into(),
        ));
    }
    // Bound row indices, decisions, temporary sort buffers and three maps
    // of group-level results before allocating. Each row can form its own group.
    let bytes = spec.rows.iter().fold(spec.outcome.len(), |size, row| {
        size.saturating_add(2048)
            .saturating_add(row.segment.len())
            .saturating_add(row.vintage.len())
            .saturating_add(row.grade.as_deref().map_or(0, str::len))
    });
    check_workspace(bytes.div_ceil(size_of::<f64>()))?;
    let mut keys = BTreeSet::new();
    for (i, row) in spec.rows.iter().enumerate() {
        let invalid = |message: &str| Error::Validation(format!("event row {i}: {message}"));
        if [
            row.entity.as_str(),
            row.segment.as_str(),
            row.vintage.as_str(),
        ]
        .into_iter()
        .chain(row.grade.as_deref())
        .any(|name| name.trim().is_empty())
        {
            return Err(invalid(
                "entity, segment, vintage and supplied grade must be nonblank",
            ));
        }
        if !keys.insert((row.decision, &row.entity)) {
            return Err(invalid("duplicate entity and decision date"));
        }
        if !(0.0..=1.0).contains(&row.probability) {
            return Err(invalid("probability must be finite and in [0, 1]"));
        }
        if row.maturity <= row.decision || row.trained_through.is_some_and(|d| d >= row.decision) {
            return Err(invalid(
                "training must precede the decision and maturity must follow it",
            ));
        }
        if row
            .event_date
            .is_some_and(|d| d <= row.decision || d > row.maturity || row.censored)
        {
            return Err(invalid(
                "events require an uncensored date in (decision, maturity]",
            ));
        }
        if row
            .outcome_available
            .is_some_and(|d| d < row.event_date.unwrap_or(row.maturity))
        {
            return Err(invalid(
                "outcome release precedes the event or completion of a negative outcome",
            ));
        }
        match (row.override_flag, row.override_reason.as_deref()) {
            (None, None) => {}
            (Some(_), Some(reason)) if !reason.trim().is_empty() => {}
            _ => return Err(invalid("each override needs a flag and a nonblank reason")),
        }
    }
    Ok(())
}

// Rank all forecasts available at a decision, before looking at outcomes.
// Filtering for maturity first would give a future-dependent queue.
fn allocate(spec: &EventEvaluationSpec) -> Vec<EventDecision> {
    let mut by_day = BTreeMap::<Date, Vec<usize>>::new();
    let mut decisions = Vec::with_capacity(spec.rows.len());
    for (row, obs) in spec.rows.iter().enumerate() {
        let exclusion = if obs.decision > spec.as_of {
            Some("future")
        } else {
            by_day.entry(obs.decision).or_default().push(row);
            if obs.maturity > spec.as_of || obs.outcome_available.is_some_and(|d| d > spec.as_of) {
                Some("pending")
            } else if obs.censored {
                Some("censored")
            } else {
                None
            }
        };
        let lead_days = if exclusion.is_none() {
            obs.event_date
                .map(|date| (date - obs.decision).whole_days() as u32)
        } else {
            None
        };
        decisions.push(EventDecision {
            row,
            model: false,
            policy: false,
            overridden: false,
            lead_days,
            exclusion: exclusion.map(str::to_owned),
        });
    }
    let capacity = spec.capacity as usize;
    for rows in by_day.values_mut() {
        rows.sort_unstable_by_key(|&i| &spec.rows[i].entity);
        for &i in rows
            .iter()
            .filter(|&&i| spec.rows[i].policy_flag)
            .take(capacity)
        {
            decisions[i].policy = true;
        }
        for &i in rows
            .iter()
            .filter(|&&i| {
                let obs = &spec.rows[i];
                obs.override_flag.unwrap_or(obs.policy_flag)
            })
            .take(capacity)
        {
            decisions[i].overridden = true;
        }
        // Stable sort keeps the same entity ordering for probability ties.
        rows.sort_by(|&a, &b| {
            (spec.rows[b].probability + 0.0).total_cmp(&(spec.rows[a].probability + 0.0))
        });
        for &i in rows.iter().take(capacity) {
            decisions[i].model = true;
        }
    }
    decisions
}

fn ratio(value: f64, n: usize) -> Option<f64> {
    (n > 0).then(|| value / n as f64)
}

fn review(
    rows: &[usize],
    decisions: &[EventDecision],
    observed: usize,
    selected: fn(&EventDecision) -> bool,
) -> ReviewMetrics {
    let mut reviewed = 0;
    let mut hits = 0;
    let mut lead = 0_u64;
    for &i in rows {
        let decision = &decisions[i];
        if selected(decision) {
            reviewed += 1;
            if let Some(days) = decision.lead_days {
                hits += 1;
                lead += u64::from(days);
            }
        }
    }
    ReviewMetrics {
        reviewed,
        hits,
        missed: observed - hits,
        false_alerts: reviewed - hits,
        precision: ratio(hits as f64, reviewed),
        recall: ratio(hits as f64, observed),
        mean_lead_days: ratio(lead as f64, hits),
    }
}

// Mann–Whitney concordance: assign one point for a strictly lower negative
// score and half a point for a tie. Count doubled points in integers.
pub(crate) fn binary_auc(
    rows: &[usize],
    observed: usize,
    probability: impl Fn(usize) -> f64,
    event: impl Fn(usize) -> bool,
) -> Option<f64> {
    if observed == 0 || observed == rows.len() {
        return None;
    }
    let Ok(ranked) = finstack_quant_core::math::stats::RankedOrder::from_indexed(
        rows.iter()
            .enumerate()
            .map(|(pos, &r)| (pos, probability(r))),
    ) else {
        return None;
    };
    let entries = ranked.entries();
    let mut below = 0_u64;
    let mut twice = 0_u64;
    for group in ranked.tie_groups() {
        let events = entries[group.start..group.end]
            .iter()
            .filter(|&&(pos, _)| event(rows[pos]))
            .count() as u64;
        let negatives = (group.end - group.start) as u64 - events;
        twice += events * (2 * below + negatives);
        below += negatives;
    }
    Some(twice as f64 / (2.0 * observed as f64 * below as f64))
}

fn summarize(
    rows: &[usize],
    spec: &EventEvaluationSpec,
    decisions: &[EventDecision],
) -> Result<EventMetrics> {
    let count = rows.len();
    let observations = || rows.iter().map(|&i| &spec.rows[i]);
    let observed = observations()
        .filter(|row| row.event_date.is_some())
        .count();
    let expected = neumaier_sum(observations().map(|row| row.probability))?;
    let observed_to_expected = (expected > 0.0).then(|| observed as f64 / expected);
    if observed_to_expected.is_some_and(|value| !value.is_finite()) {
        return Err(Error::Computation(
            "observed to expected ratio exceeds finite range".into(),
        ));
    }
    let brier = neumaier_sum(observations().map(|row| {
        let residual = row.probability - f64::from(row.event_date.is_some());
        residual * residual
    }))?;
    let impossible = observations()
        .filter(|row| {
            if row.event_date.is_some() {
                row.probability <= 0.0
            } else {
                row.probability >= 1.0
            }
        })
        .count();
    let log_loss = if impossible == 0 && count > 0 {
        Some(
            neumaier_sum(observations().map(|row| {
                if row.event_date.is_some() {
                    -elementary::log(row.probability)
                } else {
                    -elementary::log1p(-row.probability)
                }
            }))? / count as f64,
        )
    } else {
        None
    };
    Ok(EventMetrics {
        count,
        observed,
        expected,
        observed_to_expected,
        observed_rate: ratio(observed as f64, count),
        mean_probability: ratio(expected, count),
        brier: ratio(brier, count),
        log_loss,
        impossible,
        auc: binary_auc(
            rows,
            observed,
            |i| spec.rows[i].probability,
            |i| spec.rows[i].event_date.is_some(),
        ),
        model: review(rows, decisions, observed, |d| d.model),
        policy: review(rows, decisions, observed, |d| d.policy),
        overridden: review(rows, decisions, observed, |d| d.overridden),
        overrides: observations()
            .filter(|row| row.override_flag.is_some())
            .count(),
    })
}

/// Evaluate frozen probabilities and compare review queues on matured outcomes.
///
/// Each date has one common capacity across all groups. The model takes the
/// highest probabilities, breaking ties by entity code. Policy queues take
/// flagged entities in the same lexical order without filling unflagged slots.
/// Each queue includes pending decisions before outcomes are filtered. Group
/// reports reuse these selections. All summaries weight entity decisions equally.
///
/// # References
///
/// Basel Committee on Banking Supervision (2005), [Studies on the Validation of Internal Rating Systems](https://www.bis.org/publications/studies-validation-internal-rating-systems-revised).
/// The daily capacity, lexical ties and override queues are application conventions.
///
/// # Arguments
///
/// * `spec` - An [`crate::EventEvaluationSpec`] for one named binary outcome.
///   Supply at least one [`crate::EventObservation`] with a distinct entity
///   and decision date pair, a probability in [0, 1] and the policy flags
///   known at decision time. The event window excludes the decision and
///   includes maturity. Set positive `capacity` per queue per day across all
///   groups. Only uncensored rows with maturity and release on or before
///   `as_of` contribute to scores, even when an event occurred earlier.
///
/// # Returns
///
/// A decision record per input row and equally weighted scores over mature,
/// released, uncensored rows. Group maps contain only labels seen among
/// scored rows. An empty scoring sample still returns all allocations and
/// an overall count of zero.
///
/// # Errors
///
/// Invalid dates, probabilities, labels, overrides, duplicate keys, empty inputs,
/// excessive workspace or zero capacity are validation errors. Unrepresentable
/// arithmetic returns a computation error.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::dates::Date;
/// use finstack_quant_econ::{EventEvaluationSpec, EventObservation, evaluate_events};
///
/// let decision = Date::from_ordinal_date(2025, 1)?;
/// let maturity = Date::from_ordinal_date(2025, 91)?;
/// let fit = evaluate_events(&EventEvaluationSpec {
///     as_of: decision, outcome: "default".into(), capacity: 1,
///     rows: vec![EventObservation {
///         entity: "A".into(), decision, maturity, trained_through: None,
///         segment: "retail".into(), vintage: "2024".into(), grade: None,
///         probability: 0.08, policy_flag: false, override_flag: None,
///         override_reason: None, event_date: None, outcome_available: None,
///         censored: false,
///     }],
/// })?;
/// assert!(fit.decisions[0].model);
/// assert_eq!(fit.decisions[0].exclusion.as_deref(), Some("pending"));
/// assert_eq!(fit.overall.count, 0);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn evaluate_events(spec: &EventEvaluationSpec) -> Result<EventEvaluation> {
    validate(spec)?;
    let decisions = allocate(spec);
    let rows: Vec<_> = decisions
        .iter()
        .filter(|d| d.exclusion.is_none())
        .map(|d| d.row)
        .collect();
    let group = |label: fn(&EventObservation) -> Option<&str>| {
        let mut groups = BTreeMap::<&str, Vec<usize>>::new();
        for &i in &rows {
            if let Some(name) = label(&spec.rows[i]) {
                groups.entry(name).or_default().push(i);
            }
        }
        groups
            .into_iter()
            .map(|(name, members)| Ok((name.to_owned(), summarize(&members, spec, &decisions)?)))
            .collect::<Result<BTreeMap<_, _>>>()
    };
    Ok(EventEvaluation {
        as_of: spec.as_of,
        outcome: spec.outcome.clone(),
        capacity: spec.capacity,
        overall: summarize(&rows, spec, &decisions)?,
        segments: group(|r| Some(&r.segment))?,
        vintages: group(|r| Some(&r.vintage))?,
        grades: group(|r| r.grade.as_deref())?,
        decisions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::evaluation::event_example;

    fn close(a: Option<f64>, b: f64) {
        assert!(
            a.is_some_and(|x| (x - b).abs() < 1e-12),
            "{a:?} differs from {b}"
        );
    }

    #[test]
    fn group_labels_are_exact_json_keys() {
        let mut spec = event_example().unwrap();
        let labels = ["__proto__", "constructor", "toString", "東京"];
        spec.rows = labels
            .map(|label| EventObservation {
                entity: label.into(),
                segment: label.into(),
                vintage: label.into(),
                grade: Some(label.into()),
                ..spec.rows[0].clone()
            })
            .into();
        let result = evaluate_events(&spec).unwrap();
        let json = serde_json::to_value(&result).unwrap();
        for key in ["segments", "vintages", "grades"] {
            assert_eq!(json[key].as_object().unwrap().len(), labels.len());
            for label in labels {
                assert_eq!(json[key][label]["observed"], 1);
            }
        }
    }

    #[test]
    fn scores_and_review_workloads_use_the_same_book() {
        let mut spec = event_example().unwrap();
        spec.rows[0].grade = Some("CCC".into());
        spec.rows[1].grade = Some("BBB".into());
        spec.rows[1].segment = "other".into();
        spec.rows[1].vintage = "2024Q4".into();
        spec.rows[0].override_flag = Some(true);
        spec.rows[0].override_reason = Some("Escalation approved".into());
        let fit = evaluate_events(&spec).unwrap();
        let all = &fit.overall;
        assert_eq!((all.count, all.observed, all.overrides), (2, 1, 1));
        close(all.observed_to_expected, 1.);
        close(all.brier, 0.04);
        close(all.log_loss, 0.2231435513142097);
        close(all.auc, 1.);
        close(all.model.precision, 1.);
        close(all.model.recall, 1.);
        close(all.model.mean_lead_days, 10.);
        assert_eq!((all.policy.missed, all.policy.false_alerts), (1, 1));
        assert_eq!(all.overridden, all.model);
        assert_eq!(fit.segments["other"].auc, None);
        assert_eq!(fit.grades["BBB"].model.recall, None);
        assert_eq!(fit.vintages["2024Q4"].model.reviewed, 0);
        assert_eq!(fit.grades["CCC"].model.hits, 1);
        assert_eq!(fit.segments["trade"].policy.precision, None);
        assert_eq!(fit.grades["CCC"].auc, None);
    }

    #[test]
    fn ranking_precedes_maturity_and_outcomes_never_reassign_capacity() {
        let mut spec = event_example().unwrap();
        spec.rows[0].outcome_available = spec.as_of.next_day();
        let early = evaluate_events(&spec).unwrap();
        assert_eq!(early.overall.count, 1);
        assert_eq!(early.overall.model.reviewed, 0);
        assert!(early.decisions[0].model);
        assert_eq!(early.decisions[0].exclusion.as_deref(), Some("pending"));
        assert_eq!(early.decisions[0].lead_days, None);
        spec.as_of = spec.as_of.next_day().unwrap();
        let late = evaluate_events(&spec).unwrap();
        assert_eq!(late.overall.model.hits, 1);
        assert_eq!(early.decisions[1], late.decisions[1]);
        spec.as_of = spec.rows[0].event_date.unwrap();
        let immature = evaluate_events(&spec).unwrap();
        assert_eq!(immature.overall.count, 0);
        assert_eq!(immature.overall.brier, None);
        assert_eq!(immature.overall.log_loss, None);
        assert_eq!(immature.overall.auc, None);
        spec.as_of = spec.rows[0].decision.previous_day().unwrap();
        let future = evaluate_events(&spec).unwrap();
        assert!(
            future
                .decisions
                .iter()
                .all(|d| !d.model && !d.policy && d.exclusion.as_deref() == Some("future"))
        );
    }

    #[test]
    fn discrimination_credits_ties_and_daily_capacity_breaks_ties_by_entity() {
        let mut spec = event_example().unwrap();
        spec.rows[1].probability = 0.8;
        spec.rows.reverse();
        let tied = evaluate_events(&spec).unwrap();
        close(tied.overall.auc, 0.5);
        assert!(tied.decisions[1].model);
        let mut third = spec.rows[0].clone();
        third.decision = third.decision.previous_day().unwrap();
        third.probability = 0.3;
        spec.rows.push(third);
        let with_earlier = evaluate_events(&spec).unwrap();
        close(with_earlier.overall.auc, 0.75);
        assert_eq!(with_earlier.overall.model.reviewed, 2);
        spec.rows[2].censored = true;
        let censored = evaluate_events(&spec).unwrap();
        assert_eq!(censored.decisions[2].exclusion.as_deref(), Some("censored"));
        assert_eq!(censored.overall, tied.overall);
    }

    #[test]
    fn rare_non_event_preserves_the_log_loss_below_unit_spacing() {
        // A certain event and a non-event at p=1e-17. The mean negative
        // log likelihood rounds to 5e-18 (120-digit decimal reference).
        let mut spec = event_example().unwrap();
        spec.rows[0].probability = 1.0;
        spec.rows[1].probability = 1e-17;
        let result = evaluate_events(&spec).unwrap();
        assert_eq!(result.overall.log_loss, Some(5e-18));
    }

    #[test]
    fn certain_forecasts_have_exact_scores_or_explicit_infinite_loss() {
        let mut spec = event_example().unwrap();
        spec.rows[0].probability = 1.;
        spec.rows[1].probability = 0.;
        let perfect = evaluate_events(&spec).unwrap().overall;
        close(perfect.brier, 0.);
        close(perfect.log_loss, 0.);
        spec.rows[0].probability = 0.;
        spec.rows[1].probability = 1.;
        let wrong = evaluate_events(&spec).unwrap().overall;
        close(wrong.brier, 1.);
        close(wrong.auc, 0.);
        assert_eq!(wrong.impossible, 2);
        assert_eq!(wrong.log_loss, None);
        spec.rows[1].probability = -0.;
        let zero = evaluate_events(&spec).unwrap().overall;
        assert_eq!(zero.observed_to_expected, None);
        close(zero.auc, 0.5);
    }

    #[test]
    fn rejects_invalid_probabilities_dates_overrides_and_duplicate_decisions() {
        let reject = |change: fn(&mut EventEvaluationSpec)| {
            let mut spec = event_example().unwrap();
            change(&mut spec);
            assert!(matches!(evaluate_events(&spec), Err(Error::Validation(_))));
        };
        reject(|s| s.capacity = 0);
        reject(|s| s.rows[0].probability = f64::NAN);
        reject(|s| s.rows[0].probability = 1.1);
        reject(|s| s.rows[0].probability = -0.01);
        reject(|s| s.rows[0].trained_through = Some(s.rows[0].decision));
        reject(|s| s.rows[0].event_date = Some(s.rows[0].decision));
        reject(|s| s.rows[0].event_date = s.as_of.next_day());
        reject(|s| s.rows[1].outcome_available = s.as_of.previous_day());
        reject(|s| s.rows[0].override_flag = Some(true));
        reject(|s| s.rows[1].override_reason = Some("unpaired".into()));
        reject(|s| s.rows[0].censored = true);
        reject(|s| s.rows[0].segment = " ".into());
        reject(|s| s.rows.push(s.rows[0].clone()));
    }

    #[test]
    fn wire_dates_round_trip_and_unknown_fields_are_rejected() {
        let spec = event_example().unwrap();
        let mut value = serde_json::to_value(&spec).unwrap();
        assert_eq!(value["as_of"], "2025-01-31");
        assert_eq!(
            serde_json::from_value::<EventEvaluationSpec>(value.clone()).unwrap(),
            spec
        );
        value["rows"][0]["extra"] = true.into();
        assert!(serde_json::from_value::<EventEvaluationSpec>(value).is_err());
    }
}
