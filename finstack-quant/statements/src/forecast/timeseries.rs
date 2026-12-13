//! Time-series forecasting methods with trend detection and seasonal decomposition.
//!
//! # Quarterly credit-model usage
//!
//! When building quarterly financial-statement models (the most common cadence
//! for credit analysis), keep the following in mind:
//!
//! * **`season_length`** — set to `4` for quarterly seasonality. The
//!   decomposition needs at least 2 full seasonal cycles (8 quarters) of
//!   historical data; 12–16 quarters is better for stable estimates.
//!
//! * **`actuals_until` interaction** — the evaluator only invokes forecasts for
//!   periods *after* the model's last `is_actual` period. If you update
//!   `actuals_until` to include a new quarter, that quarter's value is taken
//!   from the explicit node values and the seasonal forecast starts one
//!   period later. Update the external `historical` array at the same time:
//!   the evaluator does not append model actuals, and stale history retains
//!   its old level and seasonal phase.
//!
//! * **Additive vs. multiplicative** — use `additive` when seasonal swings are
//!   roughly constant in absolute terms (e.g., a retailer's Q4 EBITDA uplift
//!   is always ~$5 M). Use `multiplicative` when the swing scales with the
//!   level (e.g., Q4 revenue is always ~20 % above trend). Multiplicative mode
//!   divides by the trend component, so it is rejected with an error when the
//!   trend crosses or touches zero (e.g. EBITDA turning from loss to profit) —
//!   use `additive` for such series. For most credit metrics that are expected
//!   to stay positive, multiplicative is the safer default.
//!
//! Unsupported parameters such as `season_start` are rejected explicitly so
//! schema typos and unsupported calendar shifts do not become silent no-ops.

use crate::error::{Error, Result};
use crate::types::{ForecastTrendMethod, SeasonalMode, SeasonalParams, TimeSeriesParams};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::math::summation::neumaier_sum;
use indexmap::IndexMap;

fn finite_history(historical: &[f64], context: &str) -> Result<()> {
    match historical.iter().position(|value| !value.is_finite()) {
        Some(idx) => Err(Error::forecast(format!(
            "{context} historical value at index {idx} must be finite, got {}",
            historical[idx]
        ))),
        None => Ok(()),
    }
}

