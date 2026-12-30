//! Equal-issuer loss comparisons and moving-block inference across fiscal dates.
//!
//! Mean losses weight issuers equally after averaging within issuer.
//! Distribution summaries pool observations. A resampled date moves all
//! issuers together, so inference needs compatible calendars and support.

use crate::{
    ForecastBootstrap, ForecastEvaluationSpec, ForecastIntervalScore, ForecastLoss, ForecastMatch,
    ForecastPoint, ForecastQuantileScore,
    evaluation::scoring::{ReportingDepth, Variation, distribution, mean_checked, pinball},
};
use finstack_quant_core::{
    Error, Result,
    math::{elementary, random::Pcg64Rng, stats::quantile_sorted, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Descriptive distribution checks and equal-issuer accuracy on one comparable cohort.
///
/// Per-model interval and quantile checks pool observations. Pairwise
/// comparisons first average within issuer and then give issuers equal
/// weight. Quantile support may differ from point support.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastCohort {
    /// Measure shared by the matched issuers.
    pub target: String,
    /// Target units on the shared reporting basis.
    pub unit: String,
    /// Path label keeping scenario and baseline results separate.
    pub scenario: String,
    /// Comparable issuer group supplied on the schedule.
    pub cohort: String,
    /// Recurring update slot on the fiscal calendar.
    pub slot: String,
    /// Target fiscal period minus decision period.
    pub horizon: u32,
    /// Whether the estimate followed period close and preceded publication.
    pub post_close: bool,
    /// Distinct issuers on the matched point sample.
    pub issuers: usize,
    /// Distinct physical origin closing dates on the matched point sample.
    pub dates: usize,
    /// Number of matched issuer-period observations on common point support.
    pub matched: usize,
    /// Per-model quantile checks pooled over observations where supplied.
    pub quantiles: BTreeMap<String, Vec<ForecastQuantileScore>>,
    /// Per-model central interval checks pooled over valid intervals.
    pub intervals: BTreeMap<String, ForecastIntervalScore>,
    /// Number of crossed predictions per model, excluded from interval scoring.
    pub crossings: BTreeMap<String, usize>,
    /// Point comparisons followed by quantile comparisons on shared support at each level.
    pub comparisons: Vec<ForecastBlockComparison>,
}

/// Equal-issuer mean losses and an optional paired 95% moving-block percentile interval.
///
/// Negative differences favor the first model. Missing bounds can mean
/// either that no bootstrap was requested or that support was inadequate.
/// Only the latter sets `unavailable`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastBlockComparison {
    /// Earlier model in the evaluation order.
    pub first: String,
    /// Later model in the evaluation order.
    pub second: String,
    /// Quantile probability for pinball loss, absent for the selected point loss.
    pub level: Option<f64>,
    /// Distinct issuers scored at this level.
    pub issuers: usize,
    /// Number of distinct physical origin closing dates contributing to this comparison.
    pub dates: usize,
    /// Issuer-period observations common to the models supplying this level.
    pub count: usize,
    /// Mean of the first model's issuer-specific mean losses, in loss units.
    pub first_loss: f64,
    /// Mean of the second model's issuer-specific mean losses, in loss units.
    pub second_loss: f64,
    /// Equal-issuer average paired loss difference, negative when the first model wins.
    pub mean_difference: f64,
    /// Lower 2.5th percentile of resampled differences when supported.
    pub lower: Option<f64>,
    /// Upper 97.5th percentile of resampled differences when supported.
    pub upper: Option<f64>,
    /// Reason a requested interval is unavailable, absent on success or without a request.
    pub unavailable: Option<String>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Group<'a> {
    target: &'a str,
    unit: &'a str,
    scenario: &'a str,
    cohort: &'a str,
    slot: &'a str,
    horizon: u32,
    post_close: bool,
}

struct Observation<'a> {
    issuer: &'a str,
    origin: i32,
    actual: f64,
    points: Vec<&'a ForecastPoint>,
    origin_end: i32,
    period: i32,
    period_end: i32,
}

