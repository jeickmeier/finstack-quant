//! Shared Rust-to-Arrow table builders and Arrow-to-Python converters.
//!
//! Keeps Arrow `RecordBatch` construction and zero-dependency pandas / dict /
//! HTML rendering in one module so individual binding domains stay small and
//! free of per-crate DataFrame boilerplate.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;

use arrow::array::{
    Array, ArrayRef, BooleanArray, Date32Array, Date64Array, Decimal128Array, Decimal256Array,
    Float32Array, Float64Array, Int8Array, Int16Array, Int32Array, Int64Array, LargeStringArray,
    PrimitiveArray, StringArray, StringViewArray, UInt8Array, UInt16Array, UInt32Array,
    UInt64Array,
};
use arrow::datatypes::{DataType, DecimalType, Field, Schema};
use arrow::record_batch::{RecordBatch, RecordBatchOptions};
use arrow::util::display::{ArrayFormatter, FormatOptions};
use numpy::PyArray1;
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyList, PyString};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::errors::value_error;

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

/// Builder constructing an Arrow [`PyArrowTable`] from typed Rust columns.
///
/// Validates consistent column lengths on every appended column and preserves
/// column declaration order and nullability in the resulting Arrow schema.
pub(crate) struct TableBuilder {
    fields: Vec<Field>,
    arrays: Vec<ArrayRef>,
    row_count: Option<usize>,
    metadata: HashMap<String, String>,
}

impl TableBuilder {
    /// Create an empty builder with no columns.
    pub(crate) fn new() -> Self {
        Self {
            fields: Vec::new(),
            arrays: Vec::new(),
            row_count: None,
            metadata: HashMap::new(),
        }
    }

    fn push_column(
        &mut self,
        name: &str,
        data_type: DataType,
        nullable: bool,
        array: ArrayRef,
    ) -> PyResult<()> {
        let len = array.len();
        match self.row_count {
            Some(expected) if expected != len => {
                return Err(value_error(format!(
                    "column '{name}' length {len} does not match expected row count {expected}"
                )));
            }
            None => self.row_count = Some(len),
            Some(_) => {}
        }
        self.fields.push(Field::new(name, data_type, nullable));
        self.arrays.push(array);
        Ok(())
    }

    /// Append a non-nullable UTF-8 string column.
    pub(crate) fn utf8(mut self, name: &str, values: Vec<String>) -> PyResult<Self> {
        let array: ArrayRef = Arc::new(StringArray::from(values));
        self.push_column(name, DataType::Utf8, false, array)?;
        Ok(self)
    }

    /// Append a nullable UTF-8 string column.
    pub(crate) fn nullable_utf8(
        mut self,
        name: &str,
        values: Vec<Option<String>>,
    ) -> PyResult<Self> {
        let array: ArrayRef = Arc::new(StringArray::from(values));
        self.push_column(name, DataType::Utf8, true, array)?;
        Ok(self)
    }

    /// Append a non-nullable `Float64` column.
    pub(crate) fn f64(mut self, name: &str, values: Vec<f64>) -> PyResult<Self> {
        let array: ArrayRef = Arc::new(Float64Array::from(values));
        self.push_column(name, DataType::Float64, false, array)?;
        Ok(self)
    }

    /// Append a nullable `Float64` column.
    pub(crate) fn nullable_f64(mut self, name: &str, values: Vec<Option<f64>>) -> PyResult<Self> {
        let array: ArrayRef = Arc::new(Float64Array::from(values));
        self.push_column(name, DataType::Float64, true, array)?;
        Ok(self)
    }

    /// Append a non-nullable `Int64` column.
    pub(crate) fn i64(mut self, name: &str, values: Vec<i64>) -> PyResult<Self> {
        let array: ArrayRef = Arc::new(Int64Array::from(values));
        self.push_column(name, DataType::Int64, false, array)?;
        Ok(self)
    }

    /// Append a nullable `Int64` column.
    pub(crate) fn nullable_i64(mut self, name: &str, values: Vec<Option<i64>>) -> PyResult<Self> {
        let array: ArrayRef = Arc::new(Int64Array::from(values));
        self.push_column(name, DataType::Int64, true, array)?;
        Ok(self)
    }

    /// Append a nullable `UInt32` column.
    pub(crate) fn nullable_u32(mut self, name: &str, values: Vec<Option<u32>>) -> PyResult<Self> {
        let array: ArrayRef = Arc::new(UInt32Array::from(values));
        self.push_column(name, DataType::UInt32, true, array)?;
        Ok(self)
    }

