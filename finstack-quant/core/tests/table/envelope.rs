//! Contract of the serializable columnar [`TableEnvelope`].

use finstack_quant_core::Error;
use finstack_quant_core::dates::Date;
use finstack_quant_core::table::{
    JsonColumnKind, TableColumn, TableColumnData, TableColumnRole, TableEnvelope,
};
use indexmap::IndexMap;
use serde_json::{Value, json};
use time::Month;

fn validation_message<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    match result {
        Err(Error::Validation(message)) => message,
        other => panic!("expected validation error, got {other:?}"),
    }
}

fn names(table: &TableEnvelope) -> Vec<&str> {
    table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect()
}

#[test]
fn new_derives_row_count_and_validate_names_the_failure() {
    let table = TableEnvelope::new(
        vec![
            TableColumn::new("id", TableColumnData::String(vec!["a".into(), "b".into()])),
            TableColumn::new("value", TableColumnData::Float64(vec![1.0, 2.0])),
        ],
        IndexMap::new(),
    )
    .expect("valid table");
    assert_eq!(table.get_row_count(), 2);
    assert!(!table.is_empty());
    assert_eq!(
        table.column("value").map(|c| &c.data),
        Some(&TableColumnData::Float64(vec![1.0, 2.0]))
    );
    assert_eq!(table.column("Value"), None, "lookup is case-sensitive");

    assert_eq!(
        validation_message(TableEnvelope::new(
            vec![
                TableColumn::new("id", TableColumnData::Int64(vec![1, 2])),
                TableColumn::new("value", TableColumnData::Float64(vec![1.0])),
            ],
            IndexMap::new(),
        )),
        "column 'value' has 1 rows but expected 2"
    );
    assert_eq!(
        validation_message(TableEnvelope::new(
            vec![
                TableColumn::new("id", TableColumnData::Int64(vec![1])),
                TableColumn::new("id", TableColumnData::Int64(vec![2])),
            ],
            IndexMap::new(),
        )),
        "duplicate column name 'id'"
    );
    assert_eq!(
        validation_message(TableEnvelope::new(
            vec![TableColumn::new("  ", TableColumnData::Int64(vec![1]))],
            IndexMap::new(),
        )),
        "column names must not be blank"
    );

    let error = serde_json::from_value::<TableEnvelope>(json!({"row_count":3, "columns":[]}))
        .expect_err("columnless table cannot contain rows");
    assert!(
        error
            .to_string()
            .contains("a table without columns must have zero rows")
    );
}

#[test]
fn metadata_with_layout_orders_layout_before_source() {
    let metadata = TableEnvelope::metadata_with_layout("long", "statement_result");
    assert_eq!(
        metadata.iter().collect::<Vec<_>>(),
        [
            (&"layout".to_string(), &json!("long")),
            (&"source".to_string(), &json!("statement_result")),
        ]
    );

    let table = TableEnvelope::new(
        vec![TableColumn::new("x", TableColumnData::UInt32(vec![7]))],
        metadata,
    )
    .expect("table with metadata");
    let wire = serde_json::to_value(&table).expect("serialize");
    assert_eq!(
        wire["metadata"],
        json!({"layout": "long", "source": "statement_result"})
    );
}

#[test]
fn column_helpers_build_nullable_columns() {
    let strings = TableColumn::nullable_string("label", [Some("a"), None, Some("c")]);
    assert_eq!(strings.name, "label");
    assert_eq!(
        strings.data,
        TableColumnData::NullableString(vec![Some("a".into()), None, Some("c".into())])
    );
    assert_eq!(strings.role, None);
    assert!(strings.metadata.is_empty());

    let present = TableColumn::nullable_string_values("label", ["x".to_string(), "y".into()]);
    assert_eq!(
        present.data,
        TableColumnData::NullableString(vec![Some("x".into()), Some("y".into())])
    );

    let floats = TableColumn::nullable_finite_f64("pnl", [1.5, f64::NAN, f64::INFINITY, -2.0]);
    assert_eq!(
        floats.data,
        TableColumnData::NullableFloat64(vec![Some(1.5), None, None, Some(-2.0)])
    );

    let ints = TableColumn::try_nullable_i64("count", [3_u32, 0]).expect("small counts");
    assert_eq!(
        ints.data,
        TableColumnData::NullableInt64(vec![Some(3), Some(0)])
    );
    assert_eq!(
        validation_message(TableColumn::try_nullable_i64("count", [u64::MAX])),
        format!("column 'count' expected int64 or null, got {}", u64::MAX)
    );
}

