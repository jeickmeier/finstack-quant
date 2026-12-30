//! Realized-variance estimators from close and OHLC price series.

use super::{MAX_EXACT_COUNT, variance};
use crate::math::scaled::ScaledFloat;
use crate::math::{log_ratio::checked_log_cross_ratio, summation::neumaier_sum};

/// Methods for calculating realized variance from price series.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RealizedVarMethod {
    /// Uncentered second moment of close-to-close returns.
    CloseToClose,
    /// Parkinson (1980) high-low estimator
    Parkinson,
    /// Garman-Klass (1980) OHLC estimator
    GarmanKlass,
    /// Rogers-Satchell (1991) drift-independent OHLC estimator
    RogersSatchell,
    /// Yang-Zhang (2000) drift and opening gaps estimator
    YangZhang,
}

/// Displays the serde name (`close_to_close`, `yang_zhang`, ...).
impl std::fmt::Display for RealizedVarMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        serde::Serialize::serialize(self, f)
    }
}

impl RealizedVarMethod {
    /// Returns `true` if this method requires OHLC data.
    pub fn requires_ohlc(self) -> bool {
        !matches!(self, Self::CloseToClose)
    }
}

/// One ordered observation window for an annualized variance estimate.
///
/// Prices share one currency and adjustment basis. Every bar must have finite
/// positive levels with both open and close inside its inclusive low/high range.
#[derive(Clone, Copy, Debug)]
pub struct OhlcParams<'a> {
    /// Opening prices in chronological order.
    pub open: &'a [f64],
    /// Intrabar highs, in the same order as the opening prices.
    pub high: &'a [f64],
    /// Intrabar lows, in the same order as the opening prices.
    pub low: &'a [f64],
    /// Closing prices, one per opening price.
    pub close: &'a [f64],
    /// Estimator applied to every supplied bar.
    pub method: RealizedVarMethod,
    /// Finite, strictly positive number of bars per year.
    pub annualization_factor: f64,
    /// Positive finite close immediately before the window for close-to-close
    /// and Yang–Zhang. Must be absent for the three range estimators.
    pub previous_close: Option<f64>,
}

fn collect_logs(logs: impl ExactSizeIterator<Item = f64>) -> crate::Result<Vec<f64>> {
    let mut values = Vec::new();
    values.try_reserve_exact(logs.len()).map_err(|err| {
        crate::Error::Computation(format!("failed to reserve log returns: {err}"))
    })?;
    values.extend(logs);
    Ok(values)
}

/// Calculate log returns from a price series.
///
/// Computes each adjacent log ratio, preserving close prices and wide price ranges.
/// Empty and singleton series yield an empty vector after input validation.
///
/// # Arguments
///
/// * `prices` - Finite, strictly positive price levels in chronological order.
///
/// # Errors
///
/// Returns a validation error if any supplied level is nonpositive or nonfinite.
pub fn log_returns(prices: &[f64]) -> crate::Result<Vec<f64>> {
    validate_prices(prices)?;
    collect_logs(prices.windows(2).map(|w| log_ratio(w[1], w[0])))
}

/// Calculate simple returns from a price series.
///
/// Each return is `(p[t] - p[t-1]) / p[t-1]`, a decimal fraction, computed by
/// [`crate::math::proportional_change`]. Empty and singleton series yield an
/// empty vector after input validation.
///
/// # Arguments
///
/// * `prices` - Finite, strictly positive price levels in chronological order.
///
/// # Errors
///
/// Returns a validation error if any supplied level is nonpositive or
/// nonfinite, or a change is not representable.
pub fn simple_returns(prices: &[f64]) -> crate::Result<Vec<f64>> {
    validate_prices(prices)?;
    prices
        .windows(2)
        .map(|w| crate::math::proportional_change(w[0], w[1]))
        .collect()
}

fn validate_prices(prices: &[f64]) -> crate::Result<()> {
    if prices.iter().any(|&p| !p.is_finite() || p <= 0.0) {
        return Err(crate::Error::Validation(
            "prices must be finite and positive".into(),
        ));
    }
    Ok(())
}