    /// Append a non-nullable `Boolean` column.
    pub(crate) fn bool(mut self, name: &str, values: Vec<bool>) -> PyResult<Self> {
        let array: ArrayRef = Arc::new(BooleanArray::from(values));
        self.push_column(name, DataType::Boolean, false, array)?;
        Ok(self)
    }

    /// Append a nullable `Boolean` column.
    pub(crate) fn nullable_bool(mut self, name: &str, values: Vec<Option<bool>>) -> PyResult<Self> {
        let array: ArrayRef = Arc::new(BooleanArray::from(values));
        self.push_column(name, DataType::Boolean, true, array)?;
        Ok(self)
    }

    /// Append a non-nullable `Date32` column from Rust dates.
    pub(crate) fn date(
        mut self,
        name: &str,
        dates: &[finstack_quant_core::dates::Date],
    ) -> PyResult<Self> {
        let days: Vec<i32> = dates
            .iter()
            .map(|d| d.to_julian_day() - UNIX_EPOCH_JULIAN_DAY)
            .collect();
        let array: ArrayRef = Arc::new(Date32Array::from(days));
        self.push_column(name, DataType::Date32, false, array)?;
        Ok(self)
    }

    /// Append a nullable `Date32` column from optional Rust dates.
    pub(crate) fn nullable_date(
        mut self,
        name: &str,
        dates: &[Option<finstack_quant_core::dates::Date>],
    ) -> PyResult<Self> {
        let days: Vec<Option<i32>> = dates
            .iter()
            .map(|opt| opt.map(|d| d.to_julian_day() - UNIX_EPOCH_JULIAN_DAY))
            .collect();
        let array: ArrayRef = Arc::new(Date32Array::from(days));
        self.push_column(name, DataType::Date32, true, array)?;
        Ok(self)
    }

    /// Finalize the columns into a [`PyArrowTable`].
    pub(crate) fn build(self) -> PyResult<PyArrowTable> {
        let schema = Arc::new(Schema::new_with_metadata(self.fields, self.metadata));
        let options = RecordBatchOptions::new().with_row_count(Some(self.row_count.unwrap_or(0)));
        let batch = RecordBatch::try_new_with_options(schema, self.arrays, &options)
            .map_err(|e| value_error(format!("Arrow record batch build failed: {e}")))?;
        Ok(PyArrowTable::from_record_batch(batch))
    }
}

#[derive(Clone, Copy)]
enum SerdeColumnKind {
    Utf8,
    Float64,
    Int64,
    UInt32,
    Boolean,
}

fn parse_serde_column_kind(dtype: &str) -> PyResult<SerdeColumnKind> {
    match dtype {
        "str" | "string" => Ok(SerdeColumnKind::Utf8),
        "float64" | "Float64" => Ok(SerdeColumnKind::Float64),
        "int64" | "Int64" => Ok(SerdeColumnKind::Int64),
        "uint32" | "UInt32" => Ok(SerdeColumnKind::UInt32),
        "bool" | "boolean" => Ok(SerdeColumnKind::Boolean),
        other => Err(value_error(format!(
            "unsupported column dtype '{other}' in serde_rows_to_arrow_table"
        ))),
    }
}

fn infer_column_kind(
    maps: &[serde_json::Map<String, serde_json::Value>],
    key: &str,
) -> SerdeColumnKind {
    let mut saw_bool = false;
    let mut saw_int = false;
    let mut saw_float = false;
    let mut saw_other = false;

    for map in maps {
        let Some(val) = map.get(key) else {
            continue;
        };
        match val {
            serde_json::Value::Null => {}
            serde_json::Value::Bool(_) => saw_bool = true,
            serde_json::Value::Number(num) => {
                if num.is_i64() || num.is_u64() {
                    saw_int = true;
                } else {
                    saw_float = true;
                }
            }
            _ => saw_other = true,
        }
    }

    if saw_other {
        SerdeColumnKind::Utf8
    } else if saw_bool && !saw_int && !saw_float {
        SerdeColumnKind::Boolean
    } else if saw_int && !saw_bool && !saw_float {
        SerdeColumnKind::Int64
    } else if !saw_bool && (saw_int || saw_float) {
        SerdeColumnKind::Float64
    } else if !saw_bool && !saw_int && !saw_float {
        // All-null columns stay Float64 to match pandas / numpy numeric expectations.
        SerdeColumnKind::Float64
    } else {
        SerdeColumnKind::Utf8
    }
}

