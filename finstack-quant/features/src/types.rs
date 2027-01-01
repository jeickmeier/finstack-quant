//! Shared transform parameter helpers.

use finstack_quant_core::{Error, Result};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Parse a snake_case operation name through the enum's serde representation.
pub(crate) fn op_from_str<T: DeserializeOwned>(
    op: &str,
    kind: &str,
    accepted: impl FnOnce() -> Vec<String>,
) -> Result<T> {
    serde_json::from_value(Value::String(op.to_owned())).map_err(|_| {
        Error::Validation(format!(
            "unsupported {kind} transform op '{op}'; accepted ops: {}",
            accepted().join(", ")
        ))
    })
}

/// Canonical snake_case wire name of a serde-tagged unit enum variant.
pub(crate) fn op_name<T: serde::Serialize>(op: &T) -> String {
    serde_json::to_value(op)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Generate `FromStr`, `ALL`, `name`, and `names` for an operation enum.
macro_rules! impl_op_enum {
    ($ty:ident, $kind:literal, [$($variant:ident),+ $(,)?]) => {
        impl ::core::str::FromStr for $ty {
            type Err = ::finstack_quant_core::Error;

            fn from_str(op: &str) -> ::finstack_quant_core::Result<Self> {
                $crate::types::op_from_str(op, $kind, Self::values)
            }
        }

        impl $ty {
            /// Every operation, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// Canonical snake_case name used by JSON and host-language APIs.
            #[must_use]
            pub fn name(self) -> String {
                $crate::types::op_name(&self)
            }

            /// Canonical names of every operation, in [`Self::ALL`] order.
            #[must_use]
            pub fn values() -> Vec<String> {
                Self::ALL.iter().map(|op| op.name()).collect()
            }
        }
    };
}
pub(crate) use impl_op_enum;

/// Reject `params` that are not a JSON object or carry keys the operation
/// does not read, so a misspelt key (`"windows"`) fails instead of silently
/// falling back to the default.
pub(crate) fn reject_unknown_params(
    params: Option<&Value>,
    op: &str,
    allowed: &[&str],
) -> Result<()> {
    let Some(params) = params else {
        return Ok(());
    };
    let Some(object) = params.as_object() else {
        return Err(Error::Validation(format!(
            "panel transform parameters for '{op}' must be a JSON object"
        )));
    };
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            let accepted = if allowed.is_empty() {
                "none".to_string()
            } else {
                allowed.join(", ")
            };
            return Err(Error::Validation(format!(
                "unknown panel transform parameter '{key}' for op '{op}'; accepted parameters: {accepted}"
            )));
        }
    }
    Ok(())
}

pub(crate) fn finite(value: Option<f64>) -> Option<f64> {
    // Signed zeros are numerically equal, including for total-ordered ranks.
    value
        .filter(|inner| inner.is_finite())
        .map(|v| if v == 0.0 { 0.0 } else { v })
}

pub(crate) fn validate_lengths(primary: usize, others: &[(&str, usize)]) -> Result<()> {
    for (name, len) in others {
        if *len != primary {
            return Err(Error::Validation(format!(
                "panel transform length mismatch: values has length {primary}, {name} has length {len}"
            )));
        }
    }
    Ok(())
}

pub(crate) const MAX_PORTABLE_INT_PARAM: u64 = u32::MAX as u64;

pub(crate) fn usize_param(params: Option<&Value>, key: &str, default: usize) -> Result<usize> {
    match params.and_then(|value| value.get(key)) {
        Some(value) => {
            // JSON Schema integers include 1.0. JavaScript also serializes it
            // as 1. Every admitted count is exactly representable in binary64.
            let raw = value.as_f64().filter(|v| v.fract() == 0.0).ok_or_else(|| {
                Error::Validation(format!(
                    "panel transform parameter '{key}' must be an integer"
                ))
            })?;
            if raw <= 0.0 {
                return Err(Error::Validation(format!(
                    "panel transform parameter '{key}' must be positive"
                )));
            }
            if raw > MAX_PORTABLE_INT_PARAM as f64 {
                return Err(Error::Validation(format!(
                    "panel transform parameter '{key}' exceeds portable integer limit {MAX_PORTABLE_INT_PARAM}"
                )));
            }
            Ok(raw as usize)
        }
        None => Ok(default),
    }
}

