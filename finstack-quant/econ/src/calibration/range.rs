//! Hansen, Lunde & Nason (2011), The Model Confidence Set, Econometrica 79,
//! 453–497. Studentized range statistic and worst standardized relative loss.

use super::{ComparisonSample, encompassing_example, prediction};
use crate::{
    ForecastBootstrap, ForecastEvaluationSpec, check_level, check_workspace,
    evaluation::{
        forecast::comparison_rows,
        scoring::{ForecastGroup, Variation, groups},
    },
};
use finstack_quant_core::{
    Error, Result,
    math::{random::Pcg64Rng, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Sequential tests of equal predictive accuracy on a common fiscal sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelConfidenceSetSpec {
    /// Dated forecasts, releases, loss and required moving-block bootstrap options.
    pub evaluation: ForecastEvaluationSpec,
    /// Desired coverage as a fraction strictly between zero and one.
    pub level: f64,
}

/// One range test before eliminating the candidate with greatest standardized loss.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RangeTest {
    /// Maximum absolute studentized paired loss difference.
    pub statistic: f64,
    /// Resampled upper-tail probability including a plus-one correction.
    pub p_value: f64,
    /// Running maximum of the test probabilities through this step.
    pub adjusted_p_value: f64,
    /// Eliminated name, absent if the test stopped without rejection.
    pub eliminated: Option<String>,
}

/// Surviving candidates at the requested level for one forecast series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfidenceGroup {
    /// Shared observation dates indexed into the input schedule.
    pub sample: ComparisonSample,
    /// Surviving names in input order. Empty if inference is unsupported.
    pub retained: Vec<String>,
    /// Sequential joint tests up to the first nonrejection or one remaining model.
    pub tests: Vec<RangeTest>,
    /// Reason a confidence set could not be constructed.
    pub unavailable: Option<String>,
}

/// Confidence sets by forecast series in forecast summary order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelConfidenceSetFit {
    /// Series-specific tests and support diagnostics.
    pub groups: Vec<ConfidenceGroup>,
}

/// Estimate a Hansen–Lunde–Nason confidence set for each forecast series.
///
/// Draw contiguous moving blocks with replacement, using identical dates for every
/// model and elimination step. Studentize each loss difference by the root mean
/// squared deviation of resampled means from the observed mean. Identical paired
/// losses contribute zero. Break exact worst-model ties in input pair order.
///
/// # Arguments
///
/// * `spec` - Confidence level and a forecast evaluation with at least two names,
///   absolute or squared error loss, a seed, at least two draws and positive
///   block length in fiscal periods covering the verified prediction depth.
///
/// # Errors
///
/// Rejects invalid forecasts, missing bootstrap options, invalid confidence
/// levels or excessive work. Gaps, fewer than two blocks, unverified depth
/// and unresolved nonzero contrasts suppress the affected set.
pub fn model_confidence_set(spec: &ModelConfidenceSetSpec) -> Result<ModelConfidenceSetFit> {
    check_level(spec.level)?;
    let options = spec.evaluation.bootstrap.as_ref().ok_or_else(|| {
        Error::Validation("Model confidence sets require explicit bootstrap settings".into())
    })?;
    let rows = comparison_rows(&spec.evaluation)?;
    let mut results = Vec::new();
    let mut work = 0usize;
    for sample in groups(&spec.evaluation, &rows) {
        let sample = sample?;
        let mut group = ConfidenceGroup {
            sample: (&sample).into(),
            retained: Vec::new(),
            tests: Vec::new(),
            unavailable: sample.depth.err().map(str::to_owned),
        };
        if let Some(depth) = group.sample.tested_depth {
            let n = sample.rows.len();
            let k = spec.evaluation.models.len();
            let b = options.replications;
            if options.block_length < depth {
                group.unavailable =
                    Some("Block length does not cover the verified reporting depth".into());
            } else if n < options.block_length.saturating_mul(2)
                || sample
                    .rows
                    .windows(2)
                    .any(|w| w[0].schedule.origin.abs_diff(w[1].schedule.origin) != 1)
            {
                group.unavailable =
                    Some("Need consecutive origins covering at least two blocks".into());
            } else {
                let pairs = k.saturating_mul(k - 1) / 2;
                check_workspace(
                    pairs
                        .saturating_mul(b.saturating_add(8))
                        .saturating_add(n.saturating_mul(2)),
                )?;
                work = work
                    .saturating_add(pairs.saturating_mul(b).saturating_mul(n.saturating_add(k)));
                if work > 1_000_000_000 {
                    return Err(Error::Validation(
                        "Model confidence set exceeds bootstrap work limit".into(),
                    ));
                }
                let mut contrasts = Vec::with_capacity(pairs);
                for i in 0..k {
                    for j in i + 1..k {
                        if let Some(pair) = contrast(&sample, &spec.evaluation, options, i, j)? {
                            contrasts.push(pair);
                        } else {
                            group.unavailable =
                                Some("Paired losses have unresolved bootstrap dispersion".into());
                        }
                    }
                }
                if group.unavailable.is_none() {
                    eliminate(
                        &mut group,
                        &spec.evaluation.models,
                        &contrasts,
                        b,
                        spec.level,
                    );
                }
            }
        }
        results.push(group);
    }
    Ok(ModelConfidenceSetFit { groups: results })
}

