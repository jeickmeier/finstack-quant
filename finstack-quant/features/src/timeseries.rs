//! Backward-looking time-series panel transforms.

use crate::index::trailing_windows;
use crate::types::{
    at_row, ewma_span, f64_param, finite, impl_op_enum, reject_unknown_params, required_f64_param,
    usize_param, validate_lengths, validate_output, window_params,
};
use finstack_quant_core::math::{
    elementary, proportional_change, stable_signed_log_ratio,
    stats::{self, EwmaMoments},
    summation::scaled_sum,
};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Supported backward-looking time-series transform operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimeSeriesOp {
    /// Simple return `v_t / v_{t-periods} - 1`; `None` for zero prior values.
    Returns,
    /// Log ratio of nonzero, same-sign observations, including two negative levels.
    LogReturns,
    /// Difference `v_t - v_{t-periods}`.
    Diff,
    /// Previous finite value at lag `periods`, available only at a finite current row.
    Lag,
    /// Mean over the trailing window of finite observations.
    RollingMean,
    /// Sum over the trailing window of finite observations.
    RollingSum,
    /// Sample (Bessel-corrected) standard deviation; needs ≥ 2 finite points.
    RollingStd,
    /// Minimum over the trailing window.
    RollingMin,
    /// Maximum over the trailing window.
    RollingMax,
    /// Z-score of the current value against the trailing sample mean/std.
    ///
    /// The window holds the current value, so a score cannot pass
    /// `(n - 1) / sqrt(n)` for `n` values: 2.04 for 6, and 3 needs 11.
    RollingZscore,
    /// Distance of the current value from the trailing median, in
    /// normal-consistent median absolute deviations. `None` when more than half
    /// of a varying window holds one value.
    RollingRobustZscore,
    /// Percentile rank of the current value against the trailing window.
    RollingRank,
    /// Quantile over the trailing window (`quantile`, default `0.5`).
    RollingQuantile,
    /// Fisher G1 skewness over the trailing window; needs ≥ 3 finite points.
    RollingSkew,
    /// Fisher G2 excess kurtosis over the trailing window; needs ≥ 4 finite points.
    RollingKurtosis,
    /// Linear trend slope over the trailing window; needs ≥ 2 finite points.
    RollingSlope,
    /// Period Sharpe `(mean - risk_free) / sample_std` over the trailing window.
    ///
    /// This is a research period feature, not the annualized `analytics` Sharpe.
    /// Optional JSON `risk_free` defaults to `0.0` in the same units as the
    /// return series. No annualization.
    RollingSharpe,
    /// Clamp the current value to trailing quantile bounds.
    RollingWinsorize,
    /// Drawdown `(level - peak) / peak` on positive levels. Gaps and nonpositive levels preserve the peak.
    Drawdown,
    /// Replace outliers with the trailing median (Hampel filter).
    HampelFilter,
    /// Current row's normalized exponential-decay weight (`half_life` required).
    ExponentialDecayWeights,
    /// Exponentially weighted mean of a return series (`span` is pandas, not RiskMetrics `lambda`).
    EwmaMean,
    /// Exponentially weighted volatility of a return series (`span` required).
    EwmaVol,
    /// Return z-score against shared EWMA mean/variance (`span` required).
    ///
    /// The mean and variance include the current return, so a score cannot pass
    /// `sqrt((1 - alpha) / alpha)`: 1.58 at span 6. Use
    /// `rolling_robust_zscore` to flag a single bad print.
    EwmaZscore,
}

impl_op_enum!(
    TimeSeriesOp,
    "time-series",
    [
        Returns,
        LogReturns,
        Diff,
        Lag,
        RollingMean,
        RollingSum,
        RollingStd,
        RollingMin,
        RollingMax,
        RollingZscore,
        RollingRobustZscore,
        RollingRank,
        RollingQuantile,
        RollingSkew,
        RollingKurtosis,
        RollingSlope,
        RollingSharpe,
        RollingWinsorize,
        Drawdown,
        HampelFilter,
        ExponentialDecayWeights,
        EwmaMean,
        EwmaVol,
        EwmaZscore,
    ]
);

