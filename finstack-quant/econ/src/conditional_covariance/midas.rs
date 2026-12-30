//! Log-link GARCH-MIDAS on publication-safe driver vintages.
//!
//! Process releases in availability order but weight them in reverse reference
//! period order. A revision can change a later target's lag vector without
//! rewriting a previously constructed row.

use crate::{
    MidasRelease, check_finite, check_work, check_workspace, ensure_finite_computation,
    optimize::minimize, volatility::simplex_optimum,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        stats::realized_variance,
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Source of the lagged variance driver. Each target uses only earlier releases.
///
/// For realized sums, provide one positive close per return plus its starting
/// close or omit prices to use the original squared returns. The final return
/// date in each window or completed block acts as its publication day.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum VarianceDriver {
    /// Point-in-time macroeconomic data. New publications replace older vintages.
    Macro {
        /// Slow period ordinals, publication days and finite observations.
        /// Each pair of period and publication day must be unique.
        releases: Vec<MidasRelease>,
    },
    /// Overlapping realized sums, updated after every return.
    Rolling {
        /// Number of consecutive returns per realized sum, from one through
        /// the input length. Each new return advances the window by one row.
        window: usize,
        /// Optional proxy close prices including an initial price. Use squared
        /// log price ratios instead of squared input returns when supplied.
        closes: Option<Vec<f64>>,
    },
    /// Realized sums for the most recent completed blocks.
    Fixed {
        /// One nondecreasing block code per return. The final block is
        /// complete at forecast time.
        blocks: Vec<i32>,
        /// Optional positive prices including an initial close, as for rolling.
        closes: Option<Vec<f64>>,
    },
}

/// Parameters of the unit-mean short multiplier and exponential slow variance.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GarchMidasParameters {
    /// Intercept of log slow variance in squared decimal return units.
    pub intercept: f64,
    /// Log variance change per unit of the weighted driver.
    pub loading: f64,
    /// Second beta shape at least one, with first shape fixed at one.
    pub shape: f64,
    /// Short loading on squared innovations divided by lagged slow variance.
    pub alpha: f64,
    /// Persistence of the short multiplier. Both loadings are nonnegative with sum below one.
    pub beta: f64,
}

/// Dated GARCH-MIDAS likelihood or filtering request.
///
/// After the initial lag warm-up, supply at least two nonconstant returns
/// for filtering. Estimation needs at least six retained returns with
/// variation in absolute size. Every retained lag window must cover
/// consecutive driver periods, including the forecast window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GarchMidasSpec {
    /// Strictly increasing integer dates on the same calendar as publication days.
    pub periods: Vec<i32>,
    /// One finite decimal return per trading date, already centered on the assumed zero mean.
    pub returns: Vec<f64>,
    /// Point-in-time driver archive or realized variance sampling rule.
    pub driver: VarianceDriver,
    /// Number of most recent completed observations to weight, two to 120.
    pub lags: usize,
    /// Positive dimensionless initial multiplier at the first eligible return.
    pub initial_short: f64,
    /// Next trading date, strictly after the final period.
    pub forecast_period: i32,
    /// Fixed coefficients. Omit to estimate jointly by Gaussian quasi-likelihood.
    pub parameters: Option<GarchMidasParameters>,
}

/// Variance decomposition after discarding dates without full initial driver history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GarchMidasFit {
    /// Retained suffix of trading dates, after the driver warm-up.
    pub periods: Vec<i32>,
    /// Fixed or jointly estimated coefficients used throughout the retained sample.
    pub parameters: GarchMidasParameters,
    /// Sum of short shock and lag weights.
    pub persistence: f64,
    /// Unit-sum beta weights, most recent driver first.
    pub weights: Vec<f64>,
    /// Driver observations at each return date, most recent period first.
    pub lag_values: Vec<Vec<f64>>,
    /// Publication dates matching each cell of lag values.
    pub publication_days: Vec<Vec<i32>>,
    /// Slow variance per return, in squared decimal units.
    pub long: Vec<f64>,
    /// Short multiplier before observing each return, including the initialization.
    pub short: Vec<f64>,
    /// Conditional variance per return, in squared decimal units.
    pub variance: Vec<f64>,
    /// Return divided by conditional standard deviation.
    pub standardized: Vec<f64>,
    /// Gaussian log likelihood including the first eligible date.
    pub log_likelihood: f64,
    /// BFGS iterations at the selected optimum, zero for fixed parameters.
    pub iterations: usize,
    /// First future target date on the input publication calendar.
    pub forecast_period: i32,
    /// Most recent driver levels available before the forecast date.
    pub forecast_lag_values: Vec<f64>,
    /// Publication dates matching each forecast driver.
    pub forecast_publication_days: Vec<i32>,
    /// Slow variance for the target date in squared decimal return units.
    pub forecast_long: f64,
    /// Dimensionless multiplier after updating with the final observed return.
    pub forecast_short: f64,
    /// One-step conditional variance in squared decimal units.
    pub forecast_variance: f64,
}

