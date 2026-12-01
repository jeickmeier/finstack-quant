//! Advanced rolling time-series helpers.

use crate::types::{f64_param, finite};
use finstack_quant_core::math::stats;
use finstack_quant_core::{Error, Result};
use serde_json::Value;

pub(super) fn drawdown(values: &[Option<f64>], indices: &[usize], output: &mut [Option<f64>]) {
    let mut peak: Option<f64> = None;
    for &idx in indices {
        output[idx] = match finite(values[idx]) {
            Some(value) if value > 0.0 => {
                let peak_value = peak.map_or(value, |prev| prev.max(value));
                peak = Some(peak_value);
                Some(value / peak_value - 1.0)
            }
            _ => None,
        };
    }
}

/// Current row's normalized exponential-decay weight over finite observations.
pub(super) fn exponential_decay_weights(
    values: &[Option<f64>],
    indices: &[usize],
    window: usize,
    decay: f64,
    output: &mut [Option<f64>],
) {
    crate::index::for_each_trailing_window(indices, window, |idx, window_indices| {
        if finite(values[idx]).is_none() {
            return;
        }
        let finite_count = window_indices
            .iter()
            .filter(|window_idx| finite(values[**window_idx]).is_some())
            .count();
        let denominator = (0..finite_count)
            .map(|age| decay.powi(age as i32))
            .sum::<f64>();
        output[idx] = Some(1.0 / denominator);
    });
}

pub(super) fn probability_param(params: Option<&Value>, key: &str, default: f64) -> Result<f64> {
    let value = f64_param(params, key, default)?;
    if !(0.0..=1.0).contains(&value) {
        return Err(Error::Validation(format!(
            "panel transform parameter '{key}' must satisfy 0 <= {key} <= 1"
        )));
    }
    Ok(value)
}

pub(super) fn rolling_rank_value(current: Option<f64>, sample: &mut [f64]) -> Option<f64> {
    let current = current?;
    sample.sort_by(f64::total_cmp);
    if sample.len() == 1 {
        return Some(0.0);
    }
    let pos = sample
        .iter()
        .position(|value| value.total_cmp(&current) == std::cmp::Ordering::Equal)?;
    Some(pos as f64 / (sample.len() - 1) as f64)
}

pub(super) fn skewness(values: &[f64]) -> Result<Option<f64>> {
    if values.len() < 3 {
        return Ok(None);
    }
    Ok(Some(stats::skewness(values)?.unwrap_or(0.0)))
}

pub(super) fn excess_kurtosis(values: &[f64]) -> Result<Option<f64>> {
    if values.len() < 4 {
        return Ok(None);
    }
    Ok(Some(stats::excess_kurtosis(values)?.unwrap_or(0.0)))
}

pub(super) fn rolling_slope(values: &[Option<f64>], indices: &[usize]) -> Result<Option<f64>> {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for (pos, &idx) in indices.iter().enumerate() {
        if let Some(value) = finite(values[idx]) {
            xs.push(pos as f64);
            ys.push(value);
        }
    }
    if xs.len() < 2 {
        return Ok(None);
    }
    let Some(corr) = stats::correlation(&ys, &xs)? else {
        return Ok(Some(0.0));
    };
    let (Some(y_std), Some(x_std)) = (stats::std_dev(&ys)?, stats::std_dev(&xs)?) else {
        return Ok(None);
    };
    Ok(Some(if x_std > 0.0 {
        corr * (y_std / x_std)
    } else {
        0.0
    }))
}

pub(super) fn rolling_sharpe(values: &[f64], risk_free: f64) -> Result<Option<f64>> {
    let Some(mean) = stats::mean(values)? else {
        return Ok(None);
    };
    Ok(match stats::std_dev(values)? {
        Some(std) if std > 0.0 => Some((mean - risk_free) / std),
        Some(_) => Some(0.0),
        None => None,
    })
}

pub(super) fn hampel_value(
    current: Option<f64>,
    sample: &mut [f64],
    threshold: f64,
) -> Result<Option<f64>> {
    let Some(current) = current else {
        return Ok(None);
    };
    sample.sort_by(f64::total_cmp);
    let Some(median) = stats::quantile_sorted(sample, 0.5)? else {
        return Ok(None);
    };
    let scale = sample.iter().copied().map(f64::abs).fold(0.0, f64::max);
    if scale <= 0.0 {
        return Ok(Some(current));
    }
    let mut deviations = sample
        .iter()
        .map(|value| (*value / scale - median / scale).abs())
        .collect::<Vec<_>>();
    deviations.sort_by(f64::total_cmp);
    let Some(mad) = stats::quantile_sorted(&deviations, 0.5)? else {
        return Ok(None);
    };
    let scaled_mad = crate::types::MAD_NORMAL_CONSISTENCY * mad;
    if (current / scale - median / scale).abs() > threshold * scaled_mad {
        Ok(Some(median))
    } else {
        Ok(Some(current))
    }
}
