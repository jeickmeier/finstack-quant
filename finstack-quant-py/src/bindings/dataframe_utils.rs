//! Shared DataFrame, Series, matrix, and Arrow PyCapsule extraction helpers.
//!
//! Lazily detects loaded host libraries via `sys.modules` so callers using only
//! plain Python / pandas never pay to import `polars` or `pyarrow`.

use finstack_quant_core::dates::Date;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use indexmap::IndexMap;
use numpy::{
    PyArrayDescrMethods, PyReadonlyArray1, PyReadonlyArray2, PyUntypedArray, PyUntypedArrayMethods,
};
use pyo3::buffer::PyBuffer;
use pyo3::prelude::*;
use pyo3::types::{
    PyBool, PyByteArray, PyBytes, PyComplex, PyDict, PyFloat, PyInt, PySlice, PyString,
};

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::dates_from_py;
use crate::errors::{core_to_py, type_error, value_error};

/// Decomposed dated panel: chronological dates, column-major values, and labels.
pub(crate) struct DataFramePanel {
    /// Chronological observation dates.
    pub(crate) dates: Vec<Date>,
    /// `columns[series_idx][row_idx]`.
    pub(crate) columns: Vec<Vec<f64>>,
    /// Series column names in declaration order.
    pub(crate) ticker_names: Vec<String>,
}

fn sys_module_get<'py>(py: Python<'py>, name: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
    let module = py
        .import("sys")?
        .getattr("modules")?
        .call_method1("get", (name,))?;
    Ok((!module.is_none()).then_some(module))
}

/// Look up `polars` in `sys.modules` without importing it.
fn polars_module<'py>(py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
    sys_module_get(py, "polars")
}

/// Return the loaded `polars` module or import it when already committed to a Polars path.
pub(crate) fn require_polars_module<'py>(py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
    match polars_module(py)? {
        Some(pl) => Ok(pl),
        None => Ok(py.import("polars")?.into_any()),
    }
}

/// Look up `pandas` in `sys.modules` without importing it.
fn pandas_module<'py>(py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
    sys_module_get(py, "pandas")
}

/// Return true if `obj` is a `polars.DataFrame`.
pub(crate) fn is_polars_dataframe(obj: &Bound<'_, PyAny>) -> PyResult<bool> {
    let Some(pl) = polars_module(obj.py())? else {
        return Ok(false);
    };
    obj.is_instance(&pl.getattr("DataFrame")?)
}

/// Return true if `obj` is a `polars.Series`.
pub(crate) fn is_polars_series(obj: &Bound<'_, PyAny>) -> PyResult<bool> {
    let Some(pl) = polars_module(obj.py())? else {
        return Ok(false);
    };
    obj.is_instance(&pl.getattr("Series")?)
}

/// Return true if `obj` is a `pandas.DataFrame`.
pub(crate) fn is_pandas_dataframe(obj: &Bound<'_, PyAny>) -> PyResult<bool> {
    let Some(pd) = pandas_module(obj.py())? else {
        return Ok(false);
    };
    obj.is_instance(&pd.getattr("DataFrame")?)
}

/// Return true if `obj` is a `pandas.Series`.
pub(crate) fn is_pandas_series(obj: &Bound<'_, PyAny>) -> PyResult<bool> {
    let Some(pd) = pandas_module(obj.py())? else {
        return Ok(false);
    };
    obj.is_instance(&pd.getattr("Series")?)
}

/// Return true for Arrow C-stream producers (`pyarrow.Table`, `ArrowTable`, DuckDB relations)
/// that are neither pandas nor Polars objects.
pub(crate) fn has_arrow_c_stream(obj: &Bound<'_, PyAny>) -> PyResult<bool> {
    if is_polars_dataframe(obj)?
        || is_polars_series(obj)?
        || is_pandas_dataframe(obj)?
        || is_pandas_series(obj)?
    {
        return Ok(false);
    }
    obj.hasattr("__arrow_c_stream__")
}

/// Return true for a `pandas.DataFrame`, `polars.DataFrame`, or Arrow C-stream table.
pub(crate) fn is_dataframe_like(obj: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(is_polars_dataframe(obj)? || is_pandas_dataframe(obj)? || has_arrow_c_stream(obj)?)
}

/// Treat `None`, `float::NAN`, `pd.NA`, `pd.NaT`, `np.datetime64('NaT')`, and `np.ma.masked` as missing.
pub(crate) fn is_missing_cell(obj: &Bound<'_, PyAny>) -> PyResult<bool> {
    if obj.is_none() {
        return Ok(true);
    }
    let ty = obj.get_type();
    let name = ty.name()?;
    if name == "NAType" || name == "NaTType" || name == "MaskedConstant" {
        return Ok(true);
    }
    if let Ok(untyped) = obj.cast::<PyUntypedArray>()
        && untyped.ndim() == 0
        && let Some(mask) = obj.getattr_opt("mask")?
        && mask.call_method0("any")?.is_truthy()?
    {
        return Ok(true);
    }
    if obj.extract::<f64>().is_ok_and(f64::is_nan) {
        return Ok(true);
    }
    if name == "datetime64" {
        return Ok(obj.str()? == "NaT");
    }
    Ok(false)
}

/// Materialize an Arrow C-stream producer (or return an existing `pyarrow.Table`) as a `pyarrow.Table`.
fn arrow_to_pyarrow_table<'py>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let arrow = py.import("pyarrow")?;
    if obj.is_instance(&arrow.getattr("Table")?)? {
        return Ok(obj.clone());
    }
    arrow.call_method1("table", (obj,))
}

/// Materialize a C-stream input once before inspecting its columns and values.
/// Pandas and Polars inputs retain their own table and index conventions.
pub(crate) fn materialize_arrow_input<'py>(obj: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    if has_arrow_c_stream(obj)? {
        arrow_to_pyarrow_table(obj.py(), obj)
    } else {
        Ok(obj.clone())
    }
}

/// Convert a pandas `DataFrame`, Polars `DataFrame`, or Arrow table to a Python list of row dicts.
pub(crate) fn table_to_py_records<'py>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    if obj.is_instance_of::<PyArrowTable>() {
        return obj.call_method0("to_records").map(Some);
    }
    if is_polars_dataframe(obj)? {
        return obj.call_method0("to_dicts").map(Some);
    }
    if is_pandas_dataframe(obj)? {
        return obj.call_method1("to_dict", ("records",)).map(Some);
    }
    if has_arrow_c_stream(obj)? {
        let tbl = arrow_to_pyarrow_table(py, obj)?;
        return tbl.call_method0("to_pylist").map(Some);
    }
    Ok(None)
}

/// Extract string column labels from a pandas `DataFrame`.
fn pandas_column_names(df: &Bound<'_, PyAny>, context: &str) -> PyResult<Vec<String>> {
    let cols_list = df.getattr("columns")?.call_method0("tolist")?;
    cols_list.extract().map_err(|_| {
        type_error(format!(
            "{context} requires string column labels; the DataFrame \
             columns are not all str — rename them, e.g. df.columns = df.columns.astype(str)"
        ))
    })
}