// Price admission is complete at each public entry point.
fn log_ratio(x: f64, y: f64) -> f64 {
    checked_log_cross_ratio(x, 1.0, y, 1.0)
}

// Finite positive binary64 prices bound every nonzero log return away
// from subnormal units. Keep the completed sum in its native units until
// both the annualization and the contractual divisor have been applied.
fn annualize(sum: f64, count: usize, factor: f64) -> crate::Result<Option<f64>> {
    if !sum.is_finite() || sum < 0.0 {
        return Err(crate::Error::Computation(
            "invalid realized variance sum".into(),
        ));
    }
    ScaledFloat::new(sum)
        .mul_scaled(ScaledFloat::new(factor))
        .div_scaled(ScaledFloat::new(count as f64))
        .checked_value()
        .map_err(|err| {
            crate::Error::Computation(format!("annualized variance out of range: {err}"))
        })
        .map(Some)
}

/// Calculate annualized close-to-close realized variance from a close price series.
///
/// Only the `CloseToClose` method is supported; OHLC-based estimators
/// (`Parkinson`, `GarmanKlass`, `RogersSatchell`, `YangZhang`) require
/// intraday high/low/open data and must be called via
/// [`realized_variance_ohlc`].
///
/// For `CloseToClose`, this function returns the annualized mean of squared log
/// returns. That is a close-to-close second moment estimator, not a de-meaned
/// sample variance. The name follows common market terminology, but callers
/// comparing against statistical variance formulas should account for that
/// convention explicitly.
///
/// # Arguments
/// * `prices` - Close price series ordered in time; every price must be finite
///   and strictly positive.
/// * `annualization_factor` - Observations per year used to annualize the
///   per-period variance (for example `252.0` for daily closes); must be
///   finite and positive.
///
/// # Errors
///
/// Returns [`Error::Validation`](crate::Error::Validation) if the annualization
/// factor is not finite and positive, or a price is not finite and positive.
///
/// # Returns
/// Annualized realized variance, or `None` when fewer than two prices are available.
pub fn realized_variance(prices: &[f64], annualization_factor: f64) -> crate::Result<Option<f64>> {
    if !annualization_factor.is_finite() || annualization_factor <= 0.0 {
        return Err(crate::Error::Validation(format!(
            "realized_variance: annualization_factor must be positive and finite, got {annualization_factor}"
        )));
    }
    validate_prices(prices)?;
    let intervals = prices.len().saturating_sub(1);
    if intervals > MAX_EXACT_COUNT {
        return Err(crate::Error::Validation("too many return intervals".into()));
    }
    if intervals == 0 {
        return Ok(None);
    }
    let sum = neumaier_sum(prices.windows(2).map(|w| {
        let r = log_ratio(w[1], w[0]);
        r * r
    }))?;
    annualize(sum, intervals, annualization_factor)
}

