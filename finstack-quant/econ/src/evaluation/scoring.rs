//! Point, calibration, paired loss and predictive quantile scores on the matched sample.
//!
//! Accumulate distribution diagnostics at each available level. For paired
//! inference, verify a shared base-to-target depth on the complete sample
//! before measuring calendar overlap. Missing dates retain their spacing.

use crate::evaluation::types::{
    ForecastAdjustment, ForecastCalibration, ForecastComparison, ForecastEvaluationSpec,
    ForecastIntervalScore, ForecastLoss, ForecastMatch, ForecastPoint, ForecastQuantileScore,
    ForecastScore, ForecastSummary, series,
};
use crate::{
    regression::linear::negligible_residual,
    series::correlogram::{bartlett_hac, lag_counts},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        special_functions::{chi_squared_survival, norm_cdf, student_t_cdf},
        stats::{LeastSquares, mean},
        summation::{neumaier_sum, scaled_rms},
    },
};
use std::collections::BTreeMap;

pub(crate) fn pinball(level: f64, forecast: f64, actual: f64) -> Result<f64> {
    let u = actual - forecast;
    let value = if u < 0.0 {
        u * (level - 1.0)
    } else {
        u * level
    };
    if !value.is_finite() {
        return Err(Error::Computation(
            "Quantile loss cannot be represented".into(),
        ));
    }
    Ok(value)
}

pub(crate) fn distribution(
    points: &[(&ForecastPoint, f64)],
) -> Result<(
    Vec<ForecastQuantileScore>,
    Option<ForecastIntervalScore>,
    usize,
)> {
    let mut losses = [Vec::new(), Vec::new(), Vec::new()];
    let mut below = [0usize; 3];
    let mut ties = [0usize; 3];
    let mut widths = Vec::new();
    let mut interval_scores = Vec::new();
    let mut covered = 0;
    let mut crossings = 0;
    let levels = [0.1, 0.5, 0.9];
    for &(p, y) in points {
        for (j, value) in [p.p10, p.p50, p.p90].into_iter().enumerate() {
            let Some(q) = value else { continue };
            below[j] += usize::from(y < q);
            ties[j] += usize::from(y.partial_cmp(&q) == Some(std::cmp::Ordering::Equal));
            losses[j].push(pinball(levels[j], q, y)?);
        }
        if p.has_crossing() {
            crossings += 1;
        } else if let (Some(lo), Some(hi)) = (p.p10, p.p90) {
            let width = hi - lo;
            widths.push(width);
            let distance = (y - y.clamp(lo, hi)).abs();
            interval_scores.push(width + 10. * distance);
            covered += usize::from((lo..=hi).contains(&y));
        }
    }
    let mut quantiles = Vec::new();
    for (j, values) in losses.iter().enumerate() {
        let count = values.len();
        if count > 0 {
            quantiles.push(ForecastQuantileScore {
                level: levels[j],
                count,
                below: below[j],
                ties: ties[j],
                coverage: (below[j] + ties[j]) as f64 / count as f64,
                pinball: average(values)?,
            });
        }
    }
    let count = widths.len();
    let interval = if count == 0 {
        None
    } else {
        Some(ForecastIntervalScore {
            count,
            coverage: covered as f64 / count as f64,
            width: average(&widths)?,
            score: average(&interval_scores)?,
        })
    };
    Ok((quantiles, interval, crossings))
}

// Use absolute rounding radii in source units. The extra subnormal step
// prevents a nonzero input from receiving a zero radius after underflow.
fn rounding(x: f64) -> f64 {
    f64::EPSILON * x.abs() + f64::from_bits(1)
}

// A constant is compatible with the sample if all error intervals overlap.
pub(crate) struct Variation {
    lower: f64,
    upper: f64,
}

impl Variation {
    pub(crate) fn new() -> Self {
        Self {
            lower: f64::NEG_INFINITY,
            upper: f64::INFINITY,
        }
    }

    fn observe(&mut self, value: f64, radius: f64) {
        self.lower = self.lower.max(value - radius);
        self.upper = self.upper.min(value + radius);
    }

    pub(crate) fn resolved(&self) -> bool {
        self.lower > self.upper
    }

    pub(crate) fn forecast(&mut self, first: f64, second: f64) -> f64 {
        let delta = first - second;
        self.observe(delta, rounding(first) + rounding(second) + rounding(delta));
        delta
    }