/// Return column names of a pandas, Polars, or already materialized Arrow table.
pub(crate) fn table_column_names(obj: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    if is_polars_dataframe(obj)? {
        return obj.getattr("columns")?.extract();
    }
    if has_arrow_c_stream(obj)? {
        if obj.is_instance_of::<PyArrowTable>() {
            return obj.call_method0("column_names")?.extract();
        }
        return obj.getattr("column_names")?.extract();
    }
    pandas_column_names(obj, "DataFrame")
}

/// Return the row and column names of a pandas, Polars, or already materialized
/// Arrow table as text, or `None` when `obj` is not a table.
///
/// Only pandas names its rows. The rows of the others get their positions,
/// which is also how pandas names an axis by default.
pub(crate) fn table_axis_labels(
    obj: &Bound<'_, PyAny>,
) -> PyResult<Option<(Vec<String>, Vec<String>)>> {
    if is_pandas_dataframe(obj)? {
        let names = |axis: &str| -> PyResult<Vec<String>> {
            obj.getattr(axis)?
                .call_method0("tolist")?
                .try_iter()?
                .map(|name| name?.str()?.extract())
                .collect()
        };
        return Ok(Some((names("index")?, names("columns")?)));
    }
    if !is_dataframe_like(obj)? {
        return Ok(None);
    }
    let columns = table_column_names(obj)?;
    let rows = (0..columns.len()).map(|i| i.to_string()).collect();
    Ok(Some((rows, columns)))
}

/// Return one named column of a pandas, Polars, or already materialized PyArrow table.
/// Returns `None` when the column is absent.
pub(crate) fn table_column_to_pylist<'py>(
    obj: &Bound<'py, PyAny>,
    col: &str,
) -> PyResult<Option<Vec<Bound<'py, PyAny>>>> {
    if is_polars_dataframe(obj)? {
        let cols: Vec<String> = obj.getattr("columns")?.extract()?;
        if !cols.iter().any(|c| c == col) {
            return Ok(None);
        }
        return obj
            .get_item(col)?
            .call_method0("to_list")?
            .extract()
            .map(Some);
    }
    if has_arrow_c_stream(obj)? {
        let cols: Vec<String> = obj.getattr("column_names")?.extract()?;
        if !cols.iter().any(|c| c == col) {
            return Ok(None);
        }
        return obj
            .call_method1("column", (col,))?
            .call_method0("to_pylist")?
            .extract()
            .map(Some);
    }
    let cols = obj.getattr("columns")?;
    if !cols.contains(col)? {
        return Ok(None);
    }
    obj.get_item(col)?
        .call_method0("tolist")?
        .extract()
        .map(Some)
}

/// Build a [`TableEnvelope`] from the named columns of a pandas `DataFrame`,
/// a Polars `DataFrame` or an Arrow table.
///
/// A name the table does not hold is skipped, so the consumer reports a
/// column it needs and cannot find in its own words. A column of numbers
/// becomes a `Float64` column, with an integer read as a float and a missing
/// cell as NaN. A column of text becomes a `NullableString` column, with a
/// missing cell as null. A column of anything else is a `TypeError` naming
/// it.
pub(crate) fn table_envelope_from_columns(
    table: &Bound<'_, PyAny>,
    names: &[&str],
) -> PyResult<TableEnvelope> {
    let table = materialize_arrow_input(table)?;
    if !is_dataframe_like(&table)? {
        return Err(type_error(
            "expected a pandas DataFrame, a Polars DataFrame or an Arrow table",
        ));
    }
    let present = table_column_names(&table)?;
    let mut columns = Vec::with_capacity(names.len());
    for name in names {
        if !present.iter().any(|column| column == name) {
            continue;
        }
        let text = if has_numeric_dtype(&table, name)? {
            None
        } else {
            text_cells(&table, name)?
        };
        let data = match text {
            Some(cells) => TableColumnData::NullableString(cells),
            None => TableColumnData::Float64(extract_numeric_table_column(&table, name)?),
        };
        columns.push(TableColumn::new(*name, data));
    }
    TableEnvelope::new(columns, IndexMap::new()).map_err(core_to_py)
}

/// Whether the declared type of a column of a materialized table is real
/// numeric: floating, integer or, in Arrow, decimal.
fn has_numeric_dtype(table: &Bound<'_, PyAny>, name: &str) -> PyResult<bool> {
    if is_polars_dataframe(table)? {
        return table
            .get_item(name)?
            .getattr("dtype")?
            .call_method0("is_numeric")?
            .extract();
    }
    if is_pandas_dataframe(table)? {
        let kind: String = table
            .get_item(name)?
            .getattr("dtype")?
            .getattr("kind")?
            .extract()?;
        return Ok(matches!(kind.as_str(), "f" | "i" | "u"));
    }
    let types = table.py().import("pyarrow")?.getattr("types")?;
    let dtype = table.call_method1("column", (name,))?.getattr("type")?;
    for check in ["is_floating", "is_integer", "is_decimal"] {
        if types.call_method1(check, (&dtype,))?.extract()? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The cells of a column as text, a missing cell as `None`; or `None` when a
/// present cell is not a string.
fn text_cells(table: &Bound<'_, PyAny>, name: &str) -> PyResult<Option<Vec<Option<String>>>> {
    let cells = match arrow_string_cells(table, name)? {
        Some(cells) => cells,
        None => match table_column_to_pylist(table, name)? {
            Some(cells) => cells,
            None => return Ok(None),
        },
    };
    let mut text = Vec::with_capacity(cells.len());
    for cell in &cells {
        if let Ok(value) = cell.cast::<PyString>() {
            text.push(Some(value.to_str()?.to_owned()));
        } else if is_missing_cell(cell)? {
            text.push(None);
        } else {
            return Ok(None);
        }
    }
    Ok(Some(text))
}

/// The cells of a string column of a materialized Arrow table, a null as
/// `None`; or `None` when the table is not Arrow or the column's type is not
/// one of Arrow's three string types.
///
/// NumPy builds the list of cells from the column in one call, several times
/// faster than Arrow's own conversion to Python objects. A dictionary column
/// does not convert that way and takes the general path.
fn arrow_string_cells<'py>(
    table: &Bound<'py, PyAny>,
    name: &str,
) -> PyResult<Option<Vec<Bound<'py, PyAny>>>> {
    if is_polars_dataframe(table)? || is_pandas_dataframe(table)? {
        return Ok(None);
    }
    let py = table.py();
    let types = py.import("pyarrow")?.getattr("types")?;
    let column = table.call_method1("column", (name,))?;
    let dtype = column.getattr("type")?;
    let mut is_string = false;
    for check in ["is_string", "is_large_string", "is_string_view"] {
        is_string = is_string || types.call_method1(check, (&dtype,))?.extract()?;
    }
    if !is_string {
        return Ok(None);
    }
    let kwargs = PyDict::new(py);
    kwargs.set_item("zero_copy_only", false)?;
    column
        .call_method("to_numpy", (), Some(&kwargs))?
        .call_method0("tolist")?
        .extract()
        .map(Some)
}

