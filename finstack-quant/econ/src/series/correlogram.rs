//! Exact-period lag products for correlograms, the Ljung–Box test and HAC.
//!
//! The common divisor and signed lag convention follow
//! [R stats](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/acf.html).
//! The portmanteau statistic follows [Ljung and Box (1978)](https://doi.org/10.1093/biomet/65.2.297).

use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        special_functions::chi_squared_survival,
        stats::mean,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Weight at lag h, with u equal to h divided by one plus the bandwidth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HacKernel {
    /// Newey–West triangular weights, 1 − u for u below one.
    Bartlett,
    /// Cubic Parzen weights with a knot at u = 1/2 and zero weight at u ≥ 1.
    Parzen,
    /// Raised cosine with zero weight for u ≥ 1. This window can give indefinite matrices.
    TukeyHanning,
    /// Andrews quadratic spectral weights over all observed calendar distances.
    /// Positive bandwidth b sets the scale to b + 1. Zero selects only lag zero.
    QuadraticSpectral,
}

impl HacKernel {
    /// Maximum contributing offsets per observation, for work and error bounds.
    pub(crate) fn support(self, bandwidth: usize, rows: usize) -> usize {
        if self == Self::QuadraticSpectral && bandwidth > 0 {
            rows.saturating_sub(1)
        } else {
            bandwidth
        }
    }

    pub(crate) fn weight(self, u: f64) -> f64 {
        match self {
            Self::QuadraticSpectral => {
                let v = (6.0 * std::f64::consts::PI / 5.0) * u;
                let v2 = v * v;
                // Avoid subtracting nearly equal numbers close to the origin.
                if v.abs() < 0.05 {
                    1.0 + v2 * (-0.1 + v2 * (1.0 / 280.0 - v2 / 15120.0))
                } else {
                    3.0 * (elementary::sin(v) / v - elementary::cos(v)) / v2
                }
            }
            _ if u >= 1.0 => 0.0,
            Self::TukeyHanning => 0.5 * (1.0 + elementary::cos(std::f64::consts::PI * u)),
            Self::Bartlett => 1.0 - u,
            Self::Parzen if u <= 0.5 => 1.0 - 6.0 * u * u * (1.0 - u),
            Self::Parzen => 2.0 * elementary::powi(1.0 - u, 3),
        }
    }
}

/// Lag selection, sample timing and long-run covariance conventions.
///
/// Use `periods` to preserve calendar distance across gaps. Omitting them
/// makes adjacent input rows one period apart. The test lag and the
/// covariance bandwidth can be chosen independently.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrelogramSpec {
    /// Unique signed integer dates in input order. Omit for consecutive rows.
    pub periods: Option<Vec<i32>>,
    /// Optional finite second series aligned row for row with the primary one.
    pub other: Option<Vec<f64>>,
    /// Largest reported positive lag and Ljung–Box order, from one through N − 1.
    pub max_lag: usize,
    /// Number of fitted parameters subtracted from the Ljung–Box order.
    /// Must be strictly smaller than `max_lag`.
    pub fit_df: usize,
    /// HAC bandwidth from zero through N − 1, independent of `max_lag`.
    /// Positive b sets scale b + 1, with unbounded support for quadratic spectral only.
    pub bandwidth: usize,
    /// Symmetric lag window for the long-run covariance estimate.
    pub kernel: HacKernel,
    /// Subtract each series' full-sample mean. False assumes known zero means.
    pub demean: bool,
}