    pub(crate) fn loss(
        &mut self,
        loss: ForecastLoss,
        first: f64,
        second: f64,
        actual: f64,
    ) -> Result<f64> {
        let (x, y) = (first - actual, second - actual);
        let forecasts = rounding(first) + rounding(second);
        // The common actual cancels on the same side, even if it dwarfs both
        // forecasts. Exact opposite forecasts likewise cancel in their sum.
        let (gap, radius) = if x.signum() == y.signum() {
            (first - second, forecasts)
        } else if first + second == 0.0 {
            (-2. * actual, 2. * rounding(actual))
        } else {
            (
                neumaier_sum([first, -actual, second, -actual]).map_err(|err| {
                    crate::map_core_numeric("Forecast loss difference overflowed", err)
                })?,
                forecasts + 2. * rounding(actual),
            )
        };
        let delta = x.signum() * gap;
        let radius = radius + rounding(delta);
        // Squared loss contrasts factor as the absolute difference times
        // the sum of error magnitudes. Propagate errors through both factors.
        let (value, bound) = match loss {
            ForecastLoss::Absolute => (delta, radius),
            ForecastLoss::Squared if delta == 0. => (0., 0.),
            ForecastLoss::Squared => {
                let total = x.abs() + y.abs();
                let value = delta * total;
                let uncertainty =
                    forecasts + 2. * rounding(actual) + rounding(x) + rounding(y) + rounding(total);
                let bound = radius * total + (delta.abs() + radius) * uncertainty + rounding(value);
                (value, bound)
            }
        };
        if !value.is_finite() || !bound.is_finite() || (delta != 0. && value == 0.) {
            return Err(Error::Computation(
                "Forecast loss difference cannot be represented".into(),
            ));
        }
        self.observe(value, bound);
        Ok(if value.abs() <= bound { 0. } else { value })
    }
}

#[derive(Default)]
struct Losses<'a> {
    points: Vec<(&'a ForecastPoint, f64)>,
    errors: Vec<f64>,
    forecasts: Vec<f64>,
    intervals: usize,
    covered: usize,
}

pub(super) fn mean_checked(values: &[f64], empty_msg: &'static str) -> Result<f64> {
    mean(values)
        .map_err(|err| crate::checks::map_core_numeric("Forecast mean cannot be represented", err))?
        .ok_or_else(|| Error::Internal(empty_msg.into()))
}

fn average(values: &[f64]) -> Result<f64> {
    mean_checked(values, "Missing matched forecast errors")
}

impl<'a> Losses<'a> {
    fn push(&mut self, point: &'a ForecastPoint, actual: f64) -> Result<()> {
        let value = point
            .value
            .ok_or_else(|| Error::Internal("Missing forecast in a complete comparison".into()))?;
        self.points.push((point, actual));
        self.errors.push(value - actual);
        self.forecasts.push(value);
        if let Some((lo, hi)) = point.interval() {
            self.intervals += 1;
            self.covered += usize::from((lo..=hi).contains(&actual));
        }
        Ok(())
    }

    fn score(
        &self,
        dates: &[i64],
        actuals: &[f64],
        depth: usize,
        suppression: Option<&str>,
    ) -> Result<ForecastScore> {
        let bias = average(&self.errors)?;
        let values: Vec<_> = self.errors.iter().map(|e| e.abs()).collect();
        let mae = average(&values)?;
        let rmse = scaled_rms(&self.errors).map_err(|err| {
            crate::checks::map_core_numeric("Forecast RMSE cannot be represented", err)
        })?;
        let coverage = (self.intervals > 0).then(|| self.covered as f64 / self.intervals as f64);
        let (quantiles, interval, crossings) = distribution(&self.points)?;
        Ok(ForecastScore {
            quantiles,
            interval,
            crossings,
            bias,
            mae,
            rmse,
            intervals: self.intervals,
            coverage,
            calibration: self.calibration(dates, actuals, depth, bias, suppression)?,
        })
    }

