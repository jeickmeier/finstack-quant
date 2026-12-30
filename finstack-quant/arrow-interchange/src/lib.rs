//! Arrow record-batch export for
//! [`finstack_quant_core::table::TableEnvelope`].
//!
//! This supporting crate is not umbrella-re-exported; the Python bindings use
//! it to hand a canonical envelope to Arrow consumers via
//! `finstack_quant.core.table.ArrowTable`.
//!
//! # Wire contract
//!
//! Columns map `String` to `Utf8`, `f64` to `Float64`, `u32` to `UInt32`,
//! `i64` to `Int64`, `bool` to `Boolean`, and calendar dates to `Date32`
//! (signed days since 1970-01-01). The envelope variant controls Arrow field
//! nullability. Non-finite floats remain representable.
//!
//! Field metadata key [`ROLE_METADATA_KEY`] (`finstack:role`) stores
//! `dimension`, `index`, `measure`, or `attribute`. [`METADATA_KEY`]
//! (`finstack:metadata`) stores a JSON object in field metadata for a column and
//! in schema metadata for the table.
//!
//! # Direction
//!
//! Export only. The public API converts a [`TableEnvelope`] into an Arrow
//! `RecordBatch`; it does not convert Arrow data back into an envelope and
//! does not read or write Arrow IPC bytes. Python callers consume the exported
//! batch through `finstack_quant.core.table.ArrowTable` and pyarrow.

#![forbid(unsafe_code)]
#![warn(clippy::float_cmp)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unreachable)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::float_cmp,
    )
)]
#![doc(test(attr(allow(clippy::unwrap_used))))]

use std::collections::HashMap;
use std::sync::Arc;

use arrow::array::{
    ArrayRef, BooleanArray, Date32Array, Float64Array, Int64Array, StringArray, UInt32Array,
};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::{RecordBatch, RecordBatchOptions};
use finstack_quant_core::dates::days_since_epoch;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};

/// Arrow field-metadata key for a column's
/// [`TableColumnRole`](finstack_quant_core::table::TableColumnRole) wire name.
///
/// Value is one of `dimension`, `index`, `measure`, or `attribute` — the same
/// snake_case spelling used by `TableColumnRole` serde and
/// [`TableColumnRole::as_str`](finstack_quant_core::table::TableColumnRole::as_str).
pub const ROLE_METADATA_KEY: &str = "finstack:role";

/// Arrow metadata key for serialized JSON metadata maps.
///
/// On a **field**, the value is the column's `metadata`
/// (`IndexMap<String, serde_json::Value>` as JSON). On the **schema**, the
/// value is the table-level `TableEnvelope::metadata` map.
pub const METADATA_KEY: &str = "finstack:metadata";

// Utf8 stores cumulative byte offsets in i32. Check the whole envelope
// before asking Arrow to allocate any arrays.
fn check_utf8_offsets<'a>(name: &str, values: impl Iterator<Item = Option<&'a str>>) -> Result<()> {
    let end = values.flatten().try_fold(0_i32, |offset, value| {
        offset.checked_add(i32::try_from(value.len()).ok()?)
    });
    if end.is_none() {
        return Err(Error::Validation(format!(
            "column '{name}': Utf8 payload exceeds {} bytes",
            i32::MAX
        )));
    }
    Ok(())
}

