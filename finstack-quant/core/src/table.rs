//! Serializable columnar table envelope for tabular result exports.
//!
//! This module provides a lightweight, serde-friendly alternative to returning
//! a third-party DataFrame type from Rust APIs. Callers can inspect columns
//! directly, serialize them for Python/WASM consumers, or convert them into a
//! host-language table type at the binding layer.
//!
//! To hand an envelope to Apache Arrow consumers, use the supporting
//! `finstack-quant-arrow` crate (`finstack_quant_arrow::to_record_batch`).
//! That crate is export-only and is not re-exported by the umbrella package.

use std::collections::HashSet;
use std::fmt::Display;

use crate::dates::Date;
use crate::{Error, Result};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Serializable columnar table envelope.
///
/// Tables preserve column order and validate that every column has the same row
/// count. Optional metadata can record domain-specific hints such as which
/// column is a metric, what a numeric field represents, or how a host-language
/// binding should interpret the data.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct TableEnvelope {
    /// Number of rows in the table.
    row_count: usize,
    /// Ordered set of columns.
    columns: Vec<TableColumn>,
    /// Table-level metadata for downstream bindings and documentation.
    #[schemars(default)]
    metadata: IndexMap<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TableEnvelopeWire {
    row_count: usize,
    columns: Vec<TableColumn>,
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    metadata: IndexMap<String, serde_json::Value>,
}

impl Serialize for TableEnvelope {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        self.validate().map_err(serde::ser::Error::custom)?;
        let mut state = serializer.serialize_struct(
            "TableEnvelope",
            if self.metadata.is_empty() { 2 } else { 3 },
        )?;
        state.serialize_field("row_count", &self.row_count)?;
        state.serialize_field("columns", &self.columns)?;
        if !self.metadata.is_empty() {
            state.serialize_field("metadata", &self.metadata)?;
        }
        state.end()
    }
}

impl<'de> Deserialize<'de> for TableEnvelope {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let wire = TableEnvelopeWire::deserialize(deserializer)?;
        let table = Self {
            row_count: wire.row_count,
            columns: wire.columns,
            metadata: wire.metadata,
        };
        table.validate().map_err(serde::de::Error::custom)?;
        Ok(table)
    }
}

impl TableEnvelope {
    /// Construct a table from validated columns and metadata.
    ///
    /// # Arguments
    ///
    /// * `columns` - Owned columns in export order, with unique names and
    ///   equal lengths; an empty list gives a zero-row table.
    /// * `metadata` - Owned table-level JSON annotations, preserved in their
    ///   insertion order without changing column values or row counts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if columns have mismatched lengths or if
    /// duplicate column names are provided.
    pub fn new(
        columns: Vec<TableColumn>,
        metadata: IndexMap<String, serde_json::Value>,
    ) -> Result<Self> {
        let row_count = columns.first().map(TableColumn::len).unwrap_or(0);
        let table = Self {
            row_count,
            columns,
            metadata,
        };
        table.validate()?;
        Ok(table)
    }

    /// Validate row counts and unique, nonempty ordered column names.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for inconsistent row counts, empty column
    /// names, or duplicate names. Numeric nonfinite results retain their meaning.
    pub fn validate(&self) -> Result<()> {
        let mut seen = crate::FxHashSet::default();

        for column in &self.columns {
            if column.len() != self.row_count {
                return Err(Error::Validation(format!(
                    "column '{}' has {} rows but expected {}",
                    column.name,
                    column.len(),
                    self.row_count
                )));
            }

            if column.name.trim().is_empty() {
                return Err(Error::Validation("column names must not be blank".into()));
            }
            if !seen.insert(&column.name) {
                return Err(Error::Validation(format!(
                    "duplicate column name '{}'",
                    column.name
                )));
            }
        }

        if self.columns.is_empty() && self.row_count != 0 {
            return Err(Error::Validation(
                "a table without columns must have zero rows".into(),
            ));
        }
        Ok(())
    }

    /// Number of rows shared by all validated columns.
    #[must_use]
    pub fn get_row_count(&self) -> usize {
        self.row_count
    }

    /// Borrow all validated columns in producer order.
    #[must_use]
    pub fn get_columns(&self) -> &[TableColumn] {
        &self.columns
    }