    fn calibration(
        &self,
        dates: &[i64],
        actuals: &[f64],
        depth: usize,
        bias: f64,
        suppression: Option<&str>,
    ) -> Result<ForecastCalibration> {
        let mut result = ForecastCalibration::default();
        if dates.len() < 3 {
            result.unavailable = Some("Calibration needs at least three matched forecasts".into());
            return Ok(result);
        }
        if self
            .forecasts
            .iter()
            .all(|&x| x.partial_cmp(&self.forecasts[0]) == Some(std::cmp::Ordering::Equal))
        {
            result.unavailable =
                Some("Constant forecasts cannot identify a calibration slope".into());
            return Ok(result);
        }
        // Fit the realized levels directly. When a prediction dominates its
        // outcome the rounded forecast error can lose the entire realization.
        let fit = match LeastSquares::fit(&self.forecasts, 1, actuals, true, None)
            .map_err(|err| crate::map_core_numeric("Calibration regression failed", err))
        {
            Ok(fit) => fit,
            Err(Error::Validation(_) | Error::Computation(_)) => {
                result.unavailable =
                    Some("Calibration regression is numerically unresolved".into());
                return Ok(result);
            }
            Err(error) => return Err(error),
        };
        result.intercept = Some(fit.coefficients()[0]);
        result.slope = Some(fit.coefficients()[1]);
        if let Some(reason) = suppression {
            result.unavailable = Some(reason.into());
        } else if negligible_residual(fit.residuals(), actuals, true) {
            result.unavailable = Some("Calibration has no residual variation".into());
        } else {
            let n = dates.len();
            crate::check_work(
                n.saturating_mul(4).saturating_mul(depth),
                "HAC lag calculation",
            )?;
            crate::check_workspace(n.saturating_mul(3).saturating_add(12))?;
            match calibration_wald(&fit, dates, depth, bias) {
                Ok((statistic, p_value)) => {
                    result.statistic = Some(statistic);
                    result.p_value = Some(p_value);
                }
                Err(Error::Computation(_)) => {
                    result.unavailable =
                        Some("Calibration covariance is singular or numerically unresolved".into());
                }
                Err(error) => return Err(error),
            }
        }
        Ok(result)
    }
}

fn calibration_wald(
    fit: &LeastSquares,
    dates: &[i64],
    depth: usize,
    bias: f64,
) -> Result<(f64, f64)> {
    let n = dates.len();
    // Center the forecast regressor for the joint restrictions. The
    // intercept restriction then becomes mean(actual − forecast) = 0,
    // with influence residual/n, and the slope restriction is unchanged.
    let mut influence = fit.coefficient_weights().map_err(|err| {
        crate::map_core_numeric("Calibration coefficient weights cannot be represented", err)
    })?;
    let (a, b) = influence.split_at_mut(n);
    for (i, &residual) in fit.residuals().iter().enumerate() {
        a[i] = residual / n as f64;
        b[i] *= residual;
        if !b[i].is_finite() {
            return Err(Error::Computation(
                "Calibration influence overflowed".into(),
            ));
        }
    }
    let cov = bartlett_hac(dates, depth, a, Some(b), false)?;
    // HAC divides by n. Multiplying back gives the sandwich for the
    // coefficient influences. Standardize before judging numerical rank.
    let sx = cov[0][0].sqrt();
    let sy = cov[1][1].sqrt();
    let rho = cov[0][1] / sx / sy;
    let determinant = 1.0 - rho * rho;
    if !determinant.is_finite() || determinant <= 16.0 * f64::EPSILON {
        return Err(Error::Computation("Singular calibration covariance".into()));
    }
    let root_n = (n as f64).sqrt();
    let x = -bias / sx / root_n;
    let y = (fit.coefficients()[1] - 1.0) / sy / root_n;
    let statistic = x * x + elementary::powi(y - rho * x, 2) / determinant;
    if !statistic.is_finite() {
        return Err(Error::Computation(
            "Calibration statistic overflowed".into(),
        ));
    }
    Ok((
        statistic,
        chi_squared_survival(statistic, 2)
            .map_err(|err| crate::map_core_numeric("Calibration p-value failed", err))?,
    ))
}

// Standardize before accumulating lag products so the choice of forecast
// units cannot overflow the fourth moments of squared-error differences.
pub(crate) fn loss_statistic(
    dates: &[i64],
    depth: usize,
    differences: &[f64],
    improvement: f64,
) -> Result<Option<f64>> {
    let scale = crate::checks::max_abs(differences);
    if differences
        .iter()
        .all(|d| d.partial_cmp(&differences[0]) == Some(std::cmp::Ordering::Equal))
    {
        return Ok(None);
    }
    let scaled: Vec<_> = differences.iter().map(|d| d / scale).collect();
    let variance = bartlett_hac(dates, depth, &scaled, None, true)?[0][0];
    let statistic = (improvement / scale) / (variance / dates.len() as f64).sqrt();
    Ok(statistic.is_finite().then_some(statistic))
}

