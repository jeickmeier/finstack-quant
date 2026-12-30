//! Historical trend and cycle decompositions for regular univariate histories.
//!
//! The [Hamilton](https://public.econ.duke.edu/~boller/Econ.883/Hamilton_wp_17.pdf)
//! regression, [Baxter–King](https://doi.org/10.1162/003465399558454) filter,
//! [Beveridge–Nelson and correlated component](https://www.uh.edu/~cmurray/courses/econ_7395/Morley%20Nelson%20and%20Zivot.pdf)
//! constructions and [boosted HP selectors](https://arxiv.org/abs/1905.00175)
//! use different information sets. Date labels always refer to the decomposed level.

use crate::{
    AdfSpec, HpFit, HpSpec, KalmanSpec, SarimaCriterion, SarimaFit, SarimaFixed, SarimaMethod,
    SarimaOrder, SarimaSearch, SarimaSpec, SarimaTerm, adf, check_finite, check_work,
    check_workspace, ensure_finite_computation, hp, kalman, map_core_numeric, max_abs, sarima,
    scale::scaled_levels,
    series::var::{ROOT_LIMIT, ar_radius},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        linalg::covariance_from_correlation,
        stats::LeastSquares,
        summation::{NeumaierAccumulator, neumaier_sum},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

fn dates(y: &[f64], periods: Option<&[i32]>) -> Result<Vec<i32>> {
    let n = y.len();
    check_workspace(n.saturating_mul(8))?;
    check_finite(y)?;
    if n == 0 || n > i32::MAX as usize {
        return Err(Error::Validation(
            "filters require a nonempty index with representable dates".into(),
        ));
    }
    let Some(t) = periods else {
        return Ok((0..n as i32).collect());
    };
    if t.len() != n || t.windows(2).any(|w| w[0].checked_add(1) != Some(w[1])) {
        return Err(Error::Validation(
            "expected consecutive periods aligned with levels".into(),
        ));
    }
    Ok(t.to_vec())
}

fn residual_trend(y: &[f64], cycle: &[f64]) -> Result<Vec<f64>> {
    y.iter()
        .zip(cycle)
        .map(|(v, c)| ensure_finite_computation(v - c, "trend overflow"))
        .collect()
}

/// Direct regression for a fixed forecast horizon with a full-sample intercept.
///
/// A target at date t uses predictors ending at t minus `horizon`. The
/// first `horizon + lags - 1` observations are conditioning history only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HamiltonSpec {
    /// Finite levels on a complete time grid, oldest first.
    pub y: Vec<f64>,
    /// Consecutive integer dates, or zero-based positions when omitted.
    pub periods: Option<Vec<i32>>,
    /// Positive lead in periods from the most recent predictor to the target.
    pub horizon: usize,
    /// Positive count of consecutive predictors, including the origin itself.
    pub lags: usize,
}

/// Historical projection onto lagged levels, dated by the target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HamiltonFit {
    /// Retained target dates in chronological order.
    pub periods: Vec<i32>,
    /// Leading observations required for predictor history and forecast lead.
    pub lost_start: usize,
    /// Forecast lead from the newest predictor, in periods.
    pub horizon: usize,
    /// Level intercept followed by dimensionless slopes from newest to oldest.
    pub coefficients: Vec<f64>,
    /// Predicted levels with parameters fit over all targets.
    pub trend: Vec<f64>,
    /// Observed minus predicted levels in observation units, aligned to the target dates.
    pub cycle: Vec<f64>,
}