pub(crate) fn cohorts(
    spec: &ForecastEvaluationSpec,
    rows: &[ForecastMatch],
) -> Result<Vec<ForecastCohort>> {
    let k = spec.models.len();
    let mut groups = BTreeMap::new();
    let missing = || Error::Internal("Missing forecast data on a matched cohort row".into());
    for row in rows.iter().filter(|row| row.exclusion.is_none()) {
        let group = Group {
            target: &row.schedule.target,
            unit: &row.schedule.unit,
            scenario: &row.schedule.scenario,
            cohort: &row.schedule.cohort,
            slot: &row.schedule.slot,
            horizon: row.horizon,
            post_close: row.post_close,
        };
        let points = row.matched_forecasts(&spec.forecasts, "Unmatched cohort forecast")?;
        let data = Observation {
            issuer: &row.schedule.issuer,
            origin: row.schedule.origin,
            actual: spec
                .actuals
                .get(row.actual_index()?)
                .ok_or_else(missing)?
                .value,
            origin_end: row.schedule.origin_end,
            period: row.schedule.period,
            period_end: row.schedule.period_end,
            points,
        };
        groups.entry(group).or_insert_with(Vec::new).push(data);
    }

    let mut work = 0usize;
    groups
        .into_iter()
        .map(|(key, mut data)| {
            data.sort_unstable_by_key(|row| (row.issuer, row.origin));
            if data
                .windows(2)
                .any(|w| w[0].issuer == w[1].issuer && w[0].origin == w[1].origin)
            {
                return Err(Error::Validation(
                    "Duplicate issuer and fiscal period in matched cohort".into(),
                ));
            }
            let mut result = ForecastCohort {
                target: key.target.into(),
                unit: key.unit.into(),
                scenario: key.scenario.into(),
                cohort: key.cohort.into(),
                slot: key.slot.into(),
                horizon: key.horizon,
                post_close: key.post_close,
                issuers: data.chunk_by(|a, b| a.issuer == b.issuer).count(),
                dates: data
                    .iter()
                    .map(|row| row.origin_end)
                    .collect::<BTreeSet<_>>()
                    .len(),
                matched: data.len(),
                comparisons: Vec::new(),
                quantiles: BTreeMap::new(),
                intervals: BTreeMap::new(),
                crossings: BTreeMap::new(),
            };
            for (i, name) in spec.models.iter().enumerate() {
                let values: Vec<_> = data.iter().map(|row| (row.points[i], row.actual)).collect();
                let (quantiles, interval, crossings) = distribution(&values)?;
                if !quantiles.is_empty() {
                    result.quantiles.insert(name.clone(), quantiles);
                }
                if let Some(interval) = interval {
                    result.intervals.insert(name.clone(), interval);
                }
                result.crossings.insert(name.clone(), crossings);
            }
            for level in [None, Some(0.1), Some(0.5), Some(0.9)] {
                // A point-only model need not eliminate every paired tail score.
                // All models reporting a given level share its comparison dates.
                let active: Vec<_> = (0..k)
                    .filter(|&i| data.iter().any(|obs| value(obs.points[i], level).is_some()))
                    .collect();
                if active.len() < 2 {
                    continue;
                }
                let common: Vec<_> = data
                    .iter()
                    .filter(|obs| {
                        active
                            .iter()
                            .all(|&i| value(obs.points[i], level).is_some())
                    })
                    .collect();
                if common.is_empty() {
                    continue;
                }
                for (index, &first) in active.iter().enumerate() {
                    for &second in &active[index + 1..] {
                        let pair =
                            compare(spec, &common, &result, [first, second], level, &mut work)?;
                        result.comparisons.push(pair);
                    }
                }
            }
            Ok(result)
        })
        .collect()
}

fn value(point: &ForecastPoint, level: Option<f64>) -> Option<f64> {
    match level {
        Some(0.1) => point.p10,
        Some(0.5) => point.p50,
        Some(0.9) => point.p90,
        _ => point.value,
    }
}

fn average(values: &[f64]) -> Result<f64> {
    mean_checked(values, "Empty matched loss sample")
}