/// Estimate annualized decimal variance from complete OHLC bars.
///
/// Parkinson, Garman–Klass and Rogers–Satchell measure intrabar variation.
/// Yang–Zhang also includes overnight gaps using the supplied preceding close.
/// Close-to-close averages squared close returns without demeaning.
///
/// # Arguments
///
/// * `params` - Complete ordered bars, explicit estimator, bars per year
///   and method-specific preceding close. Every method validates all bars.
///
/// # Errors
///
/// Invalid controls, shapes, prices or anchors are validation failures.
/// Numerical failures include an unrepresentable annualized variance.
///
/// # Returns
///
/// All methods require at least one bar and Yang–Zhang requires two.
/// A shorter valid window returns `None`.
pub fn realized_variance_ohlc(params: OhlcParams<'_>) -> crate::Result<Option<f64>> {
    let OhlcParams {
        open,
        high,
        low,
        close,
        method,
        annualization_factor,
        previous_close,
    } = params;
    let n = close.len();
    if open.len() != n || high.len() != n || low.len() != n {
        return Err(crate::Error::Validation(format!(
            "realized_variance_ohlc: open ({}), high ({}), low ({}) and close ({}) \
             series must have the same length",
            open.len(),
            high.len(),
            low.len(),
            n
        )));
    }
    if !annualization_factor.is_finite() || annualization_factor <= 0.0 {
        return Err(crate::Error::Validation(format!(
            "realized_variance_ohlc: annualization_factor must be positive and finite, got {annualization_factor}"
        )));
    }
    for i in 0..n {
        let (o, h, l, c) = (open[i], high[i], low[i], close[i]);
        if !o.is_finite()
            || !h.is_finite()
            || !l.is_finite()
            || !c.is_finite()
            || o <= 0.0
            || h <= 0.0
            || l <= 0.0
            || c <= 0.0
        {
            return Err(crate::Error::Validation(format!(
                "realized_variance_ohlc: bar {i} must contain finite positive OHLC values"
            )));
        }
        if l > o.min(c) || h < o.max(c) || l > h {
            return Err(crate::Error::Validation(format!(
                "realized_variance_ohlc: bar {i} violates low <= min(open, close) <= max(open, close) <= high"
            )));
        }
    }
    let anchored = matches!(
        method,
        RealizedVarMethod::CloseToClose | RealizedVarMethod::YangZhang
    );
    if anchored != previous_close.is_some()
        || previous_close.is_some_and(|p| !p.is_finite() || p <= 0.0)
    {
        return Err(crate::Error::Validation(format!(
            "previous_close must be finite and positive for close-to-close and Yang-Zhang, and absent for range estimators (method {method:?})"
        )));
    }
    if n == 0 || (method == RealizedVarMethod::YangZhang && n < 2) {
        return Ok(None);
    }

    if n > MAX_EXACT_COUNT {
        return Err(crate::Error::Validation(
            "too many OHLC observations".into(),
        ));
    }
    if method == RealizedVarMethod::CloseToClose {
        let previous = previous_close.into_iter().chain(close.iter().copied());
        let sum = neumaier_sum(close.iter().zip(previous).map(|(&c, p)| {
            let r = log_ratio(c, p);
            r * r
        }))?;
        return annualize(sum, n, annualization_factor);
    }

    // For each bar, a and b are the upper and lower wick log lengths, d is the body.
    // All range contributions, including Eq. 19a of Garman and Klass, are nonnegative.
    let ranges = (0..n).map(|i| {
        let upper = open[i].max(close[i]);
        let lower = open[i].min(close[i]);
        let a = log_ratio(high[i], upper);
        let b = log_ratio(lower, low[i]);
        let d = log_ratio(upper, lower);
        let s = a + b;
        match method {
            RealizedVarMethod::Parkinson => {
                let total = s + d;
                total * total / (4.0 * std::f64::consts::LN_2)
            }
            RealizedVarMethod::GarmanKlass => {
                0.5 * s * s + s * d + (1.5 - 2.0 * std::f64::consts::LN_2) * d * d
            }
            _ => a * a + b * b + d * s,
        }
    });
    let range_sum = neumaier_sum(ranges)?;
    if method != RealizedVarMethod::YangZhang {
        return annualize(range_sum, n, annualization_factor);
    }

    let anchor =
        previous_close.ok_or_else(|| crate::Error::Validation("missing previous close".into()))?;
    let overnight = collect_logs(
        open.iter()
            .enumerate()
            .map(|(i, &o)| log_ratio(o, if i == 0 { anchor } else { close[i - 1] })),
    )?;
    let intraday = collect_logs(close.iter().zip(open).map(|(&c, &o)| log_ratio(c, o)))?;
    let k = 0.34 / (2.34 + 2.0 / (n - 1) as f64);
    let (Some(vo), Some(vc)) = (variance(&overnight)?, variance(&intraday)?) else {
        return Err(crate::Error::Computation(
            "Yang-Zhang requires two observed intervals".into(),
        ));
    };
    let range = range_sum / n as f64;
    annualize(vo + k * vc + (1.0 - k) * range, 1, annualization_factor)
}