/// Regress each target on a constant and levels ending at its forecast origin.
///
/// This historical filter uses the full regression sample to estimate parameters.
/// Its fitted values are unsuitable for evaluating real-time forecasts.
///
/// # Arguments
///
/// * `spec` - In [`crate::HamiltonSpec`], provide finite, equally spaced levels and
///   a positive forecast lead in periods. Set the positive number of consecutive
///   predictors ending at the forecast origin. After losing `horizon + lags − 1`
///   initial dates, leave more targets than predictors including the intercept.
///
/// # Returns
///
/// The [`crate::HamiltonFit`] contains fitted levels and cycles on the
/// target dates after dropping `horizon + lags - 1` rows. The first slope
/// multiplies the latest available predictor at each origin.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{HamiltonSpec, hamilton};
///
/// let fit = hamilton(&HamiltonSpec {
///     y: vec![1., 2., 3., 5., 8., 4., 2., 7.],
///     periods: None, horizon: 2, lags: 2,
/// })?;
/// assert_eq!(fit.lost_start, 3);
/// assert_eq!(fit.periods, [3, 4, 5, 6, 7]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid dates, nonfinite levels, rank loss, insufficient observations,
/// excess work or storage and unrepresentable coefficients or components.
///
/// # References
///
/// - Hamilton (2017, working paper),
///   [Why You Should Never Use the Hodrick-Prescott Filter](https://public.econ.duke.edu/~boller/Econ.883/Hamilton_wp_17.pdf).
pub fn hamilton(spec: &HamiltonSpec) -> Result<HamiltonFit> {
    let n = spec.y.len();
    let p = spec.lags;
    let lost = spec.horizon.saturating_add(p).saturating_sub(1);
    let rows = n.saturating_sub(lost);
    if spec.horizon == 0 || p == 0 || rows <= p.saturating_add(1) {
        return Err(Error::Validation(
            "Hamilton requires a positive horizon, positive lags and residual degrees of freedom"
                .into(),
        ));
    }
    check_work(
        rows.saturating_mul(p).saturating_mul(p),
        "Hamilton regression",
    )?;
    check_workspace(
        rows.saturating_mul(p.saturating_mul(12).saturating_add(24))
            .saturating_add(n.saturating_mul(5)),
    )?;
    let periods = dates(&spec.y, spec.periods.as_deref())?;
    let (levels, scale) = scaled_levels(&spec.y)?;
    let mut x = Vec::with_capacity(rows * p);
    for window in levels.windows(p).take(rows) {
        x.extend(window.iter().rev().copied());
    }
    let fit = LeastSquares::fit(&x, p, &levels[lost..], true, None)
        .map_err(|e| map_core_numeric("Hamilton regression", e))?;
    let mut coefficients = fit.coefficients().to_vec();
    coefficients[0] =
        ensure_finite_computation(coefficients[0] * scale, "Hamilton intercept overflow")?;
    let cycle = fit
        .residuals()
        .iter()
        .map(|e| ensure_finite_computation(e * scale, "Hamilton residual overflow"))
        .collect::<Result<Vec<_>>>()?;
    Ok(HamiltonFit {
        periods: periods[lost..].to_vec(),
        lost_start: lost,
        horizon: spec.horizon,
        coefficients,
        trend: residual_trend(&spec.y[lost..], &cycle)?,
        cycle,
    })
}

/// Symmetric finite band-pass window in units of observation periods.
///
/// Specify cycle lengths in periods per cycle. These are reciprocal to the
/// frequencies used by [`crate::fourier_filter()`]. The sample must contain
/// at least one complete window of `2 * order + 1` observations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BaxterKingSpec {
    /// Finite levels in increasing time order.
    pub y: Vec<f64>,
    /// Consecutive integer dates, or zero-based positions when omitted.
    pub periods: Option<Vec<i32>>,
    /// Shortest retained cycle length in samples, at least two.
    pub low: f64,
    /// Longest retained cycle length in samples, strictly larger than low.
    pub high: f64,
    /// Positive number of past and future observations used around each date.
    pub order: usize,
}

/// Interior decomposition and time-domain band-pass weights.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BaxterKingFit {
    /// Interior dates with complete symmetric windows, starting after the first `order` rows.
    pub periods: Vec<i32>,
    /// Number of omitted dates at the beginning of the history.
    pub lost_start: usize,
    /// Number of omitted dates at the end of the history.
    pub lost_end: usize,
    /// Zero-sum symmetric weights ordered from earliest to latest observation.
    pub weights: Vec<f64>,
    /// Remaining levels, including frequencies above and below the passband.
    pub trend: Vec<f64>,
    /// Filtered band-pass component in observation units.
    pub cycle: Vec<f64>,
}

