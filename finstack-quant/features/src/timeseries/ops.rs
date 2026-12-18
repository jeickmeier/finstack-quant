//! Core time-series operation enum and panel transforms.

use super::advanced;
use super::advanced::{drawdown, exponential_decay_weights};
use crate::types::{
    f64_param, finite, impl_op_enum, reject_unknown_params, required_f64_param, usize_param,
    validate_lengths, validate_output, window_params,
};
use finstack_quant_core::math::{
    proportional_change, stable_signed_log_ratio,
    stats::{self, EwmaMoments},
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
    /// Log return `ln(v_t / v_{t-periods})`; `None` when the ratio is not positive.
    LogReturns,
    /// Difference `v_t - v_{t-periods}`.
    Diff,
    /// Value shifted forward by `periods`.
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
    RollingZscore,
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
    /// Drawdown `value / running_peak - 1` for a positive level series.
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

#[derive(Clone, Copy)]
pub(crate) struct ResolvedTimeSeriesOp(PreparedOp);

impl ResolvedTimeSeriesOp {
    pub(crate) fn resolve(op: TimeSeriesOp, params: Option<&Value>) -> Result<Self> {
        reject_unknown_params(params, &op.name(), op.param_keys())?;
        Ok(Self(PreparedOp::parse(op, params)?))
    }

    pub(crate) fn apply_runs(
        self,
        values: &[Option<f64>],
        runs: &[&[usize]],
    ) -> Result<Vec<Option<f64>>> {
        let mut output = vec![None; values.len()];
        for entity_indices in runs {
            transform_entity(values, entity_indices, self.0, &mut output)?;
        }
        validate_output(&output)?;
        Ok(output)
    }
}

#[derive(Clone, Copy)]
enum PreparedOp {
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
        decay: f64,
    },
    EwmaMean(f64),
    EwmaVol(f64),
    EwmaZscore(f64),
}

impl PreparedOp {
    fn parse(op: TimeSeriesOp, params: Option<&Value>) -> Result<Self> {
        let rolling = |op| {
            let (window, min_periods) = window_params(params)?;
            Ok(Self::Rolling {
                op,
                window,
                min_periods,
            })
        };
        match op {
            TimeSeriesOp::Returns => Ok(Self::Returns(usize_param(params, "periods", 1)?)),
            TimeSeriesOp::LogReturns => Ok(Self::LogReturns(usize_param(params, "periods", 1)?)),
            TimeSeriesOp::Diff => Ok(Self::Diff(usize_param(params, "periods", 1)?)),
            TimeSeriesOp::Lag => Ok(Self::Lag(usize_param(params, "periods", 1)?)),
            TimeSeriesOp::RollingMean => rolling(RollingOp::Mean),
            TimeSeriesOp::RollingSum => rolling(RollingOp::Sum),
            TimeSeriesOp::RollingStd => rolling(RollingOp::Std),
            TimeSeriesOp::RollingMin => rolling(RollingOp::Min),
            TimeSeriesOp::RollingMax => rolling(RollingOp::Max),
            TimeSeriesOp::RollingZscore => rolling(RollingOp::Zscore),
            TimeSeriesOp::RollingRank => rolling(RollingOp::Rank),
            TimeSeriesOp::RollingQuantile => rolling(RollingOp::Quantile(
                advanced::probability_param(params, "quantile", 0.5)?,
            )),
            TimeSeriesOp::RollingSkew => rolling(RollingOp::Skew),
            TimeSeriesOp::RollingKurtosis => rolling(RollingOp::Kurtosis),
            TimeSeriesOp::RollingSlope => rolling(RollingOp::Slope),
            TimeSeriesOp::RollingSharpe => {
                rolling(RollingOp::Sharpe(f64_param(params, "risk_free", 0.0)?))
            }
            TimeSeriesOp::RollingWinsorize => {
                let lower = advanced::probability_param(params, "lower", 0.01)?;
                let upper = advanced::probability_param(params, "upper", 0.99)?;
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
                    decay: (-std::f64::consts::LN_2 / half_life).exp(),
                })
            }
            TimeSeriesOp::EwmaMean => Ok(Self::EwmaMean(ewma_alpha(params)?)),
            TimeSeriesOp::EwmaVol => Ok(Self::EwmaVol(ewma_alpha(params)?)),
            TimeSeriesOp::EwmaZscore => Ok(Self::EwmaZscore(ewma_alpha(params)?)),
        }
    }
}