/// Lag summaries for the primary series and optional joint long-run covariance.
///
/// Read lag estimates alongside `pair_counts`. A zero product sum at a
/// lag without observations carries no evidence of independence. The
/// long-run covariance is still reported when calendar gaps disable the test.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrelogramFit {
    /// Number N of observed dates, the common divisor of all lag moments.
    pub n_obs: usize,
    /// Exact calendar pairs at lags zero through the requested order.
    pub pair_counts: Vec<usize>,
    /// Primary series lag products divided by N, starting at lag zero.
    pub autocovariance: Vec<f64>,
    /// Primary autocovariances divided by the lag-zero value.
    pub acf: Vec<f64>,
    /// Yule–Walker partial correlations, starting with one at lag zero.
    pub pacf: Vec<f64>,
    /// Correlation of `y[t]` with `other[t − h]` for h from −max_lag to
    /// +max_lag, absent when no second series was supplied.
    pub cross_correlation: Option<Vec<f64>>,
    /// Ljung–Box statistic for zero autocorrelation through the requested lag.
    /// Unavailable for a series with calendar gaps.
    pub ljung_box: Option<f64>,
    /// Nominal chi-squared degrees of freedom, equal to max_lag minus fit_df.
    pub df: usize,
    /// Upper-tail chi-squared probability, absent when the test is unavailable.
    pub p_value: Option<f64>,
    /// Reason for an unavailable test, absent for consecutive observations.
    pub unavailable: Option<String>,
    /// Symmetric HAC matrix in series order (primary, then optional second).
    /// Uses divisor N, no prewhitening and no small-sample correction.
    pub long_run_covariance: Vec<Vec<f64>>,
    /// Weight function used for the long-run covariance.
    pub kernel: HacKernel,
    /// HAC bandwidth in periods. Zero uses only contemporaneous products.
    pub bandwidth: usize,
    /// Whether sample means were removed before computing lag products.
    pub demean: bool,
}