pub(crate) fn baxter_king_weights(low: f64, high: f64, k: usize) -> Result<Vec<f64>> {
    let width = k.saturating_mul(2).saturating_add(1);
    if k == 0 || !(low >= 2. && low < high && high.is_finite()) {
        return Err(Error::Validation(
            "Baxter-King requires 2 <= low < high and positive order".into(),
        ));
    }
    crate::check_workspace(width)?;
    let lo = TAU / high;
    let hi = TAU / low;
    let mut weights = Vec::with_capacity(width);
    // The product form retains precision for close cutoffs.
    for i in 0..width {
        let j = i.abs_diff(k) as f64;
        let w = if i == k {
            (hi - lo) / PI
        } else {
            2. * elementary::cos((hi + lo) * j * 0.5) * elementary::sin((hi - lo) * j * 0.5)
                / (PI * j)
        };
        weights.push(w);
    }
    let offset = neumaier_sum(weights.iter().copied())? / width as f64;
    for w in &mut weights {
        *w -= offset;
    }
    if max_abs(&weights) == 0. {
        return Err(Error::Validation(
            "unresolved Baxter-King frequency band".into(),
        ));
    }
    Ok(weights)
}

/// Extract a Baxter–King cycle by truncating and centering ideal filter weights.
///
/// Both ends lose `order` dates. The reported trend retains high-frequency
/// noise as well as low-frequency variation outside the selected band.
///
/// # Arguments
///
/// * `spec` - Use [`crate::BaxterKingSpec`] with finite regular levels in
///   chronological order. Give the shortest and longest retained cycles in
///   observation periods with `2 ≤ low < high`. A positive half-width `order` drops
///   that many dates at each end. Supply at least `2 × order + 1` observations.
///
/// # Returns
///
/// The [`crate::BaxterKingFit`] contains trend and cycle on the same
/// interior dates and the full symmetric weight vector. Each cycle value
/// uses `order` future observations, so it becomes available only after
/// the final date of its window.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{BaxterKingSpec, baxter_king};
///
/// let fit = baxter_king(&BaxterKingSpec {
///     y: vec![1., 2., 3., 5., 8., 4., 2., 7.],
///     periods: None, low: 3., high: 8., order: 2,
/// })?;
/// assert_eq!(fit.periods, [2, 3, 4, 5]);
/// assert_eq!(fit.weights.len(), 5);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects gaps, invalid or unresolved cutoffs, an incomplete window,
/// excessive work or storage and nonfinite data or results.
///
/// # References
///
/// - Baxter and King (1999),
///   [Measuring Business Cycles: Approximate Band-Pass Filters for Economic Time Series](https://doi.org/10.1162/003465399558454).
pub fn baxter_king(spec: &BaxterKingSpec) -> Result<BaxterKingFit> {
    let k = spec.order;
    let n = spec.y.len();
    let width = k.saturating_mul(2).saturating_add(1);
    if width > n {
        return Err(Error::Validation(
            "Baxter-King requires 2 <= low < high and a complete positive-order window".into(),
        ));
    }
    let periods = dates(&spec.y, spec.periods.as_deref())?;
    check_work(
        width.saturating_mul(n - width + 1),
        "Baxter-King convolution",
    )?;
    let weights = baxter_king_weights(spec.low, spec.high, k)?;
    let (levels, scale) = scaled_levels(&spec.y)?;
    let mut cycle = Vec::with_capacity(n - width + 1);
    for window in levels.windows(width) {
        // Evaluate the zero-sum convolution relative to the middle level.
        let sum = neumaier_sum(
            window
                .iter()
                .zip(&weights)
                .map(|(v, w)| (v - window[k]) * w),
        )?;
        cycle.push(ensure_finite_computation(
            sum * scale,
            "Baxter-King cycle overflow",
        )?);
    }
    Ok(BaxterKingFit {
        periods: periods[k..n - k].to_vec(),
        lost_start: k,
        lost_end: k,
        weights,
        trend: residual_trend(&spec.y[k..n - k], &cycle)?,
        cycle,
    })
}

/// ARIMA(p,1,q) specification for the permanent component of a level.
///
/// The model fits first differences and projects the permanent level
/// net of future drift. Estimated parameters depend on the entire sample,
/// even though the growth state is filtered in date order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BeveridgeNelsonSpec {
    /// Finite levels in chronological order, before differencing.
    pub y: Vec<f64>,
    /// Consecutive integer dates, or zero-based positions when omitted.
    pub periods: Option<Vec<i32>>,
    /// Number of lagged first differences in the growth equation.
    pub p: usize,
    /// Number of lagged innovations entering with positive-sign coefficients.
    pub q: usize,
    /// Estimate an intercept in the first-difference equation when true.
    pub intercept: bool,
    /// Conditional, stationary exact, or conditionally initialized exact estimation.
    pub method: SarimaMethod,
    /// Optional ordinary ARMA coefficients, equation intercept and positive variance.
    /// Seasonal and regression vectors must be empty.
    pub fixed: Option<SarimaFixed>,
}