    /// Borrow the producer's table-level annotations.
    #[must_use]
    pub fn get_metadata(&self) -> &IndexMap<String, Value> {
        &self.metadata
    }

    /// Consume the envelope to reuse its columns and annotations.
    /// Rebuild through [Self::new] to validate any changed inputs.
    #[must_use]
    pub fn into_parts(self) -> (Vec<TableColumn>, IndexMap<String, Value>) {
        (self.columns, self.metadata)
    }

    /// Return whether the table has no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.row_count == 0
    }

    /// Look up a column by name.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact, case-sensitive column name to find; returns `None`
    ///   when no column has this name.
    #[must_use]
    pub fn column(&self, name: &str) -> Option<&TableColumn> {
        self.columns.iter().find(|column| column.name == name)
    }

    /// Resolve a required column before reading any cells.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact, case-sensitive name in this envelope.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] naming the missing column.
    pub fn get_required_column(&self, name: &str) -> Result<&TableColumn> {
        self.column(name)
            .ok_or_else(|| Error::Validation(format!("column '{name}' is not in the table")))
    }

    /// Build standard table metadata tagging its `layout` and `source`.
    ///
    /// # Arguments
    ///
    /// * `layout` - Table orientation tag (e.g., `"long"` or `"wide"`).
    /// * `source` - Canonical result source label (e.g., `"statement_result"`).
    #[must_use]
    pub fn metadata_with_layout(layout: &str, source: &str) -> IndexMap<String, serde_json::Value> {
        let mut metadata = IndexMap::new();
        metadata.insert("layout".to_string(), Value::String(layout.to_string()));
        metadata.insert("source".to_string(), Value::String(source.to_string()));
        metadata
    }
}

/// A single named column in a [`TableEnvelope`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TableColumn {
    /// Column name.
    pub name: String,
    /// Column values.
    pub data: TableColumnData,
    /// Optional semantic hint for bindings and consumers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<TableColumnRole>,
    /// Optional per-column metadata.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub metadata: IndexMap<String, serde_json::Value>,
}

/// A borrowed typed column. Checking the storage type does not inspect any
/// cells, so callers can resolve a whole layout before validating rows.
#[derive(Debug)]
pub struct ColumnReader<'a, T> {
    name: &'a str,
    values: ColumnValues<'a, T>,
}

#[derive(Debug)]
enum ColumnValues<'a, T> {
    Plain(&'a [T]),
    Nullable(&'a [Option<T>]),
}

impl<'a, T> ColumnReader<'a, T> {
    /// Borrow the original slice, including any floating-point sentinels.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for nullable storage even if all rows
    /// are present. Use this for layouts that require a non-nullable type.
    pub fn get_plain(&self) -> Result<&'a [T]> {
        match self.values {
            ColumnValues::Plain(values) => Ok(values),
            ColumnValues::Nullable(_) => Err(Error::Validation(format!(
                "column '{}' must be non-nullable",
                self.name
            ))),
        }
    }

    /// Borrow a present value from either storage representation.
    ///
    /// # Arguments
    ///
    /// * `row` - Zero-based row index in the source table.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] with the column and row for a null
    /// cell or an index outside the column.
    pub fn get_required(&self, row: usize) -> Result<&'a T> {
        let outside = || Error::Validation(format!("row {row} is outside column '{}'", self.name));
        match self.values {
            ColumnValues::Plain(values) => values.get(row).ok_or_else(outside),
            ColumnValues::Nullable(values) => values
                .get(row)
                .ok_or_else(outside)?
                .as_ref()
                .ok_or_else(|| {
                    Error::Validation(format!("column '{}' holds a null at row {row}", self.name))
                }),
        }
    }
}

impl ColumnReader<'_, f64> {
    /// Read a required finite number in the column's original units.
    ///
    /// # Arguments
    ///
    /// * `row` - Zero-based row index in the source table.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] naming the column and row if absent,
    /// null, infinite or NaN.
    pub fn get_finite(&self, row: usize) -> Result<f64> {
        let value = *self.get_required(row)?;
        if value.is_finite() {
            Ok(value)
        } else {
            Err(Error::Validation(format!(
                "column '{}' holds the non-finite value {value} at row {row}",
                self.name
            )))
        }
    }
}