impl ForecastComparison {
    fn test(&mut self, dates: &[i64], depth: usize, differences: &[f64]) -> Result<()> {
        let n = dates.len();
        if n <= depth {
            self.unavailable = Some("Matched count must exceed reporting depth".into());
            return Ok(());
        }
        let Some(statistic) = loss_statistic(dates, depth, differences, self.mean_difference)?
        else {
            self.unavailable = Some(
                "The paired loss difference has zero variance or unresolved long-run variance"
                    .into(),
            );
            return Ok(());
        };
        let (statistic, p_value) = match self.adjustment {
            ForecastAdjustment::Hln => {
                let gap = (n - depth) as f64;
                let t = statistic * ((gap * (gap + 1.0)).sqrt() / n as f64);
                (
                    t,
                    2.0 * student_t_cdf(-t.abs(), (n - 1) as f64).map_err(|err| {
                        crate::map_core_numeric("Paired loss p-value failed", err)
                    })?,
                )
            }
            ForecastAdjustment::Asymptotic => (statistic, 2.0 * norm_cdf(-statistic.abs())?),
        };
        self.statistic = Some(statistic);
        self.p_value = Some(p_value);
        Ok(())
    }
}

fn comparisons(
    spec: &ForecastEvaluationSpec,
    losses: &[Losses<'_>],
    summary: &mut ForecastSummary,
    dates: &[i64],
    actuals: &[f64],
) -> Result<()> {
    let adjustment = if dates.windows(2).all(|pair| pair[1] - pair[0] == 1) {
        ForecastAdjustment::Hln
    } else {
        ForecastAdjustment::Asymptotic
    };
    let mut differences = Vec::with_capacity(dates.len());
    for (i, a) in losses.iter().enumerate() {
        for (j, b) in losses.iter().enumerate().skip(i + 1) {
            differences.clear();
            let mut variation = Variation::new();
            for (row, &actual) in actuals.iter().enumerate() {
                differences.push(variation.loss(
                    spec.loss,
                    a.forecasts[row],
                    b.forecasts[row],
                    actual,
                )?);
            }
            let mean_difference = average(&differences)?;
            let reference = &summary.scores[&spec.models[j]];
            let improvement = match spec.loss {
                ForecastLoss::Absolute => -mean_difference / reference.mae,
                ForecastLoss::Squared => -mean_difference / reference.rmse / reference.rmse,
            };
            let mut pair = ForecastComparison {
                first: spec.models[i].clone(),
                second: spec.models[j].clone(),
                mean_difference,
                relative_improvement: improvement.is_finite().then_some(improvement),
                statistic: None,
                p_value: None,
                unavailable: None,
                adjustment,
            };
            if let Some(depth) = summary.tested_depth {
                if !variation.resolved() {
                    pair.unavailable = Some("The paired loss difference has zero variance".into());
                } else {
                    let n = dates.len();
                    if n > depth {
                        crate::check_work(n.saturating_mul(depth), "HAC lag calculation")?;
                        crate::check_workspace(n.saturating_mul(2).saturating_add(5))?;
                    }
                    match pair.test(dates, depth, &differences) {
                        Ok(()) => {}
                        Err(Error::Computation(_)) => {
                            pair.unavailable =
                                Some("Paired loss test is numerically unresolved".into());
                        }
                        Err(error) => return Err(error),
                    }
                }
            } else {
                pair.unavailable.clone_from(&summary.inference_unavailable);
            }
            summary.comparisons.push(pair);
        }
    }
    Ok(())
}

/// Common reporting depth of all forecasts on the matched testing sample.
#[derive(Default)]
pub(super) struct ReportingDepth {
    steps: Option<usize>,
    unknown: bool,
    mixed: bool,
}

impl ReportingDepth {
    pub(super) fn observe(&mut self, point: &ForecastPoint) {
        // Alignment has already checked the named release and its issue date.
        if let Some(steps) = point.base_id.as_ref().and(point.steps) {
            self.mixed |= self.steps.replace(steps).is_some_and(|old| old != steps);
        } else {
            self.unknown = true;
        }
    }

    pub(super) fn verified(
        &self,
        horizon: u32,
        post_close: bool,
    ) -> std::result::Result<usize, &'static str> {
        if post_close {
            Err("Post-close estimates do not support fiscal-horizon inference")
        } else if horizon == 0 {
            Err("Current-period estimates do not support fiscal-horizon inference")
        } else if self.mixed {
            Err("Reporting depths differ across matched forecasts")
        } else {
            self.steps
                .filter(|_| !self.unknown)
                .ok_or("Reporting depth at issue is unverified")
        }
    }
}