// Keep the paired difference even when the observation is much larger than
// both predictions and the individually rounded losses are identical.
fn paired_losses(
    loss: ForecastLoss,
    level: Option<f64>,
    first: f64,
    second: f64,
    actual: f64,
    variation: &mut Variation,
) -> Result<[f64; 3]> {
    if let Some(q) = level {
        let a = pinball(q, first, actual)?;
        let b = pinball(q, second, actual)?;
        let d = if first <= actual && second <= actual {
            q * (second - first)
        } else if first >= actual && second >= actual {
            (1. - q) * (first - second)
        } else if q.total_cmp(&0.5).is_eq() && first + second == 0.0 {
            if first < actual { actual } else { -actual }
        } else if first.signum() != second.signum() && actual.abs() < first.abs().min(second.abs())
        {
            let (sign, p_first, p_second) = if first < actual {
                (1.0, q, 1.0 - q)
            } else {
                (-1.0, 1.0 - q, q)
            };
            sign * neumaier_sum([actual, -p_first * first, -p_second * second]).map_err(|err| {
                crate::map_core_numeric("Quantile loss difference overflowed", err)
            })?
        } else {
            a - b
        };
        Ok([a, b, d])
    } else {
        let [a, b] = [first, second].map(|forecast| match loss {
            ForecastLoss::Absolute => (forecast - actual).abs(),
            ForecastLoss::Squared => elementary::powi(forecast - actual, 2),
        });
        if !a.is_finite() || !b.is_finite() {
            return Err(Error::Computation("Cohort forecast loss overflowed".into()));
        }
        Ok([a, b, variation.loss(loss, first, second, actual)?])
    }
}