impl TableColumn {
    /// Borrow a float64 column, plain or nullable.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for any other type.
    pub fn get_float64(&self) -> Result<ColumnReader<'_, f64>> {
        let values = match &self.data {
            TableColumnData::Float64(values) => ColumnValues::Plain(values),
            TableColumnData::NullableFloat64(values) => ColumnValues::Nullable(values),
            _ => return Err(self.wrong_type("a float64")),
        };
        Ok(ColumnReader {
            name: &self.name,
            values,
        })
    }

    /// Borrow a string column, plain or nullable.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for any other type.
    pub fn get_strings(&self) -> Result<ColumnReader<'_, String>> {
        let values = match &self.data {
            TableColumnData::String(values) => ColumnValues::Plain(values),
            TableColumnData::NullableString(values) => ColumnValues::Nullable(values),
            _ => return Err(self.wrong_type("a string")),
        };
        Ok(ColumnReader {
            name: &self.name,
            values,
        })
    }

    /// Borrow a uint32 column, plain or nullable.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for any other type.
    pub fn get_uint32(&self) -> Result<ColumnReader<'_, u32>> {
        let values = match &self.data {
            TableColumnData::UInt32(values) => ColumnValues::Plain(values),
            TableColumnData::NullableUInt32(values) => ColumnValues::Nullable(values),
            _ => return Err(self.wrong_type("a uint32")),
        };
        Ok(ColumnReader {
            name: &self.name,
            values,
        })
    }

    fn wrong_type(&self, expected: &str) -> Error {
        let name = &self.name;
        let found = match &self.data {
            TableColumnData::String(_) | TableColumnData::NullableString(_) => "string",
            TableColumnData::Float64(_) | TableColumnData::NullableFloat64(_) => "float64",
            TableColumnData::UInt32(_) | TableColumnData::NullableUInt32(_) => "uint32",
            TableColumnData::Int64(_) | TableColumnData::NullableInt64(_) => "int64",
            TableColumnData::Boolean(_) | TableColumnData::NullableBoolean(_) => "boolean",
            TableColumnData::Date(_) | TableColumnData::NullableDate(_) => "date",
        };
        Error::Validation(format!(
            "column '{name}' must be {expected} column, found a {found} column"
        ))
    }

    /// Create a column with no role or metadata.
    ///
    /// # Arguments
    ///
    /// * `name` - Owned or convertible column name used for exact table
    ///   lookup; uniqueness is validated when constructing a table.
    /// * `data` - Owned typed values whose length determines the column's
    ///   row count; nullable variants preserve missing values as `None`.
    #[must_use]
    pub fn new(name: impl Into<String>, data: TableColumnData) -> Self {
        Self {
            name: name.into(),
            data,
            role: None,
            metadata: IndexMap::new(),
        }
    }

    /// Create a nullable string column from optional string-like cells.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact column label for table lookup and export.
    /// * `values` - Ordered `Option<S>` cells where `None` becomes a null cell.
    #[must_use]
    pub fn nullable_string<S: Into<String>>(
        name: impl Into<String>,
        values: impl IntoIterator<Item = Option<S>>,
    ) -> Self {
        let values = values
            .into_iter()
            .map(|value| value.map(Into::into))
            .collect();
        Self::new(name, TableColumnData::NullableString(values))
    }

    /// Create a nullable string column whose cells are all present.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact column label for table lookup and export.
    /// * `values` - Ordered string-like cells stored as present values in a
    ///   [`TableColumnData::NullableString`] column.
    #[must_use]
    pub fn nullable_string_values<S: Into<String>>(
        name: impl Into<String>,
        values: impl IntoIterator<Item = S>,
    ) -> Self {
        let values = values.into_iter().map(|value| Some(value.into())).collect();
        Self::new(name, TableColumnData::NullableString(values))
    }

    /// Create a float column whose cells are all present.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact column label for table lookup and export.
    /// * `values` - Ordered cells stored unchanged in a
    ///   [`TableColumnData::Float64`] column.
    #[must_use]
    pub fn float64(name: impl Into<String>, values: impl IntoIterator<Item = f64>) -> Self {
        Self::new(name, TableColumnData::Float64(values.into_iter().collect()))
    }

    /// Create a nullable float column that treats non-finite observations as missing.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact column label for table lookup and export.
    /// * `values` - Ordered `f64` or `Option<f64>` cells. Missing cells, NaN, and
    ///   either infinity become null. Finite numbers keep their values and units.
    #[must_use]
    pub fn nullable_finite_f64<T: Into<Option<f64>>>(
        name: impl Into<String>,
        values: impl IntoIterator<Item = T>,
    ) -> Self {
        let values = values
            .into_iter()
            .map(|value| value.into().filter(|number| number.is_finite()))
            .collect();
        Self::new(name, TableColumnData::NullableFloat64(values))
    }

    /// Create a non-nullable signed 64-bit column from checked integer values.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact column label for table lookup and conversion errors.
    /// * `values` - Ordered integer cells, each in the signed 64-bit range.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when an integer does not fit in `i64`.
    pub fn try_int64<T: Copy + Display + TryInto<i64>>(
        name: impl Into<String>,
        values: impl IntoIterator<Item = T>,
    ) -> Result<Self> {
        let name = name.into();
        let values = values
            .into_iter()
            .map(|value| checked_integer(&name, value, "int64"))
            .collect::<Result<_>>()?;
        Ok(Self::new(name, TableColumnData::Int64(values)))
    }

    /// Create a nullable signed 64-bit column from checked integer values.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact column label for table lookup and conversion errors.
    /// * `values` - Ordered integers. Each representable value becomes a present
    ///   cell in the nullable column.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when an integer does not fit in `i64`.
    pub fn try_nullable_i64<T: Copy + Display + TryInto<i64>>(
        name: impl Into<String>,
        values: impl IntoIterator<Item = T>,
    ) -> Result<Self> {
        let name = name.into();
        let values = values
            .into_iter()
            .map(|value| checked_integer(&name, value, "int64 or null").map(Some))
            .collect::<Result<_>>()?;
        Ok(Self::new(name, TableColumnData::NullableInt64(values)))
    }

    /// Attach a semantic role to the column.
    ///
    /// # Arguments
    ///
    /// * `role` - Consumer-facing hint describing how to interpret the column;
    ///   replaces an existing role without changing its typed values.
    #[must_use]
    pub fn with_role(mut self, role: TableColumnRole) -> Self {
        self.role = Some(role);
        self
    }

    /// Attach metadata to the column.
    ///
    /// # Arguments
    ///
    /// * `metadata` - Owned JSON annotations replacing the existing metadata
    ///   map; insertion order and typed column values are preserved.
    #[must_use]
    pub fn with_metadata(mut self, metadata: IndexMap<String, serde_json::Value>) -> Self {
        self.metadata = metadata;
        self
    }

    /// Number of rows in the column.
    #[must_use]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Return whether the column has no values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Column storage variants supported by the table envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "type",
    content = "values",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum TableColumnData {
    /// Non-null string column.
    String(Vec<String>),
    /// Nullable string column.
    NullableString(Vec<Option<String>>),
    /// Non-null floating-point column.
    Float64(
        #[serde(with = "crate::wire::non_finite_f64_seq")]
        #[schemars(with = "Vec<crate::wire::NonFiniteF64Wire>")]
        Vec<f64>,
    ),
    /// Nullable floating-point column.
    NullableFloat64(
        #[serde(with = "crate::wire::nullable_non_finite_f64_seq")]
        #[schemars(with = "Vec<Option<crate::wire::NonFiniteF64Wire>>")]
        Vec<Option<f64>>,
    ),
    /// Non-null unsigned 32-bit integer column.
    UInt32(Vec<u32>),
    /// Nullable unsigned 32-bit integer column.
    NullableUInt32(Vec<Option<u32>>),
    /// Non-null signed 64-bit integer column.
    Int64(Vec<i64>),
    /// Nullable signed 64-bit integer column.
    NullableInt64(Vec<Option<i64>>),
    /// Non-null boolean column.
    Boolean(Vec<bool>),
    /// Nullable boolean column. A missing flag is distinct from `false`.
    NullableBoolean(Vec<Option<bool>>),
    /// Non-null civil calendar date column, encoded as ISO dates in JSON.
    Date(
        #[schemars(with = "Vec<crate::wire::DateWire>")]
        #[serde(deserialize_with = "crate::wire::DateWire::deserialize_dates")]
        Vec<Date>,
    ),
    /// Nullable civil calendar date column, with missing dates represented by `None`.
    NullableDate(
        #[schemars(with = "Vec<Option<crate::wire::DateWire>>")]
        #[serde(deserialize_with = "crate::wire::DateWire::nullable_dates")]
        Vec<Option<Date>>,
    ),
}