/// Permanent and transitory components from a fitted growth equation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BeveridgeNelsonFit {
    /// Dates beginning at the first scored innovation.
    pub periods: Vec<i32>,
    /// Number of levels consumed by differencing and AR conditioning.
    pub lost_start: usize,
    /// Long-run expected level increment per period.
    pub drift: f64,
    /// Eventual permanent level response to one unit of innovation.
    pub loading: f64,
    /// Long-horizon conditional levels after removing future drift.
    pub trend: Vec<f64>,
    /// Observed levels less the permanent component.
    pub cycle: Vec<f64>,
    /// Full-sample growth model, including its one-step level forecast.
    pub model: SarimaFit,
}

/// Decompose levels using the infinite sum of conditional growth deviations.
///
/// Each trend estimate conditions on the past and present at that date.
/// Exact likelihood uses the filtered stationary growth state. Conditional
/// estimation sets shocks before the scoring sample to zero.
///
/// # Arguments
///
/// * `spec` - Provide [`crate::BeveridgeNelsonSpec`] with finite consecutive levels
///   before differencing. Choose nonnegative AR and MA orders, a likelihood method
///   and whether to include an equation intercept for growth. Omit `fixed` to
///   estimate using the whole sample. Fixed coefficients must match the orders and
///   leave seasonal and regression vectors empty.
///
/// # Returns
///
/// The [`crate::BeveridgeNelsonFit`] gives permanent and transitory levels
/// from the first scored date, plus the growth model, long-run drift per
/// period and permanent response to one innovation. `lost_start` counts
/// both differencing and any initial lag conditioning.
///
/// # Errors
///
/// Rejects irregular dates, inadmissible or unidentified ARIMA fits, unresolved
/// long-run roots, excess work or storage, and nonfinite inputs or results.
///
/// # References
///
/// - Beveridge and Nelson (1981),
///   [A new approach to decomposition of economic time series into permanent and transitory components with particular attention to measurement of the ‘business cycle’](https://doi.org/10.1016/0304-3932(81)90040-4).
pub fn beveridge_nelson(spec: &BeveridgeNelsonSpec) -> Result<BeveridgeNelsonFit> {
    let periods = dates(&spec.y, spec.periods.as_deref())?;
    let model = sarima(&SarimaSpec {
        differencing: None,
        y: spec.y.clone(),
        x: vec![],
        future_x: vec![],
        orders: vec![SarimaOrder {
            p: spec.p,
            d: 1,
            q: spec.q,
            seasonal_p: 0,
            seasonal_d: 0,
            seasonal_q: 0,
        }],
        period: 1,
        method: spec.method,
        term: if spec.intercept {
            SarimaTerm::Intercept
        } else {
            SarimaTerm::None
        },
        search: SarimaSearch::Grid,
        criterion: SarimaCriterion::Aic,
        horizon: 1,
        level: 0.95,
        fixed: spec.fixed.clone(),
    })?;
    let lost = model.start;
    let (ar, ma) = (&model.ar, &model.ma);
    let denominator = 1. - neumaier_sum(ar.iter().copied())?;
    if denominator <= 64. * f64::EPSILON * (1. + neumaier_sum(ar.iter().map(|a| a.abs()))?) {
        return Err(Error::Validation(
            "unresolved long-run autoregressive denominator".into(),
        ));
    }
    let drift = model.mean;
    let loading = ensure_finite_computation(
        (1. + neumaier_sum(ma.iter().copied())?) / denominator,
        "Beveridge-Nelson loading overflow",
    )?;
    let cycle: Vec<_> = model.beveridge_nelson.iter().map(|s| -s).collect();
    Ok(BeveridgeNelsonFit {
        periods: periods[lost..].to_vec(),
        lost_start: lost,
        drift,
        loading,
        trend: residual_trend(&spec.y[lost..], &cycle)?,
        cycle,
        model,
    })
}