/// Compute a correlogram, Ljung–Box test and long-run covariance.
///
/// Dated rows are sorted together. Only exact integer lags contribute to
/// the sample sums. The common divisor and lag signs follow
/// [R stats](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/acf.html).
/// A lag without any observed pairs contributes zero and
/// has a zero pair count. The PACF uses this same sequence of moments.
/// Calendar gaps disable Ljung–Box inference. Bandwidth zero gives the
/// contemporaneous second moment of the optionally centered observations.
///
/// # Arguments
///
/// * `y` - At least two finite measurements in consistent units. Match each row to
///   its date and optional paired observation in `spec`. Without dates, supply
///   consecutive periods from oldest to newest.
/// * `spec` - Use [`crate::CorrelogramSpec`] to pair a second series or supply
///   unique integer dates for exact calendar lags. Choose a maximum lag from one
///   through N − 1 and subtract fewer fitted degrees of freedom. Set the HAC
///   bandwidth separately, from zero through N − 1. Demeaning uses each series’ own
///   sample mean.
///
/// # Returns
///
/// A [`crate::CorrelogramFit`] with lags zero through `max_lag` for the
/// primary series. The optional cross-correlation also includes negative
/// lags. Gaps preserve the lag arrays and covariance but leave `ljung_box`
/// and `p_value` absent, with a reason in `unavailable`.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{CorrelogramSpec, HacKernel, correlogram};
///
/// let fit = correlogram(&[2., 5., 1., 3.], &CorrelogramSpec {
///     periods: Some(vec![0, 1, 3, 4]), other: None, max_lag: 1, fit_df: 0,
///     bandwidth: 0, kernel: HacKernel::Bartlett, demean: true,
/// })?;
/// assert_eq!(fit.pair_counts, [4, 2]);
/// assert!(fit.ljung_box.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Returns a validation error for invalid lags, duplicate dates, misaligned
/// or nonfinite series, zero lag-zero energy, excessive workspace or more
/// than one billion observation-lag visits. Returns a computation error for
/// unrepresentable moments or a singular partial-correlation recursion.
///
/// # References
///
/// - Ljung and Box (1978),
///   [On a measure of lack of fit in time series models](https://doi.org/10.1093/biomet/65.2.297).
///   The portmanteau statistic requires a complete, equally spaced sample.
pub fn correlogram(y: &[f64], spec: &CorrelogramSpec) -> Result<CorrelogramFit> {
    let n = y.len();
    let m = spec.max_lag;
    if spec.fit_df >= m || m.max(spec.bandwidth) >= n {
        return Err(Error::Validation(
            "Require fit_df < max_lag < sample size and bandwidth < sample size".into(),
        ));
    }
    if spec.periods.as_ref().is_some_and(|p| p.len() != n)
        || spec.other.as_ref().is_some_and(|x| x.len() != n)
    {
        return Err(Error::Validation(
            "Dates and paired series must have the same length as y".into(),
        ));
    }
    let full = spec.kernel == HacKernel::QuadraticSpectral && spec.bandwidth > 0;
    let last = if full { m } else { m.max(spec.bandwidth) };
    crate::check_work(n.saturating_mul(last + 1), "Correlogram lag")?;
    if full {
        check_spectral_work(n, 1 + usize::from(spec.other.is_some()))?;
    }
    // Row permutation, dates, aligned series and temporary entity codes.
    // Per lag, allow for five product fields, reports and recursion scratch.
    crate::check_workspace(
        n.saturating_mul(5)
            .saturating_add((last + 1).saturating_mul(12)),
    )?;
    let order = match &spec.periods {
        Some(dates) => sorted_periods(dates)?,
        None => (0..n).collect(),
    };
    let dates: Vec<_> = order
        .iter()
        .map(|&i| spec.periods.as_ref().map_or(i as i64, |p| i64::from(p[i])))
        .collect();
    let y = Series::new(y, &order, spec.demean)?;
    let other = spec
        .other
        .as_ref()
        .map(|x| Series::new(x, &order, spec.demean))
        .transpose()?;
    let lags = (0..=last)
        .map(|h| products(&dates, &y, other.as_ref(), h))
        .collect::<Result<Vec<_>>>()?;
    let reported = &lags[..=m];
    let autocovariance = reported
        .iter()
        .map(|lag| rescale(lag.yy, n as f64, &y, &y))
        .collect::<Result<_>>()?;
    let acf: Vec<_> = reported.iter().map(|lag| lag.yy / lags[0].yy).collect();
    let pacf = partial_correlations(&acf)?;
    let cross_correlation = other.as_ref().map(|_| {
        let denominator = (lags[0].yy * lags[0].xx).sqrt();
        let mut cross = vec![0.0; 2 * m + 1];
        for (h, lag) in reported.iter().enumerate() {
            cross[m + h] = lag.yx / denominator;
            cross[m - h] = lag.xy / denominator;
        }
        cross
    });
    let df = m - spec.fit_df;
    let (ljung_box, p_value, unavailable) = if dates.windows(2).any(|w| w[1] - w[0] != 1) {
        (
            None,
            None,
            Some("Ljung–Box requires consecutive periods".into()),
        )
    } else {
        let sum = neumaier_sum((1..=m).map(|h| elementary::powi(acf[h], 2) / (n - h) as f64))
            .map_err(|err| crate::map_core_numeric("Ljung-Box sum overflowed", err))?;
        let q = n as f64 * (n + 2) as f64 * sum;
        let p = chi_squared_survival(q, df)
            .map_err(|err| crate::map_core_numeric("Ljung-Box p-value failed", err))?;
        (Some(q), Some(p), None)
    };
    Ok(CorrelogramFit {
        n_obs: n,
        pair_counts: reported.iter().map(|lag| lag.count).collect(),
        autocovariance,
        acf,
        pacf,
        cross_correlation,
        ljung_box,
        df,
        p_value,
        unavailable,
        long_run_covariance: if full {
            let columns = [&y, other.as_ref().unwrap_or(&y)];
            spectral_covariance(
                &dates,
                &columns[..1 + usize::from(other.is_some())],
                spec.bandwidth,
                n as f64,
            )?
        } else {
            hac(&lags[..=spec.bandwidth], &y, other.as_ref(), spec.kernel)?
        },
        kernel: spec.kernel,
        bandwidth: spec.bandwidth,
        demean: spec.demean,
    })
}

struct Series {
    values: Vec<f64>,
    scale: f64,
}

impl Series {
    fn new(raw: &[f64], order: &[usize], demean: bool) -> Result<Self> {
        let series = Self::scaled(raw, order, demean)?;
        if series.scale == 0.0 {
            return Err(Error::Validation(
                "Correlation requires positive lag-zero energy".into(),
            ));
        }
        Ok(series)
    }