fn invalid() -> Error {
    Error::Validation("GARCH-MIDAS requires ordered dates, finite varying returns, sufficient driver history, positive initialization and stationary parameters".into())
}

// Return the sum, with no annualization. An optional proxy can be a distinct
// price series, e.g. a broad index observed at the same closes.
fn realized(
    spec: &GarchMidasSpec,
    closes: Option<&[f64]>,
    start: usize,
    end: usize,
) -> Result<MidasRelease> {
    let value = if let Some(prices) = closes {
        realized_variance(&prices[start..=end], Some((end - start) as f64))?.ok_or_else(invalid)?
    } else {
        neumaier_sum(spec.returns[start..end].iter().map(|v| v * v))?
    };
    Ok(MidasRelease {
        period: 0,
        available: spec.periods[end - 1],
        value,
    })
}

fn archive(spec: &GarchMidasSpec) -> Result<Vec<MidasRelease>> {
    let n = spec.periods.len();
    let mut releases = match &spec.driver {
        VarianceDriver::Macro { releases } => {
            let mut ordered = releases.clone();
            check_finite(ordered.iter().map(|r| &r.value))?;
            ordered.sort_by_key(|r| (r.available, r.period));
            if ordered
                .windows(2)
                .any(|w| w[0].available == w[1].available && w[0].period == w[1].period)
            {
                return Err(invalid());
            }
            return Ok(ordered);
        }
        VarianceDriver::Rolling { closes, .. } | VarianceDriver::Fixed { closes, .. } => {
            if closes
                .as_ref()
                .is_some_and(|p| p.len() != n + 1 || p.iter().any(|v| !v.is_finite() || *v <= 0.))
            {
                return Err(invalid());
            }
            Vec::with_capacity(n)
        }
    };
    if let VarianceDriver::Rolling { window, closes } = &spec.driver {
        if *window == 0 || *window > n {
            return Err(invalid());
        }
        check_work(n.saturating_mul(*window), "GARCH-MIDAS rolling sums")?;
        for end in *window..=n {
            releases.push(realized(spec, closes.as_deref(), end - window, end)?);
        }
    } else if let VarianceDriver::Fixed { blocks, closes } = &spec.driver {
        if blocks.len() != n || blocks.windows(2).any(|w| w[0] > w[1]) {
            return Err(invalid());
        }
        let mut start = 0;
        for end in 1..=n {
            if end == n || blocks[end] != blocks[start] {
                releases.push(realized(spec, closes.as_deref(), start, end)?);
                start = end;
            }
        }
    }
    for (i, r) in releases.iter_mut().enumerate() {
        r.period = i as i32
    }
    Ok(releases)
}

struct Sample<'a> {
    y: &'a [f64],
    initial: f64,
    values: Vec<Vec<f64>>,
    dates: Vec<Vec<i32>>,
}

impl<'a> Sample<'a> {
    fn new(spec: &'a GarchMidasSpec) -> Result<Self> {
        let n = spec.periods.len();
        if n < 2
            || spec.returns.len() != n
            || !(2..=120).contains(&spec.lags)
            || !spec.initial_short.is_finite()
            || spec.initial_short <= 0.
            || spec.periods.windows(2).any(|w| w[0] >= w[1])
            || spec.periods[n - 1] >= spec.forecast_period
        {
            return Err(invalid());
        }
        let release_count = match &spec.driver {
            VarianceDriver::Macro { releases } => releases.len(),
            _ => n,
        };
        check_workspace(
            n.saturating_mul(24 + 2 * spec.lags)
                .saturating_add(release_count.saturating_mul(16)),
        )?;
        check_finite(&spec.returns)?;
        let mut releases = archive(spec)?.into_iter().peekable();
        let mut vintages = BTreeMap::new();
        let mut values = vec![];
        let mut dates = vec![];
        for &target in spec.periods.iter().chain([&spec.forecast_period]) {
            while let Some(r) = releases.next_if(|r| r.available < target) {
                vintages.insert(r.period, r);
            }
            if vintages.len() < spec.lags {
                continue;
            }
            let mut row = Vec::with_capacity(spec.lags);
            let mut days = Vec::with_capacity(spec.lags);
            let mut newer = None;
            for r in vintages.values().rev().take(spec.lags) {
                if newer.is_some_and(|p| r.period.checked_add(1) != Some(p)) {
                    return Err(invalid());
                }
                newer = Some(r.period);
                row.push(r.value);
                days.push(r.available);
            }
            values.push(row);
            dates.push(days);
        }
        if values.len() < 3 {
            return Err(invalid());
        }
        let y = &spec.returns[n + 1 - values.len()..];
        if y.iter().all(|v| (*v - y[0]).abs() == 0.) {
            return Err(invalid());
        }
        Ok(Self {
            y,
            initial: spec.initial_short,
            values,
            dates,
        })
    }