/// A square matrix and its axis labels, preserving the supplied axis order.
pub(crate) struct LabeledSquareMatrix {
    pub(crate) row_labels: Vec<String>,
    pub(crate) column_labels: Vec<String>,
    pub(crate) data: Vec<f64>,
}

/// Read labeled square matrices from pandas, Polars, or a materialized Arrow stream.
///
/// Pandas supplies row labels through its index. A Polars or Arrow table can
/// supply them in a leading labels column, or use its column labels for both axes.
pub(crate) fn extract_labeled_square_dataframe(
    frame: &Bound<'_, PyAny>,
) -> PyResult<LabeledSquareMatrix> {
    if is_pandas_dataframe(frame)? {
        let row_labels: Vec<String> = frame.getattr("index")?.call_method0("tolist")?.extract()?;
        let column_labels = frame
            .getattr("columns")?
            .call_method0("tolist")?
            .extract()?;
        let data = crate::bindings::matrix_input::extract_square_matrix(
            frame.py(),
            frame,
            row_labels.len(),
            "data",
        )?;
        return Ok(LabeledSquareMatrix {
            row_labels,
            column_labels,
            data,
        });
    }
    let polars = is_polars_dataframe(frame)?;
    if !polars && !has_arrow_c_stream(frame)? {
        return Err(type_error(
            "df must be a pandas DataFrame, Polars DataFrame, or Arrow table",
        ));
    }
    let table = materialize_arrow_input(frame)?;
    let columns = table_column_names(&table)?;
    let nrows: usize = table
        .getattr(if polars { "height" } else { "num_rows" })?
        .extract()?;
    let (row_labels, column_labels) = if columns.is_empty() || columns.len() == nrows {
        (columns.clone(), columns)
    } else if columns.len().checked_sub(1) == Some(nrows) {
        let mut columns = columns.into_iter();
        let label_column = columns
            .next()
            .ok_or_else(|| value_error("a labeled matrix needs one row-label column"))?;
        let labels = table_column_to_pylist(&table, &label_column)?
            .ok_or_else(|| {
                crate::errors::key_error(format!("missing row labels column {label_column:?}"))
            })?
            .into_iter()
            .map(|value| value.str()?.extract::<String>())
            .collect::<PyResult<_>>()?;
        (labels, columns.collect())
    } else {
        return Err(value_error(format!(
            "expected square (n x n) or labeled (n x (n + 1)) DataFrame, got ({nrows} x {})",
            columns.len()
        )));
    };
    let data =
        transpose_cols_to_row_major(&extract_dataframe_columns_f64(&table, &column_labels)?).0;
    Ok(LabeledSquareMatrix {
        row_labels,
        column_labels,
        data,
    })
}

/// Check for a mapping without classifying ordinary sequences as mappings.
pub(crate) fn is_mapping(obj: &Bound<'_, PyAny>) -> PyResult<bool> {
    static MAPPING: pyo3::sync::PyOnceLock<Py<PyAny>> = pyo3::sync::PyOnceLock::new();
    let py = obj.py();
    let mapping = MAPPING.get_or_try_init(py, || -> PyResult<_> {
        Ok(py.import("collections.abc")?.getattr("Mapping")?.unbind())
    })?;
    obj.is_instance(mapping.bind(py))
}

/// Boolean scalars cannot stand in for numeric observations or counts.
pub(crate) fn is_bool_scalar(obj: &Bound<'_, PyAny>) -> bool {
    obj.is_instance_of::<PyBool>()
        || obj
            .get_type()
            .name()
            .is_ok_and(|name| name == "bool" || name == "bool_")
}

/// Keep PyO3's integer range and index-protocol checks, excluding Boolean counts.
pub(crate) fn integer<'a, 'py, T: FromPyObject<'a, 'py>>(
    obj: &'a Bound<'py, PyAny>,
) -> PyResult<T> {
    if is_bool_scalar(obj) {
        return Err(type_error("expected an integer, not bool"));
    }
    obj.extract::<T>().map_err(Into::into)
}

pub(crate) fn optional_integer<'a, 'py, T: FromPyObject<'a, 'py>>(
    obj: &'a Bound<'py, PyAny>,
) -> PyResult<Option<T>> {
    (!obj.is_none()).then(|| integer(obj)).transpose()
}

/// Read an exact integer before choosing its storage width or converting to Decimal.
/// The caller handles Boolean values before entering this path.
pub(crate) fn index_integer<'py>(obj: &Bound<'py, PyAny>) -> PyResult<Option<Bound<'py, PyInt>>> {
    static INDEX: pyo3::sync::PyOnceLock<Py<PyAny>> = pyo3::sync::PyOnceLock::new();
    if let Ok(integer) = obj.cast::<PyInt>() {
        return Ok(Some(integer.clone()));
    }
    if obj.is_instance_of::<PyFloat>() || !obj.get_type().hasattr("__index__")? {
        return Ok(None);
    }
    // operator.index validates the protocol even for non-native integer scalars.
    let index = INDEX.import(obj.py(), "operator", "index")?;
    Ok(Some(index.call1((obj,))?.cast_into()?))
}

pub(crate) fn is_text_or_bytes(obj: &Bound<'_, PyAny>) -> bool {
    obj.is_instance_of::<PyString>()
        || obj.is_instance_of::<PyBytes>()
        || obj.is_instance_of::<PyByteArray>()
}

/// Reject NumPy masked arrays with any active mask entry before buffer access or casting.
pub(crate) fn reject_active_mask(obj: &Bound<'_, PyAny>, label: &str) -> PyResult<()> {
    if obj.is_instance_of::<PyUntypedArray>()
        && let Some(mask) = obj.getattr_opt("mask")?
        && mask.call_method0("any")?.is_truthy()?
    {
        return Err(value_error(format!(
            "{label} contains masked observations. Resolve missing values explicitly."
        )));
    }
    Ok(())
}

/// Read a real numeric scalar without Python's implicit Boolean coercion.
pub(crate) fn extract_real_f64(obj: &Bound<'_, PyAny>, label: &str) -> PyResult<f64> {
    if obj.is_instance_of::<PyFloat>() {
        return obj.extract();
    }
    reject_active_mask(obj, label)?;
    if is_bool_scalar(obj) {
        return Err(type_error(format!("{label} must be numeric, not bool")));
    }
    // Money converts through `float()`, which would drop its currency.
    if is_text_or_bytes(obj)
        || obj.is_instance_of::<crate::bindings::core::money::PyMoney>()
        || obj.is_instance_of::<PyComplex>()
        || obj.get_type().name().is_ok_and(|name| {
            matches!(
                name.to_str(),
                Ok("complex64" | "complex128" | "complex256" | "clongdouble")
            )
        })
    {
        return Err(type_error(format!("{label} must be real numeric")));
    }
    obj.extract::<f64>().map_err(|err| {
        if err.is_instance_of::<pyo3::exceptions::PyTypeError>(obj.py()) {
            type_error(format!("{label} must contain numeric values"))
        } else {
            err
        }
    })
}

