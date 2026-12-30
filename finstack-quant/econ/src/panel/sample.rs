//! Point-in-time panel selection and exact-period changes.
//!
//! Release dates and period ends use separate daily cutoffs. Shift operations
//! use period ordinals only after selecting one release per eligible key,
//! preserving both missing dates and explicit nulls.

use crate::{check_names, check_workspace};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// One complete release of all columns for a single entity and period.
/// A null in a revision explicitly replaces the previous value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SampleRow {
    /// Stable source identifier unique across the supplied releases.
    pub id: String,
    /// Entity identifier matched exactly against the frozen peer list.
    pub entity: String,
    /// Signed period ordinal. Adjacent periods differ by one, including across years.
    pub period: i32,
    /// Last day covered, in whole days since 1970-01-01. Keep it fixed across
    /// revisions and strictly increasing with period within each entity.
    pub period_end: i32,
    /// First day on which this release is observable, in whole days since 1970-01-01.
    pub available: i32,
    /// Revision number, strictly increasing by release day for this entity-period.
    pub revision: u32,
    /// One finite observation or explicit null per named column, in declared units.
    pub values: Vec<Option<f64>>,
}

/// Point-in-time data window, fixed membership and transformations.
///
/// Provide at least one labelled column. The two cutoffs can differ when
/// release dates lag period ends or a budget precedes its target period. Lag
/// and lead distances count periods, including gaps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SampleSpec {
    /// Unique, nonblank names in input and output column order.
    pub names: Vec<String>,
    /// One nonblank unit label per column, such as USD, shares or decimal.
    pub units: Vec<String>,
    /// Explicit nonempty, duplicate-free membership, including any focal entity.
    pub peers: Vec<String>,
    /// Latest admissible period end in whole days since 1970-01-01, inclusive.
    pub data_cutoff: i32,
    /// Latest admissible release date in whole days since 1970-01-01, inclusive.
    pub as_of: i32,
    /// Positive number of periods back for both lags and differences.
    pub lag: u32,
    /// Positive shift in calendar periods. Leads use only rows visible at
    /// `as_of`, including observations that postdate the row being shifted.
    pub lead: u32,
    /// One or more releases in any order. Every row is validated, including
    /// releases outside the peer set or after either cutoff.
    pub rows: Vec<SampleRow>,
}

/// Row exclusion or cell-level unavailability in a dated sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SampleReason {
    /// The entity is outside the supplied cohort.
    OutsidePeers,
    /// The period ends after the data cutoff.
    AfterDataCutoff,
    /// The selected fiscal period would exceed the forecast origin.
    AfterOrigin,
    /// The release was unavailable as of the decision day.
    NotReleased,
    /// A later release was eligible for the same entity and period.
    Superseded,
    /// No selected row exists at the exact target period within this entity.
    MissingPeriod,
    /// The target row exists but this column is explicitly null.
    MissingValue,
    /// A difference cannot be calculated because the current cell is null.
    MissingCurrent,
}

/// One input release left out of a dated sample.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SampleExclusion {
    /// Zero-based index of the release in the input rows.
    pub source_row: usize,
    /// Stable release identifier copied from the excluded input row.
    pub id: String,
    /// Why the release is not in the sample.
    pub reason: SampleReason,
}

/// Selected vintage, audit trail and exact-period transformations.
/// All matrices are indexed by selected row, then by column.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    /// Column labels in the order supplied.
    pub names: Vec<String>,
    /// Units of the primary cells, lags, leads and differences.
    pub units: Vec<String>,
    /// Frozen cohort in caller order, including entities with no eligible row.
    pub peers: Vec<String>,
    /// Inclusive data cutoff, in whole days since 1970-01-01.
    pub data_cutoff: i32,
    /// Inclusive release cutoff, in whole days since 1970-01-01.
    pub as_of: i32,
    /// Periods back for lags and changes.
    pub lag: u32,
    /// Distance in period ordinals used for every lead lookup.
    pub lead: u32,
    /// Latest eligible releases sorted by entity string then numeric period.
    pub rows: Vec<SampleRow>,
    /// Zero-based input index of each selected row.
    pub source_rows: Vec<usize>,
    /// Zero-based selected position of each input row, or null for exclusions.
    pub positions: Vec<Option<usize>>,
    /// Input releases left out of the sample, in input order, each with its
    /// source identifier and reason.
    pub exclusions: Vec<SampleExclusion>,
    /// True for observed primary cells, including genuine zero values.
    pub present: Vec<Vec<bool>>,
    /// Values at the exact period t − lag, within the same entity.
    pub lags: Vec<Vec<Option<f64>>>,
    /// Values at the exact period t + lead, within the same entity.
    pub leads: Vec<Vec<Option<f64>>>,
    /// Current minus lagged value in the original column units.
    pub differences: Vec<Vec<Option<f64>>>,
    /// Null where the lag is present, otherwise the reason it is unavailable.
    pub lag_reasons: Vec<Vec<Option<SampleReason>>>,
    /// Null where the lead is present, otherwise the reason it is unavailable.
    pub lead_reasons: Vec<Vec<Option<SampleReason>>>,
    /// Missing current value takes precedence over the missing lag reason.
    pub difference_reasons: Vec<Vec<Option<SampleReason>>>,
}

