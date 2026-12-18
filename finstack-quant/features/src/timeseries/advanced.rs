//! Advanced rolling time-series helpers.

use crate::types::{f64_param, finite};
use finstack_quant_core::math::stats;
use finstack_quant_core::{Error, Result};
use serde_json::Value;

pub(super) fn drawdown(
    values: &[Option<f64>],
    indices: &[usize],
    output: &mut [Option<f64>],
) -> Result<()> {
    let mut peak: Option<f64> = None;
    for &idx in indices {
        output[idx] = match finite(values[idx]) {
            Some(value) if value > 0.0 => {
                let peak_value = peak.map_or(value, |prev| prev.max(value));
                peak = Some(peak_value);
                Some(finstack_quant_core::math::proportional_change(
                    peak_value, value,
                )?)
            }
            _ => None,
        };
    }
    Ok(())
}

/// Current row's normalized exponential-decay weight over finite observations.
pub(super) fn exponential_decay_weights(
    values: &[Option<f64>],
    indices: &[usize],
    window: usize,
    decay: f64,
    output: &mut [Option<f64>],
) {
    for (idx, window_indices) in crate::index::trailing_windows(indices, window) {
        if finite(values[idx]).is_none() {
            continue;
        }
        let finite_count = window_indices
            .iter()
            .filter(|window_idx| finite(values[**window_idx]).is_some())
            .count();
        output[idx] = Some(if finite_count <= 1 || decay == 0.0 {
            1.0
        } else if (1.0 - decay).abs() == 0.0 {
            1.0 / (finite_count as f64)
        } else {
            let one_minus_decay = 1.0 - decay;
            let p = (finite_count as f64) * (-one_minus_decay).ln_1p();
            let one_minus_pow = if p <= -745.0 { 1.0 } else { -p.exp_m1() };
            one_minus_decay / one_minus_pow
        });
    }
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

pub(super) fn rolling_rank_value(current: Option<f64>, sample: &[f64]) -> Option<f64> {
    let current = current?;
    if sample.is_empty() {
        return None;
    }
    let (less, equal) = stats::count_less_and_equal(sample, current);
    if equal == 0 {
        return None;
    }
    Some(stats::closed_rank(less, sample.len()))
}

pub(super) fn skewness(values: &[f64]) -> Result<Option<f64>> {
    if values.len() < 3 {
        return Ok(None);
    }
    stats::skewness(values)
}

pub(super) fn excess_kurtosis(values: &[f64]) -> Result<Option<f64>> {
    if values.len() < 4 {
        return Ok(None);
    }
    stats::excess_kurtosis(values)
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
    stats::simple_slope(&xs, &ys)
}

pub(super) fn rolling_sharpe(values: &[f64], risk_free: f64) -> Result<Option<f64>> {
    match stats::excess_risk_ratio(values, risk_free, true, 1.0)? {
        stats::ScaledRatioOutcome::Insufficient
        | stats::ScaledRatioOutcome::ZeroDispersion { .. } => Ok(None),
        stats::ScaledRatioOutcome::Finite(v) => Ok(Some(v)),
    }
}

pub(super) fn hampel_value(
    current: Option<f64>,
    sample: &[f64],
    threshold: f64,
) -> Result<Option<f64>> {
    let Some(current) = current else {
        return Ok(None);
    };
    let Some(mad) = stats::scaled_median_mad(sample)? else {
        return Ok(None);
    };
    if mad.exceeds_scaled_threshold(current, threshold * crate::types::MAD_NORMAL_CONSISTENCY)? {
        Ok(Some(mad.median()))
    } else {
        Ok(Some(current))
    }
}
