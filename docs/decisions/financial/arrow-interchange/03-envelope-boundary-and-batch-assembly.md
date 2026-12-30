# ARROW-003: Envelope admission, batch assembly, resource limits and export direction

**Decision status:** Accepted 2026-11-17 for checked single-batch export and UTF-8 size validation.

**Implementation status:** The adapter validates the envelope and checks each string column before allocating arrays. It returns one batch or a validation error for rejected input.

**Validation status:** The 2026-12-30 tests check the exact signed offset limit and the first excess byte using bounded input storage. Typed empty columns and zero-column batches retain their shape.

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. [Scope and exact coverage](README.md).

## Accepted decision

1. Validate the envelope through the [core table contract](../core-numerics/contracts-and-diagnostics.md#accepted-decision-bounded-contract-loading-validation-and-diagnostics) at `to_record_batch` before allocating Arrow buffers. Reject blank or duplicate column names, inconsistent lengths or row counts, and positive row counts with zero columns. Preserve valid 0×0 tables and zero-row tables with typed columns.
2. Keep Arrow `Utf8` for both string variants. Before constructing arrays, use checked byte counting to enforce `i32::MAX` total UTF-8 payload bytes per column. Count present strings, with empty strings and nulls contributing zero bytes. Return a column-specific `Error::Validation` when the limit would be exceeded. Ordinary allocator exhaustion remains outside the returned-error contract.
3. Return one fully materialized `RecordBatch` on success. Supply the validated row count explicitly and retain Arrow's final consistency checks and the existing Python `ValueError` mapping for validation failures. The Rust adapter exports from `TableEnvelope`; Python's separate `ArrowTable` API owns its IPC features.

## Choice, domain and rationale

The core envelope owns name and shape invariants. The Arrow adapter owns representability in `Utf8`. Passing an explicit row count supports 0×0 batches and owned arrays give each batch an independent lifetime.

## Ordered computation and actual controls

1. Call [`TableEnvelope::validate`](../../../../finstack-quant/core/src/table.rs) before allocating fields or arrays. Core also validates construction and restoration and keeps envelope state private.
2. Preflight every `String` and `NullableString` column. Start each offset at zero, skip missing values and use checked conversion and addition of UTF-8 byte lengths into an `i32`. An unrepresentable length or sum returns `Error::Validation` naming the column and byte limit.
3. Materialize [typed arrays](01-typed-values-and-null-semantics.md) and [schema metadata](02-schema-order-and-metadata.md) in declaration order. Supply `table.get_row_count()` through `RecordBatchOptions`.
4. Call `RecordBatch::try_new_with_options` for final consistency checks. Map returned Arrow and serialization errors to core validation errors. The [Python wrapper](../../../../finstack-quant-py/src/bindings/core/table.rs) uses [`core_to_py`](../../../../finstack-quant-py/src/errors.rs) to map validation failures to `ValueError`.

## Resource and failure boundary

Each column can contain up to 2,147,483,647 present UTF-8 bytes. The preflight reads string lengths without copying payloads. This avoids offset overflow in Arrow constructors, the risk identified in the November review of Arrow 57.3.2. The [current lockfile](../../../../Cargo.lock) selects Arrow 60.2.0.

The exporter copies typed data into a single batch. The Python C stream can subsequently share its buffers. The byte check imposes no total memory cap and gives no guarantee against allocator exhaustion.

## Supported direction, alternatives and tradeoffs

The Rust adapter exports only. Larger offsets would change the agreed field type and chunking would change the return contract. IPC and stream consumption belong to Python's separate `ArrowTable` API.

## Evidence and limitations

[Adapter tests](../../../../finstack-quant/arrow-interchange/src/lib.rs) export both string variants and exercise the production offset check with repeated references to a 64 KiB multibyte block. The check accepts the exact limit with and without nulls and empty strings, then reports the offending column for one additional byte. The tests avoid constructing a multi-gigabyte batch. They also cover 0×0 batches, typed empty columns and populated batches. [Core tests](../../../../finstack-quant/core/src/table.rs) cover invalid names, inconsistent lengths and malformed restored state.