/// Apply time-series forecasting to generate future values.
///
/// Supports multiple methods:
/// - Linear trend detection
/// - Exponential smoothing
/// - Moving average
///
/// # Arguments
///
/// * `forecast_periods` - Periods that require projected values
/// * `params` - At least 2 finite `historical` observations (oldest first) and
///   the trend `method`: linear, exponential (Holt; requires `alpha` and `beta`
///   in (0, 1), optional trend damping `phi` in (0, 1], default 1.0 = classic
///   undamped Holt, legal only with this method) or moving average (requires a
///   positive `window` no longer than the history)
pub(super) fn timeseries_forecast(
    forecast_periods: &[PeriodId],
    params: &TimeSeriesParams,
) -> Result<IndexMap<PeriodId, f64>> {
    let hist_data = params.historical.as_slice();
    if hist_data.len() < 2 {
        return Err(Error::forecast(format!(
            "Need at least 2 historical periods for trend detection, got {}. \
             Provide more historical data in the 'historical' parameter.",
            hist_data.len()
        )));
    }
    finite_history(hist_data, "Time-series forecast")?;

    let method = params.method;

    // `phi` (trend damping) only has meaning for exponential smoothing; a
    // damping factor silently ignored on another method would be a no-op typo.
    if params.phi.is_some() && method != ForecastTrendMethod::Exponential {
        return Err(Error::forecast(format!(
            "'phi' is only valid with method = \"exponential\", but method is {method:?}. \
             Remove 'phi' or switch the method."
        )));
    }

    let mut result = IndexMap::new();

    match method {
        ForecastTrendMethod::Linear => {
            let fit = LinearFit::of(hist_data)?;
            for (i, period_id) in forecast_periods.iter().enumerate() {
                let value = fit.at_step(i + 1);
                if !value.is_finite() {
                    return Err(Error::forecast(format!(
                        "Linear forecast produced a non-finite value at period {:?}",
                        period_id
                    )));
                }
                result.insert(*period_id, value);
            }
        }

        ForecastTrendMethod::Exponential => {
            // Both Holt parameters are required; there is no universal default.
            let alpha = params.alpha.ok_or_else(|| {
                Error::forecast(
                    "'alpha' parameter required for exponential smoothing. \
                     Typical range: 0.05 (slow/stable) to 0.3 (fast/responsive). \
                     Industry standard: alpha = 2/(n+1) where n is smoothing window. \
                     Example: alpha = 0.2 for moderate smoothing.",
                )
            })?;

            let beta = params.beta.ok_or_else(|| {
                Error::forecast(
                    "'beta' parameter required for exponential smoothing trend. \
                     Typical range: 0.05 (slow trend) to 0.2 (fast trend). \
                     Should typically be less than alpha. \
                     Example: beta = 0.1 for moderate trend responsiveness.",
                )
            })?;

            // Validate parameter ranges — use open interval (0, 1).
            // alpha=0 means the level never updates (forecast ignores data).
            // beta=0 freezes the trend at the initial value.
            // alpha=1 or beta=1 degenerates to naïve methods.
            // See Hyndman & Athanasopoulos, "Forecasting: Principles and Practice", §8.1.
            if !(alpha > 0.0 && alpha < 1.0) {
                return Err(Error::forecast(format!(
                    "alpha must be in the open interval (0, 1), got {}. \
                     alpha=0 means the level never updates; alpha=1 uses only the latest observation. \
                     Typical values: 0.05 to 0.3",
                    alpha
                )));
            }
            if !(beta > 0.0 && beta < 1.0) {
                return Err(Error::forecast(format!(
                    "beta must be in the open interval (0, 1), got {}. \
                     beta=0 freezes the trend at its initial value; beta=1 uses only the latest trend. \
                     Typical values: 0.05 to 0.2",
                    beta
                )));
            }

            // Optional trend damping (damped Holt, Hyndman & Athanasopoulos §8.2).
            // phi = 1.0 (default) is classic Holt; phi < 1 damps the trend so
            // long-horizon forecasts converge to level + phi/(1-phi) * trend
            // instead of extrapolating linearly forever.
            let phi = params.phi.unwrap_or(1.0);
            if !phi.is_finite() || phi <= 0.0 || phi > 1.0 {
                return Err(Error::forecast(format!(
                    "phi must be in the half-open interval (0, 1], got {phi}. \
                     phi=1 is classic (undamped) Holt; smaller values damp the trend \
                     harder. Typical values: 0.8 to 0.98."
                )));
            }

            let (level, trend) = double_exponential_smoothing(hist_data, alpha, beta, phi);
            if !level.is_finite() || !trend.is_finite() {
                return Err(Error::forecast(
                    "Exponential smoothing produced a non-finite level or trend",
                ));
            }

            // Damped forecast function: ŷ_{t+h} = ℓ + (φ + φ² + … + φ^h)·b.
            // With φ = 1 the damped sum accumulates exactly 1.0 per step, so
            // it equals h and reproduces classic Holt bit-for-bit.
            let mut damped_sum = 0.0;
            let mut phi_pow = 1.0;
            for period_id in forecast_periods {
                phi_pow *= phi;
                damped_sum += phi_pow;
                let value = level + trend * damped_sum;
                if !value.is_finite() {
                    return Err(Error::forecast(format!(
                        "Exponential smoothing produced a non-finite value at period {:?}",
                        period_id
                    )));
                }
                result.insert(*period_id, value);
            }
        }

        ForecastTrendMethod::MovingAverage => {
            let window = params.window.ok_or_else(|| {
                Error::forecast(
                    "'window' parameter required for moving average forecast. \
                     Common values: 3 (short-term), 5-10 (medium-term), 20+ (long-term). \
                     Must be less than the number of historical periods. \
                     Example: window = 3 for 3-period moving average.",
                )
            })?;
            let window = usize::try_from(window)
                .map_err(|_| Error::forecast("window exceeds the supported platform size"))?;

            if window == 0 {
                return Err(Error::forecast("window must be greater than 0"));
            }
            if window > hist_data.len() {
                return Err(Error::forecast(format!(
                    "window ({}) cannot exceed historical data length ({})",
                    window,
                    hist_data.len()
                )));
            }

            let n = hist_data.len();
            let ma = scaled_mean(&hist_data[n - window..])?;

            if n > window {
                // The preceding same-length window, shifted back one slot.
                let prev_ma = scaled_mean(&hist_data[n - window - 1..n - 1])?;
                let trend = ma - prev_ma;

                // A trailing moving average is centered (window-1)/2 periods
                // behind the last observation, so extrapolating from `ma`
                // alone carries a half-window lag bias of trend*(window-1)/2
                // at every horizon. Anchor the projection at the last
                // observation's trend level instead.
                let half_window_lag = (window as f64 - 1.0) / 2.0;

                for (i, period_id) in forecast_periods.iter().enumerate() {
                    let value = ma + trend * (half_window_lag + (i + 1) as f64);
                    if !value.is_finite() {
                        return Err(Error::forecast(format!(
                            "Moving average forecast produced a non-finite value at period {:?}",
                            period_id
                        )));
                    }
                    result.insert(*period_id, value);
                }
            } else {
                // No trend, use constant MA
                for period_id in forecast_periods {
                    result.insert(*period_id, ma);
                }
            }
        }
    }

    Ok(result)
}