fn transform_entity(
    values: &[Option<f64>],
    indices: &[usize],
    op: PreparedOp,
    output: &mut [Option<f64>],
) -> Result<()> {
    match op {
        PreparedOp::Returns(periods) => shifted_ratio(values, indices, periods, output, false),
        PreparedOp::LogReturns(periods) => shifted_ratio(values, indices, periods, output, true),
        PreparedOp::Diff(periods) => {
            diff(values, indices, periods, output);
            Ok(())
        }
        PreparedOp::Lag(periods) => {
            lag(values, indices, periods, output);
            Ok(())
        }
        PreparedOp::Rolling {
            op,
            window,
            min_periods,
        } => rolling(values, indices, window, min_periods, output, op),
        PreparedOp::Drawdown => drawdown(values, indices, output),
        PreparedOp::Decay { window, decay } => {
            exponential_decay_weights(values, indices, window, decay, output);
            Ok(())
        }
        PreparedOp::EwmaMean(alpha) => ewma_scan(values, indices, alpha, output, |_, state, _| {
            Ok(Some(state.mean()))
        }),
        PreparedOp::EwmaVol(alpha) => {
            ewma_scan(
                values,
                indices,
                alpha,
                output,
                |_, state, _| Ok(state.vol()),
            )
        }
        PreparedOp::EwmaZscore(alpha) => {
            ewma_scan(values, indices, alpha, output, |idx, state, value| {
                state
                    .standardized_diff(value)
                    .map_err(|err| map_numeric_error(idx, err))
            })
        }
    }
}

/// Visit each entity row with the current finite value and the value `periods`
/// finite observations earlier (observation time). Missing rows do not advance
/// the lag and are visited as `(None, None)`.
fn for_each_finite_lag(
    values: &[Option<f64>],
    indices: &[usize],
    periods: usize,
    mut visit: impl FnMut(usize, Option<f64>, Option<f64>),
) {
    let mut finite_history: Vec<f64> = Vec::new();
    for &idx in indices {
        match finite(values[idx]) {
            Some(current) => {
                let previous = finite_history
                    .len()
                    .checked_sub(periods)
                    .and_then(|at| finite_history.get(at).copied());
                visit(idx, Some(current), previous);
                finite_history.push(current);
            }
            None => visit(idx, None, None),
        }
    }
}

fn shifted_ratio(
    values: &[Option<f64>],
    indices: &[usize],
    periods: usize,
    output: &mut [Option<f64>],
    log_return: bool,
) -> Result<()> {
    let mut err: Option<Error> = None;
    for_each_finite_lag(values, indices, periods, |idx, current, previous| {
        if err.is_some() {
            return;
        }
        match (current, previous) {
            (Some(current), Some(previous)) if previous != 0.0 => {
                let res = if log_return {
                    stable_signed_log_ratio(current, previous)
                } else {
                    proportional_change(previous, current).map(Some)
                };
                match res {
                    Ok(v) => output[idx] = v,
                    Err(e) => err = Some(map_numeric_error(idx, e)),
                }
            }
            _ => output[idx] = None,
        }
    });
    if let Some(e) = err {
        return Err(e);
    }
    Ok(())
}

fn lag(values: &[Option<f64>], indices: &[usize], periods: usize, output: &mut [Option<f64>]) {
    for_each_finite_lag(values, indices, periods, |idx, current, previous| {
        output[idx] = current.and(previous);
    });
}

fn diff(values: &[Option<f64>], indices: &[usize], periods: usize, output: &mut [Option<f64>]) {
    for_each_finite_lag(values, indices, periods, |idx, current, previous| {
        output[idx] = match (current, previous) {
            (Some(current), Some(previous)) => Some(current - previous),
            _ => None,
        };
    });
}

#[derive(Clone, Copy)]
enum RollingOp {
    Mean,
    Sum,
    Std,
    Min,
    Max,
    Zscore,
    Rank,
    Quantile(f64),
    Skew,
    Kurtosis,
    Slope,
    Sharpe(f64),
    Winsorize { lower: f64, upper: f64 },
    Hampel(f64),
}

fn map_numeric_error(idx: usize, err: Error) -> Error {
    match err {
        Error::Internal(msg) => {
            Error::Validation(format!("non-finite feature result at row {idx}: {msg}"))
        }
        other => other,
    }
}