/// Freeze the latest visible release and compute within-entity period shifts.
///
/// Eligibility tests run in peer, period-end and release-day order. A later
/// eligible release supersedes the entire earlier row. An absent period stays
/// absent. No cell is carried forward or replaced from another vintage. Leads
/// use only data visible at the supplied decision day and can postdate the
/// individual observation. A historical forecast needs its own decision day.
/// Use separate samples for series on different release schedules. A budget
/// can be released before the end of its target period.
///
/// # Arguments
///
/// * `spec` - [`crate::SampleSpec`] defines the peer set and one release archive
///   in a common column order and frequency. Use integer period ordinals for the
///   positive lag and lead distances. Give the inclusive period-end and release
///   cutoffs independently as days since 1970-01-01. Include revision rows in
///   full, using explicit nulls where the release lacks values.
///
/// # Returns
///
/// The latest eligible rows sorted by entity and period, possibly empty. Use
/// `source_rows` to recover input indices and `positions` for the reverse
/// lookup. Missing shifts and changes remain null with cell-level reasons,
/// separate from whole-release exclusions.
///
/// # Errors
///
/// Rejects malformed dimensions, names, membership, dates, revisions, source
/// identifiers, nonfinite observations or excessive workspace. Two releases
/// of one entity-period on the same day have ambiguous intraday order and
/// are rejected. Returns a computation error for an unrepresentable change.
///
/// # References
///
/// - Croushore and Stark (2001). [A real-time data set for
///   macroeconomists](https://doi.org/10.1016/S0304-4076(01)00072-0). The vintage
///   principle motivates separating publication days from reference periods.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{SampleRow, SampleSpec, sample};
///
/// let sample = sample(&SampleSpec {
///     names: vec!["sales".into()],
///     units: vec!["USD".into()],
///     peers: vec!["A".into()],
///     data_cutoff: 30, as_of: 35, lag: 1, lead: 1,
///     rows: vec![SampleRow {
///         id: "first".into(), entity: "A".into(), period: 1,
///         period_end: 30, available: 35, revision: 1,
///         values: vec![Some(80.)],
///     }],
/// })?;
/// assert_eq!(sample.source_rows, [0]);
/// assert_eq!(sample.lags[0], [None]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn sample(spec: &SampleSpec) -> Result<Sample> {
    sample_through(spec, i32::MAX)
}

pub(crate) fn sample_through(spec: &SampleSpec, origin: i32) -> Result<Sample> {
    let peers = validate(spec)?;
    let mut order: Vec<_> = (0..spec.rows.len()).collect();
    order.sort_unstable_by_key(|&i| {
        let row = &spec.rows[i];
        (row.entity.as_str(), row.period, row.available)
    });
    let mut reasons = vec![None; order.len()];
    let mut source_rows: Vec<usize> = Vec::new();
    let mut previous: Option<&SampleRow> = None;
    for i in order {
        let row = &spec.rows[i];
        if let Some(prior) = previous.filter(|r| r.entity == row.entity) {
            validate_order(prior, row)?;
        }
        previous = Some(row);
        reasons[i] = if !peers.contains(row.entity.as_str()) {
            Some(SampleReason::OutsidePeers)
        } else if row.period > origin {
            Some(SampleReason::AfterOrigin)
        } else if row.period_end > spec.data_cutoff {
            Some(SampleReason::AfterDataCutoff)
        } else if row.available > spec.as_of {
            Some(SampleReason::NotReleased)
        } else {
            if let Some(&old) = source_rows.last() {
                let prior = &spec.rows[old];
                if prior.entity == row.entity && prior.period == row.period {
                    reasons[old] = Some(SampleReason::Superseded);
                    source_rows.pop();
                }
            }
            source_rows.push(i);
            None
        };
    }

    let n = source_rows.len();
    let mut positions = vec![None; spec.rows.len()];
    let mut rows = Vec::with_capacity(n);
    for (position, &i) in source_rows.iter().enumerate() {
        positions[i] = Some(position);
        rows.push(spec.rows[i].clone());
    }
    let exclusions = reasons
        .into_iter()
        .enumerate()
        .filter_map(|(source_row, reason)| {
            reason.map(|reason| SampleExclusion {
                source_row,
                id: spec.rows[source_row].id.clone(),
                reason,
            })
        })
        .collect();
    let mut result = Sample {
        names: spec.names.clone(),
        units: spec.units.clone(),
        peers: spec.peers.clone(),
        data_cutoff: spec.data_cutoff,
        as_of: spec.as_of,
        lag: spec.lag,
        lead: spec.lead,
        rows,
        source_rows,
        positions,
        exclusions,
        present: Vec::with_capacity(n),
        lags: Vec::with_capacity(n),
        leads: Vec::with_capacity(n),
        differences: Vec::with_capacity(n),
        lag_reasons: Vec::with_capacity(n),
        lead_reasons: Vec::with_capacity(n),
        difference_reasons: Vec::with_capacity(n),
    };
    result.transform()?;
    Ok(result)
}