#[test]
fn role_and_metadata_are_serialized_only_when_present() {
    let mut column_metadata = IndexMap::new();
    column_metadata.insert("unit".to_string(), json!("bp"));
    column_metadata.insert("scale".to_string(), json!(10_000));
    let measure = TableColumn::new("dv01", TableColumnData::Float64(vec![12.5]))
        .with_role(TableColumnRole::Index)
        .with_role(TableColumnRole::Measure)
        .with_metadata(column_metadata.clone());
    assert_eq!(measure.role, Some(TableColumnRole::Measure));
    assert_eq!(measure.metadata, column_metadata);

    let dimension = TableColumn::new("book", TableColumnData::String(vec!["RATES".into()]))
        .with_role(TableColumnRole::Dimension);
    let table = TableEnvelope::new(vec![dimension, measure], IndexMap::new()).expect("table");

    let wire = serde_json::to_value(&table).expect("serialize");
    assert_eq!(
        wire,
        json!({
            "row_count": 1,
            "columns": [
                {
                    "name": "book",
                    "data": {"type": "string", "values": ["RATES"]},
                    "role": "dimension"
                },
                {
                    "name": "dv01",
                    "data": {"type": "float64", "values": [12.5]},
                    "role": "measure",
                    "metadata": {"unit": "bp", "scale": 10_000}
                }
            ]
        })
    );
    assert_eq!(
        serde_json::from_value::<TableEnvelope>(wire).expect("restore"),
        table
    );

    for role in [TableColumnRole::Index, TableColumnRole::Attribute] {
        assert_eq!(json!(role), json!(role.as_str()));
    }
}

#[test]
fn every_column_variant_reports_its_length_and_wire_tag() {
    let date = Date::from_calendar_date(2025, Month::June, 30).expect("date");
    let cases = [
        (TableColumnData::String(vec!["a".into()]), "string"),
        (
            TableColumnData::NullableString(vec![None]),
            "nullable_string",
        ),
        (TableColumnData::Float64(vec![1.0]), "float64"),
        (
            TableColumnData::NullableFloat64(vec![None]),
            "nullable_float64",
        ),
        (TableColumnData::UInt32(vec![1]), "u_int32"),
        (
            TableColumnData::NullableUInt32(vec![None]),
            "nullable_u_int32",
        ),
        (TableColumnData::Int64(vec![-1]), "int64"),
        (TableColumnData::NullableInt64(vec![None]), "nullable_int64"),
        (TableColumnData::Boolean(vec![true]), "boolean"),
        (
            TableColumnData::NullableBoolean(vec![None]),
            "nullable_boolean",
        ),
        (TableColumnData::Date(vec![date]), "date"),
        (TableColumnData::NullableDate(vec![None]), "nullable_date"),
    ];
    for (data, tag) in cases {
        assert_eq!(data.len(), 1, "{tag}");
        assert!(!data.is_empty(), "{tag}");
        let wire = serde_json::to_value(&data).expect("serialize column");
        assert_eq!(wire["type"], json!(tag));
        assert_eq!(
            serde_json::from_value::<TableColumnData>(wire).expect("restore column"),
            data
        );
    }
}