struct Contrast {
    i: usize,
    j: usize,
    observed: f64,
    centered: Vec<f64>,
}

fn contrast(
    sample: &ForecastGroup<'_>,
    input: &ForecastEvaluationSpec,
    options: &ForecastBootstrap,
    i: usize,
    j: usize,
) -> Result<Option<Contrast>> {
    let n = sample.rows.len();
    let mut variation = Variation::new();
    let mut values = sample
        .rows
        .iter()
        .map(|row| {
            let index = row
                .actual_row
                .ok_or_else(|| Error::Internal("Missing matched outcome".into()))?;
            variation.loss(
                input.loss,
                prediction(input, row, i)?,
                prediction(input, row, j)?,
                input.actuals[index].value,
            )
        })
        .collect::<Result<Vec<_>>>()?;
    let scale = values.iter().map(|v| v.abs()).fold(0.0, f64::max);
    if scale == 0. {
        return Ok(Some(Contrast {
            i,
            j,
            observed: 0.,
            centered: Vec::new(),
        }));
    }
    if !variation.resolved() {
        return Ok(None);
    }
    for v in &mut values {
        *v /= scale;
    }
    let average = neumaier_sum(values.iter().copied())? / n as f64;
    for v in &mut values {
        *v -= average;
    }
    // Restart the same stream for each pair, avoiding B x n indices.
    let mut rng = Pcg64Rng::new(u64::from(options.seed), 0);
    let length = options.block_length;
    let mut centered = Vec::with_capacity(options.replications);
    for _ in 0..options.replications {
        let draw = (0..n).step_by(length).flat_map(|offset| {
            let start = rng.index(n + 1 - length);
            values[start..start + length.min(n - offset)]
                .iter()
                .copied()
        });
        centered.push(neumaier_sum(draw)? / n as f64);
    }
    let sd = (neumaier_sum(centered.iter().map(|x| x * x))? / centered.len() as f64).sqrt();
    if sd <= 16. * f64::EPSILON || centered.iter().all(|&x| x == centered[0]) {
        return Ok(None);
    }
    for v in &mut centered {
        *v /= sd;
    }
    Ok(Some(Contrast {
        i,
        j,
        observed: average / sd,
        centered,
    }))
}

fn eliminate(
    group: &mut ConfidenceGroup,
    models: &[String],
    pairs: &[Contrast],
    draws: usize,
    level: f64,
) {
    let mut keep = vec![true; models.len()];
    let mut adjusted = 0.0f64;
    let mut maxima = vec![0.0f64; draws];
    for _ in 1..models.len() {
        maxima.fill(0.);
        let mut statistic = 0.;
        let mut worst = None;
        for pair in pairs.iter().filter(|pair| keep[pair.i] && keep[pair.j]) {
            if pair.observed.abs() > statistic {
                statistic = pair.observed.abs();
                worst = Some(if pair.observed > 0. { pair.i } else { pair.j });
            }
            for (maximum, draw) in maxima.iter_mut().zip(&pair.centered) {
                *maximum = maximum.max(draw.abs());
            }
        }
        // A bootstrap sum tied with the observed loss can round down after
        // recentering. Count numerical ties in the conservative upper tail.
        let threshold = statistic * (1. - 16. * f64::EPSILON);
        let upper = maxima.iter().filter(|&&x| x >= threshold).count();
        let p_value = (upper + 1) as f64 / (draws + 1) as f64;
        adjusted = adjusted.max(p_value);
        // Compare the upper-tail complement on the supplied confidence
        // scale. At 90%, 1 - level rounds below a discrete p-value of 0.1.
        let remove = worst.filter(|_| 1. - adjusted >= level);
        group.tests.push(RangeTest {
            statistic,
            p_value,
            adjusted_p_value: adjusted,
            eliminated: remove.map(|i| models[i].clone()),
        });
        if let Some(i) = remove {
            keep[i] = false;
        } else {
            break;
        }
    }
    group.retained = models
        .iter()
        .zip(keep)
        .filter(|(_, active)| *active)
        .map(|(name, _)| name.clone())
        .collect();
}

pub(crate) fn model_confidence_set_example() -> ModelConfidenceSetSpec {
    let mut evaluation = encompassing_example().evaluation;
    evaluation.bootstrap = Some(ForecastBootstrap {
        seed: 43,
        replications: 199,
        block_length: 2,
    });
    ModelConfidenceSetSpec {
        evaluation,
        level: 0.95,
    }
}
