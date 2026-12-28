use crate::{
    Covariance, ForecastEvaluationSpec, ForecastMatch, HacKernel, LinearSpec, PValueAdjustment,
    adjust_p_values,
    evaluation::{
        forecast::comparison_rows,
        scoring::{ForecastGroup, Variation, groups},
    },
    linear,
};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Matched fiscal sample for one issuer, target, horizon, scenario and update slot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComparisonSample {
    /// First zero-based schedule index in this group, even when no dates match.
    pub first_row: usize,
    /// Zero-based schedule indices on common support in chronological order.
    pub rows: Vec<usize>,
    /// Count excluded by the common forecast evaluation, including pending outcomes.
    pub excluded: usize,
    /// Verified common reporting span in fiscal periods, absent without support.
    pub tested_depth: Option<usize>,
}

impl From<&ForecastGroup<'_>> for ComparisonSample {
    fn from(group: &ForecastGroup<'_>) -> Self {
        Self {
            first_row: group.first.schedule_row,
            rows: group.rows.iter().map(|r| r.schedule_row).collect(),
            excluded: group.excluded,
            tested_depth: group.depth.ok(),
        }
    }
}

pub(super) fn prediction(
    spec: &ForecastEvaluationSpec,
    row: &ForecastMatch,
    model: usize,
) -> Result<f64> {
    row.forecast_rows[model]
        .and_then(|i| spec.forecasts[i].value)
        .ok_or_else(|| Error::Internal("Missing prediction on a matched comparison".into()))
}

/// Directional tests for whether a competing point forecast adds information.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EncompassingSpec {
    /// Frozen forecast schedule, at least two named models and dated outcomes.
    pub evaluation: ForecastEvaluationSpec,
}

/// Incremental value of one challenger after allowing constant bias in the baseline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EncompassingTest {
    /// Model whose actual-minus-forecast error is the response.
    pub baseline: String,
    /// Model supplying the challenger-minus-baseline regressor.
    pub challenger: String,
    /// Bias term in target units, absent for an unidentified regression.
    pub intercept: Option<f64>,
    /// Unrestricted challenger weight, absent for an unidentified regression.
    pub slope: Option<f64>,
    /// Bartlett HAC standard error of the weight when supported.
    pub std_error: Option<f64>,
    /// Two-sided Student t test of a zero weight with N minus two degrees of freedom.
    pub p_value: Option<f64>,
    /// Holm step-down probability across this group's available tests, absent when `p_value` is absent.
    pub adjusted_p_value: Option<f64>,
    /// Reason the test is unavailable, even when descriptive coefficients exist.
    pub unavailable: Option<String>,
}

/// Pairwise directional tests for one forecast series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EncompassingGroup {
    /// Common origins for all directions and models.
    pub sample: ComparisonSample,
    /// Ordered model pairs. Empty if no origins matched.
    pub tests: Vec<EncompassingTest>,
}

/// Directional forecast encompassing tests in forecast summary order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EncompassingFit {
    /// Each group uses one issuer and reporting calendar.
    pub groups: Vec<EncompassingGroup>,
}

fn apply_holm(tests: &mut [EncompassingTest]) -> Result<()> {
    let available: Vec<f64> = tests.iter().filter_map(|t| t.p_value).collect();
    if available.is_empty() {
        return Ok(());
    }
    let mut adjusted = adjust_p_values(&available, PValueAdjustment::Holm)?.into_iter();
    for test in tests.iter_mut().filter(|t| t.p_value.is_some()) {
        test.adjusted_p_value =
            Some(adjusted.next().ok_or_else(|| {
                Error::Internal("Missing Holm-adjusted encompassing p-value".into())
            })?);
    }
    Ok(())
}

/// Test whether a challenger's forecast difference explains a baseline forecast error.
///
/// For each ordered pair A and B regress actual minus A on an intercept and B minus A.
/// Use all-model common support and a Bartlett bandwidth of verified depth minus one.
/// The slope test allows an additive bias and applies Holm step-down adjustment
/// across each group's available pairwise tests to populate `adjusted_p_value`.
///
/// # Arguments
///
/// * `spec` - Frozen predictions, target-unit releases, fiscal schedule and inclusive
///   evaluation date. Calendar days are signed offsets since 1970-01-01.
///
/// # Errors
///
/// Rejects invalid forecast records and excessive workspaces. Unidentified coefficients,
/// unverified depth and unresolved covariance withhold the affected tests.
pub fn encompassing(spec: &EncompassingSpec) -> Result<EncompassingFit> {
    let input = &spec.evaluation;
    let rows = comparison_rows(input)?;
    let mut results = Vec::new();
    for sample in groups(input, &rows) {
        let sample = sample?;
        let mut tests = Vec::new();
        if !sample.rows.is_empty() {
            let n = sample.rows.len();
            let depth = sample.depth.ok();
            crate::check_workspace(n.saturating_mul(48))?;
            if let Some(d) = depth
                && d > 1
            {
                crate::check_work(n.saturating_mul(4).saturating_mul(d), "HAC lag calculation")?;
            }
            let options = LinearSpec {
                names: vec!["difference".into()],
                intercept: true,
                covariance: depth.map_or(Covariance::Hc0, |d| Covariance::Hac {
                    bandwidth: d - 1,
                    kernel: HacKernel::Bartlett,
                }),
                periods: depth.map(|_| sample.rows.iter().map(|r| r.schedule.origin).collect()),
                level: 0.95,
                weights: None,
                clusters: None,
                other_clusters: None,
            };
            for (a, baseline) in input.models.iter().enumerate() {
                let response = sample
                    .rows
                    .iter()
                    .map(|r| {
                        r.errors[a]
                            .map(|e| -e)
                            .ok_or_else(|| Error::Internal("Missing matched error".into()))
                    })
                    .collect::<Result<Vec<_>>>()?;
                for (b, challenger) in input.models.iter().enumerate().filter(|(b, _)| *b != a) {
                    let mut variation = Variation::new();
                    let difference = sample
                        .rows
                        .iter()
                        .map(|r| {
                            Ok(variation
                                .forecast(prediction(input, r, b)?, prediction(input, r, a)?))
                        })
                        .collect::<Result<Vec<_>>>()?;
                    let mut test = EncompassingTest {
                        baseline: baseline.clone(),
                        challenger: challenger.clone(),
                        intercept: None,
                        slope: None,
                        std_error: None,
                        p_value: None,
                        adjusted_p_value: None,
                        unavailable: sample.depth.err().map(str::to_owned),
                    };
                    if variation.resolved() {
                        match linear(&difference, &response, &options) {
                            Ok(fit) => {
                                test.intercept = Some(fit.coefficients[0]);
                                test.slope = Some(fit.coefficients[1]);
                                if depth.is_some() {
                                    if let Some(p) = fit.p_values[1] {
                                        test.std_error = Some(fit.std_errors[1]);
                                        test.p_value = Some(p);
                                    } else {
                                        test.unavailable =
                                            Some("Unresolved challenger weight variance".into());
                                    }
                                }
                            }
                            Err(Error::Validation(_) | Error::Computation(_)) => {
                                test.unavailable = Some(
                                    "Need three dates and a resolvable, varying forecast difference"
                                        .into(),
                                );
                            }
                            Err(error) => return Err(error),
                        }
                    } else {
                        test.unavailable = Some(
                            "Need three dates and a resolvable, varying forecast difference".into(),
                        );
                    }
                    tests.push(test);
                }
            }
            apply_holm(&mut tests)?;
        }
        results.push(EncompassingGroup {
            sample: (&sample).into(),
            tests,
        });
    }
    Ok(EncompassingFit { groups: results })
}