/// Correlated innovations in a random-walk trend and stationary AR(2) cycle.
///
/// This is a fixed-parameter decomposition. Disturbance scales are standard
/// deviations and the prior covariance is in squared level units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrelatedComponentsSpec {
    /// Observed sum of trend and cycle in chronological order, without measurement error.
    pub y: Vec<f64>,
    /// Consecutive integer dates, or zero-based positions when omitted.
    pub periods: Option<Vec<i32>>,
    /// Expected per-period change of the permanent level.
    pub drift: f64,
    /// Stable cycle coefficients on the previous one and two periods, in that order.
    pub ar: [f64; 2],
    /// Positive per-period standard deviation of trend shocks in level units.
    pub trend_sd: f64,
    /// Positive per-period standard deviation of cycle shocks in level units.
    pub cycle_sd: f64,
    /// Contemporaneous shock correlation strictly between −1 and 1.
    pub correlation: f64,
    /// Prior means of trend, cycle and lagged cycle at the first date in level units.
    pub initial_mean: [f64; 3],
    /// Prior covariance in the same order, row-major 3 × 3 in squared level units.
    pub initial_covariance: [f64; 9],
}

/// One-sided and full-sample decomposition at supplied structural parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrelatedComponentsFit {
    /// All observation dates in chronological order.
    pub periods: Vec<i32>,
    /// Trend in level units conditional on observations through the same date.
    pub filtered_trend: Vec<f64>,
    /// Cycle in level units conditional on observations through the same date.
    pub filtered_cycle: Vec<f64>,
    /// Full-sample smoothed trend in level units.
    pub smoothed_trend: Vec<f64>,
    /// Full-sample smoothed cycle in level units.
    pub smoothed_cycle: Vec<f64>,
    /// Conditional Gaussian log likelihood, including the first observation.
    pub log_likelihood: f64,
}

/// Separate a permanent stochastic trend from a correlated AR(2) cycle.
///
/// A Gaussian observation is the exact sum of both states. The first
/// observation conditions the supplied prior without a transition.
/// Parameters remain fixed for both filtering and smoothing.
///
/// # Arguments
///
/// * `spec` - Set observed trend-plus-cycle levels in chronological order in
///   [`crate::CorrelatedComponentsSpec`]. Supply per-period trend drift, a stable
///   pair of cycle slopes, positive shock standard deviations and correlation
///   strictly between −1 and 1. Order the initial mean and row-major covariance by
///   trend, cycle and lagged cycle.
///
/// # Returns
///
/// A [`crate::CorrelatedComponentsFit`] retaining every date. The filtered
/// pair uses observations through that date. The smoothed pair includes
/// later observations. Both decompose the original measurement in level units.
///
/// # Errors
///
/// Rejects gaps, nonfinite data, invalid dynamics or covariance, unresolved
/// measurement variance, and excessive work or workspace.
///
/// # References
///
/// - Morley, Nelson and Zivot (2003),
///   [Why Are the Beveridge-Nelson and Unobserved-Components Decompositions of GDP So Different?](https://doi.org/10.1162/003465303765299765).
///   This entry point conditions on supplied parameters.
pub fn correlated_components(spec: &CorrelatedComponentsSpec) -> Result<CorrelatedComponentsFit> {
    let periods = dates(&spec.y, spec.periods.as_deref())?;
    check_workspace(spec.y.len().saturating_mul(48).saturating_add(384))?;
    check_work(spec.y.len().saturating_mul(27), "correlated components")?;
    let [a, b] = spec.ar;
    let s = spec.trend_sd;
    let t = spec.cycle_sd;
    let r = spec.correlation;
    check_finite(&[a, b, s, t, r, spec.drift])?;
    if s <= 0. || t <= 0. || r.abs() >= 1. || ar_radius(&spec.ar)? >= ROOT_LIMIT {
        return Err(Error::Validation(
            "components require a stable cycle, positive shock scales and interior correlation"
                .into(),
        ));
    }
    let (v, w) = (s * s, t * t);
    if v == 0. || w == 0. {
        return Err(Error::Validation(
            "unrepresentable component shock covariance".into(),
        ));
    }
    let cov = covariance_from_correlation(r, v, w)?;
    let states = kalman(
        &spec.y.iter().copied().map(Some).collect::<Vec<_>>(),
        &KalmanSpec {
            initial_mean: spec.initial_mean.to_vec(),
            initial_covariance: spec.initial_covariance.to_vec(),
            transition: vec![1., 0., 0., 0., a, b, 0., 1., 0.],
            state_offset: vec![spec.drift, 0., 0.],
            process_covariance: vec![v, cov, 0., cov, w, 0., 0., 0., 0.],
            observation: vec![1., 1., 0.],
            observation_offset: vec![0.],
            measurement_covariance: vec![0.],
            horizon: 0,
        },
    )?;
    let column =
        |path: &[f64], j: usize| path.as_chunks::<3>().0.iter().map(|row| row[j]).collect();
    Ok(CorrelatedComponentsFit {
        periods,
        filtered_trend: column(&states.filtered_mean, 0),
        filtered_cycle: column(&states.filtered_mean, 1),
        smoothed_trend: column(&states.smoothed_mean, 0),
        smoothed_cycle: column(&states.smoothed_mean, 1),
        log_likelihood: states.log_likelihood,
    })
}