    fn filter(
        &self,
        p: GarchMidasParameters,
        mut save: impl FnMut(f64, f64, f64),
    ) -> Result<(f64, f64, Vec<f64>)> {
        let GarchMidasParameters {
            intercept,
            loading,
            shape,
            alpha,
            beta,
        } = p;
        check_finite(&[intercept, loading, shape, alpha, beta])?;
        if shape < 1. || alpha < 0. || beta < 0. || alpha + beta >= 1. {
            return Err(invalid());
        }
        let weights = weights(self.values[0].len(), shape);
        let mut cost = NeumaierAccumulator::default();
        let mut short = self.initial;
        for (&r, row) in self.y.iter().zip(&self.values) {
            let long = slow_variance(row, &weights, p)?;
            let variance = short * long;
            let z = r / variance.sqrt();
            cost.add(0.5 * (log(variance) + z * z))?;
            save(short, long, z);
            short = 1. - (alpha + beta) + (alpha * z * z + beta) * short;
        }
        Ok((cost.get_total()?, short, weights))
    }

    fn estimate(&self) -> Result<(GarchMidasParameters, usize)> {
        let n = self.y.len();
        let k = self.values[0].len();
        if n <= 5
            || self
                .y
                .iter()
                .all(|r| r.abs().to_bits() == self.y[0].abs().to_bits())
        {
            return Err(invalid());
        }
        check_work(
            n.saturating_mul(k + 8).saturating_mul(1500),
            "GARCH-MIDAS estimation",
        )?;
        let level = ensure_finite_computation(
            log(neumaier_sum(self.y.iter().map(|x| x * x))? / n as f64),
            "GARCH-MIDAS return scale is outside the finite variance range",
        )?;
        let rows = &self.values[..n];
        let center = neumaier_sum(rows.iter().flatten().copied())? / (n * k) as f64;
        let scale = (neumaier_sum(rows.iter().flatten().map(|x| (x - center) * (x - center)))?
            / (n * k) as f64)
            .sqrt();
        if scale <= 0. || !scale.is_finite() || rows.iter().all(|x| x == &rows[0]) {
            return Err(invalid());
        }
        let cost = |p| {
            self.filter(p, |_, _, _| {})
                .ok()
                .map(|(v, _, _)| v / n as f64)
        };
        // Estimate the slope on a standardized driver but report coefficients
        // in original units. Fit the flat-weight and zero feedback faces too.
        let mut best = None;
        for flat in [false, true] {
            for (shock, lag) in [(true, true), (true, false), (false, true), (false, false)] {
                // With no shocks and a unit initialization all lag values
                // produce exactly the same multiplier path.
                if !shock && lag && (self.initial - 1.).abs() == 0. {
                    continue;
                }
                let mut x = vec![0., 0.1];
                if shock {
                    x.push(-1.)
                }
                if lag {
                    x.push(1.5)
                }
                let shape_index = x.len();
                if !flat {
                    x.push(0.)
                }
                let decode = |x: &[f64]| {
                    let a = if shock { exp(x[2]) } else { 0. };
                    let b = if lag {
                        exp(x[2 + usize::from(shock)])
                    } else {
                        0.
                    };
                    let loading = x[1] / scale;
                    GarchMidasParameters {
                        intercept: level + x[0] - loading * center,
                        loading,
                        shape: if flat { 1. } else { 1. + exp(x[shape_index]) },
                        alpha: a / (1. + a + b),
                        beta: b / (1. + a + b),
                    }
                };
                let Ok(fit) = minimize(&x, |x| cost(decode(x)).unwrap_or(f64::INFINITY)) else {
                    continue;
                };
                let p = decode(&fit.point);
                if !simplex_optimum([p.alpha, p.beta], fit.value, |[alpha, beta]| {
                    cost(GarchMidasParameters { alpha, beta, ..p })
                }) || cost(GarchMidasParameters {
                    shape: p.shape + 1e-5,
                    ..p
                })
                .is_none_or(|v| v < fit.value - 2e-10)
                {
                    continue;
                }
                if best.is_none_or(|(_, _, v)| fit.value < v) {
                    best = Some((p, fit.iterations, fit.value))
                }
            }
        }
        best.map(|(p, i, _)| (p, i))
            .ok_or_else(|| Error::Computation("No stationary GARCH-MIDAS optimum".into()))
    }
}

