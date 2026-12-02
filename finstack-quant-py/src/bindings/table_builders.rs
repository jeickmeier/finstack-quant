//! Shared Arrow-to-Python converters.
//!
//! Keeps zero-dependency pandas / dict / records / HTML rendering of Arrow
//! `RecordBatch` tables in one module so individual binding domains stay small
//! and free of per-crate DataFrame boilerplate. All domain table schemas are
//! constructed in canonical Rust via `TableEnvelope`.

use std::collections::HashSet;
use std::fmt::Write as _;

use arrow::array::{
    Array, ArrayRef, BooleanArray, Date32Array, Date64Array, Decimal128Array, Decimal256Array,
    Float32Array, Float64Array, Int8Array, Int16Array, Int32Array, Int64Array, LargeStringArray,
    PrimitiveArray, StringArray, StringViewArray, UInt8Array, UInt16Array, UInt32Array,
    UInt64Array,
};
use arrow::datatypes::{DataType, DecimalType};
use arrow::record_batch::RecordBatch;
use arrow::util::display::{ArrayFormatter, FormatOptions};
use numpy::PyArray1;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyList, PyString};

use crate::bindings::date_utils::date_to_py;
use crate::errors::{type_error, value_error};

/// Julian day number of `1970-01-01` (`time::Date::from_julian_day`).
const UNIX_EPOCH_JULIAN_DAY: i32 = 2_440_588;

static PANDAS_DATAFRAME: PyOnceLock<Py<PyAny>> = PyOnceLock::new();
static PANDAS_SERIES: PyOnceLock<Py<PyAny>> = PyOnceLock::new();

fn pandas_dataframe<'py>(py: Python<'py>) -> PyResult<&'py Bound<'py, PyAny>> {
    PANDAS_DATAFRAME
        .get_or_try_init(py, || {
            Ok(py.import("pandas")?.getattr("DataFrame")?.unbind())
        })
        .map(|ctor| ctor.bind(py))
}

fn pandas_series<'py>(py: Python<'py>) -> PyResult<&'py Bound<'py, PyAny>> {
    PANDAS_SERIES
        .get_or_try_init(py, || Ok(py.import("pandas")?.getattr("Series")?.unbind()))
        .map(|ctor| ctor.bind(py))
}

fn date32_to_time_date(days: i32) -> PyResult<time::Date> {
    let julian_day = UNIX_EPOCH_JULIAN_DAY
        .checked_add(days)
        .ok_or_else(|| value_error(format!("Date32 day offset out of range: {days}")))?;
    time::Date::from_julian_day(julian_day)
        .map_err(|e| value_error(format!("invalid Date32 day offset {days}: {e}")))
}

fn downcast<T: Array + 'static>(array: &ArrayRef) -> PyResult<&T> {
    array.as_any().downcast_ref::<T>().ok_or_else(|| {
        value_error(format!(
            "internal Arrow downcast mismatch for {}",
            array.data_type()
        ))
    })
}

fn date_array_to_py_list<'py>(
    py: Python<'py>,
    days: impl Iterator<Item = PyResult<Option<i32>>>,
) -> PyResult<Bound<'py, PyList>> {
    let dates = days
        .map(|day| {
            day?.map(|offset| date_to_py(py, date32_to_time_date(offset)?))
                .transpose()
        })
        .collect::<PyResult<Vec<_>>>()?;
    PyList::new(py, dates)
}

fn decimal_array_to_py_list<'py, T: DecimalType>(
    py: Python<'py>,
    array: &PrimitiveArray<T>,
    scale: i8,
) -> PyResult<Bound<'py, PyList>>
where
    T::Native: std::fmt::Display,
{
    let decimal = py.import("decimal")?.getattr("Decimal")?;
    let exponent = -i16::from(scale);
    let values = array
        .iter()
        .map(|value| {
            // Construct from a coefficient and exponent, keeping full Arrow precision
            // and scale independently of the active Python decimal context.
            value
                .map(|value| decimal.call1((format!("{value}e{exponent}"),)))
                .transpose()
        })
        .collect::<PyResult<Vec<_>>>()?;
    PyList::new(py, values)
}

