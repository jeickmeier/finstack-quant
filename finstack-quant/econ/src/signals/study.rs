use super::forward::{ForwardReturns, ForwardRow};
use crate::{
    HacKernel, check_workspace, hac::long_run, normal_critical,
    regression::bootstrap::default_level,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        special_functions::norm_cdf,
        stats::{LeastSquares, correlation, mean, std_dev},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Characteristics and portfolio choices for signal research.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalSpec {
    /// Exact name of a panel characteristic. Larger scores enter higher portfolios.
    pub signal: String,
    /// At least two equally weighted portfolios, sorted low to high.
    pub quantiles: usize,
    /// Largest Bartlett lag in decision periods, at least the holding horizon minus one.
    pub bandwidth: usize,
    /// Two-sided pointwise confidence level in (0, 1), default 0.95.
    #[serde(default = "default_level")]
    pub level: f64,
}

/// Equally weighted mean across valid dates and a pointwise test of zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DateMean {
    /// Count of decision dates with a valid estimate.
    pub n_dates: usize,
    /// Mean in the original units, absent if there were no valid dates.
    pub mean: Option<f64>,
    /// Sample standard deviation over dates, absent with fewer than two.
    pub std_dev: Option<f64>,
    /// Mean divided by sample deviation without annualization, when resolved.
    pub information_ratio: Option<f64>,
    /// Bartlett HAC standard error of the mean with no degrees-of-freedom correction.
    pub std_error: Option<f64>,
    /// Mean divided by HAC standard error, when supported.
    pub statistic: Option<f64>,
    /// Asymptotic two-sided standard normal probability.
    pub p_value: Option<f64>,
    /// Lower normal confidence bound in mean units.
    pub lower: Option<f64>,
    /// Upper normal confidence bound in mean units.
    pub upper: Option<f64>,
    /// Reason for withholding inference, absent when the test is supported.
    pub unavailable: Option<String>,
}

/// A single cross section of signal and holding-period performance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalDate {
    /// Decision period before waiting and holding.
    pub period: i32,
    /// Members with an observable signal at the decision.
    pub eligible: usize,
    /// Members with both signal and realized return.
    pub matched: usize,
    /// Pearson correlation on matched entities.
    pub ic: Option<f64>,
    /// Spearman correlation using average ranks for ties on matched entities.
    pub rank_ic: Option<f64>,
    /// Reason for missing correlations.
    pub unavailable: Option<String>,
    /// Number initially assigned to each quantile from low to high.
    pub counts: Vec<usize>,
    /// Decimal mean returns. Empty and incompletely observed portfolios are absent.
    pub quantiles: Vec<Option<f64>>,
    /// Highest minus lowest portfolio return when both are observed.
    pub spread: Option<f64>,
}

/// Cross-sectional history and independent date averages at a fixed entry delay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalDelay {
    /// Number of periods waited before entry.
    pub delay: usize,
    /// Each decision cross section, oldest first.
    pub dates: Vec<SignalDate>,
    /// Mean information coefficient across dates.
    pub ic: DateMean,
    /// Mean rank information coefficient across dates.
    pub rank_ic: DateMean,
    /// Mean holding-period returns in ascending signal order.
    pub quantiles: Vec<DateMean>,
    /// Mean paired high-minus-low return over dates with both portfolios.
    pub spread: DateMean,
}

/// Signal predictiveness by entry delay, keeping the investment horizon fixed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalStudy {
    /// Characteristic, quantile count, confidence and inference settings.
    pub spec: SignalSpec,
    /// Number of periods held after each delay.
    pub horizon: usize,
    /// Signal decay profile, sorted by delay.
    pub delays: Vec<SignalDelay>,
}

fn groups(panel: &ForwardReturns, bandwidth: usize, width: usize) -> Result<Vec<&ForwardRow>> {
    panel.validate(bandwidth)?;
    let n = panel.rows.len();
    check_workspace(n.saturating_mul(64usize.saturating_add(24usize.saturating_mul(width))))?;
    let mut rows: Vec<_> = panel.rows.iter().collect();
    rows.sort_unstable_by_key(|r| (r.delay, r.period, r.entity.as_str()));
    if rows.windows(2).any(|w| {
        w[0].period == w[1].period && w[0].delay == w[1].delay && w[0].entity == w[1].entity
    }) {
        return Err(Error::Validation(
            "Duplicate entity, period and delay in research panel".into(),
        ));
    }
    Ok(rows)
}