/// The largest magnitude of a finite series, or 1 when it is all zeros:
/// dividing by it keeps every sum of the series representable.
fn magnitude_scale(data: &[f64]) -> f64 {
    let largest = data.iter().fold(0.0_f64, |largest, y| largest.max(y.abs()));
    if largest > 0.0 { largest } else { 1.0 }
}

/// Mean of a non-empty finite window, accumulated on scaled values with
/// compensated summation so a finite window cannot overflow its partial sums.
fn scaled_mean(window: &[f64]) -> Result<f64> {
    let scale = magnitude_scale(window);
    let total = neumaier_sum(window.iter().map(|y| y / scale))?;
    Ok(scale * (total / window.len() as f64))
}

/// Equal-weight ordinary least squares over reporting-slot indices.
///
/// The slot indices `1..=n` are centered on their mean and scaled to
/// `[-1, 1]`, and the observations are divided by their largest magnitude,
/// so the normal sums are well conditioned and cannot overflow at large
/// levels. Sums use compensated accumulation.
struct LinearFit {
    /// Largest observation magnitude; fitted values are restored by it.
    scale: f64,
    /// Mean of the scaled observations: the fitted value at the centre.
    mean: f64,
    /// Slope per unit of the scaled coordinate.
    slope: f64,
    /// Number of observations.
    n: usize,
}

impl LinearFit {
    /// Fit at least two finite observations in slot order.
    fn of(data: &[f64]) -> Result<Self> {
        debug_assert!(data.len() >= 2);
        let n = data.len();
        let scale = magnitude_scale(data);
        let mean = neumaier_sum(data.iter().map(|y| y / scale))? / n as f64;
        let cross = neumaier_sum(
            data.iter()
                .enumerate()
                .map(|(i, y)| Self::coordinate(n, i as f64) * (y / scale - mean)),
        )?;
        let spread = neumaier_sum((0..n).map(|i| Self::coordinate(n, i as f64).powi(2)))?;
        Ok(Self {
            scale,
            mean,
            slope: cross / spread,
            n,
        })
    }

    /// Centered and scaled coordinate of zero-based slot `index`: the first
    /// observation is -1 and the last is 1.
    fn coordinate(n: usize, index: f64) -> f64 {
        let half = (n as f64 - 1.0) / 2.0;
        (index - half) / half
    }

    /// The fitted line at forecast step `step` (1 is the slot after the
    /// last observation).
    fn at_step(&self, step: usize) -> f64 {
        let coordinate = Self::coordinate(self.n, (self.n - 1 + step) as f64);
        self.scale * (self.mean + self.slope * coordinate)
    }
}

/// Double exponential smoothing (Holt's method), optionally damped.
///
/// With `phi = 1.0` this is classic Holt; with `phi < 1.0` the trend is
/// damped in both the smoothing recurrences and the forecast function
/// (Hyndman & Athanasopoulos, "Forecasting: Principles and Practice", §8.2):
/// `ℓ_t = α·y_t + (1−α)(ℓ_{t−1} + φ·b_{t−1})`,
/// `b_t = β(ℓ_t − ℓ_{t−1}) + (1−β)·φ·b_{t−1}`.
fn double_exponential_smoothing(data: &[f64], alpha: f64, beta: f64, phi: f64) -> (f64, f64) {
    // The public forecast entry requires at least two observations.
    debug_assert!(data.len() >= 2);

    let mut level = data[0];
    let init_window = data.len().min(10);
    let mut trend = (data[init_window - 1] - data[0]) / (init_window - 1) as f64;

    for &value in data.iter().skip(1) {
        let prev_level = level;
        level = alpha * value + (1.0 - alpha) * (level + phi * trend);
        trend = beta * (level - prev_level) + (1.0 - beta) * phi * trend;
    }

    (level, trend)
}

