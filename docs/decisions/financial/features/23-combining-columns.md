# FEATURES-023: Weighted row average of several columns

**Decision status:** Accepted 2026-12-27.

**Implementation status:** Implemented as `combine_columns`.

**Validation status:** Values checked against exact rational averages and numpy masked averages prepared outside the suites. Rust, Python and WASM read the same [references](../../../../finstack-quant/features/tests/data/reference_panels.json).

## Accepted decision

1. For each row, return `sum(w * x) / sum(|w|)` over the columns present on that row. Weights are finite numbers in column order and default to 1 each. Only their proportions matter.
2. A negative weight flips its column's sign. The divisor adds up sizes, not signed weights, so weights 1 and −1 give half the difference and never divide by zero.
3. A column with weight zero is ignored, gaps included. Of the others, a row needs `min_count` present columns, by default all of them. A row with fewer is missing. The weight of a missing column leaves the divisor, so the present columns keep their proportions.
4. Reject an empty column list, unequal lengths, a weight count that differs from the column count, weights that are all zero, and a `min_count` above the number of columns with a nonzero weight.
5. Offer no plain sum. With nothing missing and sizes that add up to 1, the average is the weighted sum. A sum with gaps would change scale from row to row.
6. Keep the function outside `transform_panel`, whose operations read one column ([record 003](03-pipeline-and-wire-contract.md)).

For values 1, 0.5 and −2 with weights 0.4, 0.4 and −0.2 the average is 1. With the second column missing on a row holding −0.5 and 1, the divisor is 0.6 and the average is −2/3.

## Evaluation

Each present weight is divided by the largest present size and then by the sum of those ratios, so neither the weights nor their sum leaves the finite range. Core's `scaled_dot` adds the products with compensation. Two values of 1.7e308 average to 1.7e308 although their sum cannot be represented. A share below the normal range, or a sum that rounding pushes past the finite range, is recomputed from the original weights with core's exact `WeightedTotals`. The largest gap found to the exact weighted mean was 4e−16, at about 3% of its cost.

## Alternatives

- **Divide by all weights, present or not.** A missing score would then count as zero, which moves the row towards the middle without saying so.
- **Divide by the signed sum.** Undefined for a long-short pair of scores, and it changes the sign of the result when the negative weights dominate.
- **Core's exact weighted mean.** Same result to rounding at about 38 times the cost, so it is kept for the rows that need it.
- **`CompiledExpr` in core.** It evaluates a weighted sum over named columns, but a gap in one column makes the row missing, and it has no divisor over the present weights.

## Evidence

- Owning [function](../../../../finstack-quant/features/src/multi.rs): `combine_columns`. Sum: [`scaled_dot`](../../../../finstack-quant/core/src/math/summation.rs).
- [Rust](../../../../finstack-quant/features/tests/features/reference_panels.rs), [Python](../../../../finstack-quant-py/tests/test_features_reference_panels.py) and [WASM](../../../../finstack-quant-wasm/tests/facade/features_reference_panels.test.mjs) reference tests.