pub(crate) fn opt_str_param<'a>(params: Option<&'a Value>, key: &str) -> Result<Option<&'a str>> {
    match params.and_then(|value| value.get(key)) {
        Some(value) => value.as_str().map(Some).ok_or_else(|| {
            Error::Validation(format!(
                "panel transform parameter '{key}' must be a string"
            ))
        }),
        None => Ok(None),
    }
}

pub(crate) fn required_f64_param(params: Option<&Value>, key: &str) -> Result<f64> {
    params
        .and_then(|value| value.get(key))
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            Error::Validation(format!("panel transform parameter '{key}' must be finite"))
        })
}

pub(crate) fn f64_param(params: Option<&Value>, key: &str, default: f64) -> Result<f64> {
    match params.and_then(|value| value.get(key)) {
        Some(value) => finite(value.as_f64()).ok_or_else(|| {
            Error::Validation(format!("panel transform parameter '{key}' must be finite"))
        }),
        None => Ok(default),
    }
}

pub(crate) fn bool_param(params: Option<&Value>, key: &str, default: bool) -> Result<bool> {
    match params.and_then(|value| value.get(key)) {
        Some(value) => value.as_bool().ok_or_else(|| {
            Error::Validation(format!(
                "panel transform parameter '{key}' must be a boolean"
            ))
        }),
        None => Ok(default),
    }
}

/// Optional JSON array of finite numbers.
pub(crate) fn f64_list_param(params: Option<&Value>, key: &str) -> Result<Option<Vec<f64>>> {
    let Some(value) = params.and_then(|value| value.get(key)) else {
        return Ok(None);
    };
    value
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .map(|item| item.as_f64().filter(|inner| inner.is_finite()))
                .collect()
        })
        .map(Some)
        .ok_or_else(|| {
            Error::Validation(format!(
                "panel transform parameter '{key}' must be an array of finite numbers"
            ))
        })
}

/// Row-window length and required finite count, independent of input readiness.
pub(crate) fn window_params(params: Option<&Value>) -> Result<(usize, usize)> {
    let window = usize_param(params, "window", 1)?;
    let min_periods = usize_param(params, "min_periods", window)?;
    if min_periods > window {
        return Err(Error::Validation(
            "min_periods must not exceed window".into(),
        ));
    }
    Ok((window, min_periods))
}

/// EWMA span in observations. Validate even when there are no rows.
pub(crate) fn ewma_span(params: Option<&Value>) -> Result<f64> {
    let span = required_f64_param(params, "span")?;
    if span < 1.0 {
        return Err(Error::Validation(
            "panel transform parameter 'span' must be at least 1".to_string(),
        ));
    }
    Ok(span)
}

/// Reject numerical failures instead of letting JSON turn them into missing data.
pub(crate) fn validate_output(values: &mut [Option<f64>]) -> Result<()> {
    for (idx, cell) in values.iter_mut().enumerate() {
        if let Some(value) = cell {
            if !value.is_finite() {
                return Err(Error::Validation(format!(
                    "non-finite feature result at row {idx}"
                )));
            }
            if *value == 0.0 {
                *value = 0.0;
            }
        }
    }
    Ok(())
}

/// Report a core numerical failure as a validation error that names the row it
/// belongs to. A partition-wide failure names the partition's first eligible row.
pub(crate) fn at_row<T>(row: usize, result: Result<T>) -> Result<T> {
    result.map_err(|err| match err {
        Error::Validation(msg) => {
            Error::Validation(format!("feature calculation at row {row}: {msg}"))
        }
        Error::Internal(msg) => {
            Error::Validation(format!("non-finite feature result at row {row}: {msg}"))
        }
        other => other,
    })
}

/// A directly requested mean must not turn a nonzero result into zero.
/// Core permits final rounding to zero. In that case the sum distinguishes
/// exact cancellation from underflow without requiring large sums to fit.
pub(crate) fn output_mean(sample: &[f64]) -> Result<Option<f64>> {
    let mean = finstack_quant_core::math::stats::mean(sample)?;
    if matches!(mean, Some(0.0)) && finstack_quant_core::math::summation::scaled_sum(sample)? != 0.0
    {
        return Err(Error::Internal("feature mean underflowed".into()));
    }
    Ok(mean)
}
