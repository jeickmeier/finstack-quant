//! Key-column, exposure, and parameter parsing helpers for feature bindings.

pub(super) use crate::bindings::dataframe_utils::extract_opt_f64_vec;
use crate::bindings::dataframe_utils::{is_polars_series, observation_iter};
use crate::bindings::json_bridge::py_to_json_value;
use crate::errors::{core_to_py, display_to_py, type_error, value_error};
use finstack_quant_features::PanelTransformColumn;
use pyo3::prelude::*;
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyKind {
    Text,
    Date,
    Naive,
    Aware,
}

impl KeyKind {
    fn check(self, previous: &mut Option<Self>, role: &str) -> PyResult<()> {
        if let Some(kind) = *previous
            && kind != self
        {
            let problem = match (kind, self) {
                (Self::Naive, Self::Aware) | (Self::Aware, Self::Naive) => {
                    "must not mix timezone-aware and naive datetimes"
                }
                _ => "must not mix strings, dates and datetimes",
            };
            return Err(value_error(format!("{role} {problem}")));
        }
        *previous = Some(self);
        Ok(())
    }
}

fn timestamp_key(nanos: i128, aware: bool) -> PyResult<String> {
    let instant = time::OffsetDateTime::from_unix_timestamp_nanos(nanos).map_err(display_to_py)?;
    if aware {
        finstack_quant_features::datetime_order_key(instant)
    } else {
        finstack_quant_features::naive_datetime_order_key(time::PrimitiveDateTime::new(
            instant.date(),
            instant.time(),
        ))
    }
    .map_err(core_to_py)
}