fn weights(k: usize, shape: f64) -> Vec<f64> {
    // Divide by the first unnormalized weight before exponentiation.
    let mut w: Vec<_> = (0..k)
        .map(|i| exp((shape - 1.) * log((k - i) as f64 / k as f64)))
        .collect();
    let total = w.iter().sum::<f64>();
    for v in &mut w {
        *v /= total
    }
    w
}

fn slow_variance(row: &[f64], w: &[f64], p: GarchMidasParameters) -> Result<f64> {
    let driver = scaled_dot(row, w)?;
    let v = exp(p.intercept + p.loading * driver);
    if !v.is_finite() || v <= 0. {
        return Err(Error::Computation(
            "Unrepresentable GARCH-MIDAS slow variance".into(),
        ));
    }
    Ok(v)
}

/// Decompose conditional variance into a slow exponential MIDAS component
/// and a unit-mean GARCH(1,1) multiplier. Driver releases on a return date
/// first affect the next date, including revisions to previously observed data.
/// The lag selection respects availability for each target. For a historical
/// forecast, also restrict parameter estimation to the available prefix.
///
/// # Arguments
///
/// * `spec` - [`crate::GarchMidasSpec`] matching zero-mean decimal returns
///   to strictly increasing integer trading dates. Choose macro releases,
///   rolling realized sums or completed blocks as the slow driver. Set
///   `lags` to 2 through 120 completed driver observations and initialize
///   the short multiplier with a positive, dimensionless value. Supply
///   fixed coefficients or omit them for joint Gaussian estimation.
///   The forecast date must follow the final return on the same calendar.
///
/// # Returns
///
/// The retained trading dates, their driver values and publication days,
/// the slow variance and short multiplier paths, and a separate one-step
/// forecast. Multiply the two components at a given date to obtain its
/// conditional variance. All variances are per trading observation.
///
/// # Errors
///
/// Returns an error on invalid inputs, missing lag history, excessive work,
/// numerical failure or lack of a stationary optimum.
///
/// # Examples
///
/// Inspect the availability dates for two overlapping realized sums.
///
/// ```
/// use finstack_quant_econ::{GarchMidasParameters, GarchMidasSpec, VarianceDriver, garch_midas};
///
/// let fit = garch_midas(&GarchMidasSpec {
///     periods: vec![1, 2, 3, 4, 5],
///     returns: vec![0.01, -0.005, 0.008, 0.013, -0.007],
///     driver: VarianceDriver::Rolling { window: 2, closes: None },
///     lags: 2,
///     initial_short: 1.0,
///     forecast_period: 6,
///     parameters: Some(GarchMidasParameters {
///         intercept: -9.0, loading: 1.0, shape: 2.0, alpha: 0.1, beta: 0.8,
///     }),
/// })?;
/// assert_eq!(fit.periods, [4, 5]);
/// assert_eq!(fit.forecast_publication_days, [5, 4]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Engle, Ghysels and Sohn (2013), [Stock Market Volatility and Macroeconomic Fundamentals](https://doi.org/10.1162/REST_a_00300).
///   Here the slow component uses a log link and strictly earlier releases.
pub fn garch_midas(spec: &GarchMidasSpec) -> Result<GarchMidasFit> {
    let mut data = Sample::new(spec)?;
    let (parameters, iterations) = match spec.parameters {
        Some(p) => (p, 0),
        None => data.estimate()?,
    };
    let n = data.y.len();
    let mut long = Vec::with_capacity(n);
    let mut short = Vec::with_capacity(n);
    let mut variance = Vec::with_capacity(n);
    let mut standardized = Vec::with_capacity(n);
    let (cost, forecast_short, weights) = data.filter(parameters, |s, l, z| {
        long.push(l);
        short.push(s);
        variance.push(s * l);
        standardized.push(z);
    })?;
    let forecast_lag_values = data.values.pop().ok_or_else(invalid)?;
    let forecast_publication_days = data.dates.pop().ok_or_else(invalid)?;
    let forecast_long = slow_variance(&forecast_lag_values, &weights, parameters)?;
    let forecast_variance = ensure_finite_computation(
        forecast_short * forecast_long,
        "GARCH-MIDAS forecast overflow",
    )?;
    if forecast_variance <= 0. {
        return Err(invalid());
    }
    Ok(GarchMidasFit {
        periods: spec.periods[spec.periods.len() - n..].to_vec(),
        parameters,
        iterations,
        persistence: parameters.alpha + parameters.beta,
        lag_values: data.values,
        publication_days: data.dates,
        weights,
        long,
        short,
        variance,
        standardized,
        log_likelihood: -cost - 0.5 * n as f64 * log(std::f64::consts::TAU),
        forecast_period: spec.forecast_period,
        forecast_lag_values,
        forecast_publication_days,
        forecast_long,
        forecast_short,
        forecast_variance,
    })
}