fn validate(spec: &SampleSpec) -> Result<BTreeSet<&str>> {
    let k = spec.names.len();
    if k == 0 || spec.rows.is_empty() || spec.lag == 0 || spec.lead == 0 {
        return Err(Error::Validation(
            "Sample requires named columns, input rows and positive lag and lead distances".into(),
        ));
    }
    // Bound the row maps, ordered indices, nullable cells and shift results.
    let row_cost = 64_usize.saturating_add(k.saturating_mul(12));
    check_workspace(
        spec.rows
            .len()
            .saturating_mul(row_cost)
            .saturating_add(spec.peers.len().saturating_mul(8)),
    )?;
    check_names(&spec.names, false)?;
    if spec.units.len() != k || spec.units.iter().any(|u| u.trim().is_empty()) {
        return Err(Error::Validation(
            "Sample needs one nonblank unit per column".into(),
        ));
    }
    let peers: BTreeSet<_> = spec.peers.iter().map(String::as_str).collect();
    if peers.is_empty()
        || peers.len() != spec.peers.len()
        || peers.iter().any(|s| s.trim().is_empty())
    {
        return Err(Error::Validation(
            "Sample peers must be nonempty, nonblank and unique".into(),
        ));
    }
    let mut ids = BTreeSet::new();
    for (i, row) in spec.rows.iter().enumerate() {
        if row.id.trim().is_empty() || row.entity.trim().is_empty() || !ids.insert(&row.id) {
            return Err(Error::Validation(format!(
                "Sample row {i} requires a nonblank entity and unique nonblank source id"
            )));
        }
        if row.values.len() != k || row.values.iter().flatten().any(|v| !v.is_finite()) {
            return Err(Error::Validation(format!(
                "Sample row {i} requires {k} finite or null cells"
            )));
        }
    }
    Ok(peers)
}

fn validate_order(prior: &SampleRow, row: &SampleRow) -> Result<()> {
    if prior.period == row.period {
        if prior.period_end != row.period_end
            || prior.available == row.available
            || prior.revision >= row.revision
        {
            return Err(Error::Validation(format!(
                "Revisions for {} period {} require the same period end, distinct release days and increasing revision numbers",
                row.entity, row.period
            )));
        }
    } else if prior.period_end >= row.period_end {
        return Err(Error::Validation(format!(
            "Period ends for {} must increase in period order",
            row.entity
        )));
    }
    Ok(())
}

use crate::series::correlogram::exact_period_pairs;

fn shifted(target: Option<&SampleRow>, column: usize) -> (Option<f64>, Option<SampleReason>) {
    match target {
        None => (None, Some(SampleReason::MissingPeriod)),
        Some(row) => match row.values[column] {
            None => (None, Some(SampleReason::MissingValue)),
            value => (value, None),
        },
    }
}

