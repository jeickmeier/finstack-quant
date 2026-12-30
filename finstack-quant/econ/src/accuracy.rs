//! Dated point scores and nested forecast comparisons on a common information set.
//!
//! The earliest scheduled cutoff, even on an excluded row, fixes the available
//! history for each comparison. For MASE, select the requested release vintage
//! for each period before the first target. Keep pairs exactly one season
//! apart, without bridging gaps or revising the scale as new releases arrive.
use crate::{
    ForecastEvaluation, ForecastEvaluationSpec, ForecastMatch, ForecastScore, ReleasePolicy,
    evaluate_forecasts,
    evaluation::scoring::{groups, loss_statistic},
};
use finstack_quant_core::{
    Error, Result,
    math::{special_functions::norm_cdf, stats::mean, summation::scaled_rms},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Seasonally scaled scores and optional nested comparisons on a fixed archive.
///
/// The training scale is frozen per comparison group before evaluating any
/// target. Nested tests reuse the matched sample and apply Bartlett weights
/// through verified reporting depth minus one on exact fiscal lags.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccuracySpec {
    /// Archive for [`crate::evaluate_forecasts()`]. Include training
    /// releases in `actuals` as well as the realizations to score. The
    /// chosen vintage policy applies to both histories.
    pub evaluation: ForecastEvaluationSpec,
    /// Positive fiscal distance for MASE. Use 1 for consecutive-period
    /// differences. Gaps leave pairs out, and a missing or zero scale
    /// suppresses only the scaled score.
    pub season: u32,
    /// Distinct ordered pairs of different model names, restricted then enclosing.
    /// Use exact names from `evaluation.models`. The caller asserts nesting.
    /// Defaults to an empty list, which skips Clark–West tests.
    #[serde(default)]
    pub nested: Vec<[String; 2]>,
}

/// Losses on the matched rows for one model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccuracyMetrics {
    /// Exact identifier of the model scored on this group's common sample.
    pub model: String,
    /// Mean absolute percentage error in percent. Absent if any actual is zero.
    pub mape: Option<f64>,
    /// Symmetric percentage error in percent using absolute levels. A double zero contributes zero.
    pub smape: f64,
    /// Mean absolute scaled error. Absent without a positive seasonal scale.
    pub mase: Option<f64>,
    /// RMSE divided by the sum of forecast and actual RMS. Absent for two zero paths.
    pub theil_u1: Option<f64>,
    /// Relative RMSE against the unchanged verified base release for each forecast.
    /// Absent for missing release identifiers or a zero benchmark error.
    pub theil_u2: Option<f64>,
    /// Mean squared error fractions due to bias, dispersion and imperfect correlation.
    /// Absent for a perfect fit. Uses population moments.
    pub proportions: Option<[f64; 3]>,
}

/// Clark–West test of a nested enlargement with a one-sided normal reference.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClarkWest {
    /// Ordered model identifiers, restricted first and enclosing second.
    pub models: [String; 2],
    /// Mean adjusted squared-error improvement in squared target units.
    pub improvement: f64,
    /// HAC statistic. Positive values favor the enclosing model. Absent
    /// when reporting depth or the adjusted loss variance precludes inference.
    pub statistic: Option<f64>,
    /// Upper-tail probability under equal predictive accuracy, absent without a statistic.
    pub p_value: Option<f64>,
    /// Reason for withheld inference, absent for a valid test.
    pub unavailable: Option<String>,
}

/// Additional scores for one of the ordered evaluation summaries.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccuracyGroup {
    /// First scheduled information cutoff in days since the Unix epoch.
    pub training_cutoff: i32,
    /// Earlier and later actual release IDs in every exact seasonal training pair.
    pub training_pairs: Vec<[String; 2]>,
    /// Mean absolute seasonal difference in target units, absent with no exact pair.
    pub scale: Option<f64>,
    /// One score record per model in archive order, empty if no common matches.
    pub metrics: Vec<AccuracyMetrics>,
    /// Nested comparisons in caller order, empty without matches.
    pub nested: Vec<ClarkWest>,
}

/// Full vintage audit plus additional accuracy statistics in the same group order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccuracyFit {
    /// All source rows, exclusions, mean errors, MAE, RMSE, calibration and paired tests.
    pub evaluation: ForecastEvaluation,
    /// Fiscal spacing used in the fixed training sample.
    pub season: u32,
    /// One entry per evaluation summary, including excluded groups.
    pub groups: Vec<AccuracyGroup>,
}

fn avg(v: &[f64]) -> Result<f64> {
    mean(v)?.ok_or_else(|| Error::Internal("Empty accuracy sample".into()))
}