fn covariance(
    dates: &[i64],
    columns: &[&[f64]],
    bandwidth: usize,
) -> Result<Option<Vec<Vec<f64>>>> {
    if dates.len() < 2 || dates.len() <= bandwidth {
        return Ok(None);
    }
    let mut cov = long_run(dates, columns, bandwidth, HacKernel::Bartlett, true)?;
    for x in cov.iter_mut().flatten() {
        *x /= dates.len() as f64;
    }
    Ok(Some(cov))
}

fn summary(values: &[f64], variance: Option<f64>, critical: f64) -> Result<DateMean> {
    let mut result = DateMean {
        n_dates: values.len(),
        mean: mean(values)?,
        std_dev: std_dev(values)?,
        information_ratio: None,
        std_error: None,
        statistic: None,
        p_value: None,
        lower: None,
        upper: None,
        unavailable: None,
    };
    let (Some(avg), Some(sd)) = (result.mean, result.std_dev) else {
        result.unavailable = Some("Fewer than two usable dates".into());
        return Ok(result);
    };
    let noise = values.iter().map(|x| x.abs()).fold(0.0, f64::max) * 64.0 * f64::EPSILON;
    if sd > noise {
        result.information_ratio = Some(avg / sd);
    }
    let Some(v) = variance else {
        result.unavailable = Some("Too few usable dates for the requested lag".into());
        return Ok(result);
    };
    let se = v.sqrt();
    if sd <= noise || se <= noise {
        result.unavailable = Some("Unresolved variation across dates".into());
        return Ok(result);
    }
    let (z, lower, upper) = (avg / se, avg - critical * se, avg + critical * se);
    if !z.is_finite() || !lower.is_finite() || !upper.is_finite() {
        return Err(Error::Internal(
            "Date mean inference is unrepresentable".into(),
        ));
    }
    result.std_error = Some(se);
    result.statistic = Some(z);
    result.p_value = Some(2.0 * norm_cdf(-z.abs())?);
    result.lower = Some(lower);
    result.upper = Some(upper);
    Ok(result)
}

// Midpoints of tied rank intervals, zero based. One set of midpoints for
// portfolio assignment before outcomes, another on matched pairs for IC.
fn ranks(values: &[f64]) -> Vec<f64> {
    let mut order: Vec<_> = (0..values.len()).collect();
    order.sort_unstable_by(|&i, &j| values[i].total_cmp(&values[j]));
    let mut ranks = vec![0.0; values.len()];
    let mut start = 0;
    for tie in order.chunk_by(|&i, &j| values[i] == values[j]) {
        let midpoint = start as f64 + (tie.len() - 1) as f64 * 0.5;
        for &i in tie {
            ranks[i] = midpoint;
        }
        start += tie.len();
    }
    ranks
}