/// Data-dependent stopping rules of Phillips and Shi for boosted HP.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum HpStopping {
    /// Minimize the residual ratio plus the log-sample-size trace penalty.
    Bic,
    /// Stop on the first residual unit-root rejection.
    Adf {
        /// Fixed number of lagged changes and deterministic terms for each test.
        test: AdfSpec,
        /// Strict upper bound on the asymptotic left-tail probability, in (0, 1).
        alpha: f64,
    },
}

/// Regular historical sample and tuning choices for automatic HP boosting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoostedHpSpec {
    /// At least three finite levels ordered from oldest to newest.
    pub y: Vec<f64>,
    /// Consecutive integer dates, or zero-based positions when omitted.
    pub periods: Option<Vec<i32>>,
    /// Positive finite penalty on squared second differences in each smoothing pass.
    pub lambda: f64,
    /// Maximum pass count including the initial HP fit, at least one.
    pub max_iterations: usize,
    /// Full-grid BIC minimization or sequential ADF-based stopping.
    pub stopping: HpStopping,
}

/// Selected historical decomposition and diagnostics ordered by smoothing pass.
///
/// The scores cover all attempted passes, starting at one. ADF stopping
/// can terminate early. BIC reports the best fit across the entire grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoostedHpFit {
    /// Selected components, penalty and one-based pass count.
    pub fit: HpFit,
    /// Selection criterion and any test settings used to choose the pass count.
    pub stopping: HpStopping,
    /// Modified BIC values or ADF p-values, starting at one HP pass.
    pub scores: Vec<f64>,
    /// Exact smoother traces by pass for BIC, empty for ADF.
    pub effective_df: Vec<f64>,
    /// Residual ADF tests by pass through first rejection, empty for BIC.
    pub tests: Vec<crate::AdfTest>,
    /// True for an ADF rejection, false when the cap binds, absent for BIC.
    pub rejected: Option<bool>,
}