impl Sample {
    fn transform(&mut self) -> Result<()> {
        let n = self.rows.len();
        let mut lag_partner: Vec<Option<usize>> = vec![None; n];
        let mut lead_partner: Vec<Option<usize>> = vec![None; n];

        let mut start = 0;
        while start < n {
            let entity = self.rows[start].entity.as_str();
            let mut end = start + 1;
            while end < n && self.rows[end].entity == entity {
                end += 1;
            }
            let periods: Vec<i64> = self.rows[start..end]
                .iter()
                .map(|row| i64::from(row.period))
                .collect();
            for (later, earlier) in exact_period_pairs(&periods, u64::from(self.lag)) {
                lag_partner[start + later] = Some(start + earlier);
            }
            for (later, earlier) in exact_period_pairs(&periods, u64::from(self.lead)) {
                lead_partner[start + earlier] = Some(start + later);
            }
            start = end;
        }

        for (idx, row) in self.rows.iter().enumerate() {
            let prior = lag_partner[idx].map(|p| &self.rows[p]);
            let next = lead_partner[idx].map(|p| &self.rows[p]);
            let k = self.names.len();
            let mut lags = Vec::with_capacity(k);
            let mut leads = Vec::with_capacity(k);
            let mut differences = Vec::with_capacity(k);
            let mut lag_reasons = Vec::with_capacity(k);
            let mut lead_reasons = Vec::with_capacity(k);
            let mut difference_reasons = Vec::with_capacity(k);
            for (j, &current) in row.values.iter().enumerate() {
                let (lag, lag_reason) = shifted(prior, j);
                let (lead, lead_reason) = shifted(next, j);
                let difference = current.zip(lag).map(|(now, before)| now - before);
                if difference.is_some_and(|v| !v.is_finite()) {
                    return Err(Error::Computation(format!(
                        "Sample difference out of range for row {} column {}",
                        row.id, self.names[j]
                    )));
                }
                lags.push(lag);
                leads.push(lead);
                differences.push(difference);
                lag_reasons.push(lag_reason);
                lead_reasons.push(lead_reason);
                difference_reasons.push(if current.is_none() {
                    Some(SampleReason::MissingCurrent)
                } else {
                    lag_reason
                });
            }
            self.present
                .push(row.values.iter().map(Option::is_some).collect());
            self.lags.push(lags);
            self.leads.push(leads);
            self.differences.push(differences);
            self.lag_reasons.push(lag_reasons);
            self.lead_reasons.push(lead_reasons);
            self.difference_reasons.push(difference_reasons);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Sample, SampleReason, SampleRow, SampleSpec, sample};
    use crate::schema::causal::sample_example;
    use finstack_quant_core::Error;

    #[test]
    fn selection_uses_both_inclusive_cutoffs_and_preserves_input_provenance() {
        let mut spec = sample_example();
        let original = sample(&spec).expect("first report");
        assert_eq!(original.source_rows, [1, 0]);
        assert_eq!(original.positions, [Some(1), Some(0)]);
        assert_eq!(original.lags, [vec![None], vec![Some(10.)]]);
        assert_eq!(original.leads, [vec![Some(12.)], vec![None]]);
        assert_eq!(original.differences, [vec![None], vec![Some(2.)]]);

        spec.rows.push(SampleRow {
            id: "restatement".into(),
            available: 33,
            revision: 2,
            values: vec![Some(8.)],
            ..spec.rows[1].clone()
        });
        spec.rows.push(SampleRow {
            id: "future".into(),
            period: 3,
            period_end: 45,
            available: 30,
            ..spec.rows[0].clone()
        });
        spec.rows.push(SampleRow {
            id: "other".into(),
            entity: "B".into(),
            ..spec.rows[1].clone()
        });
        let replay = sample(&spec).expect("as-of replay");
        assert_eq!(replay.rows, original.rows);
        assert_eq!(replay.differences, original.differences);
        assert_eq!(replay.leads, original.leads);
        assert_eq!(
            replay
                .exclusions
                .iter()
                .map(|e| (e.source_row, e.reason))
                .collect::<Vec<_>>(),
            [
                (2, SampleReason::NotReleased),
                (3, SampleReason::AfterDataCutoff),
                (4, SampleReason::OutsidePeers)
            ]
        );
        spec.as_of = 33;
        let updated = sample(&spec).expect("revised report");
        assert_eq!(updated.source_rows, [2, 0]);
        assert_eq!(updated.positions, [Some(1), None, Some(0), None, None]);
        assert_eq!(updated.exclusions[0].source_row, 1);
        assert_eq!(updated.exclusions[0].reason, SampleReason::Superseded);
        assert_eq!(updated.rows[0].id, "restatement");
        assert_eq!(updated.differences[1], [Some(4.)]);
        spec.rows.reverse();
        let reordered = sample(&spec).expect("input permutation");
        assert_eq!(reordered.rows, updated.rows);
        assert_eq!(reordered.source_rows, [2, 4]);
        assert_eq!(reordered.differences, updated.differences);
    }

    #[test]
    fn null_revisions_keep_the_row_without_recovering_older_cells() {
        let mut spec = sample_example();
        spec.names.push("margin".into());
        spec.units.push("decimal".into());
        spec.rows[0].values.push(Some(0.25));
        spec.rows[1].values.push(Some(0.125));
        spec.rows.push(SampleRow {
            id: "corrected".into(),
            available: 29,
            revision: 2,
            values: vec![None, Some(0.)],
            ..spec.rows[1].clone()
        });
        let result = sample(&spec).expect("explicit withdrawal");
        assert_eq!(result.units, ["USD", "decimal"]);
        assert_eq!(result.present, [vec![false, true], vec![true, true]]);
        assert_eq!(result.lags[1], [None, Some(0.)]);
        assert_eq!(
            result.lag_reasons[1],
            [Some(SampleReason::MissingValue), None]
        );
        assert_eq!(result.differences[1], [None, Some(0.25)]);
        assert_eq!(
            result.difference_reasons[0][0],
            Some(SampleReason::MissingCurrent)
        );
        assert_eq!(
            result.difference_reasons[1][0],
            Some(SampleReason::MissingValue)
        );
        let wire = serde_json::to_value(&result).expect("serialize");
        assert_eq!(wire["lag_reasons"][1][0], "missing_value");
        assert_eq!(
            serde_json::from_value::<Sample>(wire).expect("deserialize"),
            result
        );
    }

    #[test]
    fn period_gaps_and_peer_boundaries_are_never_compressed() {
        let mut spec = sample_example();
        spec.peers = vec!["B".into(), "A".into(), "C".into()];
        spec.rows[0].period = 3;
        spec.rows.push(SampleRow {
            id: "b2".into(),
            entity: "B".into(),
            period: 2,
            ..spec.rows[0].clone()
        });
        let short = sample(&spec).expect("two entities");
        assert_eq!(short.peers, spec.peers);
        assert_eq!(short.source_rows, [1, 0, 2]);
        assert_eq!(short.lags, vec![vec![None]; 3]);
        assert_eq!(short.leads, vec![vec![None]; 3]);
        assert_eq!(short.lag_reasons[1][0], Some(SampleReason::MissingPeriod));
        spec.lag = 2;
        let exact = sample(&spec).expect("two-period comparison");
        assert_eq!(exact.differences[1], [Some(2.)]);
        assert_eq!(exact.leads[0], [None]);
        assert_eq!(exact.differences[2], [None]);
        spec.as_of = 0;
        let empty = sample(&spec).expect("no data available yet");
        assert!(empty.rows.is_empty());
        assert_eq!(empty.positions, [None; 3]);
        assert!(
            empty
                .exclusions
                .iter()
                .all(|e| e.reason == SampleReason::NotReleased)
        );
        assert_eq!(empty.exclusions.len(), 3);
    }

    #[test]
    fn extreme_period_ordinals_do_not_wrap_across_the_calendar() {
        let mut spec = sample_example();
        spec.rows[0].period = i32::MAX;
        spec.rows[1].period = i32::MIN;
        let ordinary = sample(&spec).expect("unit steps");
        assert_eq!(ordinary.lags[0], [None]);
        assert_eq!(ordinary.leads[1], [None]);
        spec.lag = u32::MAX;
        spec.lead = u32::MAX;
        let wide = sample(&spec).expect("full signed span");
        assert_eq!(wide.lags[1], [Some(10.)]);
        assert_eq!(wide.leads[0], [Some(12.)]);
        spec.rows[0].values[0] = Some(f64::MAX);
        spec.rows[1].values[0] = Some(-f64::MAX);
        assert!(matches!(sample(&spec), Err(Error::Computation(_))));
    }

    #[test]
    fn ambiguous_revisions_and_invalid_values_fail_even_for_excluded_rows() {
        let mut spec = sample_example();
        for (day, revision, end) in [(16, 2, 15), (17, 1, 15), (14, 2, 15), (17, 2, 16)] {
            spec.rows.push(SampleRow {
                id: "bad".into(),
                available: day,
                revision,
                period_end: end,
                ..spec.rows[1].clone()
            });
            assert!(matches!(sample(&spec), Err(Error::Validation(_))));
            spec.rows.pop();
        }
        spec.rows[0].entity = "outside".into();
        spec.rows[0].values[0] = Some(f64::NAN);
        assert!(sample(&spec).is_err());
        spec.rows[0].values.clear();
        assert!(sample(&spec).is_err());
    }

    #[test]
    fn schema_dimensions_and_identity_are_strict() {
        let example = serde_json::to_value(sample_example()).expect("sample spec");
        let mut malformed = example.clone();
        malformed["rows"][0]["available"] = 31.5.into();
        assert!(serde_json::from_value::<SampleSpec>(malformed).is_err());
        let mut unknown = example;
        unknown["rows"][0]["extra"] = true.into();
        assert!(serde_json::from_value::<SampleSpec>(unknown).is_err());
        let mut spec = sample_example();
        spec.rows[0].id = "r1".into();
        assert!(sample(&spec).is_err());
        spec.rows[0].id = "r2".into();
        spec.rows[0].period_end = 14;
        assert!(sample(&spec).is_err());
        let mut spec = sample_example();
        spec.peers.push("A".into());
        assert!(sample(&spec).is_err());
        spec.peers.clear();
        assert!(sample(&spec).is_err());
        let mut spec = sample_example();
        spec.units.clear();
        assert!(sample(&spec).is_err());
        spec.units.push(" ".into());
        assert!(sample(&spec).is_err());
        assert!(
            sample(&SampleSpec {
                lag: 0,
                ..sample_example()
            })
            .is_err()
        );
        assert!(
            sample(&SampleSpec {
                lead: 0,
                ..sample_example()
            })
            .is_err()
        );
    }

    #[test]
    fn calendar_lag_preserves_missing_period_and_missing_value_reasons() {
        let mut spec = sample_example();
        spec.rows = vec![
            SampleRow {
                id: "t1".into(),
                entity: "A".into(),
                period: 1,
                available: 1,
                revision: 1,
                period_end: 1,
                values: vec![Some(10.0)],
            },
            SampleRow {
                id: "t2".into(),
                entity: "A".into(),
                period: 2,
                available: 2,
                revision: 1,
                period_end: 2,
                values: vec![None],
            },
            SampleRow {
                id: "t3".into(),
                entity: "A".into(),
                period: 3,
                available: 3,
                revision: 1,
                period_end: 3,
                values: vec![Some(20.0)],
            },
        ];
        spec.as_of = 10;
        let fitted = sample(&spec).expect("sample");
        assert_eq!(fitted.lags, vec![vec![None], vec![Some(10.0)], vec![None]]);
        assert_eq!(
            fitted.lag_reasons,
            vec![
                vec![Some(SampleReason::MissingPeriod)],
                vec![None],
                vec![Some(SampleReason::MissingValue)],
            ]
        );
    }

    #[test]
    fn exact_period_lags_match_the_shared_five_date_corpus() {
        #[derive(serde::Deserialize)]
        struct Case {
            id: String,
            lag: u32,
            periods: Vec<i32>,
            ids: Vec<String>,
            values: Vec<Option<f64>>,
            calendar: Vec<Option<f64>>,
            reasons: Vec<Option<SampleReason>>,
        }
        let cases: Vec<Case> = serde_json::from_str(include_str!(
            "../../../test-utils/data/five_period_lags.json"
        ))
        .expect("five-period corpus");
        let mut seen = std::collections::BTreeSet::new();
        for case in cases {
            assert!(seen.insert(case.id.clone()));
            assert_eq!(case.ids.len(), case.periods.len());
            assert_eq!(case.ids.len(), case.values.len());
            let rows = case
                .periods
                .iter()
                .zip(&case.ids)
                .zip(&case.values)
                .map(|((&period, id), &value)| SampleRow {
                    id: id.clone(),
                    entity: "A".into(),
                    period,
                    available: period,
                    revision: 1,
                    period_end: period,
                    values: vec![value],
                })
                .collect();
            let actual = sample(&SampleSpec {
                names: vec!["x".into()],
                units: vec!["USD".into()],
                peers: vec!["A".into()],
                data_cutoff: 10,
                as_of: 10,
                lag: case.lag,
                lead: 1,
                rows,
            })
            .expect("sample exact periods");
            assert!(
                actual.rows.iter().map(|row| &row.id).eq(&case.ids),
                "{}",
                case.id
            );
            assert!(
                actual.lags.iter().map(|r| r[0]).eq(case.calendar),
                "{}",
                case.id
            );
            assert!(
                actual.lag_reasons.iter().map(|r| r[0]).eq(case.reasons),
                "{}",
                case.id
            );
        }
        assert_eq!(seen.len(), 484);
    }
}