fn column_to_py_list<'py>(py: Python<'py>, column: &ArrayRef) -> PyResult<Bound<'py, PyList>> {
    macro_rules! list_from_array {
        ($array:ty) => {
            PyList::new(py, downcast::<$array>(column)?.iter())
        };
    }

    match column.data_type() {
        DataType::Null => PyList::new(py, std::iter::repeat_with(|| py.None()).take(column.len())),
        DataType::Utf8 => list_from_array!(StringArray),
        DataType::LargeUtf8 => list_from_array!(LargeStringArray),
        DataType::Utf8View => list_from_array!(StringViewArray),
        DataType::Float32 => list_from_array!(Float32Array),
        DataType::Float64 => list_from_array!(Float64Array),
        DataType::Int8 => list_from_array!(Int8Array),
        DataType::Int16 => list_from_array!(Int16Array),
        DataType::Int32 => list_from_array!(Int32Array),
        DataType::Int64 => list_from_array!(Int64Array),
        DataType::UInt8 => list_from_array!(UInt8Array),
        DataType::UInt16 => list_from_array!(UInt16Array),
        DataType::UInt32 => list_from_array!(UInt32Array),
        DataType::UInt64 => list_from_array!(UInt64Array),
        DataType::Boolean => list_from_array!(BooleanArray),
        DataType::Date32 => {
            date_array_to_py_list(py, downcast::<Date32Array>(column)?.iter().map(Ok))
        }
        DataType::Date64 => {
            let days = downcast::<Date64Array>(column)?.iter().map(|millis| {
                millis
                    .map(|millis| {
                        const MILLIS_PER_DAY: i64 = 86_400_000;
                        if millis % MILLIS_PER_DAY != 0 {
                            return Err(value_error(format!(
                                "Date64 value {millis} is not midnight UTC"
                            )));
                        }
                        i32::try_from(millis / MILLIS_PER_DAY).map_err(|_| {
                            value_error(format!("Date64 day offset out of range: {millis}"))
                        })
                    })
                    .transpose()
            });
            date_array_to_py_list(py, days)
        }
        DataType::Decimal128(_, scale) => {
            decimal_array_to_py_list(py, downcast::<Decimal128Array>(column)?, *scale)
        }
        DataType::Decimal256(_, scale) => {
            decimal_array_to_py_list(py, downcast::<Decimal256Array>(column)?, *scale)
        }
        other => Err(type_error(format!(
            "native Arrow export does not support {other}; use to_pyarrow()"
        ))),
    }
}

fn column_to_pandas<'py>(
    py: Python<'py>,
    column: &ArrayRef,
    dates_as_datetime: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let values = column_to_py_list(py, column)?;
    let nullable = column.null_count() != 0;
    let dtype = match (column.data_type(), nullable) {
        (DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View, _) => "string[python]",
        (DataType::Float32, _) => "float32",
        (DataType::Float64, _) => "float64",
        (DataType::Int8, false) => "int8",
        (DataType::Int8, true) => "Int8",
        (DataType::Int16, false) => "int16",
        (DataType::Int16, true) => "Int16",
        (DataType::Int32, false) => "int32",
        (DataType::Int32, true) => "Int32",
        (DataType::Int64, false) => "int64",
        (DataType::Int64, true) => "Int64",
        (DataType::UInt8, false) => "uint8",
        (DataType::UInt8, true) => "UInt8",
        (DataType::UInt16, false) => "uint16",
        (DataType::UInt16, true) => "UInt16",
        (DataType::UInt32, false) => "uint32",
        (DataType::UInt32, true) => "UInt32",
        (DataType::UInt64, false) => "uint64",
        (DataType::UInt64, true) => "UInt64",
        (DataType::Boolean, false) => "bool",
        (DataType::Boolean, true) => "boolean",
        (DataType::Date32 | DataType::Date64, _) if dates_as_datetime => "datetime64[us]",
        _ => "object",
    };

    if nullable && matches!(column.data_type(), DataType::Float32 | DataType::Float64) {
        let data = py
            .import("numpy")?
            .call_method1("asarray", (values, dtype))?;
        let mask = PyArray1::from_iter(py, (0..column.len()).map(|row| column.is_null(row)));
        let floats = py
            .import("pandas")?
            .getattr("arrays")?
            .call_method1("FloatingArray", (data, mask))?;
        // A separate null mask keeps a present NaN distinct from an Arrow null.
        return pandas_series(py)?.call1((floats,));
    }
    let kwargs = PyDict::new(py);
    kwargs.set_item("dtype", dtype)?;
    pandas_series(py)?.call((values,), Some(&kwargs))
}

fn require_unique_columns(batch: &RecordBatch) -> PyResult<()> {
    let schema = batch.schema();
    let mut seen = HashSet::with_capacity(schema.fields().len());
    for field in schema.fields() {
        if !seen.insert(field.name()) {
            return Err(value_error(format!(
                "native Arrow export requires unique column names; repeated {:?}",
                field.name()
            )));
        }
    }
    Ok(())
}

