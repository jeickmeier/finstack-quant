//! Cross-sectional sorts and regressions over a fixed forward-return panel.
//!
//! Each delay has its own time series of estimates. Portfolio assignment precedes return
//! matching, so incomplete outcomes cannot move other names across buckets. Missing
//! estimates leave gaps on the original decision grid when accumulating lag products.

use super::forward::{ForwardReturns, ForwardRow};
use crate::{
    HacKernel, check_workspace, normal_critical, regression::bootstrap::default_level,
    series::correlogram::long_run,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        special_functions::{norm_cdf, student_t_cdf, student_t_inv_cdf},
        stats::{LeastSquares, RankedOrder, correlation, mean, midrank, midrank_bucket, std_dev},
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
    /// Number of equal-weight portfolios, at least two. Tied scores stay together, so some
    /// buckets can be empty even when there are many names.
    pub quantiles: usize,
    /// Largest Bartlett lag for direct signal studies, in decision periods. Use at least the
    /// holding horizon minus one. Gaps between usable dates retain their original spacing.
    pub bandwidth: usize,
    /// Two-sided pointwise confidence level in (0, 1), default 0.95.
    #[serde(default = "default_level")]
    pub level: f64,
}

/// Equally weighted mean across valid dates and a pointwise test of zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DateMean {
    /// Kernel used to weight calendar lag products of date-level summaries.
    pub kernel: HacKernel,
    /// Highest lag in decision periods, regardless of any gaps in the sample.
    pub bandwidth: usize,
    /// Maximum count of mutually nonoverlapping windows on retained dates.
    pub disjoint_windows: usize,
    /// Approximate Student degrees of freedom for automatic Parzen inference.
    /// Absent for direct Bartlett studies and unsupported date panels.
    pub reference_df: Option<f64>,
    /// Count of decision dates with a valid estimate.
    pub n_dates: usize,
    /// Mean in the original units, absent if there were no valid dates.
    pub mean: Option<f64>,
    /// Sample standard deviation over dates, absent with fewer than two.
    pub std_dev: Option<f64>,
    /// Mean divided by sample deviation without annualization, when resolved.
    pub information_ratio: Option<f64>,
    /// Calendar HAC standard error of the mean, absent when support or variation is
    /// insufficient. Automatic Parzen studies adjust for demeaning.
    pub std_error: Option<f64>,
    /// Mean divided by HAC standard error, when supported.
    pub statistic: Option<f64>,
    /// Two-sided p-value for a zero mean, absent when the standard error is withheld. Direct
    /// studies use a normal reference and automatic Parzen studies use Student’s t.
    pub p_value: Option<f64>,
    /// Lower pointwise confidence bound in mean units, absent without a standard error.
    pub lower: Option<f64>,
    /// Upper pointwise confidence bound in mean units, absent without a standard error.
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
    /// Pearson information coefficient on matched entities, absent with too few pairs or
    /// unresolved cross-sectional variation.
    pub ic: Option<f64>,
    /// Spearman information coefficient using average ranks within matched pairs, absent when
    /// their ranks cannot support correlation.
    pub rank_ic: Option<f64>,
    /// Reason the Pearson coefficient is absent. Portfolio results have separate coverage
    /// requirements.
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
    /// Equally weighted mean of available Pearson coefficients, with date counts and support
    /// for inference.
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