impl TimeSeriesOp {
    /// JSON parameter keys this operation reads; any other key is rejected.
    #[must_use]
    pub fn param_keys(self) -> &'static [&'static str] {
        match self {
            Self::Returns | Self::LogReturns | Self::Diff | Self::Lag => &["periods"],
            Self::RollingMean
            | Self::RollingSum
            | Self::RollingStd
            | Self::RollingMin
            | Self::RollingMax
            | Self::RollingZscore
            | Self::RollingRobustZscore
            | Self::RollingRank
            | Self::RollingSkew
            | Self::RollingKurtosis
            | Self::RollingSlope => &["window", "min_periods"],
            Self::RollingQuantile => &["window", "min_periods", "quantile"],
            Self::RollingSharpe => &["window", "min_periods", "risk_free"],
            Self::RollingWinsorize => &["window", "min_periods", "lower", "upper"],
            Self::Drawdown => &[],
            Self::HampelFilter => &["window", "min_periods", "threshold"],
            Self::ExponentialDecayWeights => &["window", "half_life"],
            Self::EwmaMean | Self::EwmaVol | Self::EwmaZscore => &["span"],
        }
    }
}

/// Transform a value column per entity with a typed operation.
///
/// `order` is compared lexicographically within each entity. Use ISO-8601 date
/// strings or another sortable key format when passing temporal labels.
/// `periods`, `half_life`, and EWMA `span` count finite observations
/// (observation time); missing rows do not advance the lag or decay. Rolling
/// `window`s span the trailing `window` rows and require `min_periods` finite
/// rows. EWMA `span` must be at least 1; centered biased variance is used.
/// Volatility is missing initially, then zero for constant data. Rolling slope
/// uses row positions, preserving gaps. Aggregates can emit at missing current
/// rows. `drawdown` expects a level series. `rolling_sharpe` is a period
/// feature, not the `analytics` Sharpe; optional JSON `risk_free` defaults to
/// `0.0` in the same units as the return series.
///
/// # Arguments
///
/// * `values` - Row-aligned observations to transform; output preserves this
///   row order after processing each entity chronologically.
/// * `entity` - Row-aligned entity identifiers; length must equal `values`.
/// * `order` - Row-aligned sortable keys that establish order within each
///   entity; length must equal `values`.
/// * `op` - Typed time-series operation that determines the transform and
///   accepted parameter keys.
/// * `params` - Optional operation-specific JSON parameters; omitted keys use
///   the operation's documented defaults.
///
/// # Errors
///
/// Returns a validation error when input lengths differ or operation parameters
/// are malformed or arithmetic produces a non-finite result.
pub fn transform_timeseries(
    values: &[Option<f64>],
    entity: &[String],
    order: &[String],
    op: TimeSeriesOp,
    params: Option<&Value>,
) -> Result<Vec<Option<f64>>> {
    validate_lengths(
        values.len(),
        &[("entity", entity.len()), ("order", order.len())],
    )?;
    let op = ResolvedTimeSeriesOp::resolve(op, params)?;
    let indices = crate::index::sorted_indices(entity, order);
    let runs = crate::index::entity_runs(entity, &indices);
    op.apply_runs(values, &runs)
}

/// A time-series operation with its parameters parsed and validated.
#[derive(Clone, Copy)]
pub(crate) enum ResolvedTimeSeriesOp {
    Returns(usize),
    LogReturns(usize),
    Diff(usize),
    Lag(usize),
    Rolling {
        op: RollingOp,
        window: usize,
        min_periods: usize,
    },
    Drawdown,
    Decay {
        window: usize,
        log_decay: f64,
    },
    EwmaMean(f64),
    EwmaVol(f64),
    EwmaZscore(f64),
}