/// Convert one key-column sequence into strings.
///
/// Strings pass through. Datetimes, pandas timestamps and NumPy timestamps go
/// to the Rust key formatter at nanosecond precision; ``datetime.date`` values
/// use ``isoformat``. Other element types (ints, floats, durations such as
/// ``pd.Timedelta``, times) raise ``TypeError``. Each column uses one representation.
pub(super) fn extract_keys(obj: &Bound<'_, PyAny>, role: &str) -> PyResult<Vec<String>> {
    if is_polars_series(obj)? {
        let dtype = obj.getattr("dtype")?;
        let dtype_name = dtype.get_type().name()?;
        if dtype_name == "Date" {
            // Polars can store dates that panic on conversion to datetime.date.
            // Validate the physical epoch days before materializing any key.
            return obj
                .call_method0("to_physical")?
                .try_iter()?
                .map(|day| {
                    let day = day?.extract::<Option<i32>>()?.ok_or_else(|| {
                        value_error(format!("{role} must not contain null dates"))
                    })?;
                    let date = finstack_quant_core::dates::date_from_epoch_days(day)
                        .ok()
                        .filter(|date| (1..=9999).contains(&date.year()))
                        .ok_or_else(|| {
                            value_error(format!("{role} dates require years 0001 through 9999"))
                        })?;
                    Ok(date.to_string())
                })
                .collect();
        }
        if dtype_name == "Datetime" {
            // Python datetime iteration truncates Polars nanoseconds. Physical
            // ticks already identify UTC instants for timezone-aware columns.
            let aware = !dtype.getattr("time_zone")?.is_none();
            let nanos: i128 = match dtype.getattr("time_unit")?.extract::<String>()?.as_str() {
                "ns" => 1,
                "us" => 1_000,
                "ms" => 1_000_000,
                unit => return Err(value_error(format!("invalid {role} timestamp unit {unit}"))),
            };
            return obj
                .call_method0("to_physical")?
                .try_iter()?
                .map(|tick| {
                    let tick = tick?.extract::<Option<i64>>()?.ok_or_else(|| {
                        value_error(format!("{role} must not contain null timestamps"))
                    })?;
                    timestamp_key(i128::from(tick) * nanos, aware)
                })
                .collect();
        }
    }
    let mut keys = Vec::new();
    let datetime_module = obj.py().import("datetime")?;
    let datetime_type = datetime_module.getattr("datetime")?;
    let date_type = datetime_module.getattr("date")?;
    let mut kind = None;
    for item in observation_iter(
        obj,
        &format!("{role} must be a sequence of str or date-like values"),
    )? {
        let mut item = item?;
        if let Ok(text) = item.extract::<String>() {
            KeyKind::Text.check(&mut kind, role)?;
            keys.push(text);
            continue;
        }

        let type_name = item.get_type().name()?;
        if type_name == "NaTType" {
            return Err(value_error(format!("{role} must not contain NaT")));
        }
        if type_name == "datetime64" {
            let scalar = item.call_method0("item").map_err(|error| {
                if error.is_instance_of::<pyo3::exceptions::PyOverflowError>(item.py()) {
                    value_error(format!("{role} timestamp exceeds years 0001 through 9999"))
                } else {
                    error
                }
            })?;
            if scalar.is_none() {
                return Err(value_error(format!("{role} must not contain NaT")));
            }
            if scalar.is_instance_of::<pyo3::types::PyInt>() {
                // .item() returns an integer for finer-than-microsecond values
                // and for dates outside Python's range. Casting a coarse date
                // outside that range to nanoseconds can silently wrap.
                let invalid_range = || {
                    value_error(format!(
                        "{role} contains a timestamp outside the NumPy nanosecond range"
                    ))
                };
                let (unit, step): (String, i64) = item
                    .py()
                    .import("numpy")?
                    .call_method1("datetime_data", (item.getattr("dtype")?,))?
                    .extract()?;
                let divisor = match unit.as_str() {
                    "ns" => 1,
                    "ps" => 1_000,
                    "fs" => 1_000_000,
                    "as" => 1_000_000_000,
                    _ => return Err(invalid_range()),
                };
                let ticks = i128::from(scalar.extract::<i64>()?) * i128::from(step);
                if ticks % divisor != 0 {
                    return Err(value_error(format!(
                        "{role} timestamps must be exact whole nanoseconds"
                    )));
                }
                KeyKind::Naive.check(&mut kind, role)?;
                keys.push(timestamp_key(ticks / divisor, false)?);
                continue;
            }
            item = scalar;
        }

        if item.is_instance(&datetime_type)? {
            // pandas can represent local year 0 or 10000 even when the UTC
            // instant is in range. Its utcoffset() may try to build a Python
            // date first. Check the fixed offset before converting to UTC.
            if type_name == "Timestamp"
                && !(1..=9999).contains(&item.getattr("year")?.extract::<i32>()?)
                && !item.getattr("tzinfo")?.is_none()
            {
                let zone = item.getattr("tzinfo")?;
                // ZoneInfo stores integral-second TZif offsets even when the
                // zone has no single offset independent of the date.
                if !zone.is_instance(&item.py().import("zoneinfo")?.getattr("ZoneInfo")?)? {
                    let offset = zone.call_method1("utcoffset", (item.py().None(),))?;
                    if offset.is_none() || offset.getattr("microseconds")?.extract::<i32>()? != 0 {
                        return Err(value_error(format!(
                            "{role} UTC offsets must be whole seconds"
                        )));
                    }
                }
                item = item.call_method1("tz_convert", ("UTC",))?;
            }
            let offset = item.call_method0("utcoffset")?;
            let aware = !offset.is_none();
            let current = if aware {
                KeyKind::Aware
            } else {
                KeyKind::Naive
            };
            current.check(&mut kind, role)?;
            let wall = wall_datetime(&item)?;
            let key = if aware {
                let part = |name: &str| offset.getattr(name)?.extract::<i32>();
                if part("microseconds")? != 0 {
                    return Err(value_error(format!(
                        "{role} UTC offsets must be whole seconds"
                    )));
                }
                let seconds = part("days")? * 86_400 + part("seconds")?;
                let offset = time::UtcOffset::from_whole_seconds(seconds).map_err(display_to_py)?;
                finstack_quant_features::datetime_order_key(wall.assume_offset(offset))
            } else {
                finstack_quant_features::naive_datetime_order_key(wall)
            };
            keys.push(key.map_err(core_to_py)?);
        } else if item.is_instance(&date_type)? {
            // A plain date: ISO `YYYY-MM-DD` sorts chronologically. Other
            // objects with an `isoformat` (durations such as `pd.Timedelta`,
            // times) do not sort correctly as text, so they are rejected below.
            KeyKind::Date.check(&mut kind, role)?;
            keys.push(item.call_method0("isoformat")?.extract()?);
        } else {
            return Err(type_error(format!(
                "{role} entries must be str, datetime or date, got {}",
                item.get_type().name()?
            )));
        }
    }
    Ok(keys)
}

/// Wall-clock fields of a ``datetime`` / pandas ``Timestamp`` (with its
/// ``nanosecond`` when present), without any timezone conversion.
fn wall_datetime(value: &Bound<'_, PyAny>) -> PyResult<time::PrimitiveDateTime> {
    let small = |name: &str| -> PyResult<u8> { value.getattr(name)?.extract() };
    let microsecond: u32 = value.getattr("microsecond")?.extract()?;
    let nanosecond: u32 = if value.hasattr("nanosecond")? {
        value.getattr("nanosecond")?.extract()?
    } else {
        0
    };
    let month = time::Month::try_from(small("month")?).map_err(display_to_py)?;
    let year: i32 = value.getattr("year")?.extract()?;
    let date = finstack_quant_core::dates::Date::from_calendar_date(year, month, small("day")?)
        .map_err(display_to_py)?;
    let clock = time::Time::from_hms_nano(
        small("hour")?,
        small("minute")?,
        small("second")?,
        microsecond * 1000 + nanosecond,
    )
    .map_err(display_to_py)?;
    Ok(time::PrimitiveDateTime::new(date, clock))
}

