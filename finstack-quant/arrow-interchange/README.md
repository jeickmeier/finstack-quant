# finstack-quant-arrow

Apache Arrow export for finstack-quant tabular outputs.

Directory: `finstack-quant/arrow-interchange`. Package / import name:
`finstack-quant-arrow` / `finstack_quant_arrow`.

Converts [`finstack_quant_core::table::TableEnvelope`](../core/src/table.rs)
to an Arrow `RecordBatch`. Column roles and metadata are written into Arrow
field/schema metadata. This crate is export-only: it does not convert Arrow
data back into a `TableEnvelope` and does not read or write Arrow IPC bytes.

## Position in the workspace

This is a supporting crate, not one of the 14 domain crates:

- **not** re-exported by the `finstack-quant` umbrella crate — depend on it
  directly
- depends on `finstack-quant-core` (for `TableEnvelope` and `Error`), `arrow`,
  and `serde_json` (`indexmap` is dev-only for tests); nothing else in the
  workspace
- consumed by the Python bindings (`finstack-quant-py`) to back
  `finstack_quant.core.table.ArrowTable`
- no WASM binding: `arrow-rs` is not built for `wasm32`

## Dependency

```toml
[dependencies]
finstack-quant-arrow = { path = "../arrow-interchange", version = "0.11.0" }
finstack-quant-core = { path = "../core", version = "0.11.0" }
```

```rust
use finstack_quant_arrow::to_record_batch;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
```

## Public API

| Item | Role |
|------|------|
| `to_record_batch` | `TableEnvelope` → Arrow `RecordBatch` |
| `ROLE_METADATA_KEY` | Field metadata key for column role (`"finstack:role"`) |
| `METADATA_KEY` | Field/schema metadata key for JSON metadata (`"finstack:metadata"`) |

`to_record_batch` returns `finstack_quant_core::Result<RecordBatch>`. Arrow
construction failures map to `Error::Validation` with an `arrow …` context
prefix; metadata serialization failures map to `Error::Validation` with a
column-scoped or table-scoped message.

## Column type map

| `TableColumnData` | Arrow type | Nullable |
|-------------------|------------|----------|
| `String` | `Utf8` | no |
| `NullableString` | `Utf8` | yes |
| `Float64` | `Float64` | no |
| `NullableFloat64` | `Float64` | yes |
| `UInt32` | `UInt32` | no |
| `NullableUInt32` | `UInt32` | yes |
| `Int64` | `Int64` | no |
| `NullableInt64` | `Int64` | yes |
| `Boolean` | `Boolean` | no |
| `NullableBoolean` | `Boolean` | yes |
| `Date` | `Date32` | no |
| `NullableDate` | `Date32` | yes |

`Date32` values are signed civil days since 1970-01-01.
Nullability is schema-driven: a nullable envelope column
becomes a nullable Arrow field even when the column contains no nulls, and
`None` entries become validity-bitmap nulls. Non-finite floats (`NaN`, `±∞`)
are preserved. Column order and names are preserved exactly.

## Metadata contract

| Key | Constant | Location | Value |
|-----|----------|----------|-------|
| `finstack:role` | `ROLE_METADATA_KEY` | Arrow field metadata | Role wire name: `dimension`, `index`, `measure`, or `attribute` (same spelling as `TableColumnRole` serde) |
| `finstack:metadata` | `METADATA_KEY` | Arrow field metadata | JSON object of per-column metadata (`IndexMap<String, Value>`) |
| `finstack:metadata` | `METADATA_KEY` | Arrow schema metadata | JSON object of table-level metadata |

Fields omit `finstack:role` when the source column has no role. Fields and the
schema omit `finstack:metadata` when their respective maps are empty. The
exporter serializes these typed JSON values and carries embedded strings as text.
Roles and metadata are advisory. Repeated exports preserve equivalent fields,
values and annotations. IPC byte ordering is unspecified.