#[derive(Clone, Copy)]
pub(crate) enum RollingOp {
    Mean,
    Sum,
    Std,
    Min,
    Max,
    Zscore,
    RobustZscore,
    Rank,
    Quantile(f64),
    Skew,
    Kurtosis,
    Slope,
    Sharpe(f64),
    Winsorize { lower: f64, upper: f64 },
    Hampel(f64),
}

impl ResolvedTimeSeriesOp {
    pub(crate) fn resolve(op: TimeSeriesOp, params: Option<&Value>) -> Result<Self> {
        reject_unknown_params(params, &op.name(), op.param_keys())?;
        let periods = || usize_param(params, "periods", 1);
        let rolling = |op| {
            let (window, min_periods) = window_params(params)?;
            Ok(Self::Rolling {
                op,
                window,
                min_periods,
            })
        };
        match op {
            TimeSeriesOp::Returns => Ok(Self::Returns(periods()?)),
            TimeSeriesOp::LogReturns => Ok(Self::LogReturns(periods()?)),
            TimeSeriesOp::Diff => Ok(Self::Diff(periods()?)),
            TimeSeriesOp::Lag => Ok(Self::Lag(periods()?)),
            TimeSeriesOp::RollingMean => rolling(RollingOp::Mean),
            TimeSeriesOp::RollingSum => rolling(RollingOp::Sum),
            TimeSeriesOp::RollingStd => rolling(RollingOp::Std),
            TimeSeriesOp::RollingMin => rolling(RollingOp::Min),
            TimeSeriesOp::RollingMax => rolling(RollingOp::Max),
            TimeSeriesOp::RollingZscore => rolling(RollingOp::Zscore),
            TimeSeriesOp::RollingRobustZscore => rolling(RollingOp::RobustZscore),
            TimeSeriesOp::RollingRank => rolling(RollingOp::Rank),
            TimeSeriesOp::RollingQuantile => rolling(RollingOp::Quantile(probability_param(
                params, "quantile", 0.5,
            )?)),
            TimeSeriesOp::RollingSkew => rolling(RollingOp::Skew),
            TimeSeriesOp::RollingKurtosis => rolling(RollingOp::Kurtosis),
            TimeSeriesOp::RollingSlope => rolling(RollingOp::Slope),
            TimeSeriesOp::RollingSharpe => {
                rolling(RollingOp::Sharpe(f64_param(params, "risk_free", 0.0)?))
            }
            TimeSeriesOp::RollingWinsorize => {
                let lower = probability_param(params, "lower", 0.01)?;
                let upper = probability_param(params, "upper", 0.99)?;
                if lower > upper {
                    return Err(Error::Validation(
                        "rolling_winsorize requires lower <= upper".into(),
                    ));
                }
                rolling(RollingOp::Winsorize { lower, upper })
            }
            TimeSeriesOp::HampelFilter => {
                let threshold = f64_param(params, "threshold", 3.0)?;
                if threshold < 0.0 {
                    return Err(Error::Validation(
                        "hampel_filter requires threshold >= 0".into(),
                    ));
                }
                rolling(RollingOp::Hampel(threshold))
            }
            TimeSeriesOp::Drawdown => Ok(Self::Drawdown),
            TimeSeriesOp::ExponentialDecayWeights => {
                let window = usize_param(params, "window", 1)?;
                let half_life = required_f64_param(params, "half_life")?;
                if half_life <= 0.0 {
                    return Err(Error::Validation("half_life must be positive".into()));
                }
                Ok(Self::Decay {
                    window,
                    // At a half-life of 1/55 or less the first omitted weight
                    // is at most 2^-55. Both expm1 calls round to -1, even at
                    // the shortest positive half-life. Keep the log finite.
                    log_decay: -std::f64::consts::LN_2 / half_life.max(1.0 / 55.0),
                })
            }
            TimeSeriesOp::EwmaMean => Ok(Self::EwmaMean(ewma_span(params)?)),
            TimeSeriesOp::EwmaVol => Ok(Self::EwmaVol(ewma_span(params)?)),
            TimeSeriesOp::EwmaZscore => Ok(Self::EwmaZscore(ewma_span(params)?)),
        }
    }