fn rolling(
    values: &[Option<f64>],
    indices: &[usize],
    window: usize,
    min_periods: usize,
    output: &mut [Option<f64>],
    op: RollingOp,
) -> Result<()> {
    let required = match op {
        RollingOp::Std | RollingOp::Zscore | RollingOp::Slope | RollingOp::Sharpe(_) => {
            min_periods.max(2)
        }
        RollingOp::Skew => min_periods.max(3),
        RollingOp::Kurtosis => min_periods.max(4),
        _ => min_periods,
    };
    for (idx, window_indices) in crate::index::trailing_windows(indices, window) {
        let mut finite_values = window_indices
            .iter()
            .filter_map(|window_idx| finite(values[*window_idx]))
            .collect::<Vec<_>>();
        if finite_values.len() < required {
            output[idx] = None;
            continue;
        }
        output[idx] = match op {
            RollingOp::Mean => {
                stats::mean(&finite_values).map_err(|e| map_numeric_error(idx, e))?
            }
            RollingOp::Sum => Some(
                finstack_quant_core::math::summation::scaled_sum(&finite_values)
                    .map_err(|err| map_numeric_error(idx, err))?,
            ),
            RollingOp::Std => {
                stats::std_dev(&finite_values).map_err(|e| map_numeric_error(idx, e))?
            }
            RollingOp::Min => finite_values.into_iter().reduce(f64::min),
            RollingOp::Max => finite_values.into_iter().reduce(f64::max),
            RollingOp::Zscore => match finite(values[idx]) {
                Some(val) => {
                    let cs = stats::CenterScale::fit(&finite_values)
                        .map_err(|e| map_numeric_error(idx, e))?;
                    if cs.is_constant() {
                        Some(0.0)
                    } else {
                        cs.standardize_sample(val)
                            .map_err(|e| map_numeric_error(idx, e))?
                    }
                }
                None => None,
            },
            RollingOp::Rank => advanced::rolling_rank_value(finite(values[idx]), &finite_values),
            RollingOp::Quantile(q) => {
                finite_values.sort_by(f64::total_cmp);
                stats::quantile_sorted(&finite_values, q).map_err(|e| map_numeric_error(idx, e))?
            }
            RollingOp::Skew => {
                advanced::skewness(&finite_values).map_err(|e| map_numeric_error(idx, e))?
            }
            RollingOp::Kurtosis => {
                advanced::excess_kurtosis(&finite_values).map_err(|e| map_numeric_error(idx, e))?
            }
            RollingOp::Slope => advanced::rolling_slope(values, window_indices)
                .map_err(|e| map_numeric_error(idx, e))?,
            RollingOp::Sharpe(risk_free) => advanced::rolling_sharpe(&finite_values, risk_free)
                .map_err(|e| map_numeric_error(idx, e))?,
            RollingOp::Winsorize { lower, upper } => {
                finite_values.sort_by(f64::total_cmp);
                match (
                    finite(values[idx]),
                    stats::quantile_bounds_sorted(&finite_values, lower, upper)
                        .map_err(|e| map_numeric_error(idx, e))?,
                ) {
                    (Some(current), Some((lower_bound, upper_bound))) => {
                        Some(current.clamp(lower_bound, upper_bound))
                    }
                    _ => None,
                }
            }
            RollingOp::Hampel(threshold) => {
                advanced::hampel_value(finite(values[idx]), &finite_values, threshold)
                    .map_err(|e| map_numeric_error(idx, e))?
            }
        };
    }
    Ok(())
}

fn ewma_alpha(params: Option<&Value>) -> Result<f64> {
    let span = required_f64_param(params, "span")?;
    if span < 1.0 {
        return Err(Error::Validation(
            "panel transform parameter 'span' must be at least 1".to_string(),
        ));
    }
    Ok(2.0 / (span + 1.0))
}

fn ewma_scan(
    values: &[Option<f64>],
    indices: &[usize],
    alpha: f64,
    output: &mut [Option<f64>],
    project: impl Fn(usize, EwmaMoments, f64) -> Result<Option<f64>>,
) -> Result<()> {
    let mut state: Option<EwmaMoments> = None;
    for &idx in indices {
        output[idx] = match finite(values[idx]) {
            Some(value) => {
                let next = match state {
                    Some(prev) => prev
                        .update(value, alpha)
                        .map_err(|e| map_numeric_error(idx, e))?,
                    None => EwmaMoments::first(value).map_err(|e| map_numeric_error(idx, e))?,
                };
                state = Some(next);
                project(idx, next, value)?
            }
            None => None,
        };
    }
    Ok(())
}