fn signal_date(rows: &[&ForwardRow], column: usize, q: usize) -> Result<SignalDate> {
    let (scores, outcomes): (Vec<_>, Vec<_>) = rows
        .iter()
        .filter_map(|r| Some((r.values[column]?, r.outcome)))
        .unzip();
    let mut counts = vec![0; q];
    let mut portfolios = vec![Vec::new(); q];
    let mut x = Vec::new();
    let mut y = Vec::new();
    for ((&score, outcome), rank) in scores.iter().zip(outcomes).zip(ranks(&scores)) {
        let bucket = ((rank + 0.5) * q as f64 / scores.len() as f64).floor() as usize;
        counts[bucket] += 1;
        if let Some(value) = outcome {
            portfolios[bucket].push(value);
            x.push(score);
            y.push(value);
        }
    }
    let quantiles = portfolios
        .iter()
        .zip(&counts)
        .map(|(returns, &n)| {
            if returns.len() == n {
                mean(returns)
            } else {
                Ok(None)
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let spread = quantiles[q - 1].zip(quantiles[0]).map(|(hi, lo)| hi - lo);
    let ic = correlation(&x, &y)?;
    let rank_ic = correlation(&ranks(&x), &ranks(&y))?;
    let unavailable = ic.is_none().then(|| {
        if x.len() < 2 {
            "Too few matched entities".into()
        } else {
            "Constant signal or return".into()
        }
    });
    Ok(SignalDate {
        period: rows[0].period,
        eligible: scores.len(),
        matched: x.len(),
        ic,
        rank_ic,
        unavailable,
        counts,
        quantiles,
        spread,
    })
}

fn signal_delay(
    rows: &[&ForwardRow],
    column: usize,
    spec: &SignalSpec,
    critical: f64,
) -> Result<SignalDelay> {
    let dates = rows
        .chunk_by(|a, b| a.period == b.period)
        .map(|s| signal_date(s, column, spec.quantiles))
        .collect::<Result<Vec<_>>>()?;
    let summarize = |field: &dyn Fn(&SignalDate) -> Option<f64>| {
        let (times, values): (Vec<_>, Vec<_>) = dates
            .iter()
            .filter_map(|d| Some((i64::from(d.period), field(d)?)))
            .unzip();
        let variance = covariance(&times, &[&values], spec.bandwidth)?.map(|m| m[0][0]);
        summary(&values, variance, critical)
    };
    let quantiles = (0..spec.quantiles)
        .map(|q| summarize(&|d| d.quantiles[q]))
        .collect::<Result<Vec<_>>>()?;
    Ok(SignalDelay {
        delay: rows[0].delay,
        ic: summarize(&|d| d.ic)?,
        rank_ic: summarize(&|d| d.rank_ic)?,
        spread: summarize(&|d| d.spread)?,
        quantiles,
        dates,
    })
}

/// Calculate IC, rank IC, equal-weight quantile performance and signal decay.
///
/// Bucket membership uses the midpoint of each tied group's percentile
/// interval, with exact cutoffs joining the higher bucket. Missing returns
/// invalidate that portfolio. Correlations use pairwise complete entities.
/// Date means have equal date weights and pointwise Bartlett HAC inference.
///
/// # Arguments
///
/// * `panel` - Output of [`crate::forward_returns()`] or prepared decision rows with
///   one simple decimal return per entity, date and execution delay.
/// * `spec` - Signal label, number of quantiles, maximum HAC lag and coverage.
///
/// # Errors
///
/// Rejects invalid names, values, duplicate keys, insufficient overlap
/// bandwidth, invalid coverage or quantiles, excessive work and numerical errors.
pub fn signal_study(panel: &ForwardReturns, spec: &SignalSpec) -> Result<SignalStudy> {
    let critical = normal_critical(spec.level)?;
    let column = panel
        .names
        .iter()
        .position(|n| n == &spec.signal)
        .ok_or_else(|| Error::Validation("Unknown signal".into()))?;
    if spec.quantiles < 2 {
        return Err(Error::Validation(
            "At least two portfolios are required".into(),
        ));
    }
    let rows = groups(panel, spec.bandwidth, spec.quantiles)?;
    let delays = rows
        .chunk_by(|a, b| a.delay == b.delay)
        .map(|s| signal_delay(s, column, spec, critical))
        .collect::<Result<Vec<_>>>()?;
    Ok(SignalStudy {
        spec: spec.clone(),
        horizon: panel.horizon,
        delays,
    })
}

/// Cross-sectional regression inference settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FamaMacBethSpec {
    /// Bartlett bandwidth in decision periods, at least the holding horizon minus one.
    pub bandwidth: usize,
    /// Two-sided pointwise confidence level in (0, 1), default 0.95.
    #[serde(default = "default_level")]
    pub level: f64,
}

/// One cross-sectional regression using the available entities at a date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FamaMacBethDate {
    /// Historical decision period.
    pub period: i32,
    /// Number of entities in the decision universe.
    pub eligible: usize,
    /// Number with observed returns and complete characteristics.
    pub matched: usize,
    /// Intercept followed by slopes in panel order, absent for unsupported fits.
    pub coefficients: Option<Vec<f64>>,
    /// Reason this date was excluded from cross-date inference.
    pub unavailable: Option<String>,
}

/// Date-weighted estimates and their joint covariance at a single entry delay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FamaMacBethDelay {
    /// Waiting periods before the holding window begins.
    pub delay: usize,
    /// Time-ordered coefficient estimates, including failed dates.
    pub dates: Vec<FamaMacBethDate>,
    /// Average intercept and premia in decimal return per predictor unit.
    pub coefficients: Vec<DateMean>,
    /// Bartlett HAC covariance of mean coefficients in the same order on both axes.
    /// Absent if fewer than two dates support estimation or bandwidth exceeds N−1.
    pub covariance: Option<Vec<Vec<f64>>>,
}