    // A constant score gives a valid zero row of the covariance matrix.
    // Only correlation needs a strictly positive denominator.
    fn scaled(raw: &[f64], order: &[usize], demean: bool) -> Result<Self> {
        if raw.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation("Lag moments require finite data".into()));
        }
        let mut values: Vec<_> = order.iter().map(|&i| raw[i]).collect();
        if demean {
            // Subtract a nearby origin first to preserve small fluctuations
            // around a large level without spanning opposite extreme signs.
            let min = raw.iter().copied().fold(f64::INFINITY, f64::min);
            let max = raw.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let origin = 0.0_f64.clamp(min, max);
            for v in &mut values {
                *v -= origin;
            }
            let center = mean(&values)
                .map_err(|err| crate::map_core_numeric("Series mean cannot be represented", err))?
                .ok_or_else(|| Error::Validation("Empty series".into()))?;
            for v in &mut values {
                *v -= center;
            }
        }
        let scale = values.iter().map(|v| v.abs()).fold(0.0, f64::max);
        if !scale.is_finite() {
            return Err(Error::Computation(
                "Centering overflowed the range of a series".into(),
            ));
        }
        if scale > 0.0 {
            for v in &mut values {
                *v /= scale;
            }
        }
        Ok(Self { values, scale })
    }
}

fn rescale(sum: f64, divisor: f64, a: &Series, b: &Series) -> Result<f64> {
    let value = sum / divisor * a.scale.max(b.scale) * a.scale.min(b.scale);
    if !value.is_finite() || (value == 0.0 && sum != 0.0) {
        return Err(Error::Computation(
            "Lag moment outside floating-point range".into(),
        ));
    }
    Ok(value)
}

// Entries of the product sum z[t] z[t-h]' with z = (y, x).
struct Lag {
    count: usize,
    yy: f64,
    yx: f64,
    xy: f64,
    xx: f64,
}

/// Yield `(later, earlier)` index pairs whose strictly increasing periods satisfy
/// `periods[later] - periods[earlier] == offset` without signed overflow or
/// lag truncation.
pub(crate) fn exact_period_pairs(
    periods: &[i64],
    offset: u64,
) -> impl Iterator<Item = (usize, usize)> + '_ {
    let target = i128::from(offset);
    let mut earlier = 0;
    (0..periods.len()).filter_map(move |later| {
        let current = i128::from(periods[later]);
        while current - i128::from(periods[earlier]) > target {
            earlier += 1;
        }
        (current - i128::from(periods[earlier]) == target).then_some((later, earlier))
    })
}

pub(crate) fn sorted_periods(periods: &[i32]) -> Result<Vec<usize>> {
    if periods.is_empty() {
        return Err(Error::Validation("Period series must not be empty".into()));
    }
    crate::check_workspace(periods.len())?;
    let mut order: Vec<_> = (0..periods.len()).collect();
    order.sort_unstable_by_key(|&i| periods[i]);
    if let Some(pair) = order.windows(2).find(|w| periods[w[0]] == periods[w[1]]) {
        let period = periods[pair[0]];
        return Err(Error::Validation(format!(
            "Duplicate period identifier {period}"
        )));
    }
    Ok(order)
}

// Both correlograms and forecast tests use exact calendar lags. Missing
// observations do not shorten a lag or change the common sample divisor.
fn pairs(dates: &[i64], lag: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
    exact_period_pairs(dates, lag as u64)
}

pub(crate) fn lag_counts(dates: &[i64], horizon: usize) -> Vec<usize> {
    (0..horizon).map(|lag| pairs(dates, lag).count()).collect()
}