fn compare(
    spec: &ForecastEvaluationSpec,
    rows: &[&Observation<'_>],
    group: &ForecastCohort,
    pair: [usize; 2],
    level: Option<f64>,
    work: &mut usize,
) -> Result<ForecastBlockComparison> {
    let mut dates: BTreeMap<i32, Vec<f64>> = BTreeMap::new();
    let mut issuer = [Vec::new(), Vec::new(), Vec::new()];
    let mut depth = ReportingDepth::default();
    let mut variation = Variation::new();
    let mut calendar = BTreeMap::new();
    let mut aligned = true;
    for batch in rows.chunk_by(|a, b| a.issuer == b.issuer) {
        let mut series = [Vec::new(), Vec::new(), Vec::new()];
        for row in batch {
            // Absolute dates synchronize issuers. A strictly increasing map back
            // to ordinals also rules out two different ends for one fiscal label.
            for (end, ordinal) in [(row.origin_end, row.origin), (row.period_end, row.period)] {
                aligned &= calendar
                    .insert(end, ordinal)
                    .is_none_or(|old| old == ordinal);
            }
            let [first, second] = pair.map(|model| {
                let point = row.points[model];
                depth.observe(point);
                value(point, level)
                    .ok_or_else(|| Error::Internal("Missing matched loss input".into()))
            });
            let losses = paired_losses(
                spec.loss,
                level,
                first?,
                second?,
                row.actual,
                &mut variation,
            )?;
            dates.entry(row.origin_end).or_default().push(losses[2]);
            for (values, loss) in series.iter_mut().zip(losses) {
                values.push(loss);
            }
        }
        for (out, values) in issuer.iter_mut().zip(&series) {
            out.push(average(values)?);
        }
    }
    let mut comparison = ForecastBlockComparison {
        first: spec.models[pair[0]].clone(),
        second: spec.models[pair[1]].clone(),
        level,
        issuers: issuer[0].len(),
        dates: dates.len(),
        count: rows.len(),
        first_loss: average(&issuer[0])?,
        second_loss: average(&issuer[1])?,
        mean_difference: average(&issuer[2])?,
        lower: None,
        upper: None,
        unavailable: None,
    };
    if let Some(options) = &spec.bootstrap {
        let span = match depth.verified(group.horizon, group.post_close) {
            Ok(steps) => steps,
            Err(reason) => {
                comparison.unavailable = Some(reason.into());
                return Ok(comparison);
            }
        };
        if !aligned
            || !calendar
                .values()
                .zip(calendar.values().skip(1))
                .all(|(a, b)| a < b)
        {
            comparison.unavailable = Some("Issuer fiscal calendars are incompatible".into());
        } else if options.block_length < span {
            comparison.unavailable = Some("Block length does not cover forecast overlap".into());
        } else if dates.values().any(|v| v.len() != group.issuers) {
            comparison.unavailable =
                Some("All issuers must be observed together for block inference".into());
        } else if level.is_none() && !variation.resolved() {
            comparison.unavailable = Some("The paired loss difference has zero variance".into());
        } else {
            // On balanced support, averaging the entire cross section first
            // is equivalent to drawing every issuer together for each date.
            let means = dates
                .into_iter()
                .map(|(end, values)| Ok((calendar[&end], average(&values)?)))
                .collect::<Result<Vec<_>>>()?;
            if let Some((lower, upper)) = block_bounds(&means, options, work)? {
                comparison.lower = Some(lower);
                comparison.upper = Some(upper);
            } else {
                comparison.unavailable =
                    Some("Insufficient contiguous support for two forecast blocks".into());
            }
        }
    }
    Ok(comparison)
}

fn block_bounds(
    data: &[(i32, f64)],
    options: &ForecastBootstrap,
    work: &mut usize,
) -> Result<Option<(f64, f64)>> {
    let length = options.block_length;
    if data.len() < length.saturating_mul(2) {
        return Ok(None);
    }
    let starts: Vec<_> = data
        .windows(length)
        .enumerate()
        .filter_map(|(i, window)| {
            let distance = i64::from(window[length - 1].0) - i64::from(window[0].0);
            (distance == length as i64 - 1).then_some(i)
        })
        .collect();
    // No date can be dropped entirely just because it is next to a gap.
    if starts.first() != Some(&0)
        || starts.last() != Some(&(data.len() - length))
        || starts.windows(2).any(|pair| pair[1] - pair[0] > length)
    {
        return Ok(None);
    }
    *work = work.saturating_add(data.len().saturating_mul(options.replications));
    crate::check_work(*work, "Forecast bootstrap")?;
    let mut rng = Pcg64Rng::new(u64::from(options.seed), 0);
    let mut draws = Vec::with_capacity(options.replications);
    let mut sample = Vec::with_capacity(data.len());
    for _ in 0..options.replications {
        sample.clear();
        while sample.len() < data.len() {
            let first = starts[rng.index(starts.len())];
            let count = length.min(data.len() - sample.len());
            sample.extend(data[first..first + count].iter().map(|&(_, loss)| loss));
        }
        draws.push(average(&sample)?);
    }
    draws.sort_unstable_by(f64::total_cmp);
    Ok(quantile_sorted(&draws, 0.025)?.zip(quantile_sorted(&draws, 0.975)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ForecastActual, ForecastSchedule, ReleasePolicy, evaluate_forecasts};

    fn panel() -> ForecastEvaluationSpec {
        panel_with_dates(4)
    }

    fn panel_with_dates(n: i32) -> ForecastEvaluationSpec {
        let mut spec = ForecastEvaluationSpec {
            as_of: (n + 2) * 90,
            models: vec!["pulse".into(), "constant".into(), "point".into()],
            loss: ForecastLoss::Absolute,
            policy: ReleasePolicy::Latest,
            bootstrap: Some(ForecastBootstrap {
                seed: 7,
                replications: 101,
                block_length: 2,
            }),
            schedule: Vec::new(),
            forecasts: Vec::new(),
            actuals: Vec::new(),
        };
        for issuer in ["A", "B"] {
            for period in [0, 1] {
                spec.actuals.push(ForecastActual {
                    id: format!("actual-{issuer}{period}"),
                    issuer: issuer.into(),
                    target: "fcf".into(),
                    period,
                    available: period * 90,
                    value: 4.,
                });
            }
            for origin in 1..=n {
                let id = format!("{issuer}{origin}");
                let decision = origin * 90;
                let period = origin + 1;
                let period_end = period * 90;
                spec.schedule.push(ForecastSchedule {
                    id: id.clone(),
                    issuer: issuer.into(),
                    target: "fcf".into(),
                    unit: "USD".into(),
                    slot: "end".into(),
                    scenario: "base".into(),
                    cohort: "sector".into(),
                    origin,
                    origin_end: decision,
                    period,
                    period_end,
                    decision,
                    cutoff: decision - 1,
                });
                spec.actuals.push(ForecastActual {
                    id: format!("actual-{issuer}{period}"),
                    issuer: issuer.into(),
                    target: "fcf".into(),
                    period,
                    available: period_end,
                    value: 4.,
                });
                let pulse = if (issuer == "A") == (origin % 2 == 1) {
                    6.
                } else {
                    4.
                };
                for (model, value, p10) in [
                    ("pulse", pulse, Some(6.)),
                    ("constant", 4., Some(4.)),
                    ("point", 5., None),
                ] {
                    spec.forecasts.push(ForecastPoint {
                        schedule_id: id.clone(),
                        model: model.into(),
                        issued: decision - 1,
                        value: Some(value),
                        steps: Some(2),
                        base_period: Some(origin - 1),
                        base_id: Some(format!("actual-{issuer}{}", origin - 1)),
                        p10,
                        p50: p10.map(|q| q + 1.),
                        p90: p10.map(|q| q + 2.),
                        ..Default::default()
                    });
                }
            }
        }
        spec
    }

    #[test]
    fn resamples_every_issuer_together_and_keeps_point_only_models() {
        let mut spec = panel();
        let g = evaluate_forecasts(&spec).unwrap().cohorts.remove(0);
        assert_eq!((g.matched, g.issuers, g.dates), (8, 2, 4));
        assert_eq!(g.comparisons.len(), 6);
        // The two issuers move in opposite directions, so each joint draw
        // has mean one even though the individual series are volatile.
        let pair = &g.comparisons[0];
        assert_eq!(
            (pair.mean_difference, pair.lower, pair.upper),
            (1., Some(1.), Some(1.))
        );
        assert_eq!(g.quantiles["pulse"][0].below, 8);
        assert_eq!(g.quantiles["constant"][0].ties, 8);
        assert_eq!(g.comparisons[3].level, Some(0.1));
        assert!((g.comparisons[3].mean_difference - 1.8).abs() < 1e-12);
        spec.forecasts.reverse();
        spec.schedule.reverse();
        spec.actuals.reverse();
        assert_eq!(g, evaluate_forecasts(&spec).unwrap().cohorts.remove(0));
    }

    #[test]
    fn weights_issuers_equally_and_flags_incomplete_dates() {
        let mut spec = panel();
        spec.forecasts
            .retain(|p| !p.schedule_id.starts_with('B') || p.schedule_id == "B1");
        let g = evaluate_forecasts(&spec).unwrap().cohorts.remove(0);
        let pair = &g.comparisons[0];
        assert_eq!((pair.issuers, pair.count), (2, 5));
        // A has four rows with average loss one. B has one row with no loss.
        assert_eq!(pair.mean_difference, 0.5);
        assert!(pair.lower.is_none() && pair.upper.is_none() && pair.unavailable.is_some());
    }

    #[test]
    fn nonconstant_block_bounds_repeat_and_reverse_with_the_pair() {
        let mut spec = panel();
        for p in &mut spec.forecasts {
            if p.model == "pulse" {
                p.value = Some(if p.schedule_id.ends_with(['1', '2']) {
                    4.
                } else {
                    10.
                });
            }
        }
        let result = evaluate_forecasts(&spec).unwrap();
        assert_eq!(result.bootstrap, spec.bootstrap);
        let forward = &result.cohorts[0].comparisons[0];
        // The overlapping two-date blocks have means 0, 3 and 6. With
        // two independent blocks, each extreme has probability 1/9.
        assert_eq!(forward.mean_difference, 3.);
        assert_eq!((forward.lower, forward.upper), (Some(0.), Some(6.)));
        assert_eq!(result, evaluate_forecasts(&spec).unwrap());
        spec.models.swap(0, 1);
        let reverse = evaluate_forecasts(&spec).unwrap();
        let reverse = &reverse.cohorts[0].comparisons[0];
        assert_eq!((reverse.lower, reverse.upper), (Some(-6.), Some(0.)));
    }

    #[test]
    fn respects_depth_and_per_quantile_support() {
        let mut spec = panel();
        spec.bootstrap.as_mut().unwrap().block_length = 1;
        spec.forecasts[0].p10 = None;
        let g = evaluate_forecasts(&spec).unwrap().cohorts.remove(0);
        assert_eq!(g.comparisons[3].count, 7);
        assert_eq!(g.comparisons[4].count, 8);
        assert!(
            g.comparisons
                .iter()
                .all(|p| p.lower.is_none() && p.unavailable.is_some())
        );
    }

    #[test]
    fn calendar_shift_preserves_seven_physical_dates_under_either_labeling() {
        for shift in [0, 1] {
            let mut spec = panel_with_dates(6);
            for s in spec.schedule.iter_mut().filter(|s| s.issuer == "B") {
                s.origin += shift;
                s.period += shift;
                s.origin_end += 90;
                s.period_end += 90;
                s.decision += 90;
                s.cutoff += 90;
            }
            for p in spec
                .forecasts
                .iter_mut()
                .filter(|p| p.schedule_id.starts_with('B'))
            {
                p.issued += 90;
                *p.base_period.as_mut().unwrap() += shift;
            }
            for a in spec.actuals.iter_mut().filter(|a| a.issuer == "B") {
                a.period += shift;
                a.available += 90;
            }
            let g = evaluate_forecasts(&spec).unwrap().cohorts.remove(0);
            assert_eq!((g.dates, g.matched), (7, 12));
            for pair in g.comparisons {
                assert_eq!(pair.dates, 7);
                assert!(pair.lower.is_none() && pair.upper.is_none());
                let reason = pair.unavailable.unwrap();
                assert!(reason.contains(if shift == 0 { "calendars" } else { "together" }));
            }
        }
    }

    #[test]
    fn blocks_require_common_verified_depth_even_with_sufficient_length() {
        let mut spec = panel_with_dates(6);
        spec.bootstrap.as_mut().unwrap().block_length = 3;
        // Vary `point` across dates so constant-vs-point retains resolvable variation
        // while still isolating pulse's depth mismatch from comparisons[2].
        for p in &mut spec.forecasts {
            if p.model == "point" {
                p.value = Some(if p.schedule_id.ends_with(['1', '2', '3']) {
                    5.0
                } else {
                    6.0
                });
            }
        }
        let point = &mut spec.forecasts[3];
        point.base_period = Some(0);
        point.base_id = Some("actual-A0".into());
        point.steps = Some(3);
        point.issued = 89;
        let g = evaluate_forecasts(&spec).unwrap().cohorts.remove(0);
        assert!(
            g.comparisons[0]
                .unavailable
                .as_ref()
                .unwrap()
                .contains("differ")
        );
        assert!(g.comparisons[0].lower.is_none());
        assert!(g.comparisons[2].lower.is_some());
        spec.forecasts[3].base_id = None;
        spec.forecasts[3].base_period = None;
        let g = evaluate_forecasts(&spec).unwrap().cohorts.remove(0);
        assert!(
            g.comparisons[0]
                .unavailable
                .as_ref()
                .unwrap()
                .contains("unverified")
        );
        assert!(g.comparisons[0].upper.is_none());
    }

    #[test]
    fn never_compresses_gaps_or_discards_isolated_dates() {
        let opts = ForecastBootstrap {
            seed: 7,
            replications: 99,
            block_length: 2,
        };
        let paired = [(1, 1.), (2, -1.), (4, -1.), (5, 1.)];
        assert_eq!(
            block_bounds(&paired, &opts, &mut 0).unwrap(),
            Some((0., 0.))
        );
        let isolated = [(1, 1.), (2, -1.), (4, -1.), (6, 1.)];
        assert_eq!(block_bounds(&isolated, &opts, &mut 0).unwrap(), None);
    }

    #[test]
    fn point_comparison_withholds_bounds_when_variation_is_unresolved() {
        let mut spec = panel();
        for p in &mut spec.forecasts {
            if p.model == "pulse" {
                p.value = Some(6.0);
            }
        }
        let g = evaluate_forecasts(&spec).unwrap().cohorts.remove(0);
        let pair = &g.comparisons[0];
        assert_eq!(pair.mean_difference, 2.0);
        assert!(pair.lower.is_none() && pair.upper.is_none());
        assert_eq!(
            pair.unavailable.as_deref(),
            Some("The paired loss difference has zero variance")
        );
    }

    #[test]
    fn quantile_straddle_loss_difference_preserves_small_actual() {
        let mut variation = Variation::new();
        let median = paired_losses(
            ForecastLoss::Absolute,
            Some(0.5),
            -1e16,
            1e16,
            1.0,
            &mut variation,
        )
        .unwrap();
        assert_eq!(median[2], 1.0);

        let reversed = paired_losses(
            ForecastLoss::Absolute,
            Some(0.5),
            1e16,
            -1e16,
            1.0,
            &mut variation,
        )
        .unwrap();
        assert_eq!(reversed[2], -1.0);

        let shifted = paired_losses(
            ForecastLoss::Absolute,
            Some(0.1),
            -9e16,
            1e16 + 10.0,
            1.0,
            &mut variation,
        )
        .unwrap();
        assert_eq!(shifted[2], -8.0);

        let same_side_origin = paired_losses(
            ForecastLoss::Absolute,
            Some(0.1),
            1e16 - 2.0,
            1e16 + 2.0,
            1e16,
            &mut variation,
        )
        .unwrap();
        assert!((same_side_origin[2] - (-1.6)).abs() < 1e-12);
    }
}