/// PyO3 scalar converter. PyO3 attaches the argument name to conversion errors.
pub(crate) fn real(obj: &Bound<'_, PyAny>) -> PyResult<f64> {
    extract_real_f64(obj, "value")
}

pub(crate) fn optional_real(obj: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    (!obj.is_none()).then(|| real(obj)).transpose()
}

/// PyO3 vector converter with the scalar rules of [`real`] for every element.
pub(crate) fn reals(obj: &Bound<'_, PyAny>) -> PyResult<Vec<f64>> {
    extract_f64_vec(obj, "values")
}

/// Get a sequence iterator without silently iterating text or mapping keys.
pub(crate) fn observation_iter<'py>(
    obj: &Bound<'py, PyAny>,
    error: &str,
) -> PyResult<Bound<'py, pyo3::types::PyIterator>> {
    if is_text_or_bytes(obj) || is_mapping(obj)? {
        return Err(type_error(error.to_owned()));
    }
    obj.try_iter().map_err(|err| {
        if err.is_instance_of::<pyo3::exceptions::PyTypeError>(obj.py()) {
            type_error(error.to_owned())
        } else {
            err
        }
    })
}

/// Pull a numeric pandas Series into a float vector, preserving missing values.
fn extract_float64_column(series: &Bound<'_, PyAny>, col_label: &str) -> PyResult<Vec<f64>> {
    let dtype = series.getattr("dtype")?;
    let kind: String = dtype.getattr("kind")?.extract()?;
    if kind == "O"
        && !matches!(
            dtype.getattr("name")?.extract::<String>()?.as_str(),
            "str" | "string"
        )
    {
        // Object columns may hold actual Decimal and missing values. Inspect
        // their cells rather than letting NumPy parse numeric text for us.
        return series
            .call_method0("tolist")?
            .try_iter()?
            .map(|item| {
                let item = item?;
                if is_missing_cell(&item)? {
                    Ok(f64::NAN)
                } else {
                    extract_real_f64(&item, col_label)
                }
            })
            .collect();
    }
    if !matches!(kind.as_str(), "f" | "i" | "u") {
        return Err(type_error(format!(
            "Column {col_label:?} has non-numeric or boolean dtype {dtype}; expected numeric values"
        )));
    }
    let py = series.py();
    let kwargs = PyDict::new(py);
    kwargs.set_item("dtype", "float64")?;
    kwargs.set_item("copy", false)?;
    let array = match series.call_method("to_numpy", (), Some(&kwargs)) {
        Ok(arr) => arr,
        Err(first_err) => {
            let na_kwargs = PyDict::new(py);
            na_kwargs.set_item("dtype", "float64")?;
            na_kwargs.set_item("na_value", f64::NAN)?;
            series
                .call_method("to_numpy", (), Some(&na_kwargs))
                .map_err(|_| {
                    type_error(format!(
                        "Column {col_label:?} could not be converted to a float64 NumPy array: {first_err}"
                    ))
                })?
        }
    };
    let buffer = PyBuffer::<f64>::get(&array).map_err(|err| {
        value_error(format!(
            "Column {col_label:?} did not expose a contiguous float64 buffer: {err}"
        ))
    })?;
    buffer.to_vec(py).map_err(|err| {
        value_error(format!(
            "Column {col_label:?} could not be read as float64 buffer: {err}"
        ))
    })
}

/// Extract a numeric Polars `Series` as `Vec<f64>`, converting `null` to `NaN`.
fn extract_polars_float64_column(series: &Bound<'_, PyAny>, col_label: &str) -> PyResult<Vec<f64>> {
    let py = series.py();
    let pl = require_polars_module(py)?;
    let dtype = series.getattr("dtype")?;
    let is_numeric: bool = dtype.call_method0("is_numeric")?.extract()?;
    let is_null: bool = dtype.eq(pl.getattr("Null")?)?;
    if !is_numeric && !is_null {
        return Err(type_error(format!(
            "Column {col_label:?} has non-numeric Polars dtype {dtype}; expected numeric values"
        )));
    }
    let float_dtype = pl.getattr("Float64")?;
    let float_series = series
        .call_method1("cast", (float_dtype,))
        .map_err(|err| {
            type_error(format!(
                "Column {col_label:?} could not be converted to Polars Float64: {err}"
            ))
        })?
        .call_method1("fill_null", (f64::NAN,))?;
    let array = float_series.call_method0("to_numpy")?;
    let buffer = PyBuffer::<f64>::get(&array).map_err(|err| {
        value_error(format!(
            "Column {col_label:?} did not expose a float64 buffer: {err}"
        ))
    })?;
    buffer.to_vec(py).map_err(|err| {
        value_error(format!(
            "Column {col_label:?} could not be read as float64 buffer: {err}"
        ))
    })
}

fn extract_arrow_float64_column(
    pa_types: &Bound<'_, PyAny>,
    float64_ty: &Bound<'_, PyAny>,
    col: &Bound<'_, PyAny>,
    col_label: &str,
) -> PyResult<Vec<f64>> {
    let dtype = col.getattr("type")?;
    let is_float: bool = pa_types.call_method1("is_floating", (&dtype,))?.extract()?;
    let is_int: bool = pa_types.call_method1("is_integer", (&dtype,))?.extract()?;
    let is_null: bool = pa_types.call_method1("is_null", (&dtype,))?.extract()?;
    let is_decimal: bool = pa_types.call_method1("is_decimal", (&dtype,))?.extract()?;
    if !is_float && !is_int && !is_null && !is_decimal {
        return Err(type_error(format!(
            "Column {col_label:?} has non-numeric Arrow type {dtype}; expected numeric values"
        )));
    }
    // One buffer for the column, as the Polars path reads one: a null
    // becomes NaN in Arrow and the chunks are joined by NumPy, so no Python
    // object is made per cell.
    let py = col.py();
    let kwargs = PyDict::new(py);
    kwargs.set_item("zero_copy_only", false)?;
    let array = col
        .call_method1("cast", (float64_ty,))?
        .call_method1("fill_null", (f64::NAN,))?
        .call_method("to_numpy", (), Some(&kwargs))?;
    let buffer = PyBuffer::<f64>::get(&array).map_err(|err| {
        value_error(format!(
            "Column {col_label:?} did not expose a float64 buffer: {err}"
        ))
    })?;
    buffer.to_vec(py).map_err(|err| {
        value_error(format!(
            "Column {col_label:?} could not be read as float64 buffer: {err}"
        ))
    })
}

