# ARROW-002: Ordered schema, semantic roles and JSON metadata

**Decision status:** Accepted 2026-11-17 for ordered schema and advisory metadata.

**Implementation status:** The exporter preserves column order and scopes optional annotations to the field or schema.

**Validation status:** On 2026-12-30 Rust tests covered all roles, omission, nested metadata and repeated exports. Python tests checked the Arrow schema across streams and IPC.

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. [Scope and exact coverage](README.md).

## Accepted decision

1. Preserve producer row and column order, exact column names, declared types and nullability. The [core table contract](../core-numerics/contracts-and-diagnostics.md#accepted-decision-bounded-contract-loading-validation-and-diagnostics) governs name and shape admission.
2. Carry optional field roles under `finstack:role` using the core role spellings. Carry nonempty typed JSON metadata objects under `finstack:metadata` on the field or schema where they belong. Omit absent roles and empty maps. Treat both roles and metadata as advisory annotations. Serialize embedded strings as text.
3. Repeated exports of the same envelope preserve equivalent fields, values and annotations. JSON member order, Arrow metadata key order and IPC byte identity are outside the contract.

## Choice, domain and rationale

Each field retains the envelope column's name, declared type and nullability; optional semantic information travels separately in Arrow metadata. This supports identifiers, time-like axes, model measures and attributes without interpreting their economic meaning. The [crate README](../../../../finstack-quant/arrow-interchange/README.md) documents the two fixed metadata keys and omission of absent information. No metadata-based pricing, unit conversion or table reconstruction is selected.

Carrying annotations alongside the typed arrays lets consumers discover finstack hints without changing how they read the values. Metadata retention depends on the host consumer.

## Ordered construction and selection

1. Iterate `table.get_columns()` in declaration order. Pair each field with its array and preserve the validated name exactly, including case. [ARROW-003](03-envelope-boundary-and-batch-assembly.md) governs admission.
2. When the column has a role, insert its `TableColumnRole::as_str()` spelling under `finstack:role`. The four spellings are `dimension`, `index`, `measure` and `attribute`. Roles impose no type constraint.
3. Serialize each nonempty column map as one JSON object under `finstack:metadata`. Embedded strings remain literal text. A nested member named `finstack:role` cannot overwrite the Arrow role. An empty map omits the key, while a map containing a null-valued member remains present.
4. Serialize nonempty table metadata separately under the same key on the schema. Table and field maps have independent scopes and never merge.

## Ordering, errors and repeated export

The adapter borrows its input and builds fresh arrays and schema on every call. Repeated exports preserve equivalent values and annotations. Consumers can compare decoded JSON objects without relying on map iteration order or IPC bytes.

Metadata serialization errors return `Error::Validation` identifying the column or table. The maps already contain typed JSON values. Embedded strings need no additional parsing.

## Alternatives and tradeoffs

Flattening annotations would change namespacing and typed JSON values. The exporter does not use metadata to enforce currency, scale, sign or provenance. Consumers cannot distinguish an empty map from an absent annotation after export.

## Evidence and limitations

- [Rust tests](../../../../finstack-quant/arrow-interchange/src/lib.rs) verify exact names and order, all four role spellings, omitted roles, empty maps, nested arrays and objects, literal text, null-valued members, reserved keys and repeated export.
- [Statements tests](../../../../finstack-quant-py/tests/test_arrow_interchange.py) check all roles and the layout and source on repeated PyArrow streams and after IPC restoration. [Host tests](../../../../finstack-quant-py/tests/test_core_table_arrow.py) also check nested field and schema metadata on an empty typed IPC table.
- Use the Arrow schema to read annotations. The pandas and Polars checks cover column order, values and missing data. DataFrame conversions carry no guarantee of Arrow metadata or declared field nullability.
