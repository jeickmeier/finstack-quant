# Arrow interchange methodology inventory

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

**Decision status:** All three Arrow interchange records accepted 2026-11-17.

**Implementation status:** All three decisions implemented. The [coverage ledger](coverage.json) describes the original audit revision. The ten rows below describe the current adapter, including nullable Booleans and both date variants.

**Validation status:** On 2026-12-30 all eight adapter tests and 34 focused Python tests passed. Coverage includes the UTF-8 byte limit, transport of all twelve variants, schema metadata and the distinction between exact and analytical monetary values.

The supporting crate exports one Arrow `RecordBatch` per core `TableEnvelope`. Python owns IPC and C-stream integration. Producers own financial meaning, units and precision.

## Algorithm inventory

| Operation | Selection and evidence | Boundary | Decision |
| --- | --- | --- | --- |
| Numeric, Boolean and date output | Typed arrays preserve values, integer widths and signed epoch days | Dates have no time of day | [ARROW-001](01-typed-values-and-null-semantics.md) |
| Identifiers and text | Both string variants use `Utf8`. Tests include Unicode and empty strings | No temporal inference | [ARROW-001](01-typed-values-and-null-semantics.md) |
| Missing and undefined results | All six nullable variants tested with mixed, empty, all-null and all-present inputs | Present NaN, infinities and signed zeros keep validity | [ARROW-001](01-typed-values-and-null-semantics.md) |
| Envelope JSON and direct Arrow transport | Core uses nonfinite sentinels in JSON. Arrow receives typed floats directly | Producers define availability | [ARROW-001](01-typed-values-and-null-semantics.md) |
| Row and column order | Fixed arrays and schema assertions cover all twelve variants | No sorting or name normalization | [ARROW-002](02-schema-order-and-metadata.md) |
| Roles and field metadata | Four role names, omitted keys, nested values and embedded text tested | Advisory only | [ARROW-002](02-schema-order-and-metadata.md) |
| Table metadata and repeated export | Separate schema map preserved on repeated export and Python IPC restoration | No byte ordering guarantee | [ARROW-002](02-schema-order-and-metadata.md) |
| Envelope admission | Core validates construction and restoration. Export rechecks shape | Zero columns require zero rows | [ARROW-003](03-envelope-boundary-and-batch-assembly.md) |
| Batch consistency | Explicit row count and Arrow consistency checks | Validation failures map to Python `ValueError` | [ARROW-003](03-envelope-boundary-and-batch-assembly.md) |
| UTF-8 offsets | Checked per-column counting before allocation, tested at the limit and one byte above | At most `i32::MAX` present bytes per column | [ARROW-003](03-envelope-boundary-and-batch-assembly.md) |

## Evidence and decision boundaries

- The [adapter and tests](../../../../finstack-quant/arrow-interchange/src/lib.rs) implement the [crate contract](../../../../finstack-quant/arrow-interchange/README.md) over [core tables](../../../../finstack-quant/core/src/table.rs).
- [Statements](../../../../finstack-quant/statements/src/evaluator/export.rs) provides exact decimal text and currency in long format. [Portfolio positions](../../../../finstack-quant/portfolio/src/dataframe/valuation.rs) supplies analytical Float64 values. [ADR 0020](../conventions/0020-numerical-representation-and-rounding.md) governs monetary precision and [ADR 0009](../conventions/0009-missing-and-invalid-data.md) governs missing data.
- [Producer tests](../../../../finstack-quant-py/tests/test_to_arrow_producers.py), [consumer checks](../../../../finstack-quant-py/tests/test_arrow_interchange.py) and [IPC fixtures](../../../../finstack-quant-py/tests/test_core_table_arrow.py) cover the [Python wrapper](../../../../finstack-quant-py/src/bindings/core/table.rs). Read annotations from the Arrow schema. DataFrame checks qualify value transport.