fn products(dates: &[i64], y: &Series, x: Option<&Series>, lag: usize) -> Result<Lag> {
    let mut sums = [NeumaierAccumulator::new(); 4];
    let mut count = 0;
    let map_err = |err| crate::map_core_numeric("Lag product sum overflowed", err);
    for (i, j) in pairs(dates, lag) {
        count += 1;
        sums[0].add(y.values[i] * y.values[j]).map_err(map_err)?;
        if let Some(x) = x {
            sums[1].add(y.values[i] * x.values[j]).map_err(map_err)?;
            sums[2].add(x.values[i] * y.values[j]).map_err(map_err)?;
            sums[3].add(x.values[i] * x.values[j]).map_err(map_err)?;
        }
    }
    Ok(Lag {
        count,
        yy: sums[0].get_total().map_err(map_err)?,
        yx: sums[1].get_total().map_err(map_err)?,
        xy: sums[2].get_total().map_err(map_err)?,
        xx: sums[3].get_total().map_err(map_err)?,
    })
}

// Forecast evaluation passes sorted origins and aligned data. Keep this
// independent of the PACF recursion and Ljung–Box degrees of freedom.
pub(crate) fn bartlett_hac(
    dates: &[i64],
    horizon: usize,
    primary: &[f64],
    other: Option<&[f64]>,
    demean: bool,
) -> Result<Vec<Vec<f64>>> {
    let bandwidth = horizon
        .checked_sub(1)
        .ok_or_else(|| Error::Validation("HAC needs a positive horizon".into()))?;
    let columns = [primary, other.unwrap_or_default()];
    long_run(
        dates,
        &columns[..1 + usize::from(other.is_some())],
        bandwidth,
        HacKernel::Bartlett,
        demean,
    )
}

// Long-run covariance of k aligned score columns, with optional division by n.
// Form the upper triangle directly. Exact integer offsets preserve missing
// periods and all callers share the lag convention used in correlograms.
pub(crate) fn long_run(
    dates: &[i64],
    columns: &[&[f64]],
    bandwidth: usize,
    kernel: HacKernel,
    demean: bool,
) -> Result<Vec<Vec<f64>>> {
    long_run_scaled(dates, columns, bandwidth, kernel, demean, true)
}

pub(crate) fn long_run_sum(
    dates: &[i64],
    columns: &[&[f64]],
    bandwidth: usize,
    kernel: HacKernel,
    demean: bool,
) -> Result<Vec<Vec<f64>>> {
    long_run_scaled(dates, columns, bandwidth, kernel, demean, false)
}

fn hac_weighted_sum(
    bandwidth: usize,
    kernel: HacKernel,
    mut lag_pair_sum: impl FnMut(usize) -> Result<f64>,
) -> Result<f64> {
    let map_err = |err| crate::map_core_numeric("HAC weighted sum overflowed", err);
    let mut total = NeumaierAccumulator::new();
    let lag0 = lag_pair_sum(0)?;
    total.add(lag0).map_err(map_err)?;
    for h in 1..=bandwidth {
        let weight = kernel.weight(h as f64 / (bandwidth + 1) as f64);
        total.add(weight * lag_pair_sum(h)?).map_err(map_err)?;
    }
    total.get_total().map_err(map_err)
}

fn long_run_scaled(
    dates: &[i64],
    columns: &[&[f64]],
    bandwidth: usize,
    kernel: HacKernel,
    demean: bool,
    divide_by_n: bool,
) -> Result<Vec<Vec<f64>>> {
    let n = dates.len();
    let k = columns.len();
    if n == 0
        || k == 0
        || columns.iter().any(|x| x.len() != n)
        || dates.windows(2).any(|w| w[0] >= w[1])
        || dates[n - 1].checked_sub(dates[0]).is_none()
    {
        return Err(Error::Validation(
            "HAC requires aligned scores and strictly increasing periods".into(),
        ));
    }
    let cells = k.saturating_mul(k);
    crate::check_work(
        n.saturating_mul(cells)
            .saturating_mul(bandwidth.saturating_add(1)),
        "HAC lag calculation",
    )?;
    let full = kernel == HacKernel::QuadraticSpectral && bandwidth > 0;
    if full {
        check_spectral_work(n, k)?;
    }
    crate::check_workspace(n * (k + 1) + cells + 4 * k)?;
    let order: Vec<_> = (0..n).collect();
    let scaled = columns
        .iter()
        .map(|x| Series::scaled(x, &order, demean))
        .collect::<Result<Vec<_>>>()?;
    let divisor = if divide_by_n { n as f64 } else { 1.0 };
    if full {
        return spectral_covariance(
            dates,
            &scaled.iter().collect::<Vec<_>>(),
            bandwidth,
            divisor,
        );
    }
    let mut cov = vec![vec![0.0; k]; k];
    for (a, left) in scaled.iter().enumerate() {
        for (b, right) in scaled.iter().enumerate().skip(a) {
            let total = hac_weighted_sum(bandwidth, kernel, |h| {
                let map_err = |err| crate::map_core_numeric("HAC lag sum overflowed", err);
                let mut sum = NeumaierAccumulator::new();
                for (i, j) in pairs(dates, h) {
                    sum.add(left.values[i] * right.values[j]).map_err(map_err)?;
                    if h > 0 {
                        sum.add(left.values[j] * right.values[i]).map_err(map_err)?;
                    }
                }
                sum.get_total().map_err(map_err)
            })?;
            let entry = rescale(total, divisor, left, right)?;
            cov[a][b] = entry;
            cov[b][a] = entry;
        }
    }
    Ok(cov)
}