/// Apply a seasonal forecast with decomposition.
///
/// The supplied history is decomposed into a centered moving-average trend
/// and one effect per phase; the forecast grows the final trend and applies
/// the effect of each slot's phase. Phase is keyed by position in the
/// history and continues across every forecast slot.
///
/// # Arguments
///
/// * `forecast_periods` - Periods that require projected values
/// * `params` - Finite `historical` observations (oldest first, at least two
///   full seasons of consecutive slots ending at the forecast opening),
///   positive `season_length`, decomposition `mode`, and optional
///   **per-slot** compound trend `growth` (default 0.0): forecast step `h`
///   uses `last_trend * (1 + growth)^h`. Multiplicative mode requires
///   `growth > -1`.
pub(super) fn seasonal_forecast(
    forecast_periods: &[PeriodId],
    params: &SeasonalParams,
) -> Result<IndexMap<PeriodId, f64>> {
    let hist_data = params.historical.as_slice();
    finite_history(hist_data, "Seasonal forecast")?;

    let season_length = usize::try_from(params.season_length)
        .map_err(|_| Error::forecast("season_length exceeds the supported platform size"))?;
    if season_length == 0 {
        return Err(Error::forecast("season_length must be greater than 0"));
    }
    let minimum_history = season_length.checked_mul(2).ok_or_else(|| {
        Error::forecast("season_length is too large to represent two full seasons")
    })?;
    if hist_data.len() < minimum_history {
        return Err(Error::forecast(format!(
            "Need at least 2 full seasons of historical data for seasonal decomposition. \
             Season length: {}, need {} periods, got {}. \
             Provide more historical data or reduce season_length.",
            season_length,
            minimum_history,
            hist_data.len()
        )));
    }

    let mode = params.mode;
    let growth = params.growth.unwrap_or(0.0);
    if !growth.is_finite() || (mode == SeasonalMode::Multiplicative && growth <= -1.0) {
        return Err(Error::forecast(format!(
            "Seasonal 'growth' must be finite, and above -1 in multiplicative mode; got {growth}"
        )));
    }

    let trend = centered_trend(hist_data, season_length)?;
    let effects = match mode {
        SeasonalMode::Additive => additive_effects(hist_data, season_length, &trend)?,
        SeasonalMode::Multiplicative => multiplicative_factors(hist_data, season_length, &trend)?,
    };
    let last_trend = trend[trend.len() - 1];

    let mut results = IndexMap::new();
    let mut growth_factor = 1.0;
    for (i, period_id) in forecast_periods.iter().enumerate() {
        growth_factor *= 1.0 + growth;
        let trend_value = last_trend * growth_factor;
        // Phase continues from the history, one step per slot.
        let effect = effects[(hist_data.len() + i) % season_length];
        let value = match mode {
            SeasonalMode::Additive => trend_value + effect,
            SeasonalMode::Multiplicative => trend_value * effect,
        };
        if !value.is_finite() {
            return Err(Error::forecast(format!(
                "Seasonal forecast produced a non-finite value at period {:?}",
                period_id
            )));
        }
        results.insert(*period_id, value);
    }

    Ok(results)
}