## Edge cases

- Empty envelope (0 columns, 0 rows) exports as a zero-row, zero-column batch.
- Zero rows with columns export with the schema preserved.
- The exported batch receives the envelope's explicit row count. The core
  table contract requires zero rows for a table with no columns.
- Core validates names and shape at construction and restoration.
  `to_record_batch` revalidates the envelope before allocating arrays.
- Both string variants use signed 32-bit offsets. The adapter checks each
  column for at most `i32::MAX` present UTF-8 bytes before building any arrays.
  Empty strings and nulls contribute zero bytes. Overflow returns
  `Error::Validation` naming the column. See
  [ARROW-003](../../docs/decisions/financial/arrow-interchange/03-envelope-boundary-and-batch-assembly.md).
- Producers choose monetary precision. Statements long format supplies exact
  decimal text in `amount` with `currency`. Float64 values alone can lose cents.

## Quick start

```rust
use finstack_quant_arrow::to_record_batch;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope};

fn export() -> finstack_quant_core::Result<()> {
    let table = TableEnvelope::new(vec![
        TableColumn::new("id", TableColumnData::String(vec!["a".into(), "b".into()]))
            .with_role(TableColumnRole::Dimension),
        TableColumn::new("pv", TableColumnData::Float64(vec![101.5, 99.25]))
            .with_role(TableColumnRole::Measure),
    ], Default::default())?;

    let batch = to_record_batch(&table)?;
    assert_eq!(batch.num_rows(), 2);
    assert_eq!(batch.num_columns(), 2);
    assert_eq!(batch.schema().field(0).name(), "id");
    Ok(())
}
```

## Python binding surface

Rust producers build a `TableEnvelope`; the Python binding converts it with
`to_record_batch` and wraps the batch as `finstack_quant.core.table.ArrowTable`,
which implements the Arrow PyCapsule C-stream protocol
(`__arrow_c_stream__`). PyArrow can read annotations from the schema.
DataFrame consumers can read the values and may copy data or drop annotations.

```python
import pyarrow as pa
import polars as pl

# arrow_table comes from a producer method; there is no public ArrowTable
# constructor.
table = pa.table(arrow_table)
df = pl.DataFrame(arrow_table)

# Shape can be read without materializing through a host library.
arrow_table.num_rows  # int
arrow_table.num_columns  # int
arrow_table.column_names()  # list[str], declaration order
```

Examples of producers that return an `ArrowTable`

| Python method | Owner |
|---------------|-------|
| `to_arrow(orient="long")`, `to_arrow(orient="wide")` | `finstack_quant.statements.StatementResult` |
| `to_arrow()` | `finstack_quant.portfolio.PortfolioValuation` |
| `to_arrow(...)` | `finstack_quant.analytics.Performance` |
| `to_arrow(metrics)` | `finstack_quant.statements_analytics.ScenarioResults` |

Parity note: `finstack-quant-py/parity_contract.toml` marks `core.table` as
Python-only (no WASM), and records `ArrowTable` as a binding-level host-interop
type rather than a binding of the Rust envelope types. See
[`table.pyi`](../../finstack-quant-py/finstack_quant/core/table.pyi).

## Related types

- `finstack_quant_core::table::TableEnvelope` — canonical tabular result model
- `finstack_quant_core::table::TableColumn` / `TableColumnData` / `TableColumnRole`
- Python: `finstack_quant.core.table.ArrowTable`

## Verification

```bash
mise run rust-lint-crate -- finstack-quant-arrow
mise run rust-test-crate -- finstack-quant-arrow
```

The workspace doctest pass includes the crate examples. For Python host
interoperability, run `mise run python-build` followed by

```bash
uv run pytest finstack-quant-py/tests/test_arrow_interchange.py \
  finstack-quant-py/tests/test_core_table_arrow.py \
  finstack-quant-py/tests/test_to_arrow_producers.py
```