/// Build the Arrow field + array for one envelope column.
fn column_to_arrow(column: &TableColumn) -> Result<(Field, ArrayRef)> {
    let (data_type, nullable, array): (DataType, bool, ArrayRef) = match &column.data {
        TableColumnData::String(values) => (
            DataType::Utf8,
            false,
            Arc::new(StringArray::from_iter_values(
                values.iter().map(String::as_str),
            )),
        ),
        TableColumnData::NullableString(values) => (
            DataType::Utf8,
            true,
            Arc::new(values.iter().map(|v| v.as_deref()).collect::<StringArray>()),
        ),
        TableColumnData::Float64(values) => (
            DataType::Float64,
            false,
            Arc::new(Float64Array::from(values.clone())),
        ),
        TableColumnData::NullableFloat64(values) => (
            DataType::Float64,
            true,
            Arc::new(Float64Array::from(values.clone())),
        ),
        TableColumnData::UInt32(values) => (
            DataType::UInt32,
            false,
            Arc::new(UInt32Array::from(values.clone())),
        ),
        TableColumnData::NullableUInt32(values) => (
            DataType::UInt32,
            true,
            Arc::new(UInt32Array::from(values.clone())),
        ),
        TableColumnData::Int64(values) => (
            DataType::Int64,
            false,
            Arc::new(Int64Array::from(values.clone())),
        ),
        TableColumnData::NullableInt64(values) => (
            DataType::Int64,
            true,
            Arc::new(Int64Array::from(values.clone())),
        ),
        TableColumnData::Boolean(values) => (
            DataType::Boolean,
            false,
            Arc::new(BooleanArray::from(values.clone())),
        ),
        TableColumnData::NullableBoolean(values) => (
            DataType::Boolean,
            true,
            Arc::new(BooleanArray::from(values.clone())),
        ),
        TableColumnData::Date(values) => (
            DataType::Date32,
            false,
            Arc::new(Date32Array::from_iter_values(
                values.iter().copied().map(days_since_epoch),
            )),
        ),
        TableColumnData::NullableDate(values) => (
            DataType::Date32,
            true,
            Arc::new(
                values
                    .iter()
                    .map(|date| date.map(days_since_epoch))
                    .collect::<Date32Array>(),
            ),
        ),
    };

    let mut metadata = HashMap::new();
    if let Some(role) = column.role {
        metadata.insert(ROLE_METADATA_KEY.to_string(), role.as_str().to_string());
    }
    if !column.metadata.is_empty() {
        let json = serde_json::to_string(&column.metadata).map_err(|e| {
            Error::Validation(format!(
                "column '{}': metadata serialization failed: {e}",
                column.name
            ))
        })?;
        metadata.insert(METADATA_KEY.to_string(), json);
    }
    Ok((
        Field::new(column.name.clone(), data_type, nullable).with_metadata(metadata),
        array,
    ))
}

/// Convert a [`TableEnvelope`] into an Arrow [`RecordBatch`].
///
/// Column order, names, and roles are preserved: each Arrow field carries the
/// source column's role (if any) and per-column metadata as field metadata
/// (`finstack:role`, `finstack:metadata`), and table-level metadata is carried
/// as schema metadata (`finstack:metadata`).
///
/// # Arguments
///
/// * `table` - Validated envelope to convert; its column order, names, roles,
///   and metadata are carried into the resulting Arrow schema.
///
/// # Errors
///
/// Returns [`Error::Validation`] if envelope validation, metadata serialization
/// or Arrow record batch construction fails, or if the present strings in
/// any one column exceed [`i32::MAX`] UTF-8 bytes in total.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
/// use finstack_quant_arrow::to_record_batch;
///
/// let table = TableEnvelope::new(vec![TableColumn::new(
///     "pv",
///     TableColumnData::Float64(vec![101.5, 99.25]),
/// )], Default::default())
/// .unwrap();
/// assert_eq!(to_record_batch(&table).unwrap().num_rows(), 2);
/// ```
pub fn to_record_batch(table: &TableEnvelope) -> Result<RecordBatch> {
    table.validate()?;
    for column in table.get_columns() {
        match &column.data {
            TableColumnData::String(values) => {
                check_utf8_offsets(&column.name, values.iter().map(|s| Some(s.as_str())))?;
            }
            TableColumnData::NullableString(values) => {
                check_utf8_offsets(&column.name, values.iter().map(Option::as_deref))?;
            }
            _ => {}
        }
    }
    let mut fields = Vec::with_capacity(table.get_columns().len());
    let mut arrays: Vec<ArrayRef> = Vec::with_capacity(table.get_columns().len());
    for column in table.get_columns() {
        let (field, array) = column_to_arrow(column)?;
        fields.push(field);
        arrays.push(array);
    }

    let mut schema_metadata = HashMap::new();
    if !table.get_metadata().is_empty() {
        let json = serde_json::to_string(table.get_metadata())
            .map_err(|e| Error::Validation(format!("table metadata serialization failed: {e}")))?;
        schema_metadata.insert(METADATA_KEY.to_string(), json);
    }

    let schema = Arc::new(Schema::new_with_metadata(fields, schema_metadata));
    let options = RecordBatchOptions::new().with_row_count(Some(table.get_row_count()));
    RecordBatch::try_new_with_options(schema, arrays, &options)
        .map_err(|e| Error::Validation(format!("arrow record batch construction: {e}")))
}

#[cfg(test)]
mod tests {
    use super::{check_utf8_offsets, to_record_batch};
    use arrow::array::{
        Array, AsArray, BooleanArray, Date32Array, Float64Array, Int64Array, StringArray,
        UInt32Array,
    };
    use arrow::datatypes::{DataType, Float64Type, Int64Type, UInt32Type};
    use finstack_quant_core::Error;
    use finstack_quant_core::dates::parse_iso_date;
    use finstack_quant_core::table::{
        TableColumn, TableColumnData, TableColumnRole, TableEnvelope,
    };
    use indexmap::IndexMap;
    use serde_json::json;

