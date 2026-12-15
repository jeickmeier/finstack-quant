//! Point, calibration, paired loss and predictive quantile scores on the matched sample.

use crate::evaluation::forecast::{
    ForecastAdjustment, ForecastCalibration, ForecastComparison, ForecastEvaluationSpec,
    ForecastIntervalScore, ForecastLoss, ForecastMatch, ForecastPoint, ForecastQuantileScore,
    ForecastScore, ForecastSummary,
};
use crate::{
    regression::linear::negligible_residual,
    series::correlogram::{bartlett_hac, lag_counts},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        special_functions::{chi_squared_survival, norm_cdf, student_t_cdf},
        stats::{LeastSquares, mean},
        summation::neumaier_sum,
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
        return Err(Error::Internal(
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
        let mut previous = None;
        let mut crossed = false;
        for (j, value) in [p.p10, p.p50, p.p90].into_iter().enumerate() {
            let Some(q) = value else { continue };
            below[j] += usize::from(y < q);
            ties[j] += usize::from(y == q);
            losses[j].push(pinball(levels[j], q, y)?);
            crossed |= previous.is_some_and(|v| v > q);
            previous = Some(q);
        }
        if crossed {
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

pub(crate) fn point_difference(
    loss: ForecastLoss,
    first: f64,
    second: f64,
    actual: f64,
) -> Result<f64> {
    let (x, y) = (first - actual, second - actual);
    // Pair before subtracting the actual. If it dwarfs both forecasts their
    // separately rounded errors may be identical.
    let delta = x.signum()
        * if x.signum() == y.signum() {
            first - second
        } else {
            neumaier_sum([first, -actual, second, -actual])?
        };
    match loss {
        ForecastLoss::Absolute => Ok(delta),
        ForecastLoss::Squared if delta == 0.0 => Ok(0.0),
        ForecastLoss::Squared => {
            let value = delta * (x.abs() + y.abs());
            if !value.is_finite() || value == 0.0 {
                return Err(Error::Internal(
                    "Squared loss difference cannot be represented".into(),
                ));
            }
            Ok(value)
        }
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

fn average(values: &[f64]) -> Result<f64> {
    mean(values)?.ok_or_else(|| Error::Internal("Missing matched forecast errors".into()))
}

impl<'a> Losses<'a> {
    fn push(&mut self, point: &'a ForecastPoint, actual: f64) -> Result<()> {
        let value = point
            .value
            .ok_or_else(|| Error::Internal("Missing forecast in a complete comparison".into()))?;
        self.points.push((point, actual));
        self.errors.push(value - actual);
        self.forecasts.push(value);
        if let (Some(lo), Some(hi)) = (point.lower, point.upper) {
            self.intervals += 1;
            self.covered += usize::from((lo..=hi).contains(&actual));
        }
        Ok(())
    }

    fn score(
        &self,
        dates: &[i64],
        actuals: &[f64],
        horizon: usize,
        suppression: Option<&str>,
    ) -> Result<ForecastScore> {
        let bias = average(&self.errors)?;
        let mut values: Vec<_> = self.errors.iter().map(|e| e.abs()).collect();
        let mae = average(&values)?;
        let scale = values.iter().copied().fold(0.0, f64::max);
        let rmse = if scale > 0.0 {
            for value in &mut values {
                *value = (*value / scale).powi(2);
            }
            let rms = scale * average(&values)?.sqrt();
            if !rms.is_finite() || rms == 0.0 {
                return Err(Error::Internal(
                    "Forecast RMSE cannot be represented".into(),
                ));
            }
            rms
        } else {
            0.0
        };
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
            calibration: self.calibration(dates, actuals, horizon, bias, suppression),
        })
    }

    fn calibration(
        &self,
        dates: &[i64],
        actuals: &[f64],
        horizon: usize,
        bias: f64,
        suppression: Option<&str>,
    ) -> ForecastCalibration {
        let mut result = ForecastCalibration::default();
        if let Some(reason) = suppression {
            result.unavailable = Some(reason.into());
            return result;
        }
        if dates.len() < 3 {
            result.unavailable = Some("Calibration needs at least three matched forecasts".into());
            return result;
        }
        if self.forecasts.iter().all(|&x| x == self.forecasts[0]) {
            result.unavailable =
                Some("Constant forecasts cannot identify a calibration slope".into());
            return result;
        }
        // Fit the realized levels directly. When a prediction dominates its
        // outcome the rounded forecast error can lose the entire realization.
        let Ok(fit) = LeastSquares::fit(&self.forecasts, 1, actuals, true, None) else {
            result.unavailable = Some("Calibration regression is numerically unresolved".into());
            return result;
        };
        result.intercept = Some(fit.coefficients()[0]);
        result.slope = Some(fit.coefficients()[1]);
        if dates.len() <= horizon {
            result.unavailable = Some("Matched count must exceed the forecast horizon".into());
        } else if negligible_residual(fit.residuals(), actuals, true) {
            result.unavailable = Some("Calibration has no residual variation".into());
        } else if let Ok((statistic, p_value)) = calibration_wald(&fit, dates, horizon, bias) {
            result.statistic = Some(statistic);
            result.p_value = Some(p_value);
        } else {
            result.unavailable =
                Some("Calibration covariance is singular or numerically unresolved".into());
        }
        result
    }
}

fn calibration_wald(
    fit: &LeastSquares,
    dates: &[i64],
    horizon: usize,
    bias: f64,
) -> Result<(f64, f64)> {
    let n = dates.len();
    // Center the forecast regressor for the joint restrictions. The
    // intercept restriction then becomes mean(actual − forecast) = 0,
    // with influence residual/n, and the slope restriction is unchanged.
    let mut influence = fit.coefficient_weights()?;
    let (a, b) = influence.split_at_mut(n);
    for (i, &residual) in fit.residuals().iter().enumerate() {
        a[i] = residual / n as f64;
        b[i] *= residual;
    }
    let cov = bartlett_hac(dates, horizon, a, Some(b), false)?;
    // HAC divides by n. Multiplying back gives the sandwich for the
    // coefficient influences. Standardize before judging numerical rank.
    let sx = cov[0][0].sqrt();
    let sy = cov[1][1].sqrt();
    let rho = cov[0][1] / sx / sy;
    let determinant = 1.0 - rho * rho;
    if !determinant.is_finite() || determinant <= 16.0 * f64::EPSILON {
        return Err(Error::Internal("Singular calibration covariance".into()));
    }
    let root_n = (n as f64).sqrt();
    let x = -bias / sx / root_n;
    let y = (fit.coefficients()[1] - 1.0) / sy / root_n;
    let statistic = x * x + (y - rho * x).powi(2) / determinant;
    if !statistic.is_finite() {
        return Err(Error::Internal("Calibration statistic overflowed".into()));
    }
    Ok((statistic, chi_squared_survival(statistic, 2)?))
}

impl ForecastComparison {
    fn test(&mut self, dates: &[i64], horizon: usize, differences: &[f64]) -> Result<()> {
        let n = dates.len();
        if n <= horizon {
            self.unavailable = Some("Matched count must exceed the forecast horizon".into());
            return Ok(());
        }
        let scale = differences.iter().map(|d| d.abs()).fold(0.0, f64::max);
        if differences.iter().all(|d| *d == differences[0]) {
            self.unavailable = Some("The paired loss difference has zero variance".into());
            return Ok(());
        }
        let scaled: Vec<_> = differences.iter().map(|d| d / scale).collect();
        let variance = bartlett_hac(dates, horizon, &scaled, None, true)?[0][0];
        let statistic = (self.mean_difference / scale) / (variance / n as f64).sqrt();
        if !statistic.is_finite() {
            self.unavailable = Some("Long-run loss variance is numerically unresolved".into());
            return Ok(());
        }
        let (statistic, p_value) = match self.adjustment {
            ForecastAdjustment::Hln => {
                let gap = (n - horizon) as f64;
                let t = statistic * ((gap * (gap + 1.0)).sqrt() / n as f64);
                (t, 2.0 * student_t_cdf(-t.abs(), (n - 1) as f64)?)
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
            for (row, &actual) in actuals.iter().enumerate() {
                differences.push(point_difference(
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
            if let Some(reason) = &summary.inference_unavailable {
                pair.unavailable = Some(reason.clone());
            } else if pair
                .test(dates, summary.horizon as usize, &differences)
                .is_err()
            {
                pair.unavailable = Some("Paired loss test is numerically unresolved".into());
            }
            summary.comparisons.push(pair);
        }
    }
    Ok(())
}

pub(crate) fn summarize(
    rows: &[ForecastMatch],
    spec: &ForecastEvaluationSpec,
    work: &mut usize,
) -> Result<ForecastSummary> {
    let k = spec.models.len();
    let mut losses: Vec<_> = (0..k).map(|_| Losses::default()).collect();
    let mut dates = Vec::new();
    let mut unsupported = false;
    let mut actuals = Vec::new();
    for row in rows.iter().filter(|r| r.exclusion.is_none()) {
        let actual = row
            .actual_row
            .ok_or_else(|| Error::Internal("Missing matched actual".into()))?;
        let value = spec.actuals[actual].value;
        actuals.push(value);
        for (index, column) in row.forecast_rows.iter().zip(&mut losses) {
            let i = index.ok_or_else(|| Error::Internal("Missing matched forecast".into()))?;
            let p = &spec.forecasts[i];
            let first = row
                .first_actual_row
                .ok_or_else(|| Error::Internal("Missing first release in matched sample".into()))?;
            unsupported |= p
                .steps
                .map_or(spec.actuals[first].available > row.period_end, |steps| {
                    steps > row.horizon as usize
                });
            column.push(p, value)?;
        }
        dates.push(i64::from(row.origin));
    }
    let matched = dates.len();
    let horizon = rows[0].horizon as usize;
    let first = &rows[0];
    let suppression = if first.post_close {
        Some("Post-close estimates do not support fiscal-horizon inference")
    } else if horizon == 0 {
        Some("Current-period estimates do not support fiscal-horizon inference")
    } else if unsupported {
        Some("Reporting delays extend dependence beyond the fiscal horizon")
    } else {
        None
    };
    let mut summary = ForecastSummary {
        issuer: first.issuer.clone(),
        unit: first.unit.clone(),
        slot: first.slot.clone(),
        scenario: first.scenario.clone(),
        cohort: first.cohort.clone(),
        post_close: first.post_close,
        policy: spec.policy,
        inference_unavailable: suppression.map(str::to_owned),
        target: rows[0].target.clone(),
        horizon: rows[0].horizon,
        matched,
        excluded: rows.len() - matched,
        scores: BTreeMap::new(),
        comparisons: Vec::new(),
        lag_pairs: Vec::new(),
    };
    if matched > 0 {
        let eligible = matched > horizon && suppression.is_none();
        let lags = if eligible { horizon } else { 1 };
        *work = work.saturating_add(
            k.saturating_mul(k)
                .saturating_mul(matched)
                .saturating_mul(lags),
        );
        if *work > 1_000_000_000 {
            return Err(Error::Validation(
                "Forecast comparison exceeds the lag work limit".into(),
            ));
        }
        if eligible {
            summary.lag_pairs = lag_counts(&dates, horizon);
        }
        for (name, column) in spec.models.iter().zip(&losses) {
            summary.scores.insert(
                name.clone(),
                column.score(&dates, &actuals, horizon, suppression)?,
            );
        }
        comparisons(spec, &losses, &mut summary, &dates, &actuals)?;
    }
    Ok(summary)
}