    pub(crate) fn apply_runs(
        self,
        values: &[Option<f64>],
        runs: &[&[usize]],
    ) -> Result<Vec<Option<f64>>> {
        let mut output = vec![None; values.len()];
        for indices in runs {
            self.apply(values, indices, &mut output)?;
        }
        validate_output(&mut output)?;
        Ok(output)
    }

    /// Fill `output` for one entity. `indices` are its rows in time order and
    /// `output` starts as `None` for all of them.
    fn apply(
        self,
        values: &[Option<f64>],
        indices: &[usize],
        output: &mut [Option<f64>],
    ) -> Result<()> {
        match self {
            Self::Returns(periods) => {
                with_lag(values, indices, periods, output, |current, previous| {
                    if previous == 0.0 {
                        return Ok(None);
                    }
                    proportional_change(previous, current).map(Some)
                })
            }
            Self::LogReturns(periods) => {
                with_lag(values, indices, periods, output, |current, previous| {
                    if previous == 0.0 {
                        return Ok(None);
                    }
                    stable_signed_log_ratio(current, previous)
                })
            }
            Self::Diff(periods) => {
                with_lag(values, indices, periods, output, |current, previous| {
                    Ok(Some(current - previous))
                })
            }
            Self::Lag(periods) => with_lag(values, indices, periods, output, |_, previous| {
                Ok(Some(previous))
            }),
            Self::Rolling {
                op,
                window,
                min_periods,
            } => rolling(values, indices, op, window, min_periods, output),
            Self::Drawdown => drawdown(values, indices, output),
            Self::Decay { window, log_decay } => {
                decay_weights(values, indices, window, log_decay, output)
            }
            Self::EwmaMean(span) => ewma(values, indices, span, output, |state, _| {
                state.checked_mean().map(Some)
            }),
            Self::EwmaVol(span) => ewma(values, indices, span, output, |state, _| {
                state.checked_vol()
            }),
            Self::EwmaZscore(span) => ewma(values, indices, span, output, |state, value| {
                state.standardized_diff(value)
            }),
        }
    }
}

fn probability_param(params: Option<&Value>, key: &str, default: f64) -> Result<f64> {
    let value = f64_param(params, key, default)?;
    if !(0.0..=1.0).contains(&value) {
        return Err(Error::Validation(format!(
            "panel transform parameter '{key}' must satisfy 0 <= {key} <= 1"
        )));
    }
    Ok(value)
}

/// Combine each finite value with the one `periods` finite observations
/// earlier (observation time). Missing rows do not advance the lag.
fn with_lag(
    values: &[Option<f64>],
    indices: &[usize],
    periods: usize,
    output: &mut [Option<f64>],
    combine: impl Fn(f64, f64) -> Result<Option<f64>>,
) -> Result<()> {
    let mut history = Vec::new();
    for &idx in indices {
        let Some(current) = finite(values[idx]) else {
            continue;
        };
        if let Some(at) = history.len().checked_sub(periods) {
            output[idx] = at_row(idx, combine(current, history[at]))?;
        }
        history.push(current);
    }
    Ok(())
}