fn check_spectral_work(n: usize, k: usize) -> Result<()> {
    let size = n.saturating_mul(k);
    crate::check_work(size.saturating_mul(size), "Quadratic spectral HAC")?;
    crate::check_workspace(size + 4 * k * k + 6 * k + n)
}

// Visit only observed pairs. Iterating through calendar lags would both
// truncate the noncompact tail and make long gaps expensive.
fn spectral_covariance(
    dates: &[i64],
    columns: &[&Series],
    bandwidth: usize,
    divisor: f64,
) -> Result<Vec<Vec<f64>>> {
    let k = columns.len();
    let mut sums = vec![NeumaierAccumulator::new(); k * k];
    let error = |e| crate::map_core_numeric("Quadratic spectral HAC overflowed", e);
    for (i, &date) in dates.iter().enumerate() {
        for (j, &earlier) in dates[..=i].iter().enumerate() {
            let u = (date - earlier) as f64 / (bandwidth + 1) as f64;
            let w = HacKernel::QuadraticSpectral.weight(u);
            for (a, left) in columns.iter().enumerate() {
                for (b, right) in columns.iter().enumerate().skip(a) {
                    let sum = &mut sums[a * k + b];
                    sum.add(w * left.values[i] * right.values[j])
                        .map_err(error)?;
                    if i != j {
                        sum.add(w * left.values[j] * right.values[i])
                            .map_err(error)?;
                    }
                }
            }
        }
    }
    let mut result = vec![vec![0.0; k]; k];
    for (a, left) in columns.iter().enumerate() {
        for (b, right) in columns.iter().enumerate().skip(a) {
            let entry = rescale(
                sums[a * k + b].get_total().map_err(error)?,
                divisor,
                left,
                right,
            )?;
            result[a][b] = entry;
            result[b][a] = entry;
        }
    }
    Ok(result)
}

fn hac(lags: &[Lag], y: &Series, x: Option<&Series>, kernel: HacKernel) -> Result<Vec<Vec<f64>>> {
    let n = lags[0].count;
    let bandwidth = lags.len() - 1;
    let window = |lag_pair_sum: fn(&Lag, usize) -> f64| {
        hac_weighted_sum(bandwidth, kernel, |h| Ok(lag_pair_sum(&lags[h], h)))
    };
    // Add each lag and its transpose, counting the symmetric lag zero once.
    let yy = rescale(
        window(|lag, h| if h == 0 { lag.yy } else { 2.0 * lag.yy })?,
        n as f64,
        y,
        y,
    )?;
    if let Some(x) = x {
        let yx = rescale(
            window(|lag, h| if h == 0 { lag.yx } else { lag.yx + lag.xy })?,
            n as f64,
            y,
            x,
        )?;
        let xx = rescale(
            window(|lag, h| if h == 0 { lag.xx } else { 2.0 * lag.xx })?,
            n as f64,
            x,
            x,
        )?;
        Ok(vec![vec![yy, yx], vec![yx, xx]])
    } else {
        Ok(vec![vec![yy]])
    }
}