// Matched rows refer directly to the validated schedule, submissions and releases.
// Keep the first (possibly excluded) schedule record to identify an empty group.
pub(crate) struct ForecastGroup<'a> {
    pub first: &'a ForecastMatch,
    pub earliest_cutoff: i32,
    pub rows: Vec<&'a ForecastMatch>,
    pub excluded: usize,
    pub depth: std::result::Result<usize, &'static str>,
}

pub(crate) fn groups<'a>(
    spec: &'a ForecastEvaluationSpec,
    rows: &'a [ForecastMatch],
) -> impl Iterator<Item = Result<ForecastGroup<'a>>> {
    let mut work = 0usize;
    let k = spec.models.len();
    rows.chunk_by(|a, b| series(a) == series(b))
        .map(move |group| {
            let first = &group[0];
            let mut depth = ReportingDepth::default();
            let mut rows = Vec::new();
            for row in group.iter().filter(|r| r.exclusion.is_none()) {
                for &i in row.forecast_rows.iter().flatten() {
                    depth.observe(&spec.forecasts[i]);
                }
                rows.push(row);
            }
            let depth = depth
                .verified(first.horizon, first.post_close)
                .and_then(|d| {
                    (rows.len() > d)
                        .then_some(d)
                        .ok_or("Matched count must exceed reporting depth")
                });
            work = work.saturating_add(
                k.saturating_mul(k)
                    .saturating_mul(rows.len())
                    .saturating_mul(depth.unwrap_or(1)),
            );
            crate::check_work(work, "Forecast comparison")?;
            Ok(ForecastGroup {
                first,
                earliest_cutoff: group
                    .iter()
                    .map(|r| r.schedule.cutoff)
                    .min()
                    .unwrap_or(first.schedule.cutoff),
                excluded: group.len() - rows.len(),
                rows,
                depth,
            })
        })
}