    /// Envelope exercising column variants, roles, and metadata.
    fn full_envelope() -> TableEnvelope {
        let date = parse_iso_date("1969-12-31").expect("valid calendar date");
        let epoch = parse_iso_date("1970-01-01").expect("valid calendar date");
        let mut column_meta = IndexMap::new();
        column_meta.insert("unit".to_string(), json!("USD"));
        column_meta.insert("scale".to_string(), json!(2));

        let mut table_meta = IndexMap::new();
        table_meta.insert("kind".to_string(), json!("unit_test"));
        table_meta.insert("orientation".to_string(), json!("long"));

        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "id",
                    TableColumnData::String(vec!["東京".into(), "é".into()]),
                )
                .with_role(TableColumnRole::Dimension),
                TableColumn::new(
                    "label",
                    TableColumnData::NullableString(vec![Some(String::new()), None]),
                )
                .with_role(TableColumnRole::Attribute),
                TableColumn::new("pv", TableColumnData::Float64(vec![1.5, -2.25]))
                    .with_role(TableColumnRole::Measure)
                    .with_metadata(column_meta),
                TableColumn::new(
                    "pv_opt",
                    TableColumnData::NullableFloat64(vec![Some(0.5), None]),
                ),
                TableColumn::new("count", TableColumnData::UInt32(vec![1, 2])),
                TableColumn::new(
                    "count_opt",
                    TableColumnData::NullableUInt32(vec![None, Some(7)]),
                ),
                TableColumn::new("qty", TableColumnData::Int64(vec![-5, 5]))
                    .with_role(TableColumnRole::Index),
                TableColumn::new(
                    "qty_opt",
                    TableColumnData::NullableInt64(vec![Some(-1), None]),
                ),
                TableColumn::new("flag", TableColumnData::Boolean(vec![true, false])),
                TableColumn::new(
                    "flag_opt",
                    TableColumnData::NullableBoolean(vec![Some(false), None]),
                ),
                TableColumn::new("date", TableColumnData::Date(vec![date, epoch])),
                TableColumn::new(
                    "date_opt",
                    TableColumnData::NullableDate(vec![None, Some(epoch)]),
                ),
            ],
            table_meta,
        )
        .unwrap()
    }

    #[test]
    fn to_record_batch_maps_types_nullability_and_metadata() {
        let batch = to_record_batch(&full_envelope()).unwrap();
        assert_eq!(batch.num_rows(), 2);
        assert_eq!(batch.num_columns(), 12);

        let schema = batch.schema();
        let expected = [
            ("id", DataType::Utf8, false),
            ("label", DataType::Utf8, true),
            ("pv", DataType::Float64, false),
            ("pv_opt", DataType::Float64, true),
            ("count", DataType::UInt32, false),
            ("count_opt", DataType::UInt32, true),
            ("qty", DataType::Int64, false),
            ("qty_opt", DataType::Int64, true),
            ("flag", DataType::Boolean, false),
            ("flag_opt", DataType::Boolean, true),
            ("date", DataType::Date32, false),
            ("date_opt", DataType::Date32, true),
        ];
        for (i, (name, dtype, nullable)) in expected.iter().enumerate() {
            let field = schema.field(i);
            assert_eq!(field.name(), name);
            assert_eq!(field.data_type(), dtype);
            assert_eq!(field.is_nullable(), *nullable, "field {name}");
        }

        for (index, role) in [
            (0, "dimension"),
            (1, "attribute"),
            (2, "measure"),
            (6, "index"),
        ] {
            assert_eq!(schema.field(index).metadata()["finstack:role"], role);
        }
        assert_eq!(schema.field(0).metadata().len(), 1);
        assert!(schema.field(3).metadata().is_empty());
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(
                &schema.field(2).metadata()["finstack:metadata"]
            )
            .unwrap(),
            json!({"unit": "USD", "scale": 2})
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&schema.metadata()["finstack:metadata"])
                .unwrap(),
            json!({"kind": "unit_test", "orientation": "long"})
        );
    }

    #[test]
    fn every_variant_preserves_values_and_validity_in_row_order() {
        let batch = to_record_batch(&full_envelope()).unwrap();
        let expected: [&dyn Array; 12] = [
            &StringArray::from(vec!["東京", "é"]),
            &StringArray::from(vec![Some(""), None]),
            &Float64Array::from(vec![1.5, -2.25]),
            &Float64Array::from(vec![Some(0.5), None]),
            &UInt32Array::from(vec![1, 2]),
            &UInt32Array::from(vec![None, Some(7)]),
            &Int64Array::from(vec![-5, 5]),
            &Int64Array::from(vec![Some(-1), None]),
            &BooleanArray::from(vec![true, false]),
            &BooleanArray::from(vec![Some(false), None]),
            &Date32Array::from(vec![-1, 0]),
            &Date32Array::from(vec![None, Some(0)]),
        ];
        for (index, array) in expected.into_iter().enumerate() {
            assert_eq!(batch.column(index).as_ref(), array, "column {index}");
        }
    }

    #[test]
    fn full_width_integers_and_nonfinite_values_remain_present() {
        use TableColumnData as Data;
        let table = TableEnvelope::new(
            vec![
                TableColumn::new("signed", Data::Int64(vec![i64::MIN, i64::MAX, 0, -1, 1])),
                TableColumn::new(
                    "signed_opt",
                    Data::NullableInt64(vec![Some(i64::MIN), None, Some(i64::MAX), None, None]),
                ),
                TableColumn::new("unsigned", Data::UInt32(vec![0, u32::MAX, 1, 2, 3])),
                TableColumn::new(
                    "unsigned_opt",
                    Data::NullableUInt32(vec![Some(u32::MAX), None, Some(0), None, None]),
                ),
                TableColumn::new(
                    "value",
                    Data::Float64(vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.0, 0.0]),
                ),
                TableColumn::new(
                    "value_opt",
                    Data::NullableFloat64(vec![
                        Some(f64::NAN),
                        Some(f64::INFINITY),
                        Some(f64::NEG_INFINITY),
                        Some(-0.0),
                        None,
                    ]),
                ),
            ],
            Default::default(),
        )
        .unwrap();
        let batch = to_record_batch(&table).unwrap();
        let signed = batch.column(0).as_primitive::<Int64Type>();
        let signed_opt = batch.column(1).as_primitive::<Int64Type>();
        let unsigned = batch.column(2).as_primitive::<UInt32Type>();
        let unsigned_opt = batch.column(3).as_primitive::<UInt32Type>();
        assert_eq!(signed.values().as_ref(), &[i64::MIN, i64::MAX, 0, -1, 1]);
        assert_eq!(
            signed_opt.iter().collect::<Vec<_>>(),
            [Some(i64::MIN), None, Some(i64::MAX), None, None]
        );
        assert_eq!(unsigned.values().as_ref(), &[0, u32::MAX, 1, 2, 3]);
        assert_eq!(
            unsigned_opt.iter().collect::<Vec<_>>(),
            [Some(u32::MAX), None, Some(0), None, None]
        );
        let required = batch.column(4).as_primitive::<Float64Type>();
        let optional = batch.column(5).as_primitive::<Float64Type>();
        for values in [required, optional] {
            assert!(values.is_valid(0) && values.value(0).is_nan());
            assert!(values.is_valid(1) && values.value(1) == f64::INFINITY);
            assert!(values.is_valid(2) && values.value(2) == f64::NEG_INFINITY);
            assert!(values.is_valid(3) && values.value(3).to_bits() == (-0.0_f64).to_bits());
        }
        assert_eq!(required.value(4).to_bits(), 0);
        assert!(optional.is_null(4));
    }

    #[test]
    fn nullable_fields_keep_their_types_when_empty_all_null_or_all_present() {
        use TableColumnData as Data;
        let epoch = parse_iso_date("1970-01-01").unwrap();
        let cases = [
            (
                DataType::Utf8,
                Data::NullableString(vec![]),
                Data::NullableString(vec![None]),
                Data::NullableString(vec![Some("é".into())]),
            ),
            (
                DataType::Float64,
                Data::NullableFloat64(vec![]),
                Data::NullableFloat64(vec![None]),
                Data::NullableFloat64(vec![Some(0.0)]),
            ),
            (
                DataType::UInt32,
                Data::NullableUInt32(vec![]),
                Data::NullableUInt32(vec![None]),
                Data::NullableUInt32(vec![Some(0)]),
            ),
            (
                DataType::Int64,
                Data::NullableInt64(vec![]),
                Data::NullableInt64(vec![None]),
                Data::NullableInt64(vec![Some(-1)]),
            ),
            (
                DataType::Boolean,
                Data::NullableBoolean(vec![]),
                Data::NullableBoolean(vec![None]),
                Data::NullableBoolean(vec![Some(false)]),
            ),
            (
                DataType::Date32,
                Data::NullableDate(vec![]),
                Data::NullableDate(vec![None]),
                Data::NullableDate(vec![Some(epoch)]),
            ),
        ];
        for (dtype, empty, missing, present) in cases {
            for (data, rows, nulls) in [(empty, 0, 0), (missing, 1, 1), (present, 1, 0)] {
                let table =
                    TableEnvelope::new(vec![TableColumn::new("field", data)], IndexMap::new())
                        .unwrap();
                let batch = to_record_batch(&table).unwrap();
                assert_eq!(batch.num_rows(), rows);
                assert_eq!(batch.column(0).null_count(), nulls);
                assert_eq!(batch.column(0).data_type(), &dtype);
                assert!(batch.schema().field(0).is_nullable());
                assert!(batch.schema().field(0).metadata().is_empty());
                assert!(batch.schema().metadata().is_empty());
            }
        }
    }

    #[test]
    fn repeated_exports_keep_nested_metadata_scoped_and_embedded_text_literal() {
        let field_meta = IndexMap::from([
            ("finstack:role".into(), json!("inner")),
            (
                "details".into(),
                json!({"tags": [true, null, "東京"], "text": "{invalid"}),
            ),
        ]);
        let table_meta = IndexMap::from([("details".into(), json!({"tags": [], "scale": null}))]);
        let table = TableEnvelope::new(
            vec![
                TableColumn::new("Price", TableColumnData::UInt32(vec![7]))
                    .with_role(TableColumnRole::Measure)
                    .with_metadata(field_meta.clone()),
                TableColumn::new("price", TableColumnData::Boolean(vec![false]))
                    .with_metadata(IndexMap::from([("source".into(), json!(null))])),
                TableColumn::new("other", TableColumnData::Boolean(vec![true]))
                    .with_metadata(IndexMap::new()),
            ],
            table_meta.clone(),
        )
        .unwrap();
        let batch = to_record_batch(&table).unwrap();
        assert_eq!(batch, to_record_batch(&table).unwrap());
        let schema = batch.schema();
        assert_eq!(schema.field(0).name(), "Price");
        assert_eq!(schema.field(1).name(), "price");
        assert_eq!(schema.field(0).metadata()["finstack:role"], "measure");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(
                &schema.field(0).metadata()["finstack:metadata"]
            )
            .unwrap(),
            json!(field_meta)
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&schema.metadata()["finstack:metadata"])
                .unwrap(),
            json!(table_meta)
        );
        assert_eq!(schema.field(1).metadata().len(), 1);
        assert_eq!(
            schema.field(1).metadata()["finstack:metadata"],
            r#"{"source":null}"#
        );
        assert!(schema.field(2).metadata().is_empty());
    }

    #[test]
    fn utf8_offsets_count_present_bytes_and_reject_the_first_byte_past_i32_max() {
        // Borrow one 64 KiB block repeatedly. 32,767 blocks and a 65,535-byte
        // tail reach the exact limit without allocating a multi-gigabyte array.
        let block = "é".repeat(32_768);
        let tail = "x".repeat(65_535);
        let at_limit =
            std::iter::repeat_n(Some(block.as_str()), 32_767).chain([Some(tail.as_str())]);
        for padding in [vec![], vec![None, Some(""), None]] {
            let values = at_limit.clone().chain(padding);
            check_utf8_offsets("names", values.clone()).unwrap();
            let error = check_utf8_offsets("names", values.chain([Some("x")])).unwrap_err();
            assert!(matches!(error, Error::Validation(message)
                if message == "column 'names': Utf8 payload exceeds 2147483647 bytes"));
        }
    }

    #[test]
    fn typed_empty_table_keeps_its_field() {
        let table = TableEnvelope::new(
            vec![TableColumn::new("count", TableColumnData::Int64(vec![]))],
            Default::default(),
        )
        .expect("typed empty");
        let batch = to_record_batch(&table).expect("empty batch");
        assert_eq!(batch.num_rows(), 0);
        assert_eq!(batch.num_columns(), 1);
        assert_eq!(batch.schema().field(0).name(), "count");
        assert_eq!(
            batch.schema().field(0).data_type(),
            &arrow::datatypes::DataType::Int64
        );
    }

    #[test]
    fn to_record_batch_preserves_row_count_for_zero_column_table() {
        let table = TableEnvelope::new(vec![], Default::default()).unwrap();
        let batch = to_record_batch(&table).unwrap();
        assert_eq!(batch.num_rows(), 0);
        assert_eq!(batch.num_columns(), 0);
    }
}

/// Compiles the crate `README.md` Rust samples as doctests.
///
/// The README is *not* included in the rendered crate documentation — this
/// item exists only under `cfg(doctest)` so that every ` ```rust ` block in the
/// README is compiled and run by `cargo test --doc`. Without it those samples
/// are dead text and rot silently on any API change.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
