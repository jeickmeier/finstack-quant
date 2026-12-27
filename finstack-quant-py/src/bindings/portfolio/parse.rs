//! Mapping and sequence normalization helpers for portfolio Python bindings.

pub(super) use crate::bindings::dataframe_utils::{is_mapping, is_text_or_bytes};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple};

const MAX_MAPPING_DEPTH: usize = 64;

/// Normalize nested `collections.abc.Mapping` instances into plain `dict`s for
/// `py_to_serde`, enforcing a bounded recursion depth against cyclic inputs.
///
/// Exact `dict`, `list`, and `tuple` containers whose children need no
/// conversion are returned unchanged without copying.
pub(super) fn materialize_mappings<'py>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
    label: &str,
) -> PyResult<Bound<'py, PyAny>> {
    materialize_mappings_inner(py, obj, label, 0).map(|(value, _)| value)
}

fn materialize_mappings_inner<'py>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
    label: &str,
    depth: usize,
) -> PyResult<(Bound<'py, PyAny>, bool)> {
    if depth > MAX_MAPPING_DEPTH {
        return Err(crate::errors::value_error(format!(
            "{label} nesting exceeds maximum depth"
        )));
    }
    if obj.is_none()
        || obj.is_instance_of::<PyFloat>()
        || obj.is_instance_of::<PyInt>()
        || obj.is_instance_of::<PyString>()
        || obj.is_instance_of::<PyBool>()
    {
        return Ok((obj.clone(), false));
    }
    if obj.is_exact_instance_of::<PyDict>() {
        let dict = obj.cast::<PyDict>()?;
        let mut out: Option<Bound<'py, PyDict>> = None;
        let mut seen: Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)> = Vec::new();
        for (k, v) in dict.iter() {
            let (mat_v, changed) = materialize_mappings_inner(py, &v, label, depth + 1)?;
            if let Some(target) = &out {
                target.set_item(k, mat_v)?;
            } else if changed {
                let target = PyDict::new(py);
                for (prev_k, prev_v) in seen.drain(..) {
                    target.set_item(prev_k, prev_v)?;
                }
                target.set_item(k, mat_v)?;
                out = Some(target);
            } else {
                seen.push((k, v));
            }
        }
        return Ok(match out {
            Some(target) => (target.into_any(), true),
            None => (obj.clone(), false),
        });
    }
    if is_mapping(obj)? {
        let dict = PyDict::new(py);
        for item in obj.call_method0("items")?.try_iter()? {
            let (k, v): (Bound<'py, PyAny>, Bound<'py, PyAny>) = item?.extract()?;
            let (mat_v, _) = materialize_mappings_inner(py, &v, label, depth + 1)?;
            dict.set_item(k, mat_v)?;
        }
        return Ok((dict.into_any(), true));
    }
    if let Ok(list) = obj.cast::<PyList>() {
        return materialize_sequence_slots(
            obj,
            obj.is_exact_instance_of::<PyList>(),
            list.len(),
            || list.iter(),
            label,
            depth,
        );
    }
    if let Ok(tuple) = obj.cast::<PyTuple>() {
        return materialize_sequence_slots(
            obj,
            obj.is_exact_instance_of::<PyTuple>(),
            tuple.len(),
            || tuple.iter(),
            label,
            depth,
        );
    }
    Ok((obj.clone(), false))
}

fn materialize_sequence_slots<'py, I>(
    obj: &Bound<'py, PyAny>,
    is_exact: bool,
    c_len: usize,
    make_iter: impl Fn() -> I,
    label: &str,
    depth: usize,
) -> PyResult<(Bound<'py, PyAny>, bool)>
where
    I: Iterator<Item = Bound<'py, PyAny>>,
{
    let py = obj.py();
    let mut out: Option<Vec<Bound<'py, PyAny>>> =
        (!is_exact).then(|| Vec::with_capacity(c_len.min(1024)));
    for (count, item) in make_iter().enumerate() {
        let (mat_item, changed) = materialize_mappings_inner(py, &item, label, depth + 1)?;
        if let Some(vec) = &mut out {
            vec.push(mat_item);
        } else if changed {
            let mut vec = Vec::with_capacity(c_len.min(1024));
            vec.extend(make_iter().take(count));
            vec.push(mat_item);
            out = Some(vec);
        }
    }
    Ok(match out {
        Some(vec) => (PyList::new(py, vec)?.into_any(), true),
        None => (obj.clone(), false),
    })
}