/// Fama–MacBeth cross-sectional results by entry delay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FamaMacBethFit {
    /// Bandwidth and interval coverage.
    pub spec: FamaMacBethSpec,
    /// Labels for coefficients and both covariance axes. Intercept first.
    pub names: Vec<String>,
    /// Number of periods held after each delay.
    pub horizon: usize,
    /// Results sorted by entry delay.
    pub delays: Vec<FamaMacBethDelay>,
}

fn premia_date(rows: &[&ForwardRow], k: usize) -> Result<FamaMacBethDate> {
    let mut x = Vec::new();
    let mut y = Vec::new();
    for row in rows {
        if let Some(r) = row.outcome
            && row.values.iter().all(Option::is_some)
        {
            x.extend(row.values.iter().flatten().copied());
            y.push(r);
        }
    }
    let (coefficients, unavailable) = match LeastSquares::fit(&x, k, &y, true, None) {
        Ok(fit) => (Some(fit.coefficients().to_vec()), None),
        Err(Error::Validation(reason)) => (None, Some(reason)),
        Err(e) => return Err(e),
    };
    Ok(FamaMacBethDate {
        period: rows[0].period,
        eligible: rows.len(),
        matched: y.len(),
        coefficients,
        unavailable,
    })
}

fn premia_delay(
    rows: &[&ForwardRow],
    k: usize,
    spec: &FamaMacBethSpec,
    critical: f64,
) -> Result<FamaMacBethDelay> {
    let dates = rows
        .chunk_by(|a, b| a.period == b.period)
        .map(|s| premia_date(s, k))
        .collect::<Result<Vec<_>>>()?;
    let mut times = Vec::new();
    let mut columns = vec![Vec::new(); k + 1];
    for date in &dates {
        if let Some(coefs) = &date.coefficients {
            times.push(i64::from(date.period));
            for (col, &b) in columns.iter_mut().zip(coefs) {
                col.push(b);
            }
        }
    }
    let refs: Vec<_> = columns.iter().map(Vec::as_slice).collect();
    let covariance = covariance(&times, &refs, spec.bandwidth)?;
    let coefficients = columns
        .iter()
        .enumerate()
        .map(|(i, x)| summary(x, covariance.as_ref().map(|m| m[i][i]), critical))
        .collect::<Result<Vec<_>>>()?;
    Ok(FamaMacBethDelay {
        delay: rows[0].delay,
        dates,
        coefficients,
        covariance,
    })
}

/// Estimate Fama–MacBeth risk premia and exact-period HAC uncertainty.
///
/// Each cross section regresses the forward return on a constant and all
/// characteristics. A usable cross section needs a full-rank design and
/// more complete entities than coefficients, including the intercept.
/// Report unsupported dates without bridging calendar gaps. Each usable
/// date gets equal weight.
///
/// # Arguments
///
/// * `panel` - Output of [`crate::forward_returns()`] or prepared rows with decimal holding
///   returns and decision-time predictors. Supply each entity once per period and delay.
/// * `spec` - Bartlett lag choice and confidence level for normal intervals.
///
/// # Errors
///
/// Rejects malformed panels, invalid confidence, insufficient overlap
/// bandwidth, excessive workspace or work, and unresolved numerical fits.
pub fn fama_macbeth(panel: &ForwardReturns, spec: &FamaMacBethSpec) -> Result<FamaMacBethFit> {
    let critical = normal_critical(spec.level)?;
    let k = panel.names.len();
    let rows = groups(panel, spec.bandwidth, k)?;
    if rows.len().saturating_mul(k).saturating_mul(k) > 1_000_000_000 {
        return Err(Error::Validation(
            "Fama–MacBeth regression work limit exceeded".into(),
        ));
    }
    let delays = rows
        .chunk_by(|a, b| a.delay == b.delay)
        .map(|s| premia_delay(s, k, spec, critical))
        .collect::<Result<Vec<_>>>()?;
    Ok(FamaMacBethFit {
        spec: spec.clone(),
        names: std::iter::once("intercept".into())
            .chain(panel.names.iter().cloned())
            .collect(),
        horizon: panel.horizon,
        delays,
    })
}