impl TableColumnData {
    /// Number of rows in the column.
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::String(values) => values.len(),
            Self::NullableString(values) => values.len(),
            Self::Float64(values) => values.len(),
            Self::NullableFloat64(values) => values.len(),
            Self::UInt32(values) => values.len(),
            Self::NullableUInt32(values) => values.len(),
            Self::Int64(values) => values.len(),
            Self::NullableInt64(values) => values.len(),
            Self::Boolean(values) => values.len(),
            Self::NullableBoolean(values) => values.len(),
            Self::Date(values) => values.len(),
            Self::NullableDate(values) => values.len(),
        }
    }

    /// Return whether the column stores no values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Optional semantic hint for a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TableColumnRole {
    /// Row identifier or primary grouping field.
    Dimension,
    /// Ordinal or time-like axis column.
    Index,
    /// Numeric value column.
    Measure,
    /// Auxiliary classification column.
    Attribute,
}

impl TableColumnRole {
    /// Serde / Arrow metadata wire name (`snake_case`).
    ///
    /// Kept in lockstep with `#[serde(rename_all = "snake_case")]` so Arrow
    /// field metadata and JSON serialization share one spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dimension => "dimension",
            Self::Index => "index",
            Self::Measure => "measure",
            Self::Attribute => "attribute",
        }
    }
}