pub(super) fn summarize(
    group: ForecastGroup<'_>,
    spec: &ForecastEvaluationSpec,
) -> Result<ForecastSummary> {
    let mut losses: Vec<_> = (0..spec.models.len()).map(|_| Losses::default()).collect();
    let mut dates = Vec::new();
    let mut actuals = Vec::new();
    let first = group.first;
    for row in group.rows {
        let actual = row.actual_index()?;
        let value = spec.actuals[actual].value;
        actuals.push(value);
        for (point, column) in row
            .matched_forecasts(&spec.forecasts, "Missing matched forecast")?
            .into_iter()
            .zip(&mut losses)
        {
            column.push(point, value)?;
        }
        dates.push(i64::from(row.schedule.origin));
    }
    let matched = dates.len();
    let suppression = group.depth.err();
    let mut summary = ForecastSummary {
        issuer: first.schedule.issuer.clone(),
        unit: first.schedule.unit.clone(),
        slot: first.schedule.slot.clone(),
        scenario: first.schedule.scenario.clone(),
        cohort: first.schedule.cohort.clone(),
        post_close: first.post_close,
        policy: spec.policy,
        inference_unavailable: suppression.map(str::to_owned),
        tested_depth: group.depth.ok(),
        target: first.schedule.target.clone(),
        horizon: first.horizon,
        matched,
        excluded: group.excluded,
        scores: BTreeMap::new(),
        comparisons: Vec::new(),
        lag_pairs: Vec::new(),
    };
    if matched > 0 {
        let lags = summary.tested_depth.unwrap_or(1);
        if let Some(depth) = summary.tested_depth {
            summary.lag_pairs = lag_counts(&dates, depth);
        }
        for (name, column) in spec.models.iter().zip(&losses) {
            summary.scores.insert(
                name.clone(),
                column.score(&dates, &actuals, lags, suppression)?,
            );
        }
        comparisons(spec, &losses, &mut summary, &dates, &actuals)?;
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercise the numerical kernels independently of eligibility. In particular
    // depth one cannot occur in the pre-close forward reporting workflow.
    #[test]
    fn pure_loss_and_calibration_kernels_match_all_r_reference_depths() {
        #[derive(serde::Deserialize)]
        struct ComparisonRef {
            first: String,
            second: String,
            mean_difference: f64,
            relative_improvement: Option<f64>,
            statistic: Option<f64>,
            p_value: Option<f64>,
        }
        #[derive(serde::Deserialize)]
        struct Reference {
            horizon: usize,
            origins: Vec<i64>,
            actual: Vec<f64>,
            loss: ForecastLoss,
            predictions: BTreeMap<String, Vec<f64>>,
            adjustment: ForecastAdjustment,
            lag_pairs: Vec<usize>,
            calibration: BTreeMap<String, ForecastCalibration>,
            comparisons: Vec<ComparisonRef>,
        }
        let suite = finstack_quant_test_utils::golden::load_suite_from_str::<Reference>(
            include_str!("../../tests/golden/forecast_inference.json"),
        )
        .unwrap();
        let close = |a: Option<f64>, b: Option<f64>| {
            let (a, b) = (a.unwrap(), b.unwrap());
            assert!((a - b).abs() <= 1e-10 + 1e-8 * b.abs(), "{a} vs {b}");
        };
        for case in suite.cases {
            let depth = case.horizon;
            assert_eq!(lag_counts(&case.origins, depth), case.lag_pairs);
            for (name, expected) in case.calibration {
                let points: Vec<_> = case.predictions[&name]
                    .iter()
                    .map(|&value| ForecastPoint {
                        value: Some(value),
                        ..Default::default()
                    })
                    .collect();
                let mut column = Losses::default();
                for (point, &y) in points.iter().zip(&case.actual) {
                    column.push(point, y).unwrap();
                }
                let cal = column
                    .score(&case.origins, &case.actual, depth, None)
                    .unwrap()
                    .calibration;
                close(cal.intercept, expected.intercept);
                close(cal.slope, expected.slope);
                close(cal.statistic, expected.statistic);
                close(cal.p_value, expected.p_value);
            }
            for expected in case.comparisons {
                let differences: Vec<_> = case
                    .actual
                    .iter()
                    .enumerate()
                    .map(|(i, &y)| {
                        Variation::new()
                            .loss(
                                case.loss,
                                case.predictions[&expected.first][i],
                                case.predictions[&expected.second][i],
                                y,
                            )
                            .unwrap()
                    })
                    .collect();
                let mean_difference = average(&differences).unwrap();
                close(Some(mean_difference), Some(expected.mean_difference));
                let mut pair = ForecastComparison {
                    first: expected.first,
                    second: expected.second,
                    mean_difference,
                    relative_improvement: expected.relative_improvement,
                    statistic: None,
                    p_value: None,
                    adjustment: case.adjustment,
                    unavailable: None,
                };
                pair.test(&case.origins, depth, &differences).unwrap();
                close(pair.statistic, expected.statistic);
                close(pair.p_value, expected.p_value);
            }
        }
    }

    #[test]
    fn extreme_and_zero_forecast_errors_preserve_exact_mae_and_rmse() {
        for mag in [1.0e-240, 1.0e-200, 1.0e200, 1.0e240, 0.0] {
            let col = Losses {
                errors: vec![mag],
                forecasts: vec![mag],
                ..Default::default()
            };
            let score = col.score(&[1], &[0.0], 1, None).unwrap();
            assert_eq!(score.bias, mag);
            assert_eq!(score.mae, mag);
            assert_eq!(score.rmse, mag);
        }
    }

    #[test]
    fn extreme_scale_calibration_degrades_to_unavailable() {
        let col = Losses {
            forecasts: vec![0.0, 1.0e-200, 2.0e-200, 3.0e-200],
            ..Default::default()
        };
        let actuals = [0.0, 1.0e200, 2.0e200, 3.1e200];
        let cal = col
            .calibration(&[1, 2, 3, 4], &actuals, 1, -1.525e200, None)
            .expect("core representation error must degrade to unavailable");
        assert_eq!(
            cal.unavailable.as_deref(),
            Some("Calibration regression is numerically unresolved")
        );
        assert_eq!(cal.intercept, None);
        assert_eq!(cal.slope, None);
        assert_eq!(cal.statistic, None);
        assert_eq!(cal.p_value, None);
    }
}