/// Choose the number of HP passes by modified BIC or residual unit-root tests.
///
/// BIC uses equation (15) of Phillips and Shi
/// with the earliest global minimum over the supplied grid. ADF stops at
/// the first MacKinnon p-value strictly below alpha or uses the final pass.
/// The ADF values guide iteration and do not provide post-selection inference.
///
/// # Arguments
///
/// * `spec` - In [`crate::BoostedHpSpec`], supply at least three consecutive finite
///   levels and a positive penalty for the sampling interval. Count the initial HP
///   fit toward the positive pass limit. BIC compares all passes. ADF stopping uses
///   the same lag count and deterministic terms at each pass and stops on the first
///   rejection.
///
/// # Returns
///
/// The [`crate::BoostedHpFit`] reports a full-length trend and cycle at
/// the selected pass with scores for each attempted pass. For ADF, inspect
/// `rejected` to distinguish a rejection from stopping at the cap. For BIC
/// that field is absent and `effective_df` contains the smoother traces.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{BoostedHpSpec, HpStopping, boosted_hp};
///
/// let fit = boosted_hp(&BoostedHpSpec {
///     y: vec![10., 12., 11., 13., 14., 15., 14., 17.], periods: None,
///     lambda: 1600., max_iterations: 3, stopping: HpStopping::Bic,
/// })?;
/// assert_eq!(fit.scores.len(), 3);
/// assert!(fit.rejected.is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid inputs, degenerate residuals or ADF designs, excess work
/// or storage and unrepresentable scores. Exact BIC traces require work
/// proportional to the pass count times the square of the sample size.
///
/// # References
///
/// - Phillips and Shi (2019, revised 2020),
///   [Boosting: Why You Can Use the HP Filter](https://arxiv.org/abs/1905.00175).
pub fn boosted_hp(spec: &BoostedHpSpec) -> Result<BoostedHpFit> {
    let n = spec.y.len();
    let m = spec.max_iterations;
    if n < 3 || m == 0 || !spec.lambda.is_finite() || spec.lambda <= 0. {
        return Err(Error::Validation(
            "boosted HP requires three levels, a positive penalty and positive pass limit".into(),
        ));
    }
    let cost = match spec.stopping {
        HpStopping::Bic => n.saturating_add(2),
        HpStopping::Adf { test, alpha } => {
            if !(0. < alpha && alpha < 1.) {
                return Err(Error::Validation(
                    "ADF stopping alpha must lie in (0,1)".into(),
                ));
            }
            test.lags.saturating_add(3).saturating_pow(2)
        }
    };
    check_work(
        n.saturating_mul(m).saturating_mul(cost),
        "boosted HP selection",
    )?;
    check_workspace(n.saturating_mul(12).saturating_add(m.saturating_mul(14)))?;
    dates(&spec.y, spec.periods.as_deref())?;
    let mut operator = crate::series::hp::HpResidual::new(n, spec.lambda)?;
    let (mut cycle, _) = scaled_levels(&spec.y)?;
    let mut scores = Vec::with_capacity(m);
    let mut tests = Vec::new();
    let mut effective_df = Vec::new();
    let mut rejected = None;
    let mut selected = 1;
    match spec.stopping {
        HpStopping::Bic => {
            operator.apply(&mut cycle)?;
            let scale = max_abs(&cycle);
            if !scale.is_finite() || scale == 0. {
                return Err(Error::Validation(
                    "boosted HP BIC requires a nonzero initial cycle".into(),
                ));
            }
            for value in &mut cycle {
                *value /= scale;
            }
            let first = neumaier_sum(cycle.iter().map(|v| v * v))?;
            let traces = residual_traces(&mut operator, n, m)?;
            let penalty = elementary::log(n as f64) / traces[0];
            for (i, trace) in traces.into_iter().enumerate() {
                if i > 0 {
                    operator.apply(&mut cycle)?;
                }
                let df = n as f64 - trace;
                let rss = neumaier_sum(cycle.iter().map(|v| v * v))?;
                let score = ensure_finite_computation(
                    rss / first + penalty * df,
                    "boosted HP BIC overflow",
                )?;
                effective_df.push(df);
                if i == 0 || score < scores[selected - 1] {
                    selected = i + 1;
                }
                scores.push(score);
            }
        }
        HpStopping::Adf { test, alpha } => {
            rejected = Some(false);
            for pass in 1..=m {
                operator.apply(&mut cycle)?;
                let result = adf(&cycle, &test)?;
                scores.push(result.p_value);
                tests.push(result);
                selected = pass;
                if result.p_value < alpha {
                    rejected = Some(true);
                    break;
                }
            }
        }
    }
    let fit = hp(&HpSpec {
        y: spec.y.clone(),
        periods: spec.periods.clone(),
        lambda: spec.lambda,
        iterations: selected,
    })?;
    Ok(BoostedHpFit {
        fit,
        stopping: spec.stopping,
        scores,
        effective_df,
        tests,
        rejected,
    })
}

// The j-th diagonal of (I-S)^m is the j-th entry after applying the
// high-pass operator m times to e_j. No random probes or dense matrices.
fn residual_traces(
    operator: &mut crate::series::hp::HpResidual,
    n: usize,
    passes: usize,
) -> Result<Vec<f64>> {
    let mut traces = vec![NeumaierAccumulator::new(); passes];
    let mut impulse = vec![0.; n];
    for j in 0..n {
        impulse.fill(0.);
        impulse[j] = 1.;
        for trace in &mut traces {
            operator.apply(&mut impulse)?;
            trace.add(impulse[j])?;
        }
    }
    traces.into_iter().map(|trace| trace.get_total()).collect()
}