fn ratio(a: f64, b: f64) -> Option<f64> {
    let r = a / b;
    r.is_finite().then_some(r)
}

fn training(spec: &AccuracySpec, first: &ForecastMatch, cutoff: i32) -> Result<AccuracyGroup> {
    let s = &first.schedule;
    let mut records = BTreeMap::new();
    for r in &spec.evaluation.actuals {
        if r.issuer != s.issuer
            || r.target != s.target
            || r.available > cutoff
            || r.period >= s.period
        {
            continue;
        }
        let selected = records.entry(r.period).or_insert(r);
        let newer = r.available > selected.available;
        if newer == (spec.evaluation.policy == ReleasePolicy::Latest) {
            *selected = r;
        }
    }
    let mut training_pairs = Vec::new();
    let mut distances = Vec::new();
    for (&period, now) in &records {
        if let Some(past) = period
            .checked_sub_unsigned(spec.season)
            .and_then(|p| records.get(&p))
        {
            training_pairs.push([past.id.clone(), now.id.clone()]);
            distances.push((now.value - past.value).abs());
        }
    }
    Ok(AccuracyGroup {
        training_cutoff: cutoff,
        training_pairs,
        scale: (!distances.is_empty())
            .then(|| avg(&distances))
            .transpose()?,
        metrics: vec![],
        nested: vec![],
    })
}

fn scores(
    model: &str,
    score: &ForecastScore,
    y: &[f64],
    f: &[f64],
    scale: Option<f64>,
    naive: Option<f64>,
) -> Result<AccuracyMetrics> {
    let mut ape = Vec::new();
    let mut symmetric = Vec::new();
    for (&a, &p) in y.iter().zip(f) {
        if a != 0. {
            ape.push(((p - a) / a).abs());
        }
        let m = a.abs().max(p.abs());
        symmetric.push(if m > 0. {
            ((p - a) / m).abs() / (a.abs() / m + p.abs() / m)
        } else {
            0.
        });
    }
    let proportions = if score.rmse > 0. {
        let sd = |v: &[f64]| -> Result<f64> {
            let mu = avg(v)?;
            scaled_rms(&v.iter().map(|x| x - mu).collect::<Vec<_>>())
        };
        let b = score.bias / score.rmse;
        let d = (sd(f)? - sd(y)?) / score.rmse;
        let c = 1. - b * b - d * d;
        if !c.is_finite() || c < -1e-10 {
            return Err(Error::Computation("Unresolved Theil decomposition".into()));
        }
        Some([b * b, d * d, c.max(0.)])
    } else {
        None
    };
    let ry = scaled_rms(y)?;
    let rf = scaled_rms(f)?;
    let normalizer = ry.max(rf);
    Ok(AccuracyMetrics {
        model: model.to_owned(),
        mape: if ape.len() == y.len() {
            Some(100. * avg(&ape)?).filter(|x| x.is_finite())
        } else {
            None
        },
        smape: 200. * avg(&symmetric)?,
        mase: scale.and_then(|v| ratio(score.mae, v)),
        theil_u1: ratio(score.rmse / normalizer, ry / normalizer + rf / normalizer),
        theil_u2: naive.and_then(|r| ratio(score.rmse, r)),
        proportions,
    })
}

fn clark_west(
    models: &[String; 2],
    dates: &[i64],
    actuals: &[f64],
    small: &[f64],
    large: &[f64],
    depth: std::result::Result<usize, &str>,
) -> Result<ClarkWest> {
    // e_small² - e_large² + (f_large - f_small)², cancelling before squaring.
    let adjusted = actuals
        .iter()
        .zip(small)
        .zip(large)
        .map(|((&a, &s), &l)| 2. * (a - s) * (l - s))
        .collect::<Vec<_>>();
    let improvement = avg(&adjusted)?;
    let mut result = ClarkWest {
        models: models.clone(),
        improvement,
        statistic: None,
        p_value: None,
        unavailable: depth.err().map(str::to_owned),
    };
    if let Ok(d) = depth {
        if let Some(z) = loss_statistic(dates, d, &adjusted, improvement)? {
            result.statistic = Some(z);
            result.p_value = Some(norm_cdf(-z)?);
        } else {
            result.unavailable = Some("Adjusted loss variance is zero or unresolved".into());
        }
    }
    Ok(result)
}