impl RollingOp {
    /// Statistic of one window, whose rows are `rows` and whose finite values
    /// are `sample`, in time order. May reorder `sample`. Core returns `None`
    /// for a sample below the statistic's own floor.
    fn evaluate(
        self,
        values: &[Option<f64>],
        rows: &[usize],
        current: Option<f64>,
        sample: &mut [f64],
    ) -> Result<Option<f64>> {
        match self {
            Self::Mean => crate::types::output_mean(sample),
            Self::Sum => scaled_sum(sample).map(Some),
            Self::Std => stats::std_dev(sample),
            Self::Min => Ok(sample.iter().copied().reduce(f64::min)),
            Self::Max => Ok(sample.iter().copied().reduce(f64::max)),
            Self::Zscore => {
                let Some(current) = current else {
                    return Ok(None);
                };
                // Reverse the excess ratio so a current value close to the
                // mean retains its exact numerator through cancellation.
                Ok(
                    match stats::excess_risk_ratio(sample, current, true, 1.0)? {
                        stats::ScaledRatioOutcome::Insufficient => None,
                        stats::ScaledRatioOutcome::ZeroDispersion { .. } => Some(0.0),
                        stats::ScaledRatioOutcome::Finite(ratio) => {
                            Some(if ratio == 0.0 { 0.0 } else { -ratio })
                        }
                    },
                )
            }
            Self::RobustZscore => {
                let Some(current) = current.filter(|_| sample.len() > 1) else {
                    return Ok(None);
                };
                match stats::scaled_median_mad_in_place(sample)? {
                    Some(mad) => mad.scorer(stats::NORMAL_MAD)?(current),
                    None => Ok(None),
                }
            }
            Self::Rank => Ok(current.map(|value| {
                let (less, _) = stats::count_less_and_equal(sample, value);
                stats::closed_rank(less, sample.len())
            })),
            Self::Quantile(q) => {
                sample.sort_by(f64::total_cmp);
                stats::quantile_sorted(sample, q)
            }
            Self::Skew => stats::skewness(sample),
            Self::Kurtosis => stats::excess_kurtosis(sample),
            Self::Slope => {
                // Positions count missing rows, so gaps keep their length.
                // The portable u32 window bound keeps every position exact.
                let positions = (0..rows.len())
                    .filter(|&at| finite(values[rows[at]]).is_some())
                    .map(|at| at as f64)
                    .collect::<Vec<_>>();
                stats::simple_slope(&positions, sample)
            }
            Self::Sharpe(risk_free) => Ok(
                match stats::excess_risk_ratio(sample, risk_free, true, 1.0)? {
                    stats::ScaledRatioOutcome::Finite(ratio) => Some(ratio),
                    stats::ScaledRatioOutcome::Insufficient
                    | stats::ScaledRatioOutcome::ZeroDispersion { .. } => None,
                },
            ),
            Self::Winsorize { lower, upper } => {
                let Some(current) = current else {
                    return Ok(None);
                };
                sample.sort_by(f64::total_cmp);
                let bounds = stats::quantile_bounds_sorted(sample, lower, upper)?;
                Ok(bounds.map(|(low, high)| current.clamp(low, high)))
            }
            Self::Hampel(threshold) => {
                let Some(current) = current else {
                    return Ok(None);
                };
                let Some(mad) = stats::scaled_median_mad_in_place(sample)? else {
                    return Ok(None);
                };
                let outlier =
                    mad.exceeds_scaled_threshold(current, threshold, 1.0 / stats::NORMAL_MAD)?;
                if outlier {
                    // The exact midpoint can be smaller than the least subnormal.
                    // Check its range only when it becomes the requested output.
                    stats::quantile_sorted(sample, 0.5)
                } else {
                    Ok(Some(current))
                }
            }
        }
    }
}

fn rolling(
    values: &[Option<f64>],
    indices: &[usize],
    op: RollingOp,
    window: usize,
    min_periods: usize,
    output: &mut [Option<f64>],
) -> Result<()> {
    let mut sample = Vec::new();
    for (idx, rows) in trailing_windows(indices, window) {
        sample.clear();
        sample.extend(rows.iter().filter_map(|&row| finite(values[row])));
        if sample.len() >= min_periods {
            let current = finite(values[idx]);
            output[idx] = at_row(idx, op.evaluate(values, rows, current, &mut sample))?;
        }
    }
    Ok(())
}

