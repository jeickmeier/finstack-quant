//! Shared input-extraction helpers for scenario operation bindings.
//!
//! Every enum-valued parameter accepts either the typed wrapper
//! (`CurveKind.DISCOUNT`) or its canonical snake-case wire label
//! (`"discount"`); attribute maps accept a mapping or a sequence of pairs.

use std::str::FromStr;

use finstack_quant_scenarios::{CurveKind, TenorMatchMode, TimeRollMode};
use finstack_quant_valuations::pricer::InstrumentType;
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::bindings::macros::typed_or_label;

use super::kinds::{PyCurveKind, PyTenorMatchMode, PyTimeRollMode};

fn parse_instrument_type(name: &str) -> PyResult<InstrumentType> {
    InstrumentType::from_str(name)
        .map_err(|e| crate::errors::value_error(format!("Invalid instrument type {name:?}: {e}")))
}

pub(super) fn parse_instrument_types(names: Vec<String>) -> PyResult<Vec<InstrumentType>> {
    names.iter().map(|s| parse_instrument_type(s)).collect()
}

typed_or_label!(
    pub(crate) fn extract_curve_kind -> CurveKind,
    PyCurveKind,
    "CurveKind or canonical string",
    |label| crate::bindings::extract::parse_label(label, "curve_kind")
);
typed_or_label!(
    pub(super) fn extract_tenor_match_mode -> TenorMatchMode,
    PyTenorMatchMode,
    "TenorMatchMode or canonical string",
    |label| crate::bindings::extract::parse_label(label, "tenor_match_mode")
);
typed_or_label!(
    pub(super) fn extract_time_roll_mode -> TimeRollMode,
    PyTimeRollMode,
    "TimeRollMode or canonical string",
    |label| crate::bindings::extract::parse_label(label, "time_roll_mode")
);

/// Check each basis-point selector before PyO3 can coerce a Boolean to 0 or 1.
pub(super) fn extract_detachments(value: &Bound<'_, PyAny>) -> PyResult<Vec<i32>> {
    use crate::bindings::dataframe_utils::{integer, is_mapping, is_text_or_bytes};

    if is_text_or_bytes(value) || is_mapping(value)? {
        return Err(crate::errors::type_error(
            "detachment_bp must be a sequence of integers",
        ));
    }
    value
        .extract::<Vec<Bound<'_, PyAny>>>()?
        .iter()
        .map(integer)
        .collect()
}

/// Preserve exact selector strings and reject Boolean or monetary amplitudes.
pub(super) fn extract_nodes(value: &Bound<'_, PyAny>) -> PyResult<Vec<(String, f64)>> {
    let nodes = value.extract::<Vec<(String, Bound<'_, PyAny>)>>()?;
    nodes
        .into_iter()
        .map(|(key, amount)| Ok((key, crate::bindings::dataframe_utils::real(&amount)?)))
        .collect()
}

/// Accept `Mapping[str, str]` or `Sequence[tuple[str, str]]`, preserving
/// insertion order.
pub(super) fn extract_attrs(obj: &Bound<'_, PyAny>) -> PyResult<IndexMap<String, String>> {
    let pairs: Vec<(String, String)> = match obj.cast::<PyDict>() {
        Ok(dict) => dict
            .iter()
            .map(|(k, v)| Ok((k.extract::<String>()?, v.extract::<String>()?)))
            .collect::<PyResult<Vec<_>>>()?,
        _ => {
            if obj.hasattr("items")? {
                obj.call_method0("items")?
                    .try_iter()?
                    .map(|item| item?.extract::<(String, String)>())
                    .collect::<PyResult<Vec<_>>>()?
            } else {
                obj.extract().map_err(|_| {
                    crate::errors::value_error(format!(
                "attrs must be a mapping of str -> str or a sequence of (key, value) pairs; got {}",
                obj.get_type()
            ))
                })?
            }
        }
    };
    let mut map = IndexMap::with_capacity(pairs.len());
    for (k, v) in pairs {
        if map.contains_key(&k) {
            return Err(crate::errors::value_error(format!(
                "duplicate attribute key {k:?}"
            )));
        }
        map.insert(k, v);
    }
    Ok(map)
}