#[test]
fn json_column_kinds_project_cells_and_reject_mismatches() {
    let cells = [
        json!("text"),
        json!(3),
        json!({"k": [1, true]}),
        Value::Null,
    ];
    let utf8 = JsonColumnKind::Utf8
        .to_column("mixed", cells.iter().map(Some).chain([None]))
        .expect("utf8 column");
    assert_eq!(utf8.name, "mixed");
    assert_eq!(
        utf8.data,
        TableColumnData::NullableString(vec![
            Some("text".into()),
            Some("3".into()),
            Some(r#"{"k":[1,true]}"#.into()),
            None,
            None,
        ])
    );

    let floats = [json!(1), json!(-2.5), json!(u64::MAX)];
    assert_eq!(
        JsonColumnKind::Float64
            .to_column("x", floats.iter().map(Some))
            .expect("float column")
            .data,
        TableColumnData::NullableFloat64(vec![Some(1.0), Some(-2.5), Some(u64::MAX as f64)])
    );

    let ints = [json!(-4), json!(i64::MAX as u64)];
    assert_eq!(
        JsonColumnKind::Int64
            .to_column("n", ints.iter().map(Some).chain([None]))
            .expect("int column")
            .data,
        TableColumnData::NullableInt64(vec![Some(-4), Some(i64::MAX), None])
    );

    let bools = [json!(true), Value::Null, json!(false)];
    assert_eq!(
        JsonColumnKind::Boolean
            .to_column("flag", bools.iter().map(Some))
            .expect("bool column")
            .data,
        TableColumnData::NullableBoolean(vec![Some(true), None, Some(false)])
    );

    for (kind, bad, expected) in [
        (JsonColumnKind::Float64, json!("1.0"), "float"),
        (JsonColumnKind::Int64, json!(1.5), "int64"),
        (JsonColumnKind::Int64, json!(u64::MAX), "int64"),
        (JsonColumnKind::Boolean, json!(1), "bool"),
    ] {
        assert_eq!(
            validation_message(kind.to_column("col", [Some(&bad)])),
            format!("column 'col' expected {expected} or null, got {bad}")
        );
    }
}

#[test]
fn from_json_rows_projects_declared_then_inferred_columns() {
    let rows = vec![
        json!({"id": "A", "count": 1, "ratio": 0.5, "flag": true, "mixed": 1, "blank": null, "text": "x"}),
        json!({"id": "B", "count": 2, "ratio": 2, "flag": false, "mixed": true, "extra": [1]}),
        json!({"id": null}),
    ];
    let table = TableEnvelope::from_json_rows(
        &rows,
        &[
            ("id", JsonColumnKind::Utf8),
            ("declared", JsonColumnKind::Boolean),
        ],
    )
    .expect("projected table");

    // `serde_json::Map` iterates keys sorted, so first-seen order is alphabetical per row.
    assert_eq!(
        names(&table),
        [
            "id", "declared", "blank", "count", "flag", "mixed", "ratio", "text", "extra"
        ]
    );
    assert_eq!(table.get_row_count(), 3);
    assert!(table.get_metadata().is_empty());
    let column = |name: &str| &table.column(name).expect("column").data;
    assert_eq!(
        column("id"),
        &TableColumnData::NullableString(vec![Some("A".into()), Some("B".into()), None])
    );
    assert_eq!(
        column("declared"),
        &TableColumnData::NullableBoolean(vec![None, None, None])
    );
    assert_eq!(
        column("count"),
        &TableColumnData::NullableInt64(vec![Some(1), Some(2), None])
    );
    assert_eq!(
        column("ratio"),
        &TableColumnData::NullableFloat64(vec![Some(0.5), Some(2.0), None])
    );
    assert_eq!(
        column("flag"),
        &TableColumnData::NullableBoolean(vec![Some(true), Some(false), None])
    );
    assert_eq!(
        column("mixed"),
        &TableColumnData::NullableString(vec![Some("1".into()), Some("true".into()), None])
    );
    assert_eq!(
        column("blank"),
        &TableColumnData::NullableFloat64(vec![None, None, None])
    );
    assert_eq!(
        column("text"),
        &TableColumnData::NullableString(vec![Some("x".into()), None, None])
    );
    assert_eq!(
        column("extra"),
        &TableColumnData::NullableString(vec![None, Some("[1]".into()), None])
    );

    let empty = TableEnvelope::from_json_rows(&[], &[("id", JsonColumnKind::Utf8)])
        .expect("empty projection");
    assert!(empty.is_empty());
    assert_eq!(names(&empty), ["id"]);

    assert_eq!(
        validation_message(TableEnvelope::from_json_rows(
            &[json!({"id": 1}), json!([1, 2])],
            &[],
        )),
        "table rows must be JSON objects"
    );
    assert_eq!(
        validation_message(TableEnvelope::from_json_rows(
            &[json!({"n": "seven"})],
            &[("n", JsonColumnKind::Int64)],
        )),
        r#"column 'n' expected int64 or null, got "seven""#
    );
    assert_eq!(
        validation_message(TableEnvelope::from_json_rows(&[json!({"": 1})], &[],)),
        "column names must not be blank"
    );
}

#[test]
fn serialization_and_restoration_enforce_the_envelope_contract() {
    let table = TableEnvelope::new(
        vec![TableColumn::new("a", TableColumnData::Int64(vec![1, 2]))],
        IndexMap::new(),
    )
    .expect("table");
    let wire = serde_json::to_value(&table).expect("serialize");
    assert_eq!(
        wire,
        json!({"row_count": 2, "columns": [{"name": "a", "data": {"type": "int64", "values": [1, 2]}}]})
    );
    assert!(wire.get("metadata").is_none());

    let mut duplicate = wire.clone();
    duplicate["columns"]
        .as_array_mut()
        .expect("columns")
        .push(wire["columns"][0].clone());
    let error = serde_json::from_value::<TableEnvelope>(duplicate).expect_err("duplicate name");
    assert!(error.to_string().contains("duplicate column name 'a'"));

    let mut unknown_column_field = wire;
    unknown_column_field["columns"][0]["unit"] = json!("bp");
    assert!(serde_json::from_value::<TableEnvelope>(unknown_column_field).is_err());

    let error = serde_json::from_value::<TableEnvelope>(json!({
        "row_count":0,
        "columns":[{"name":"","data":{"type":"boolean","values":[]}}]
    }))
    .expect_err("blank column names cannot be restored");
    assert!(error.to_string().contains("column names must not be blank"));
}

#[test]
fn exact_i64_wire_and_checked_reconstruction() {
    let table = TableEnvelope::new(
        vec![TableColumn::new(
            " count ",
            TableColumnData::NullableInt64(vec![Some(i64::MIN), None, Some(i64::MAX)]),
        )],
        Default::default(),
    )
    .expect("full width integers");
    let wire = serde_json::to_string(&table).expect("wire");
    assert!(wire.contains("[-9223372036854775808,null,9223372036854775807]"));
    let restored: TableEnvelope = serde_json::from_str(&wire).expect("full width integer tokens");
    assert_eq!(restored, table);
    assert!(restored.column("count").is_none());
    assert!(restored.column(" count ").is_some());
    let (mut columns, metadata) = restored.into_parts();
    columns.push(TableColumn::new("other", TableColumnData::UInt32(vec![1])));
    assert!(TableEnvelope::new(columns, metadata).is_err());
}