/// Read a pandas Series as index labels paired with numeric values in row order.
///
/// The index converter decides what labels are meaningful. Pass a DataFrame
/// value column as a Series to keep its row labels.
pub(crate) fn extract_indexed_table_rows<'py, T>(
    series: &Bound<'py, PyAny>,
    label: &str,
    extract_index: impl Fn(&Bound<'py, PyAny>) -> PyResult<T>,
) -> PyResult<Vec<(T, f64)>> {
    let index: Vec<Bound<'py, PyAny>> =
        series.getattr("index")?.call_method0("tolist")?.extract()?;
    let values = extract_float64_column(series, label)?;
    index
        .iter()
        .zip(values)
        .map(|(key, value)| Ok((extract_index(key)?, value)))
        .collect()
}

/// Read a named numeric column from a materialized table.
pub(crate) fn extract_numeric_table_column(
    table: &Bound<'_, PyAny>,
    name: &str,
) -> PyResult<Vec<f64>> {
    if is_polars_dataframe(table)? || is_pandas_dataframe(table)? {
        return extract_f64_vec(&table.get_item(name)?, name);
    }
    let pa = table.py().import("pyarrow")?;
    extract_arrow_float64_column(
        &pa.getattr("types")?,
        &pa.call_method0("float64")?,
        &table.call_method1("column", (name,))?,
        name,
    )
}

/// Copy named numeric columns from a Polars frame or a materialized Arrow table.
fn extract_dataframe_columns_f64(
    table: &Bound<'_, PyAny>,
    names: &[String],
) -> PyResult<Vec<Vec<f64>>> {
    if is_polars_dataframe(table)? {
        return names
            .iter()
            .map(|name| extract_polars_float64_column(&table.get_item(name)?, name))
            .collect();
    }
    let pa = table.py().import("pyarrow")?;
    let pa_types = pa.getattr("types")?;
    let float64_ty = pa.getattr("float64")?.call0()?;
    names
        .iter()
        .map(|name| {
            extract_arrow_float64_column(
                &pa_types,
                &float64_ty,
                &table.call_method1("column", (name,))?,
                name,
            )
        })
        .collect()
}

/// Extract a 1-D float vector from a sequence, NumPy array, pandas `Series`, or Polars `Series`.
pub(crate) fn extract_f64_vec(obj: &Bound<'_, PyAny>, label: &str) -> PyResult<Vec<f64>> {
    if is_polars_series(obj)? {
        return extract_polars_float64_column(obj, label);
    }
    if is_dataframe_like(obj)? {
        return Err(type_error(format!(
            "{label} must be a sequence of floats, a NumPy array, a pandas Series, or a Polars Series"
        )));
    }
    if is_pandas_series(obj)? {
        return extract_float64_column(obj, label);
    }
    if let Ok(untyped) = obj.cast::<PyUntypedArray>() {
        reject_active_mask(obj, label)?;
        let kind = untyped.dtype().kind();
        if !matches!(kind, b'f' | b'i' | b'u') {
            return Err(type_error(format!(
                "{label} must have a real numeric dtype, not bool or non-numeric"
            )));
        }
        if untyped.ndim() != 1 {
            return Err(type_error(format!(
                "{label} must be a 1-D sequence, got {}-D array",
                untyped.ndim()
            )));
        }
        if let Ok(array) = obj.extract::<PyReadonlyArray1<'_, f64>>() {
            return Ok(array.as_array().iter().copied().collect());
        }
        let casted = obj.call_method1("astype", ("float64",))?;
        let array = casted.extract::<PyReadonlyArray1<'_, f64>>()?;
        return Ok(array.as_array().iter().copied().collect());
    }
    observation_iter(
        obj,
        &format!("{label} must be a sequence of floats, a NumPy array, a pandas Series, or a Polars Series"),
    )?
    .map(|item| extract_real_f64(&item?, label))
    .collect()
}

/// Read nested rows, preserving variable row lengths for domain shape validation.
pub(crate) fn extract_numeric_rows(obj: &Bound<'_, PyAny>, label: &str) -> PyResult<Vec<Vec<f64>>> {
    observation_iter(obj, &format!("{label} must be a sequence of numeric rows"))?
        .map(|row| extract_f64_vec(&row?, label))
        .collect()
}

pub(crate) enum NumericSequence {
    Flat(Vec<f64>),
    Rows(Vec<Vec<f64>>),
}

/// Read either a vector or nested rows from a non-table value.
pub(crate) fn extract_numeric_sequence(
    obj: &Bound<'_, PyAny>,
    label: &str,
) -> PyResult<NumericSequence> {
    if obj.is_instance_of::<PyUntypedArray>() || is_pandas_series(obj)? || is_polars_series(obj)? {
        return extract_f64_vec(obj, label).map(NumericSequence::Flat);
    }
    let mut items = observation_iter(obj, &format!("{label} must be a numeric sequence"))?;
    let Some(first) = items.next().transpose()? else {
        return Ok(NumericSequence::Flat(Vec::new()));
    };
    let nested = !is_text_or_bytes(&first) && !is_mapping(&first)? && first.try_iter().is_ok();
    let items = std::iter::once(Ok(first)).chain(items);
    if nested {
        items
            .map(|item| extract_f64_vec(&item?, label))
            .collect::<PyResult<_>>()
            .map(NumericSequence::Rows)
    } else {
        items
            .map(|item| extract_real_f64(&item?, label))
            .collect::<PyResult<_>>()
            .map(NumericSequence::Flat)
    }
}

/// Extract a 1-D optional-float vector (`None`, `pd.NA`, Polars `null`, masked cells, and `NaN` -> `None`).
pub(crate) fn extract_opt_f64_vec(
    obj: &Bound<'_, PyAny>,
    label: &str,
) -> PyResult<Vec<Option<f64>>> {
    if is_polars_series(obj)? || is_pandas_series(obj)? {
        return Ok(extract_f64_vec(obj, label)?
            .into_iter()
            .map(|v| (!v.is_nan()).then_some(v))
            .collect());
    }
    if let Ok(untyped) = obj.cast::<PyUntypedArray>() {
        let kind = untyped.dtype().kind();
        if !matches!(kind, b'f' | b'i' | b'u') {
            return Err(type_error(format!(
                "{label} must have a real numeric dtype, not bool or non-numeric"
            )));
        }
        if untyped.ndim() != 1 {
            return Err(type_error(format!(
                "{label} must be a 1-D sequence, got {}-D array",
                untyped.ndim()
            )));
        }
        if let Some(mask_obj) = obj.getattr_opt("mask")? {
            let data_obj = obj.getattr("data")?;
            let data: Vec<f64> = if let Ok(array) = data_obj.extract::<PyReadonlyArray1<'_, f64>>()
            {
                array.as_array().iter().copied().collect()
            } else {
                let casted = data_obj.call_method1("astype", ("float64",))?;
                let array = casted.extract::<PyReadonlyArray1<'_, f64>>()?;
                array.as_array().iter().copied().collect()
            };
            if is_bool_scalar(&mask_obj) {
                if mask_obj.is_truthy()? {
                    return Ok(vec![None; data.len()]);
                }
                return Ok(data
                    .into_iter()
                    .map(|v| (!v.is_nan()).then_some(v))
                    .collect());
            }
            let mask_array = mask_obj.extract::<PyReadonlyArray1<'_, bool>>()?;
            return Ok(data
                .into_iter()
                .zip(mask_array.as_array().iter().copied())
                .map(|(v, masked)| (!masked && !v.is_nan()).then_some(v))
                .collect());
        }
        return Ok(extract_f64_vec(obj, label)?
            .into_iter()
            .map(|v| (!v.is_nan()).then_some(v))
            .collect());
    }
    if is_dataframe_like(obj)? {
        return Err(type_error(format!(
            "{label} must be a 1-D sequence, NumPy array, pandas Series, or Polars Series"
        )));
    }
    observation_iter(
        obj,
        &format!("{label} must be a 1-D sequence of optional floats"),
    )?
    .map(|item| {
        let item = item?;
        if is_missing_cell(&item)? {
            return Ok(None);
        }
        extract_real_f64(&item, label).map(Some)
    })
    .collect()
}