/// Score matched forecasts with fixed seasonal scaling and nested tests.
///
/// # References
///
/// * Hyndman and Koehler (2006), [Another Look at Measures of Forecast Accuracy](https://doi.org/10.1016/j.ijforecast.2006.03.001), for MASE.
/// * Clark and West (2006), [Approximately Normal Tests for Equal Predictive Accuracy in Nested Models](https://www.nber.org/papers/t0326).
///   This implementation uses the upper tail and a fixed vintage rule.
///
/// # Arguments
///
/// * `spec` - An [`crate::AccuracySpec`] using the same dated archive and
///   model order as [`crate::evaluate_forecasts()`]. Set `season` to a positive
///   fiscal distance, for example 4 for annual differences on quarterly data.
///   Include releases preceding the first target and available by the earliest
///   scheduled cutoff to estimate each group's scale. Supply issue-time base
///   release IDs for Theil U2. List each nested pair once, restricted model
///   first, or pass an empty list to skip Clark–West comparisons.
///
/// # Returns
///
/// The full audit from [`crate::evaluate_forecasts()`] and one score group
/// per summary in the same order. Without common matches a group still
/// reports its training pairs and scale. Each Clark–West test uses squared
/// errors regardless of the paired loss selected in the archive. Unavailable
/// tests retain the estimated improvement and explain the missing inference.
///
/// See [`crate::evaluate_forecasts()`] for a worked example.
///
/// # Errors
///
/// Rejects invalid archives, duplicate or unknown nested pairs, zero seasonal
/// distance, excessive resource use and unrepresentable results.
pub fn forecast_accuracy(spec: &AccuracySpec) -> Result<AccuracyFit> {
    let data = &spec.evaluation;
    if spec.season == 0 {
        return Err(Error::Validation("Season must be positive".into()));
    }
    let evaluation = evaluate_forecasts(data)?;
    let mut unique = BTreeSet::new();
    let mut pairs = Vec::new();
    for names in &spec.nested {
        let locate = |name: &String| {
            data.models
                .iter()
                .position(|m| m == name)
                .ok_or_else(|| Error::Validation("Unknown nested forecast model".into()))
        };
        if names[0] == names[1] || !unique.insert(names) {
            return Err(Error::Validation(
                "Nested comparisons require distinct models and unique pairs".into(),
            ));
        }
        pairs.push((locate(&names[0])?, locate(&names[1])?));
    }
    let history = data
        .actuals
        .len()
        .saturating_mul(evaluation.summaries.len());
    crate::check_work(history, "Seasonal training histories")?;
    crate::check_workspace(
        history
            .saturating_mul(8)
            .saturating_add(evaluation.rows.len().saturating_mul(data.models.len() + 10)),
    )?;
    let lookup = data
        .actuals
        .iter()
        .map(|r| (r.id.as_str(), r.value))
        .collect::<BTreeMap<_, _>>();
    let mut result = Vec::new();
    for (sample, summary) in groups(data, &evaluation.rows).zip(&evaluation.summaries) {
        let sample = sample?;
        let mut group = training(spec, sample.first, sample.earliest_cutoff)?;
        if !sample.rows.is_empty() {
            let mut actuals = Vec::new();
            let mut dates = Vec::new();
            let mut forecasts = vec![vec![]; data.models.len()];
            let mut naive = vec![vec![]; data.models.len()];
            for row in &sample.rows {
                let actual = data.actuals[row
                    .actual_row
                    .ok_or_else(|| Error::Internal("Missing matched actual".into()))?]
                .value;
                actuals.push(actual);
                dates.push(i64::from(row.schedule.origin));
                for (j, &i) in row.forecast_rows.iter().enumerate() {
                    let p = &data.forecasts
                        [i.ok_or_else(|| Error::Internal("Missing forecast index".into()))?];
                    forecasts[j].push(
                        p.value
                            .ok_or_else(|| Error::Internal("Missing point".into()))?,
                    );
                    if let Some(base) = p.base_id.as_deref().and_then(|id| lookup.get(id)) {
                        naive[j].push(actual - base);
                    }
                }
            }
            for (j, name) in data.models.iter().enumerate() {
                let benchmark = (naive[j].len() == actuals.len())
                    .then(|| scaled_rms(&naive[j]))
                    .transpose()?;
                group.metrics.push(scores(
                    name,
                    &summary.scores[name],
                    &actuals,
                    &forecasts[j],
                    group.scale,
                    benchmark,
                )?);
            }
            for (names, &(a, b)) in spec.nested.iter().zip(&pairs) {
                group.nested.push(clark_west(
                    names,
                    &dates,
                    &actuals,
                    &forecasts[a],
                    &forecasts[b],
                    sample.depth,
                )?);
            }
        }
        result.push(group);
    }
    Ok(AccuracyFit {
        evaluation,
        season: spec.season,
        groups: result,
    })
}
