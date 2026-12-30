# ARROW-001: Typed values, validity, precision and transport boundaries

**Decision status:** Accepted 2026-11-17 for typed Arrow export and preservation of missing and nonfinite results.

**Implementation status:** All twelve column variants export with the declared type and nullability. Both Float64 JSON variants preserve nonfinite values.

**Validation status:** On 2026-12-30 the adapter tests covered every payload type and all six nullable variants. Python tests covered exact monetary text, host scalar fidelity and IPC.

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. [Scope and exact coverage](README.md).

## Accepted decision

1. Map each declared table column variant to its corresponding plain Arrow type. Preserve source order, exact integer values and widths, and declared field nullability. Encode `None` as an Arrow null and retain present `NaN` and infinities as floating-point values.
2. Apply the [accepted core table wire contract](../core-numerics/contracts-and-diagnostics.md#accepted-decision-bounded-contract-loading-validation-and-diagnostics) to canonical envelope JSON. Encode finite Float64 values as numbers and present nonfinite values with the existing `"nan"`, `"inf"` and `"-inf"` sentinels. Reserve `null` for missing values in nullable columns. The owning operation defines when each state is valid under [ADR 0009](../conventions/0009-missing-and-invalid-data.md).
3. Keep units, currency, time conventions and contractual monetary precision with the producer. Plain Arrow primitives carry the values the producer supplies. Exact monetary exports require a producer-level representation that preserves the precision required by [ADR 0020](../conventions/0020-numerical-representation-and-rounding.md).

## Choice, domain and rationale

All supported result producers use the same enum-driven conversion. There is no instrument-specific dispatch or estimation. Numeric representation, units, currency, sign, period convention and missing-data meaning are supplied by the producer. The adapter neither calculates nor rescales a value, and role/metadata hints do not select another Arrow representation.

The [crate contract](../../../../finstack-quant/arrow-interchange/README.md) selects plain Arrow types and preserves nonfinite floating values. Direct Arrow export builds arrays from the typed representation. Each producer owns the precision and interpretation of the values it supplies.

## Ordered conversion and selection

1. Match `TableColumnData` exhaustively. Each required and nullable pair selects one of `Utf8`, `Float64`, `UInt32`, `Int64`, `Boolean` and `Date32`. The [type map](../../../../finstack-quant/arrow-interchange/README.md#column-type-map) lists all twelve variants.
2. Copy strings in source order after the [UTF-8 preflight](03-envelope-boundary-and-batch-assembly.md). Empty text remains present. Rust strings contain valid UTF-8 and the adapter applies no normalization.
3. Copy numbers and Booleans directly. Unsigned 32-bit and signed 64-bit integers keep their widths, including integers outside the exact range of binary64. Convert calendar dates to signed days since 1970-01-01.
4. Set field nullability from the variant even for empty, all-null and all-present columns. Only `None` clears validity. NaN, infinities and signed zeros remain present. Physical values under null slots have no consumer-facing meaning.
5. Pass each field and array to [schema construction](02-schema-order-and-metadata.md) in declaration order. Rows stay in producer order.

## Precision, time and JSON boundaries

Only calendar date variants become `Date32`. A date-looking string stays text and an integer has no inferred time unit. The adapter applies no day count, timezone conversion or financial convention.

The [Statements long export](../../../../finstack-quant/statements/src/evaluator/export.rs) supplies normalized exact decimal text in `amount` alongside `currency` and an analytical Float64 `value`. A USD input of `9007199254740992.01` retains its cent in the text. At that magnitude binary64 spacing is two dollars, so the numeric field holds `9007199254740992.0`. Consumers requiring contractual precision need the amount and currency together. The [portfolio position export](../../../../finstack-quant/portfolio/src/dataframe/valuation.rs) calls `Money::amount()` upstream. Its Float64 columns and currency labels cannot recover discarded precision.

The [core JSON adapters](../../../../finstack-quant/core/src/table.rs) encode present nonfinite values with sentinel strings. Direct Arrow export takes typed inputs without a JSON conversion.

## Alternatives, limitations and failures

Replacing NaN with null would merge states a producer may distinguish. Rejecting all nonfinite values would exclude legitimate undefined results. ADR 0009 assigns availability and validity to the owning operation. Decimal and timestamp fields would require explicit envelope variants and producer conventions. Metadata alone cannot select those representations.

## Evidence and limitations

- [Rust adapter tests](../../../../finstack-quant/arrow-interchange/src/lib.rs) compare every array with fixed values, including dates before the epoch, Unicode, empty text and missing entries. Additional cases cover integer extrema, signed zeros, NaN, both infinities and nullable columns with no rows, no nulls or only nulls.
- [Statement producer tests](../../../../finstack-quant-py/tests/test_arrow_interchange.py) pass an exact Decimal through the evaluator, export, repeated C streams and IPC. [Host tests](../../../../finstack-quant-py/tests/test_core_table_arrow.py) use independently supplied IPC values to check full-width integers, nulls, signed zero and nonfinite values through PyArrow, Polars, native dictionaries and pandas.
- These checks qualify transport. They make no claim about pricing accuracy, preservation of NaN payload bits or an inverse Arrow-to-envelope conversion.