fn transpose_cols_to_row_major(cols: &[Vec<f64>]) -> (Vec<f64>, usize, usize) {
    let ncols = cols.len();
    let nrows = cols.first().map_or(0, Vec::len);
    let mut out = Vec::with_capacity(nrows * ncols);
    for r in 0..nrows {
        for col in cols {
            out.push(col[r]);
        }
    }
    (out, nrows, ncols)
}

/// Extract a 2-D numeric `(row_major_flat, nrows, ncols)` from a DataFrame, Arrow table, or ndarray.
pub(crate) fn extract_2d_f64(
    obj: &Bound<'_, PyAny>,
    label: &str,
) -> PyResult<Option<(Vec<f64>, usize, usize)>> {
    let py = obj.py();
    if is_pandas_dataframe(obj)? {
        let nrows: usize = obj.getattr("shape")?.get_item(0)?.extract()?;
        let col_objs: Vec<Bound<'_, PyAny>> =
            obj.getattr("columns")?.call_method0("tolist")?.extract()?;
        if col_objs.is_empty() {
            return Ok(Some((Vec::new(), nrows, 0)));
        }
        let iloc = obj.getattr("iloc")?;
        let all_rows = PySlice::full(py);
        let mut cols = Vec::with_capacity(col_objs.len());
        for (i, col_obj) in col_objs.iter().enumerate() {
            let label = col_obj.str()?.extract::<String>()?;
            let series = iloc.get_item((&all_rows, i))?;
            cols.push(extract_float64_column(&series, &label)?);
        }
        return Ok(Some(transpose_cols_to_row_major(&cols)));
    }
    if is_polars_dataframe(obj)? || has_arrow_c_stream(obj)? {
        let table = materialize_arrow_input(obj)?;
        let columns = extract_dataframe_columns_f64(&table, &table_column_names(&table)?)?;
        return Ok(Some(transpose_cols_to_row_major(&columns)));
    }
    if let Ok(untyped) = obj.cast::<PyUntypedArray>() {
        reject_active_mask(obj, label)?;
        let kind = untyped.dtype().kind();
        if !matches!(kind, b'f' | b'i' | b'u') {
            return Err(type_error(format!(
                "{label} elements must have a real numeric dtype, not bool or non-numeric"
            )));
        }
        if untyped.ndim() != 2 {
            return Err(value_error(
                "expected a rectangular nested list or 2-D array",
            ));
        }
        if let Ok(array) = obj.extract::<PyReadonlyArray2<'_, f64>>() {
            let shape = array.shape();
            return Ok(Some((numpy_row_major(&array), shape[0], shape[1])));
        }
        let casted = obj.call_method1("astype", ("float64",))?;
        let array = casted.extract::<PyReadonlyArray2<'_, f64>>()?;
        let shape = array.shape();
        return Ok(Some((numpy_row_major(&array), shape[0], shape[1])));
    }
    Ok(None)
}

/// Copy a NumPy matrix into logical C/row-major order.
fn numpy_row_major(array: &PyReadonlyArray2<'_, f64>) -> Vec<f64> {
    if array.is_c_contiguous()
        && let Ok(slice) = array.as_slice()
    {
        return slice.to_vec();
    }
    array.as_array().iter().copied().collect()
}

/// Resolve an explicit pandas date column index, rejecting missing or duplicate names.
fn resolve_pandas_date_col_idx(col_names: &[String], date_col: &str) -> PyResult<usize> {
    let mut matches = col_names
        .iter()
        .enumerate()
        .filter_map(|(idx, col)| (col == date_col).then_some(idx));
    let Some(first) = matches.next() else {
        return Err(crate::errors::key_error(format!(
            "date_col {date_col:?} not found in DataFrame columns"
        )));
    };
    if matches.next().is_some() {
        return Err(value_error(format!(
            "duplicate date_col {date_col:?} in DataFrame columns"
        )));
    }
    Ok(first)
}

/// Return true only for `pl.Date` or `pl.Datetime` (excluding `Time`/`Duration`).
fn is_polars_date_dtype(pl: &Bound<'_, PyAny>, dtype: &Bound<'_, PyAny>) -> PyResult<bool> {
    let pl_date = pl.getattr("Date")?;
    let pl_datetime = pl.getattr("Datetime")?;
    Ok(dtype.eq(&pl_date)? || dtype.is_instance(&pl_datetime)? || dtype.eq(&pl_datetime)?)
}

const POLARS_MISSING_DATE: &str =
    "Polars DataFrame has no Date or Datetime column; pass date_col=... to specify the date column";
const ARROW_MISSING_DATE: &str =
    "Arrow table has no Date or Timestamp column; pass date_col=... to specify the date column";

fn select_named_date_col(
    column_names: &[String],
    date_col: Option<&str>,
    mut is_date: impl FnMut(&str) -> PyResult<bool>,
    table_description: &str,
) -> PyResult<Option<String>> {
    if let Some(name) = date_col {
        if column_names.iter().any(|col| col == name) {
            return Ok(Some(name.to_owned()));
        }
        return Err(crate::errors::key_error(format!(
            "date_col {name:?} not found in DataFrame columns"
        )));
    }
    let mut matches = Vec::new();
    for name in column_names {
        if is_date(name)? {
            matches.push(name.as_str());
        }
    }
    match matches.as_slice() {
        [single] => Ok(Some((*single).to_owned())),
        [] => Ok(None),
        _ => Err(value_error(format!(
            "{table_description} ({}); keep only the observation date column and numeric series columns",
            matches.join(", ")
        ))),
    }
}