// Durbin–Levinson recursion on the Toeplitz correlation matrix.
fn partial_correlations(acf: &[f64]) -> Result<Vec<f64>> {
    let mut coefficients = vec![0.0; acf.len()];
    let mut pacf = vec![1.0; acf.len()];
    let mut variance = 1.0;
    for k in 1..acf.len() {
        let prediction = neumaier_sum((1..k).map(|j| coefficients[j] * acf[k - j]))
            .map_err(|err| crate::map_core_numeric("PACF sum overflowed", err))?;
        let r = (acf[k] - prediction) / variance;
        if !r.is_finite() || r.abs() >= 1.0 {
            return Err(Error::Computation("Singular Yule–Walker recursion".into()));
        }
        for j in 1..=k / 2 {
            let (left, right) = (coefficients[j], coefficients[k - j]);
            coefficients[j] = left - r * right;
            coefficients[k - j] = right - r * left;
        }
        coefficients[k] = r;
        pacf[k] = r;
        variance *= (1.0 - r) * (1.0 + r);
    }
    Ok(pacf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_match_dense_calendar_weights_including_zero_columns() -> Result<()> {
        let dates = [0_i64, 1, 3, 4];
        let x = [2., 1., -1., -2.];
        let y = [4., 8., 12., 24.];
        let z = [1.; 4];
        let columns: [&[f64]; 3] = [&x, &y, &z];
        // Centered calendar HAC matrices from X' K X / 4, bandwidth two.
        for (kernel, expected) in [
            (
                HacKernel::Bartlett,
                [
                    [3.666666666666666, -15.333333333333332, 0.0],
                    [-15.333333333333332, 66.66666666666666, 0.0],
                    [0.0, 0.0, 0.0],
                ],
            ),
            (
                HacKernel::Parzen,
                [
                    [3.574074074074074, -14.814814814814813, 0.0],
                    [-14.814814814814813, 64.88888888888889, 0.0],
                    [0.0, 0.0, 0.0],
                ],
            ),
        ] {
            let covariance = long_run(&dates, &columns, 2, kernel, true)?;
            assert_eq!(covariance.len(), 3);
            for (row, reference) in covariance.iter().zip(expected) {
                assert_eq!(row.len(), 3);
                for (&actual, target) in row.iter().zip(reference) {
                    assert!((actual - target).abs() < 1e-12);
                }
            }
        }
        assert!(long_run(&[0, 2, 1, 3], &columns, 1, HacKernel::Bartlett, true).is_err());
        Ok(())
    }

    #[test]
    fn hac_shared_reduction_matches_explicit_gapped_and_extreme_scales() -> Result<()> {
        let periods = [0_i32, 1, 4, 5];
        let dates = [0_i64, 1, 4, 5];
        let y = [2.0e150, -1.0e150, 3.0e150, 4.0e150];
        let x = [1.0e-150, 2.0e-150, -1.0e-150, 3.0e-150];
        // Bandwidth 0 (no positive lags), bandwidth 2 with empty lag 2 on [0, 1, 4, 5],
        // and asymmetric cross-lag terms across both kernels.
        for kernel in [HacKernel::Bartlett, HacKernel::Parzen] {
            for bandwidth in [0_usize, 2] {
                let fit = correlogram(
                    &y,
                    &CorrelogramSpec {
                        periods: Some(periods.to_vec()),
                        other: Some(x.to_vec()),
                        max_lag: 2,
                        fit_df: 0,
                        kernel,
                        bandwidth,
                        demean: false,
                    },
                )?;
                let mv = long_run(&dates, &[&y, &x], bandwidth, kernel, false)?;
                for (row, mv_row) in mv.iter().enumerate() {
                    for (col, &b) in mv_row.iter().enumerate() {
                        let a = fit.long_run_covariance[row][col];
                        assert!(
                            (a - b).abs() <= 1e-12 * a.abs().max(1e-300),
                            "kernel={kernel:?} bw={bandwidth} ({row},{col}): {a} vs {b}"
                        );
                    }
                }
            }
        }
        Ok(())
    }
}