pub(super) fn parse_params(
    py: Python<'_>,
    params: Option<&Bound<'_, PyAny>>,
    label: &str,
) -> PyResult<Option<Value>> {
    params
        .map(|value| py_to_json_value(py, value, label))
        .transpose()
}

/// Extract the canonical Rust operation from a ``str`` or its Python wrapper.
pub(super) fn extract_op<T, R>(obj: &Bound<'_, PyAny>, inner_of: impl Fn(&T) -> R) -> PyResult<R>
where
    T: pyo3::PyClass,
    R: std::str::FromStr<Err = finstack_quant_core::Error>,
{
    use pyo3::types::{PyString, PyStringMethods};

    if let Ok(text) = obj.cast::<PyString>() {
        return text.to_str()?.parse().map_err(core_to_py);
    }
    if let Ok(op) = obj.extract::<PyRef<'_, T>>() {
        return Ok(inner_of(&op));
    }
    Err(crate::errors::type_error(
        "op must be a str or the corresponding operation enum value",
    ))
}

/// A column's label and its values, both as Python objects.
type LabeledColumn<'py> = (Bound<'py, PyAny>, Bound<'py, PyAny>);

/// Labels and columns of a pandas, Polars or Arrow table in table order, or
/// `None` for any other object. Columns are read by position, so labels may
/// repeat and need not be text.
fn table_columns<'py>(obj: &Bound<'py, PyAny>) -> PyResult<Option<Vec<LabeledColumn<'py>>>> {
    use crate::bindings::dataframe_utils::{
        has_arrow_c_stream, is_pandas_dataframe, is_polars_dataframe, materialize_arrow_input,
    };
    let columns: PyResult<Vec<_>> = if is_polars_dataframe(obj)? {
        obj.call_method0("get_columns")?
            .try_iter()?
            .map(|column| {
                let column = column?;
                Ok((column.getattr("name")?, column))
            })
            .collect()
    } else if is_pandas_dataframe(obj)? {
        let iloc = obj.getattr("iloc")?;
        let all_rows = pyo3::types::PySlice::full(obj.py());
        obj.getattr("columns")?
            .try_iter()?
            .enumerate()
            .map(|(at, label)| Ok((label?, iloc.get_item((&all_rows, at))?)))
            .collect()
    } else if has_arrow_c_stream(obj)? {
        let table = materialize_arrow_input(obj)?;
        table
            .getattr("column_names")?
            .try_iter()?
            .enumerate()
            .map(|(at, label)| {
                let column = table.call_method1("column", (at,))?;
                Ok((label?, column.call_method0("to_pylist")?))
            })
            .collect()
    } else {
        return Ok(None);
    };
    columns.map(Some)
}

/// Extract value columns from a pandas, Polars or Arrow table, or from a
/// column-major sequence. `role` names the argument in errors.
pub(super) fn extract_columns(
    obj: &Bound<'_, PyAny>,
    role: &str,
) -> PyResult<Vec<Vec<Option<f64>>>> {
    if let Some(columns) = table_columns(obj)? {
        return columns
            .iter()
            .map(|(label, column)| extract_opt_f64_vec(column, &label.str()?.to_string()))
            .collect();
    }
    observation_iter(
        obj,
        &format!("{role} must be column-major sequences of optional floats or a DataFrame"),
    )?
    .map(|item| extract_opt_f64_vec(&item?, role))
    .collect()
}

/// Extract named value columns from a pandas, Polars or Arrow table, or from a
/// ``dict`` of columns. `role` names the argument in errors.
pub(super) fn extract_named_columns(
    obj: &Bound<'_, PyAny>,
    role: &str,
) -> PyResult<Vec<PanelTransformColumn>> {
    let columns = match table_columns(obj)? {
        Some(columns) => columns,
        None => obj
            .cast::<pyo3::types::PyDict>()
            .map_err(|_| {
                type_error(format!(
                    "{role} must be a DataFrame, an Arrow table or a dict of named columns"
                ))
            })?
            .iter()
            .collect(),
    };
    columns
        .into_iter()
        .map(|(name, column)| {
            let name: String = name
                .extract()
                .map_err(|_| type_error(format!("{role} names must be str")))?;
            let values = extract_opt_f64_vec(&column, &name)?;
            Ok(PanelTransformColumn { name, values })
        })
        .collect()
}