fn push_serde_column(
    builder: TableBuilder,
    maps: &[serde_json::Map<String, serde_json::Value>],
    name: &str,
    kind: SerdeColumnKind,
) -> PyResult<TableBuilder> {
    match kind {
        SerdeColumnKind::Utf8 => {
            let mut vals = Vec::with_capacity(maps.len());
            for map in maps {
                let cell = match map.get(name) {
                    None | Some(serde_json::Value::Null) => None,
                    Some(serde_json::Value::String(s)) => Some(s.clone()),
                    Some(other) => Some(other.to_string()),
                };
                vals.push(cell);
            }
            builder.nullable_utf8(name, vals)
        }
        SerdeColumnKind::Float64 => {
            let mut vals = Vec::with_capacity(maps.len());
            for map in maps {
                let cell = match map.get(name) {
                    None | Some(serde_json::Value::Null) => None,
                    Some(v) => Some(v.as_f64().ok_or_else(|| {
                        value_error(format!("column '{name}' expected float or null, got {v}"))
                    })?),
                };
                vals.push(cell);
            }
            builder.nullable_f64(name, vals)
        }
        SerdeColumnKind::Int64 => {
            let mut vals = Vec::with_capacity(maps.len());
            for map in maps {
                let cell = match map.get(name) {
                    None | Some(serde_json::Value::Null) => None,
                    Some(v) => Some(
                        v.as_i64()
                            .or_else(|| v.as_u64().and_then(|u| i64::try_from(u).ok()))
                            .ok_or_else(|| {
                                value_error(format!(
                                    "column '{name}' expected int64 or null, got {v}"
                                ))
                            })?,
                    ),
                };
                vals.push(cell);
            }
            builder.nullable_i64(name, vals)
        }
        SerdeColumnKind::UInt32 => {
            let mut vals = Vec::with_capacity(maps.len());
            for map in maps {
                let cell = match map.get(name) {
                    None | Some(serde_json::Value::Null) => None,
                    Some(v) => Some(v.as_u64().and_then(|u| u32::try_from(u).ok()).ok_or_else(
                        || value_error(format!("column '{name}' expected uint32 or null, got {v}")),
                    )?),
                };
                vals.push(cell);
            }
            builder.nullable_u32(name, vals)
        }
        SerdeColumnKind::Boolean => {
            let mut vals = Vec::with_capacity(maps.len());
            for map in maps {
                let cell = match map.get(name) {
                    None | Some(serde_json::Value::Null) => None,
                    Some(v) => Some(v.as_bool().ok_or_else(|| {
                        value_error(format!("column '{name}' expected bool or null, got {v}"))
                    })?),
                };
                vals.push(cell);
            }
            builder.nullable_bool(name, vals)
        }
    }
}

/// Build an Arrow [`PyArrowTable`] from serializable row objects and an
/// authoritative column schema, preserving declared column order and empty dtypes.
///
/// Any extra keys emitted by rows that are not listed in `columns` are appended
/// after the declared columns in deterministic first-seen order with inferred
/// Arrow types.
pub(crate) fn serde_rows_to_arrow_table<T: serde::Serialize>(
    rows: &[T],
    columns: &[(&str, &str)],
) -> PyResult<PyArrowTable> {
    let mut maps = Vec::with_capacity(rows.len());
    for row in rows {
        let value = serde_json::to_value(row).map_err(crate::errors::display_to_py)?;
        let serde_json::Value::Object(map) = value else {
            return Err(value_error(
                "serde_rows_to_arrow_table expected each row to serialize as a JSON object",
            ));
        };
        maps.push(map);
    }

    let mut builder = TableBuilder::new();
    let mut seen: HashSet<String> = HashSet::with_capacity(columns.len());
    for &(name, dtype) in columns {
        let kind = parse_serde_column_kind(dtype)?;
        builder = push_serde_column(builder, &maps, name, kind)?;
        seen.insert(name.to_string());
    }

    let mut extra_keys: Vec<String> = Vec::new();
    for map in &maps {
        for key in map.keys() {
            if seen.insert(key.clone()) {
                extra_keys.push(key.clone());
            }
        }
    }
    for key in &extra_keys {
        let kind = infer_column_kind(&maps, key);
        builder = push_serde_column(builder, &maps, key, kind)?;
    }

    builder.build()
}

/// Build a single-row Arrow [`PyArrowTable`] from a serializable object and an
/// authoritative ordered column schema.
pub(crate) fn serde_object_to_single_row_arrow_table<T: serde::Serialize>(
    value: &T,
    columns: &[(&str, &str)],
) -> PyResult<PyArrowTable> {
    serde_rows_to_arrow_table(std::slice::from_ref(value), columns)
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
        other => Err(PyTypeError::new_err(format!(
            "native Arrow export does not support {other}; use to_pyarrow()"
        ))),
    }
}

fn column_to_pandas<'py>(py: Python<'py>, column: &ArrayRef) -> PyResult<Bound<'py, PyAny>> {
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
        data.set_item(position, column_to_pandas(py, column)?)?;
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