pub(crate) fn select_polars_date_col(
    pl: &Bound<'_, PyAny>,
    df: &Bound<'_, PyAny>,
    column_names: &[String],
    date_col: Option<&str>,
) -> PyResult<Option<String>> {
    select_named_date_col(
        column_names,
        date_col,
        |name| is_polars_date_dtype(pl, &df.get_item(name)?.getattr("dtype")?),
        "Polars DataFrame has multiple Date/Datetime columns",
    )
}

pub(crate) fn select_arrow_date_col(
    pa_types: &Bound<'_, PyAny>,
    table: &Bound<'_, PyAny>,
    column_names: &[String],
    date_col: Option<&str>,
) -> PyResult<Option<String>> {
    select_named_date_col(
        column_names,
        date_col,
        |name| {
            let dtype = table.call_method1("column", (name,))?.getattr("type")?;
            let date: bool = pa_types.call_method1("is_date", (&dtype,))?.extract()?;
            let timestamp: bool = pa_types
                .call_method1("is_timestamp", (&dtype,))?
                .extract()?;
            Ok(date || timestamp)
        },
        "Arrow table has multiple Date/Timestamp columns",
    )
}

/// Require distinct labels before mapping values by column name.
pub(crate) fn reject_duplicate_panel_columns(names: &[String], message: &str) -> PyResult<()> {
    let mut unique = std::collections::HashSet::with_capacity(names.len());
    if names.iter().any(|name| !unique.insert(name)) {
        return Err(value_error(message.to_owned()));
    }
    Ok(())
}

fn extract_pandas_panel(df: &Bound<'_, PyAny>, date_col: Option<&str>) -> PyResult<DataFramePanel> {
    let py = df.py();
    let col_names = pandas_column_names(df, "DataFrame panel")?;
    let iloc = df.getattr("iloc")?;
    let all_rows = PySlice::full(py);

    let (dates_list, date_idx) = if let Some(name) = date_col {
        let idx = resolve_pandas_date_col_idx(&col_names, name)?;
        let series = iloc.get_item((&all_rows, idx))?;
        (series.call_method0("tolist")?, Some(idx))
    } else {
        (df.getattr("index")?.call_method0("tolist")?, None)
    };

    let dates_py: Vec<Bound<'_, PyAny>> = dates_list.extract()?;
    let dates = dates_from_py(&dates_py)?;

    let mut ticker_names = Vec::with_capacity(col_names.len());
    let mut columns = Vec::with_capacity(col_names.len());
    for (i, col) in col_names.iter().enumerate() {
        if date_idx == Some(i) {
            continue;
        }
        let series = iloc.get_item((&all_rows, i))?;
        ticker_names.push(col.clone());
        columns.push(extract_float64_column(&series, col)?);
    }

    Ok(DataFramePanel {
        dates,
        columns,
        ticker_names,
    })
}

/// Read a dated numeric panel from a Polars frame or materialized Arrow table.
///
/// Returns `None` when there is no explicitly requested or inferable date column.
pub(crate) fn extract_optional_dated_panel(
    table: &Bound<'_, PyAny>,
    date_col: Option<&str>,
) -> PyResult<Option<DataFramePanel>> {
    let py = table.py();
    let mut names = table_column_names(table)?;
    reject_duplicate_panel_columns(&names, "DataFrame panel contains duplicate value columns")?;
    let date = if is_polars_dataframe(table)? {
        select_polars_date_col(&require_polars_module(py)?, table, &names, date_col)?
    } else {
        let pa_types = py.import("pyarrow")?.getattr("types")?;
        select_arrow_date_col(&pa_types, table, &names, date_col)?
    };
    let Some(date) = date else {
        return Ok(None);
    };
    let dates = table_column_to_pylist(table, &date)?
        .ok_or_else(|| crate::errors::key_error(format!("missing date column {date:?}")))?;
    let dates = dates_from_py(&dates)?;
    names.retain(|name| name != &date);
    let columns = extract_dataframe_columns_f64(table, &names)?;
    Ok(Some(DataFramePanel {
        dates,
        columns,
        ticker_names: names,
    }))
}

fn series_to_frame<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let name = value.getattr("name")?;
    let label: String = if name.is_none() {
        "asset".to_owned()
    } else {
        name.str()?.extract()?
    };
    value.call_method1("to_frame", (label,))
}

/// Extract dates, column-major numeric series, and labels from pandas, Polars, or Arrow tables.
pub(crate) fn extract_dataframe_panel(
    frame: &Bound<'_, PyAny>,
    date_col: Option<&str>,
    error_message: &str,
) -> PyResult<DataFramePanel> {
    if is_polars_dataframe(frame)? {
        return extract_optional_dated_panel(frame, date_col)?
            .ok_or_else(|| value_error(POLARS_MISSING_DATE));
    }
    if is_polars_series(frame)? {
        return Err(type_error(
            "Expected a pandas DataFrame/Series, Polars DataFrame, or Arrow table; a Polars Series has no date index — wrap it in a polars.DataFrame with a date column",
        ));
    }
    if has_arrow_c_stream(frame)? {
        let table = arrow_to_pyarrow_table(frame.py(), frame)?;
        return extract_optional_dated_panel(&table, date_col)?
            .ok_or_else(|| value_error(ARROW_MISSING_DATE));
    }
    if is_pandas_series(frame)? {
        if date_col.is_some() {
            return Err(value_error(
                "date_col cannot be used with a pandas Series; a Series always uses its index for dates",
            ));
        }
        let promoted = series_to_frame(frame)?;
        return extract_pandas_panel(&promoted, None);
    }
    if is_pandas_dataframe(frame)? {
        return extract_pandas_panel(frame, date_col);
    }
    Err(type_error(error_message.to_owned()))
}

enum SelectedPanelSource {
    Polars {
        value_cols: Vec<String>,
    },
    Arrow {
        table: Py<PyAny>,
        value_cols: Vec<String>,
    },
    Pandas,
}