fn drawdown(values: &[Option<f64>], indices: &[usize], output: &mut [Option<f64>]) -> Result<()> {
    let mut peak = 0.0_f64;
    for &idx in indices {
        if let Some(level) = finite(values[idx]).filter(|level| *level > 0.0) {
            peak = peak.max(level);
            output[idx] = Some(at_row(idx, proportional_change(peak, level))?);
        }
    }
    Ok(())
}

/// Current row's normalized exponential-decay weight over finite observations.
fn decay_weights(
    values: &[Option<f64>],
    indices: &[usize],
    window: usize,
    log_decay: f64,
    output: &mut [Option<f64>],
) -> Result<()> {
    // Count finite observations in the trailing row window, including
    // the current observation. Expire a row even on a missing current row.
    let mut count = 0;
    for (position, &idx) in indices.iter().enumerate() {
        if position >= window && finite(values[indices[position - window]]).is_some() {
            count -= 1;
        }
        if finite(values[idx]).is_some() {
            count += 1;
            output[idx] = Some(at_row(idx, decay_weight(log_decay, count))?);
        }
    }
    Ok(())
}

fn decay_weight(log_decay: f64, count: usize) -> Result<f64> {
    // A validated window bounds the count by u32::MAX, exactly representable
    // in binary64. Multiplying the finite log by this count cannot overflow.
    let n = u32::try_from(count)
        .map_err(|_| Error::Internal("decay count exceeds portable window".into()))?;
    Ok(elementary::expm1(log_decay) / elementary::expm1(f64::from(n) * log_decay))
}

/// Advance the shared EWMA state over finite rows and emit `project` of the
/// updated state and the current value.
fn ewma(
    values: &[Option<f64>],
    indices: &[usize],
    span: f64,
    output: &mut [Option<f64>],
    project: impl Fn(EwmaMoments, f64) -> Result<Option<f64>>,
) -> Result<()> {
    let mut state: Option<EwmaMoments> = None;
    for &idx in indices {
        let Some(value) = finite(values[idx]) else {
            continue;
        };
        let next = at_row(
            idx,
            match state {
                Some(previous) => previous.update_with_span(value, span),
                None => EwmaMoments::first(value),
            },
        )?;
        output[idx] = at_row(idx, project(next, value))?;
        state = Some(next);
    }
    Ok(())
}

#[cfg(test)]
mod decay_tests {
    use super::*;

    #[test]
    fn shortest_half_life_has_a_finite_decay_argument() {
        // exp(-ln(2) / 2^-1074) is far below half an ulp at one.
        let op = ResolvedTimeSeriesOp::resolve(
            TimeSeriesOp::ExponentialDecayWeights,
            Some(&serde_json::json!({"window": 2, "half_life": 5e-324})),
        )
        .unwrap();
        let ResolvedTimeSeriesOp::Decay { window, log_decay } = op else {
            panic!("expected exponential decay");
        };
        assert!(log_decay.is_finite());
        assert_eq!(decay_weight(log_decay, window).unwrap(), 1.0);
    }

    #[test]
    fn portable_window_limit_preserves_nonuniform_decay() {
        // Direct geometric sum (1 - 2^(-1/h)) / (1 - 2^(-n/h)),
        // h = 2e16 and n = 4294967295, CPython 3.14.9 Decimal, 120 digits.
        // A rounded single-period decay of one would give 2.3283064370807974e-10.
        let op = ResolvedTimeSeriesOp::resolve(
            TimeSeriesOp::ExponentialDecayWeights,
            Some(&serde_json::json!({"window": 4294967295_u32, "half_life": 2e16})),
        )
        .unwrap();
        let ResolvedTimeSeriesOp::Decay { window, log_decay } = op else {
            panic!("expected exponential decay");
        };
        assert_eq!(window, u32::MAX as usize);
        let weight = decay_weight(log_decay, window).unwrap();
        // Two expm1 evaluations and division, four ulps at this scale.
        assert!((weight - 2.328_306_610_367_597e-10).abs() <= 2.1e-25);
    }
}