/// Storage kind of a nullable column projected from JSON report rows.
#[derive(Debug, Clone, Copy)]
pub enum JsonColumnKind {
    /// Text, preserving strings and rendering other present values as compact JSON.
    Utf8,
    /// Signed or unsigned JSON numbers converted to double precision.
    Float64,
    /// Integers representable as signed 64-bit values.
    Int64,
    /// True and false.
    Boolean,
}

impl JsonColumnKind {
    /// Project borrowed JSON cells into one nullable column.
    ///
    /// # Arguments
    ///
    /// * `name` - Exact column label, used in table schemas and conversion errors.
    /// * `cells` - Ordered cell values. Absent cells and explicit JSON nulls remain missing.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a non-null cell of the wrong type or
    /// an integer outside the selected column's range.
    pub fn to_column<'a>(
        self,
        name: &str,
        cells: impl IntoIterator<Item = Option<&'a Value>>,
    ) -> Result<TableColumn> {
        let values = cells
            .into_iter()
            .map(|cell| cell.filter(|value| !value.is_null()));
        let data = match self {
            Self::Utf8 => TableColumnData::NullableString(
                values
                    .map(|cell| {
                        cell.map(|value| match value {
                            Value::String(text) => text.clone(),
                            other => other.to_string(),
                        })
                    })
                    .collect(),
            ),
            Self::Float64 => TableColumnData::NullableFloat64(project_cells(
                values,
                name,
                "float",
                Value::as_f64,
            )?),
            Self::Int64 => {
                TableColumnData::NullableInt64(project_cells(values, name, "int64", to_i64)?)
            }
            Self::Boolean => TableColumnData::NullableBoolean(project_cells(
                values,
                name,
                "bool",
                Value::as_bool,
            )?),
        };
        Ok(TableColumn::new(name, data))
    }
}

fn project_cells<'a, T>(
    cells: impl Iterator<Item = Option<&'a Value>>,
    name: &str,
    kind: &str,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<Option<T>>> {
    cells
        .map(|cell| {
            cell.map(|value| {
                read(value).ok_or_else(|| {
                    Error::Validation(format!(
                        "column '{name}' expected {kind} or null, got {value}"
                    ))
                })
            })
            .transpose()
        })
        .collect()
}

fn to_i64(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_u64().and_then(|number| i64::try_from(number).ok()))
}