/// Centered moving-average trend of at least two complete seasons.
///
/// For an odd season length `m` the `m` observations around a slot have
/// equal weight. For an even `m` the `m + 1` observations around it are
/// used with half weight at each endpoint, and the weighted sum is divided
/// by `m`. Each edge is extended linearly with the slope between its two
/// nearest centered points; the slope is used as computed.
fn centered_trend(data: &[f64], season_length: usize) -> Result<Vec<f64>> {
    debug_assert!(season_length > 0 && data.len() >= 2 * season_length);
    let n = data.len();
    let half = season_length / 2;
    let scale = magnitude_scale(data);
    let mut trend = vec![0.0; n];

    for (center, value) in trend.iter_mut().enumerate().take(n - half).skip(half) {
        let window = &data[center - half..=center + half];
        let weighted = if season_length.is_multiple_of(2) {
            // m + 1 observations, half weight at both ends.
            let last = window.len() - 1;
            neumaier_sum(window.iter().enumerate().map(|(k, y)| {
                let weight = if k == 0 || k == last { 0.5 } else { 1.0 };
                weight * (y / scale)
            }))?
        } else {
            neumaier_sum(window.iter().map(|y| y / scale))?
        };
        *value = scale * (weighted / season_length as f64);
    }

    // Two complete seasons give at least two centered points, except for a
    // season length of one, where every slot is its own centered point.
    if half > 0 {
        let (first, last) = (half, n - half - 1);
        let slope_front = trend[first + 1] - trend[first];
        let slope_back = trend[last] - trend[last - 1];
        for i in 0..half {
            trend[i] = trend[first] - slope_front * (first - i) as f64;
            trend[last + 1 + i] = trend[last] + slope_back * (i + 1) as f64;
        }
    }
    if trend.iter().any(|value| !value.is_finite()) {
        return Err(Error::forecast(
            "Seasonal decomposition produced a non-finite trend",
        ));
    }
    Ok(trend)
}

/// Mean of `values` at the slots of each phase: `values[phase]`,
/// `values[phase + m]`, and so on.
fn phase_means(values: &[f64], season_length: usize) -> Result<Vec<f64>> {
    (0..season_length)
        .map(|phase| {
            let slots = values.iter().skip(phase).step_by(season_length);
            let count = slots.clone().count();
            Ok(neumaier_sum(slots.copied())? / count as f64)
        })
        .collect()
}

/// Additive phase effects: the mean observation-minus-trend residual of
/// each phase, centered so the effects average zero across phases.
fn additive_effects(data: &[f64], season_length: usize, trend: &[f64]) -> Result<Vec<f64>> {
    let residuals: Vec<f64> = data.iter().zip(trend).map(|(y, t)| y - t).collect();
    if residuals.iter().any(|residual| !residual.is_finite()) {
        return Err(Error::forecast(
            "Seasonal decomposition produced a non-finite residual",
        ));
    }
    let mut effects = phase_means(&residuals, season_length)?;
    let mean = neumaier_sum(effects.iter().copied())? / season_length as f64;
    for effect in &mut effects {
        *effect -= mean;
    }
    Ok(effects)
}

/// Multiplicative phase factors: the mean observation-to-trend ratio of
/// each phase, normalized so the factors average one across phases.
///
/// The trend must be non-zero with one sign, and every observation must
/// share that sign or be exactly zero, so every ratio is non-negative.
fn multiplicative_factors(data: &[f64], season_length: usize, trend: &[f64]) -> Result<Vec<f64>> {
    let negative = trend[0] < 0.0;
    if trend.iter().any(|t| *t == 0.0 || (*t < 0.0) != negative) {
        return Err(Error::forecast(
            "Multiplicative seasonal decomposition is undefined for series whose trend \
             crosses or touches zero (the seasonal ratio divides by the trend). \
             Use mode 'additive' for series that change sign or hover near zero.",
        ));
    }
    if data.iter().any(|y| *y != 0.0 && (*y < 0.0) != negative) {
        return Err(Error::forecast(
            "Multiplicative seasonal decomposition requires every observation to share the \
             sign of the trend or be exactly zero. Use mode 'additive' for series that \
             change sign.",
        ));
    }
    let ratios: Vec<f64> = data.iter().zip(trend).map(|(y, t)| y / t).collect();
    let mut factors = phase_means(&ratios, season_length)?;
    let mean = neumaier_sum(factors.iter().copied())? / season_length as f64;
    if !(mean.is_finite() && mean > 0.0) || ratios.iter().any(|ratio| !ratio.is_finite()) {
        return Err(Error::forecast(
            "Multiplicative seasonal factors cannot be normalized: their average is not a \
             positive finite number",
        ));
    }
    for factor in &mut factors {
        *factor /= mean;
    }
    Ok(factors)
}

#[cfg(test)]
#[path = "tests/timeseries.rs"]
mod tests;