/// Extract selected row indices from a dated numeric panel (pandas, Polars, or Arrow)
/// without importing optional libraries eagerly and without converting unselected rows.
pub(crate) fn extract_selected_dated_panel(
    df: &Bound<'_, PyAny>,
    date_col: Option<&str>,
    error_message: &str,
    select_rows: impl FnOnce(Vec<Date>) -> PyResult<Vec<usize>>,
) -> PyResult<Vec<Vec<f64>>> {
    let py = df.py();
    let (labels, source): (Vec<Bound<'_, PyAny>>, SelectedPanelSource) =
        if is_polars_dataframe(df)? || has_arrow_c_stream(df)? {
            let is_polars = is_polars_dataframe(df)?;
            let table = if is_polars {
                df.clone()
            } else {
                arrow_to_pyarrow_table(py, df)?
            };
            let mut value_cols = table_column_names(&table)?;
            reject_duplicate_panel_columns(
                &value_cols,
                "DataFrame panel contains duplicate value columns",
            )?;
            let date_name = if is_polars {
                select_polars_date_col(&require_polars_module(py)?, &table, &value_cols, date_col)?
                    .ok_or_else(|| value_error(POLARS_MISSING_DATE))?
            } else {
                let pa_types = py.import("pyarrow")?.getattr("types")?;
                select_arrow_date_col(&pa_types, &table, &value_cols, date_col)?
                    .ok_or_else(|| value_error(ARROW_MISSING_DATE))?
            };
            let labels = table_column_to_pylist(&table, &date_name)?.ok_or_else(|| {
                crate::errors::key_error(format!("missing date column {date_name:?}"))
            })?;
            value_cols.retain(|name| name != &date_name);
            let source = if is_polars {
                SelectedPanelSource::Polars { value_cols }
            } else {
                SelectedPanelSource::Arrow {
                    table: table.unbind(),
                    value_cols,
                }
            };
            (labels, source)
        } else if is_pandas_dataframe(df)? {
            let labels = if let Some(name) = date_col {
                let col_names = pandas_column_names(df, "DataFrame panel")?;
                let date_idx = resolve_pandas_date_col_idx(&col_names, name)?;
                df.getattr("iloc")?
                    .get_item((PySlice::full(py), date_idx))?
                    .call_method0("tolist")?
                    .extract()?
            } else {
                df.getattr("index")?.call_method0("tolist")?.extract()?
            };
            (labels, SelectedPanelSource::Pandas)
        } else {
            return Err(type_error(error_message.to_owned()));
        };

    let dates = dates_from_py(&labels)?;
    let positions = select_rows(dates)?;

    match source {
        SelectedPanelSource::Polars { value_cols } => {
            if value_cols.is_empty() {
                return Ok(Vec::new());
            }
            let taken = df
                .call_method1("select", (&value_cols,))?
                .get_item(&positions)?;
            extract_dataframe_columns_f64(&taken, &value_cols)
        }
        SelectedPanelSource::Arrow { table, value_cols } => {
            if value_cols.is_empty() {
                return Ok(Vec::new());
            }
            let taken = table.bind(py).call_method1("take", (positions,))?;
            extract_dataframe_columns_f64(&taken, &value_cols)
        }
        SelectedPanelSource::Pandas => {
            let selected = df.getattr("iloc")?.get_item(positions)?;
            Ok(extract_pandas_panel(&selected, date_col)?.columns)
        }
    }
}

/// Row-keyed table extracted from a pandas DataFrame, Polars DataFrame, or Arrow table.
pub(crate) struct KeyedTableRows<'py> {
    /// Non-key column labels in declaration order.
    pub(crate) columns: Vec<String>,
    /// `(row_key, cells_aligned_with_columns)` for every row.
    pub(crate) rows: Vec<(String, Vec<Bound<'py, PyAny>>)>,
}

/// Extract row keys and per-column cells from a pandas DataFrame, Polars DataFrame,
/// or Arrow table without importing `pyarrow` for native [`PyArrowTable`] inputs.
pub(crate) fn extract_keyed_table_rows<'py>(
    df: &Bound<'py, PyAny>,
    explicit_id_col: Option<&str>,
    preferred_id_cols: &[&str],
    prefer_named_id_over_pandas_index: bool,
    context: &str,
) -> PyResult<KeyedTableRows<'py>> {
    let py = df.py();
    if is_polars_dataframe(df)? || has_arrow_c_stream(df)? {
        let table = if df.is_instance_of::<PyArrowTable>() {
            df.clone()
        } else {
            materialize_arrow_input(df)?
        };
        let cols = table_column_names(&table)?;
        if cols.is_empty() {
            return Err(value_error(format!("{context}: DataFrame has no columns")));
        }
        let id_col = match explicit_id_col {
            Some(c) => {
                if !cols.iter().any(|name| name == c) {
                    return Err(crate::errors::key_error(format!(
                        "{context}: column {c:?} not found in DataFrame"
                    )));
                }
                c.to_owned()
            }
            None => cols
                .iter()
                .find(|c| preferred_id_cols.contains(&c.as_str()))
                .cloned()
                .unwrap_or_else(|| cols[0].clone()),
        };
        let value_cols: Vec<String> = cols.into_iter().filter(|c| c != &id_col).collect();
        let records = table_to_py_records(py, &table)?
            .ok_or_else(|| value_error(format!("{context}: expected table records")))?;
        let raw_rows: Vec<Bound<'py, PyDict>> = records.extract()?;
        let mut rows = Vec::with_capacity(raw_rows.len());
        for row in raw_rows {
            let key = row
                .get_item(&id_col)?
                .filter(|v| !v.is_none())
                .ok_or_else(|| {
                    value_error(format!("{context}: row is missing key column {id_col:?}"))
                })?
                .str()?
                .extract::<String>()?;
            let mut cells = Vec::with_capacity(value_cols.len());
            for col in &value_cols {
                let cell = row
                    .get_item(col)?
                    .unwrap_or_else(|| py.None().into_bound(py));
                cells.push(cell);
            }
            rows.push((key, cells));
        }
        return Ok(KeyedTableRows {
            columns: value_cols,
            rows,
        });
    }

    let frame = match explicit_id_col {
        Some(col) => df.call_method1("set_index", (col,))?,
        None if prefer_named_id_over_pandas_index => {
            let cols: Vec<String> = df
                .getattr("columns")?
                .try_iter()?
                .map(|c| Ok(c?.str()?.to_string()))
                .collect::<PyResult<_>>()?;
            if let Some(found) = cols
                .iter()
                .find(|c| preferred_id_cols.contains(&c.as_str()))
            {
                df.call_method1("set_index", (found.as_str(),))?
            } else {
                df.clone()
            }
        }
        None => df.clone(),
    };
    let columns: Vec<String> = frame
        .getattr("columns")?
        .try_iter()?
        .map(|col| Ok(col?.str()?.to_string()))
        .collect::<PyResult<_>>()?;
    let index: Vec<Bound<'py, PyAny>> =
        frame.getattr("index")?.call_method0("tolist")?.extract()?;
    let iloc = frame.getattr("iloc")?;
    let all_rows = PySlice::full(py);
    let mut col_lists: Vec<Vec<Bound<'py, PyAny>>> = Vec::with_capacity(columns.len());
    for i in 0..columns.len() {
        col_lists.push(
            iloc.get_item((&all_rows, i))?
                .call_method0("tolist")?
                .extract()?,
        );
    }
    let mut rows = Vec::with_capacity(index.len());
    for (row_idx, key_obj) in index.into_iter().enumerate() {
        if key_obj.is_none() {
            return Err(value_error(format!("{context}: row is missing key label")));
        }
        let key = key_obj.str()?.extract::<String>()?;
        let cells = col_lists
            .iter()
            .map(|col| col[row_idx].clone())
            .collect::<Vec<_>>();
        rows.push((key, cells));
    }
    Ok(KeyedTableRows { columns, rows })
}