fn infer_column_kind(rows: &[&Map<String, Value>], name: &str) -> JsonColumnKind {
    let mut saw_bool = false;
    let mut saw_int = false;
    let mut saw_float = false;

    for value in rows.iter().filter_map(|row| row.get(name)) {
        match value {
            Value::Null => {}
            Value::Bool(_) => saw_bool = true,
            Value::Number(number) if number.is_i64() || number.is_u64() => saw_int = true,
            Value::Number(_) => saw_float = true,
            _ => return JsonColumnKind::Utf8,
        }
    }

    match (saw_bool, saw_int, saw_float) {
        (true, false, false) => JsonColumnKind::Boolean,
        (false, true, false) => JsonColumnKind::Int64,
        (false, _, _) => JsonColumnKind::Float64,
        (true, _, _) => JsonColumnKind::Utf8,
    }
}

impl TableEnvelope {
    /// Project JSON rows into ordered nullable columns without re-encoding them.
    ///
    /// # Arguments
    ///
    /// * `rows` - One JSON object per row. Absent or explicit null fields
    ///   become missing values.
    /// * `columns` - Ordered names and storage kinds for declared columns.
    ///   Additional row keys are appended in first-seen order. Additional
    ///   columns infer their type from non-null values and use floating-point
    ///   storage when all their values are null.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a non-object row, incompatible cells,
    /// or invalid column names.
    pub fn from_json_rows(rows: &[Value], columns: &[(&str, JsonColumnKind)]) -> Result<Self> {
        let rows = rows
            .iter()
            .map(|row| {
                row.as_object()
                    .ok_or_else(|| Error::Validation("table rows must be JSON objects".into()))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut seen = HashSet::with_capacity(columns.len());
        let mut projection = columns.to_vec();
        seen.extend(columns.iter().map(|(name, _)| *name));
        for name in rows.iter().flat_map(|row| row.keys()) {
            if seen.insert(name.as_str()) {
                projection.push((name.as_str(), infer_column_kind(&rows, name)));
            }
        }
        let projected = projection
            .into_iter()
            .map(|(name, kind)| kind.to_column(name, rows.iter().map(|row| row.get(name))))
            .collect::<Result<Vec<_>>>()?;
        Self::new(projected, Default::default())
    }
}

fn checked_integer<T: Copy + Display + TryInto<i64>>(
    name: &str,
    value: T,
    expected: &str,
) -> Result<i64> {
    value
        .try_into()
        .map_err(|_| Error::Validation(format!("column '{name}' expected {expected}, got {value}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn typed_columns_check_layout_before_reading_cells() -> Result<()> {
        let table = TableEnvelope::new(
            vec![
                TableColumn::new(
                    "path",
                    TableColumnData::NullableUInt32(vec![Some(7), Some(9)]),
                ),
                TableColumn::nullable_string("group", [Some("A"), None]),
                TableColumn::new("x", TableColumnData::NullableFloat64(vec![None, Some(4.5)])),
            ],
            Default::default(),
        )?;
        assert!(matches!(table.get_required_column("X"),
            Err(Error::Validation(message)) if message == "column 'X' is not in the table"));
        let paths = table.get_required_column("path")?;
        assert!(matches!(paths.get_float64(),
            Err(Error::Validation(message)) if message == "column 'path' must be a float64 column, found a uint32 column"));
        // A strict layout requires plain storage even with no nulls.
        assert!(matches!(paths.get_uint32()?.get_plain(),
            Err(Error::Validation(message)) if message == "column 'path' must be non-nullable"));
        assert_eq!(*paths.get_uint32()?.get_required(1)?, 9);
        let groups = table.get_required_column("group")?.get_strings()?;
        assert_eq!(groups.get_required(0)?, "A");
        assert!(matches!(groups.get_required(1),
            Err(Error::Validation(message)) if message == "column 'group' holds a null at row 1"));
        let x = table.get_required_column("x")?.get_float64()?;
        assert_eq!(x.get_finite(1)?, 4.5);
        assert!(matches!(x.get_finite(0),
            Err(Error::Validation(message)) if message == "column 'x' holds a null at row 0"));
        assert!(matches!(x.get_finite(2),
            Err(Error::Validation(message)) if message == "row 2 is outside column 'x'"));
        Ok(())
    }

    #[test]
    fn typed_float_columns_distinguish_result_sentinels_from_finite_inputs() -> Result<()> {
        let column = TableColumn::float64("value", [1.5, f64::NEG_INFINITY]);
        let values = column.get_float64()?;
        assert_eq!(values.get_plain()?, &[1.5, f64::NEG_INFINITY]);
        assert_eq!(values.get_finite(0)?, 1.5);
        assert!(matches!(values.get_finite(1),
            Err(Error::Validation(message)) if message == "column 'value' holds the non-finite value -inf at row 1"));
        assert!(matches!(values.get_finite(2),
            Err(Error::Validation(message)) if message == "row 2 is outside column 'value'"));
        Ok(())
    }

    #[test]
    fn table_validates_column_lengths() {
        let result = TableEnvelope::new(
            vec![
                TableColumn::new("a", TableColumnData::String(vec!["x".into(), "y".into()])),
                TableColumn::new("b", TableColumnData::Float64(vec![1.0])),
            ],
            Default::default(),
        );

        assert!(result.is_err());
    }

    #[test]
    fn table_rejects_duplicate_column_names() {
        let result = TableEnvelope::new(
            vec![
                TableColumn::new("a", TableColumnData::String(vec!["x".into()])),
                TableColumn::new("a", TableColumnData::Float64(vec![1.0])),
            ],
            Default::default(),
        );

        assert!(result.is_err());
    }

    #[test]
    fn table_round_trips_with_metadata() {
        let column = TableColumn::new(
            "period_id",
            TableColumnData::String(vec!["2025Q1".into(), "2025Q2".into()]),
        )
        .with_role(TableColumnRole::Index);

        let mut metadata = IndexMap::new();
        metadata.insert("orientation".to_string(), json!("long"));

        let table = TableEnvelope::new(vec![column], metadata).expect("valid table");
        let json = serde_json::to_string(&table).expect("serializes");
        let restored: TableEnvelope = serde_json::from_str(&json).expect("deserializes");

        assert_eq!(restored.row_count, 2);
        assert_eq!(restored.metadata.get("orientation"), Some(&json!("long")));
        assert_eq!(restored.column("period_id").map(TableColumn::len), Some(2));
    }

    #[test]
    fn date_and_nullable_flag_columns_round_trip() {
        let date = time::macros::date!(1969 - 12 - 31);
        let table = TableEnvelope::new(
            vec![
                TableColumn::new("date", TableColumnData::Date(vec![date; 2])),
                TableColumn::new(
                    "date_opt",
                    TableColumnData::NullableDate(vec![Some(date), None]),
                ),
                TableColumn::new(
                    "flag_opt",
                    TableColumnData::NullableBoolean(vec![Some(false), None]),
                ),
            ],
            Default::default(),
        )
        .expect("valid table");

        let json = serde_json::to_value(&table).expect("serialize table");
        assert_eq!(
            json["columns"][0]["data"],
            json!({"type": "date", "values": ["1969-12-31", "1969-12-31"]})
        );
        assert_eq!(
            json["columns"][1]["data"],
            json!({"type": "nullable_date", "values": ["1969-12-31", null]})
        );
        assert_eq!(
            json["columns"][2]["data"],
            json!({"type": "nullable_boolean", "values": [false, null]})
        );
        let restored: TableEnvelope = serde_json::from_value(json).expect("restore table");
        assert_eq!(restored, table);
    }

    #[test]
    fn float_results_round_trip_distinct_nonfinite_values() {
        let table = TableEnvelope::new(
            vec![TableColumn::new(
                "risk",
                TableColumnData::Float64(vec![0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY]),
            )],
            Default::default(),
        )
        .expect("table");
        let json = serde_json::to_value(&table).expect("serialize");
        assert_eq!(
            json["columns"][0]["data"]["values"],
            json!([0.0, "nan", "inf", "-inf"])
        );
        let restored: TableEnvelope = serde_json::from_value(json).expect("restore");
        let TableColumnData::Float64(values) = &restored.columns[0].data else {
            panic!("float column");
        };
        assert!(values[1].is_nan());
        assert_eq!(values[2], f64::INFINITY);
        assert_eq!(values[3], f64::NEG_INFINITY);
    }

    #[test]
    fn nullable_float_results_distinguish_missing_from_nonfinite_values() {
        let data = TableColumnData::NullableFloat64(vec![
            None,
            Some(-0.0),
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(f64::NEG_INFINITY),
        ]);
        let json = serde_json::to_value(&data).expect("serialize column");
        assert_eq!(json["values"], json!([null, -0.0, "nan", "inf", "-inf"]));
        let TableColumnData::NullableFloat64(values) =
            serde_json::from_value(json).expect("restore column")
        else {
            panic!("nullable float column");
        };
        assert_eq!(values[0], None);
        assert_eq!(values[1].map(f64::to_bits), Some((-0.0_f64).to_bits()));
        assert!(values[2].is_some_and(f64::is_nan));
        assert_eq!(values[3..], [Some(f64::INFINITY), Some(f64::NEG_INFINITY)]);
    }

    #[test]
    fn nullable_finite_float_column_maps_only_missing_and_non_finite_values_to_null() {
        let values = [
            None,
            Some(2.5),
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(f64::NEG_INFINITY),
        ];
        let optional = TableColumn::nullable_finite_f64("pnl", values);
        let required = TableColumn::nullable_finite_f64("pnl", [2.5, f64::NAN]);

        assert_eq!(
            optional.data,
            TableColumnData::NullableFloat64(vec![None, Some(2.5), None, None, None])
        );
        assert_eq!(
            required.data,
            TableColumnData::NullableFloat64(vec![Some(2.5), None])
        );
    }

    #[test]
    fn required_integer_column_preserves_boundaries_and_rejects_overflow() {
        let column = TableColumn::try_int64("period", [i64::MIN, 0, i64::MAX])
            .expect("representable periods");
        assert_eq!(
            column.data,
            TableColumnData::Int64(vec![i64::MIN, 0, i64::MAX])
        );
        assert!(matches!(
            TableColumn::try_int64("count", [0_u64, 9_223_372_036_854_775_808]),
            Err(Error::Validation(message))
                if message == "column 'count' expected int64, got 9223372036854775808"
        ));
    }

    #[test]
    fn nullable_integer_column_rejects_overflow_with_its_column_label() {
        let column = TableColumn::try_nullable_i64("count", [0_u64, i64::MAX as u64])
            .expect("representable count");
        assert_eq!(
            column.data,
            TableColumnData::NullableInt64(vec![Some(0), Some(i64::MAX)])
        );

        let out_of_range = i64::MAX as u64 + 1;
        assert!(matches!(
            TableColumn::try_nullable_i64("count", [out_of_range]),
            Err(Error::Validation(message))
                if message == format!("column 'count' expected int64 or null, got {out_of_range}")
        ));
    }

    #[test]
    fn table_rejects_malformed_restored_or_mutated_structure() {
        let table = TableEnvelope::new(
            vec![TableColumn::new("a", TableColumnData::Float64(vec![1.0]))],
            Default::default(),
        )
        .expect("table");
        let original = serde_json::to_value(&table).expect("serialize");
        for key in ["row_count", "unknown"] {
            let mut json = original.clone();
            json[key] = json!(2);
            assert!(serde_json::from_value::<TableEnvelope>(json).is_err());
        }
        let mut null = original;
        null["columns"][0]["data"]["values"][0] = serde_json::Value::Null;
        assert!(serde_json::from_value::<TableEnvelope>(null).is_err());
        let mut mutated = table;
        mutated.row_count = 2;
        assert!(serde_json::to_value(mutated).is_err());
    }

    #[test]
    fn empty_table_and_columns_report_empty_state() {
        let table = TableEnvelope::new(vec![], Default::default()).expect("empty table is valid");
        let column = TableColumn::new("empty", TableColumnData::Int64(vec![]));

        assert!(table.is_empty());
        assert!(column.is_empty());
        assert!(column.data.is_empty());
        assert_eq!(table.column("missing"), None);
    }

    #[test]
    fn column_role_as_str_matches_serde_rename() {
        for role in [
            TableColumnRole::Dimension,
            TableColumnRole::Index,
            TableColumnRole::Measure,
            TableColumnRole::Attribute,
        ] {
            let json = serde_json::to_string(&role).expect("serializes");
            assert_eq!(json, format!("\"{}\"", role.as_str()));
        }
    }
}