pub(crate) fn groups(panel: &ForwardReturns, width: usize) -> Result<Vec<&ForwardRow>> {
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

// Automatic studies use the same kernel across the whole cross section.
// The date grid and disjoint support can vary by statistic within a delay.
struct Inference {
    kernel: HacKernel,
    bandwidth: usize,
    disjoint_windows: usize,
    df: Option<f64>,
    critical: f64,
    covariance: Option<Vec<Vec<f64>>>,
}

/// Each column uses the same ordered decision dates. Equal-length windows
/// allow the earliest available start to maximize the number of disjoint
/// holdings. Keep all dates for covariance estimation, including overlaps.
fn inference(
    dates: &[i64],
    columns: &[&[f64]],
    horizon: usize,
    kernel: HacKernel,
    bandwidth: usize,
    level: f64,
) -> Result<Inference> {
    let mut next = i64::MIN;
    let mut disjoint_windows = 0;
    for &t in dates {
        if t >= next {
            disjoint_windows += 1;
            next = t + horizon as i64;
        }
    }
    let mut out = Inference {
        kernel,
        bandwidth,
        disjoint_windows,
        df: None,
        critical: normal_critical(level)?,
        covariance: None,
    };
    if disjoint_windows < 16 || dates.len() <= bandwidth {
        return Ok(out);
    }
    let n = dates.len() as f64;
    let mut cov = long_run(dates, columns, bandwidth, kernel, true)?;
    let mut divisor = n;
    if kernel == HacKernel::Parzen {
        // W contains exact-period kernel weights. Under independent scores,
        // demeaning reduces E[x'Wx] by a fraction d = 1'W1 / N². Use 1/d
        // as an approximate number of blocks for a finite-sample t reference.
        // The simulation in tests/reference/signal_evaluation.R checks its size.
        let mut mass = n;
        for (i, &t) in dates.iter().enumerate() {
            for &later in &dates[i + 1..] {
                let lag = (later - t) as usize;
                if lag > bandwidth {
                    break;
                }
                mass += 2. * kernel.weight(lag as f64 / (bandwidth + 1) as f64);
            }
        }
        let d = mass / (n * n);
        let df = 1. / d - 1.;
        if df < 5. {
            return Ok(out);
        }
        divisor *= 1. - d;
        out.df = Some(df);
        out.critical = -student_t_inv_cdf((1. - level) * 0.5, df)?;
    }
    for x in cov.iter_mut().flatten() {
        *x /= divisor;
    }
    out.covariance = Some(cov);
    Ok(out)
}

fn summary(values: &[f64], fit: &Inference, column: usize) -> Result<DateMean> {
    let mut result = DateMean {
        kernel: fit.kernel,
        bandwidth: fit.bandwidth,
        disjoint_windows: fit.disjoint_windows,
        reference_df: fit.df,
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
    let noise = crate::max_abs(values) * 64.0 * f64::EPSILON;
    if sd > noise {
        let ir = avg / sd;
        if !ir.is_finite() {
            return Err(Error::Computation(
                "Date mean information ratio is unrepresentable".into(),
            ));
        }
        result.information_ratio = Some(ir);
    }
    let Some(cov) = &fit.covariance else {
        result.unavailable = Some(if fit.disjoint_windows < 16 {
            "Fewer than 16 disjoint holding windows".into()
        } else if values.len() <= fit.bandwidth {
            "Too few usable dates for the requested lag".into()
        } else {
            "Fewer than six effective date blocks".into()
        });
        return Ok(result);
    };
    let v = cov[column][column];
    if !v.is_finite() || v < 0.0 {
        return Err(Error::Computation("Date mean variance is invalid".into()));
    }
    let se = v.sqrt();
    let se_noise = noise / (values.len() as f64).sqrt();
    if !se.is_finite() || sd <= noise || se <= se_noise {
        result.unavailable = Some("Unresolved variation across dates".into());
        return Ok(result);
    }
    let critical = fit.critical;
    let (z, lower, upper) = (avg / se, avg - critical * se, avg + critical * se);
    if !z.is_finite() || !lower.is_finite() || !upper.is_finite() {
        return Err(Error::Computation(
            "Date mean inference is unrepresentable".into(),
        ));
    }
    result.std_error = Some(se);
    result.statistic = Some(z);
    result.p_value = Some(
        2.0 * match fit.df {
            Some(df) => student_t_cdf(-z.abs(), df)?,
            None => norm_cdf(-z.abs())?,
        },
    );
    result.lower = Some(lower);
    result.upper = Some(upper);
    Ok(result)
}

// Midpoints of tied rank intervals, zero based. One set of midpoints for
// portfolio assignment before outcomes, another on matched pairs for IC.
fn midranks(values: &[f64]) -> Result<Vec<f64>> {
    let order = RankedOrder::new(values)?;
    let entries = order.entries();
    let mut ranks = vec![0.0; values.len()];
    for group in order.tie_groups() {
        let midpoint = midrank(group.start, group.end);
        for &(i, _) in &entries[group.start..group.end] {
            ranks[i] = midpoint;
        }
    }
    Ok(ranks)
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
    let order = RankedOrder::new(&scores)?;
    let n = order.len();
    let entries = order.entries();
    let mut assigned = vec![0usize; n];
    for group in order.tie_groups() {
        let bucket = midrank_bucket(group.start, group.end, n, q)?;
        for &(idx, _) in &entries[group.start..group.end] {
            assigned[idx] = bucket;
        }
    }
    for ((&score, outcome), bucket) in scores.iter().zip(outcomes).zip(assigned) {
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
    let rank_ic = correlation(&midranks(&x)?, &midranks(&y)?)?;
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

fn summarize_field(
    dates: &[SignalDate],
    horizon: usize,
    kernel: HacKernel,
    spec: &SignalSpec,
    field: impl Fn(&SignalDate) -> Option<f64>,
) -> Result<DateMean> {
    let (times, values): (Vec<_>, Vec<_>) = dates
        .iter()
        .filter_map(|d| Some((i64::from(d.period), field(d)?)))
        .unzip();
    let fit = inference(
        &times,
        &[&values],
        horizon,
        kernel,
        spec.bandwidth,
        spec.level,
    )?;
    summary(&values, &fit, 0)
}

fn signal_delay(
    rows: &[&ForwardRow],
    column: usize,
    spec: &SignalSpec,
    horizon: usize,
    kernel: HacKernel,
) -> Result<SignalDelay> {
    let dates = rows
        .chunk_by(|a, b| a.period == b.period)
        .map(|s| signal_date(s, column, spec.quantiles))
        .collect::<Result<Vec<_>>>()?;
    let quantiles = (0..spec.quantiles)
        .map(|q| summarize_field(&dates, horizon, kernel, spec, |d| d.quantiles[q]))
        .collect::<Result<Vec<_>>>()?;
    Ok(SignalDelay {
        delay: rows[0].delay,
        ic: summarize_field(&dates, horizon, kernel, spec, |d| d.ic)?,
        rank_ic: summarize_field(&dates, horizon, kernel, spec, |d| d.rank_ic)?,
        spread: summarize_field(&dates, horizon, kernel, spec, |d| d.spread)?,
        quantiles,
        dates,
    })
}

/// Calculate IC, rank IC, equal-weight quantile performance and signal decay.
///
/// Bucket membership uses the midpoint of each tied group's percentile
/// interval, with exact cutoffs joining the higher bucket. Missing returns
/// invalidate that portfolio. Correlations use pairwise complete entities.
/// Date means have equal date weights and pointwise Bartlett HAC inference
/// when at least 16 disjoint holding windows support the statistic.
///
/// # Arguments
///
/// * `panel` - A [`crate::ForwardReturns`] panel from [`crate::forward_returns()`] or
///   equivalent prepared rows. Supply each entity at most once per decision period and entry
///   delay. Preserve missing scores and simple decimal outcomes as absent cells so portfolio
///   membership and return coverage remain distinguishable.
/// * `spec` - [`crate::SignalSpec`] selects one exact characteristic label and at least two
///   equal-weight portfolios, sorted low to high. Set the Bartlett lag limit to at least
///   `panel.horizon - 1` to cover overlap. `level` is the two-sided coverage for each date
///   mean.
///
/// # Returns
///
/// One history per observed delay, with separate date means for each correlation, each
/// portfolio and the high-minus-low spread. A missing statistic drops only that date from
/// its own mean. Check [`crate::DateMean::unavailable`] before interpreting a test. See
/// [`crate::forward_returns()`] for a complete workflow.
///
/// # Errors
///
/// Rejects invalid names, values, duplicate keys, insufficient overlap
/// bandwidth, invalid coverage or quantiles, excessive work and numerical errors.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{ForwardReturns, ForwardRow, SignalSpec, signal_study};
///
/// let panel = ForwardReturns {
///     names: vec!["value".into()], horizon: 1, exclusions: vec![],
///     rows: [("A", 1., Some(-0.01)), ("B", 2., Some(0.03)), ("C", 3., None)]
///         .into_iter().map(|(id, score, outcome)| ForwardRow {
///             entity: id.into(), period: 5, delay: 0, values: vec![Some(score)],
///             outcome, unavailable: None,
///         }).collect(),
/// };
/// let fit = signal_study(&panel, &SignalSpec {
///     signal: "value".into(), quantiles: 2, bandwidth: 0, level: 0.95,
/// })?;
/// let date = &fit.delays[0].dates[0];
/// assert_eq!(date.eligible, 3);
/// assert_eq!(date.matched, 2);
/// assert!(date.spread.is_none()); // The high portfolio has a missing return.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Spearman (1904). [The Proof and Measurement of Association Between Two
///   Things](https://doi.org/10.2307/1412159). The rank information coefficient uses midranks
///   for ties.
/// * Newey and West (1987). [A Simple, Positive Semi-Definite, Heteroskedasticity and
///   Autocorrelation Consistent Covariance Matrix](https://doi.org/10.2307/1913610). Bartlett
///   weighting is applied to date-level estimates on the decision grid.
pub fn signal_study(panel: &ForwardReturns, spec: &SignalSpec) -> Result<SignalStudy> {
    panel.validate(spec.bandwidth)?;
    summarize_signal(
        panel,
        spec,
        &groups(panel, spec.quantiles)?,
        HacKernel::Bartlett,
    )
}

// Internal benchmark-relative outcomes can be below −1. The public raw-return API checks that bound.
pub(crate) fn summarize_signal(
    panel: &ForwardReturns,
    spec: &SignalSpec,
    rows: &[&ForwardRow],
    kernel: HacKernel,
) -> Result<SignalStudy> {
    normal_critical(spec.level)?;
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
    let delays = rows
        .chunk_by(|a, b| a.delay == b.delay)
        .map(|s| signal_delay(s, column, spec, panel.horizon, kernel))
        .collect::<Result<Vec<_>>>()?;
    Ok(SignalStudy {
        spec: spec.clone(),
        horizon: panel.horizon,
        delays,
    })
}

/// Lag cutoff and confidence level for the time series of cross-sectional coefficients.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FamaMacBethSpec {
    /// Maximum Bartlett lag for direct regression inference in decision periods. Use at least
    /// the holding horizon minus one, even when some cross sections fail.
    pub bandwidth: usize,
    /// Two-sided pointwise confidence level in (0, 1), default 0.95.
    #[serde(default = "default_level")]
    pub level: f64,
}

/// One cross-sectional regression using the available entities at a date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FamaMacBethDate {
    /// Decision period used as the HAC time index, before the entry delay.
    pub period: i32,
    /// Number of entities in the decision universe.
    pub eligible: usize,
    /// Number with observed returns and complete characteristics.
    pub matched: usize,
    /// Intercept followed by slopes in panel order, absent for unsupported fits.
    pub coefficients: Option<Vec<f64>>,
    /// Reason a cross section could not be estimated, such as rank deficiency or too few
    /// complete observations. Absent on successful dates.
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
    /// Calendar HAC covariance of mean coefficients in the same order on both axes.
    /// Absent when calendar support is insufficient for inference.
    pub covariance: Option<Vec<Vec<f64>>>,
}

/// Fama–MacBeth cross-sectional results by entry delay.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FamaMacBethFit {
    /// Calendar lag cutoff and pointwise confidence level applied to each coefficient mean.
    pub spec: FamaMacBethSpec,
    /// Labels for coefficients and both covariance axes. Intercept first.
    pub names: Vec<String>,
    /// Number of periods held after each delay.
    pub horizon: usize,
    /// One result per delay present in the panel, sorted by waiting time. Delays are never
    /// pooled for estimation.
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
    horizon: usize,
    kernel: HacKernel,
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
    let fit = inference(&times, &refs, horizon, kernel, spec.bandwidth, spec.level)?;
    let coefficients = columns
        .iter()
        .enumerate()
        .map(|(i, x)| summary(x, &fit, i))
        .collect::<Result<Vec<_>>>()?;
    Ok(FamaMacBethDelay {
        delay: rows[0].delay,
        dates,
        coefficients,
        covariance: fit.covariance,
    })
}

/// Estimate Fama–MacBeth risk premia and exact-period HAC uncertainty.
///
/// Each cross section regresses the forward return on a constant and all
/// characteristics. A usable cross section needs a full-rank design and
/// more complete entities than coefficients, including the intercept.
/// Report unsupported dates without bridging calendar gaps. Each usable
/// date gets equal weight. Inference needs at least 16 disjoint holding windows.
///
/// # Arguments
///
/// * `panel` - A [`crate::ForwardReturns`] panel from [`crate::forward_returns()`] or
///   matching decision rows with a unique entity, period and delay key. Put all
///   decision-time predictors in `panel.names` order, excluding the intercept. Each
///   regression uses only entities with complete predictors and a realized simple decimal
///   holding return.
/// * `spec` - [`crate::FamaMacBethSpec`] controls inference on the mean coefficients at each
///   entry delay. Supply a maximum Bartlett lag of at least `panel.horizon - 1` decision
///   periods and a two-sided coverage fraction for pointwise normal intervals.
///
/// # Returns
///
/// Intercept and slope series by delay, mean estimates and their joint covariance.
/// Unsupported cross sections remain in the history with a reason. A short series may have
/// estimates without inference. See [`crate::forward_returns()`] for an example using the
/// same panel for sorts and regressions.
///
/// # Errors
///
/// Rejects malformed panels, invalid confidence, insufficient overlap
/// bandwidth, excessive workspace or work, and unresolved numerical fits.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{FamaMacBethSpec, ForwardReturns, ForwardRow, fama_macbeth};
///
/// let panel = ForwardReturns {
///     names: vec!["size".into()], horizon: 2, exclusions: vec![],
///     rows: [("A", 1., 0.02), ("B", 2., 0.01), ("C", 4., -0.03)]
///         .into_iter().map(|(id, size, ret)| ForwardRow {
///             entity: id.into(), period: 5, delay: 1, values: vec![Some(size)],
///             outcome: Some(ret), unavailable: None,
///         }).collect(),
/// };
/// let fit = fama_macbeth(&panel, &FamaMacBethSpec { bandwidth: 1, level: 0.95 })?;
/// assert_eq!(fit.delays[0].coefficients.len(), 2); // Intercept, then size.
/// assert_eq!(fit.delays[0].coefficients[1].n_dates, 1);
/// assert!(fit.delays[0].covariance.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Fama and MacBeth (1973). [Risk, Return, and Equilibrium: Empirical
///   Tests](https://doi.org/10.1086/260061). Cross-sectional estimation followed by equal
///   weighting across dates.
/// * Newey and West (1987). [A Simple, Positive Semi-Definite, Heteroskedasticity and
///   Autocorrelation Consistent Covariance Matrix](https://doi.org/10.2307/1913610). The date
///   averages here use calendar-lag Bartlett covariance.
pub fn fama_macbeth(panel: &ForwardReturns, spec: &FamaMacBethSpec) -> Result<FamaMacBethFit> {
    panel.validate(spec.bandwidth)?;
    summarize_premia(
        panel,
        spec,
        &groups(panel, panel.names.len())?,
        HacKernel::Bartlett,
    )
}

// Internal benchmark-relative outcomes can be below −1. The public raw-return API checks that bound.
pub(crate) fn summarize_premia(
    panel: &ForwardReturns,
    spec: &FamaMacBethSpec,
    rows: &[&ForwardRow],
    kernel: HacKernel,
) -> Result<FamaMacBethFit> {
    normal_critical(spec.level)?;
    let k = panel.names.len();
    crate::check_work(
        rows.len().saturating_mul(k).saturating_mul(k),
        "Fama–MacBeth regression",
    )?;
    let delays = rows
        .chunk_by(|a, b| a.delay == b.delay)
        .map(|s| premia_delay(s, k, spec, panel.horizon, kernel))
        .collect::<Result<Vec<_>>>()?;
    Ok(FamaMacBethFit {
        spec: *spec,
        names: crate::with_intercept_name(&panel.names, true),
        horizon: panel.horizon,
        delays,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::math::random::{Pcg64Rng, path_stream};

    #[test]
    fn exact_gaps_control_date_support() -> Result<()> {
        let x = (0..48).map(|i| (i % 4) as f64).collect::<Vec<_>>();
        let dates = (0..48).collect::<Vec<_>>();
        let fit = inference(&dates, &[&x], 3, HacKernel::Parzen, 11, 0.95)?;
        assert_eq!(fit.disjoint_windows, 16);
        let result = summary(&x, &fit, 0)?;
        assert_eq!(result.mean, Some(1.5));
        assert!(result.p_value.is_none());
        assert!(result.unavailable.is_some_and(|s| s.contains("effective")));
        let dates = dates.into_iter().map(|t| t * 12).collect::<Vec<_>>();
        let fit = inference(&dates, &[&x], 3, HacKernel::Parzen, 11, 0.95)?;
        assert_eq!(fit.disjoint_windows, 48);
        let result = summary(&x, &fit, 0)?;
        assert_eq!(result.reference_df, Some(47.));
        let independent_se = 0.16308201826336052;
        assert!((result.std_error.unwrap() - independent_se).abs() < 1e-13);
        Ok(())
    }

    #[test]
    #[ignore = "2,000 held-out monthly panels with four overlapping horizons"]
    fn signal_spread_null_size_and_power() -> Result<()> {
        // Keep this independent of the Python audit seed. The full 64-cell
        // calibration family is in tests/reference/signal_evaluation.R --slow.
        use crate::{ForwardSpec, ReturnRelease, SignalRelease, forward_returns};
        let mut request = ForwardSpec {
            names: vec!["score".into()],
            horizon: 1,
            delays: vec![0],
            as_of: 251,
            signals: (0..240)
                .flat_map(|period| {
                    (0..4).map(move |i| SignalRelease {
                        entity: i.to_string(),
                        period,
                        available: period,
                        member: true,
                        values: vec![Some(f64::from(i))],
                    })
                })
                .collect(),
            returns: (1..=251)
                .flat_map(|period| {
                    (0..4).map(move |i| ReturnRelease {
                        entity: i.to_string(),
                        period,
                        available: period,
                        value: None,
                    })
                })
                .collect(),
        };
        let mut rejections = [0; 4];
        let mut power = [0; 4];
        for stream in 0..2000 {
            let mut rng = Pcg64Rng::new(75006, path_stream(stream));
            for row in &mut request.returns {
                row.value = Some(rng.normal(0., 0.01)?);
            }
            for (j, (h, bandwidth, threshold)) in [
                (1, 13, -0.003),
                (3, 13, -0.009),
                (6, 23, -0.018),
                (12, 47, -0.036),
            ]
            .into_iter()
            .enumerate()
            {
                request.horizon = h;
                let panel = forward_returns(&request)?;
                let spec = SignalSpec {
                    signal: "score".into(),
                    quantiles: 2,
                    bandwidth,
                    level: 0.95,
                };
                let fit = summarize_signal(&panel, &spec, &groups(&panel, 2)?, HacKernel::Parzen)?;
                let stat = &fit.delays[0].spread;
                assert_eq!(stat.n_dates, 240);
                rejections[j] += usize::from(stat.p_value.unwrap() < 0.05);
                power[j] += usize::from(stat.lower.unwrap() > threshold);
            }
        }
        eprintln!("Signal null rejections {rejections:?}, shifted rejections {power:?}");
        // At alpha=0.05 and n=2000 independent streams, Binomial(2000, 0.05) has
        // E=100, SD=9.747; 65..=139 spans [-3.59 sigma, +4.00 sigma] (each tail < 6e-5).
        // Under iid N(0, 0.01^2) returns the true spread is 0 with h-period overlapping
        // SE ≈ h * 0.01 / sqrt(240) ≈ 0.000645 * h, so lower > -0.003 * h rejects a
        // shifted negative null at ~4.65 SE (expect > 1800 / 2000 rejections).
        for i in 0..4 {
            assert!((65..=139).contains(&rejections[i]));
            assert!(power[i] > 1800);
        }
        Ok(())
    }

    #[test]
    fn midrank_bucket_splits_tied_1223_as_one_and_three() -> Result<()> {
        let scores = [1.0, 2.0, 2.0, 3.0];
        let order = RankedOrder::new(&scores)?;
        let mut counts = [0usize; 2];
        for g in order.tie_groups() {
            let b = midrank_bucket(g.start, g.end, order.len(), 2)?;
            counts[b] += g.end - g.start;
        }
        assert_eq!(counts, [1, 3]);
        Ok(())
    }
}