/// Convert an Arrow [`RecordBatch`] into a `pandas.DataFrame` without requiring `pyarrow`.
pub(crate) fn record_batch_to_pandas<'py>(
    py: Python<'py>,
    batch: &RecordBatch,
    dates_as_datetime: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let data = PyDict::new(py);
    if batch.num_columns() == 0 {
        let kwargs = PyDict::new(py);
        kwargs.set_item(
            "index",
            py.import("pandas")?
                .call_method1("RangeIndex", (batch.num_rows(),))?,
        )?;
        return pandas_dataframe(py)?.call((data,), Some(&kwargs));
    }
    for (position, column) in batch.columns().iter().enumerate() {
        data.set_item(position, column_to_pandas(py, column, dates_as_datetime)?)?;
    }
    let frame = pandas_dataframe(py)?.call1((data,))?;
    let schema = batch.schema();
    let names = PyList::new(py, schema.fields().iter().map(|field| field.name()))?;
    let kwargs = PyDict::new(py);
    kwargs.set_item("dtype", "object")?;
    let columns = py
        .import("pandas")?
        .call_method("Index", (names,), Some(&kwargs))?;
    frame.setattr("columns", columns)?;
    Ok(frame)
}

/// Convert an Arrow [`RecordBatch`] into a column-oriented `dict[str, list[Any]]`.
pub(crate) fn record_batch_to_py_dict<'py>(
    py: Python<'py>,
    batch: &RecordBatch,
) -> PyResult<Bound<'py, PyDict>> {
    require_unique_columns(batch)?;
    let out = PyDict::new(py);
    let schema = batch.schema();
    for (field, col) in schema.fields().iter().zip(batch.columns()) {
        out.set_item(field.name(), column_to_py_list(py, col)?)?;
    }
    Ok(out)
}

/// Convert an Arrow [`RecordBatch`] into a row-oriented `list[dict[str, Any]]`.
pub(crate) fn record_batch_to_py_records<'py>(
    py: Python<'py>,
    batch: &RecordBatch,
) -> PyResult<Bound<'py, PyList>> {
    require_unique_columns(batch)?;
    let num_rows = batch.num_rows();
    let schema = batch.schema();
    let py_keys: Vec<Bound<'py, PyString>> = schema
        .fields()
        .iter()
        .map(|f| PyString::new(py, f.name()))
        .collect();
    let py_cols: Vec<Bound<'py, PyList>> = batch
        .columns()
        .iter()
        .map(|col| column_to_py_list(py, col))
        .collect::<PyResult<_>>()?;

    let mut rows = Vec::with_capacity(num_rows);
    for row_idx in 0..num_rows {
        let row = PyDict::new(py);
        for (key, col_list) in py_keys.iter().zip(py_cols.iter()) {
            row.set_item(key, col_list.get_item(row_idx)?)?;
        }
        rows.push(row);
    }
    PyList::new(py, rows)
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            other => out.push(other),
        }
    }
    out
}

/// Render an Arrow [`RecordBatch`] as an HTML table preview with zero Python dependencies.
pub(crate) fn record_batch_to_html(batch: &RecordBatch) -> String {
    let schema = batch.schema();
    let options = FormatOptions::default().with_null("None");
    let formatters: Vec<_> = batch
        .columns()
        .iter()
        .map(|column| ArrayFormatter::try_new(column.as_ref(), &options).ok())
        .collect();
    let num_rows = batch.num_rows();
    let num_cols = batch.num_columns();

    let mut html = String::from("<div>\n<table>\n<thead>\n<tr>");
    for field in schema.fields() {
        let _ = write!(html, "<th>{}</th>", escape_html(field.name()));
    }
    html.push_str("</tr>\n</thead>\n<tbody>\n");

    let push_row = |buf: &mut String, row: usize| {
        buf.push_str("<tr>");
        for (column, formatter) in batch.columns().iter().zip(&formatters) {
            let text = match formatter {
                Some(formatter) => formatter.value(row).to_string(),
                None => format!("<{}>", column.data_type()),
            };
            let _ = write!(buf, "<td>{}</td>", escape_html(&text));
        }
        buf.push_str("</tr>\n");
    };

    if num_rows > 25 {
        for row in 0..10 {
            push_row(&mut html, row);
        }
        html.push_str("<tr>");
        for _ in 0..num_cols {
            html.push_str("<td>...</td>");
        }
        html.push_str("</tr>\n");
        for row in (num_rows - 10)..num_rows {
            push_row(&mut html, row);
        }
    } else {
        for row in 0..num_rows {
            push_row(&mut html, row);
        }
    }

    let _ = write!(
        html,
        "</tbody>\n</table>\n<p>{num_rows} rows &times; {num_cols} columns</p>\n</div>"
    );
    html
}
