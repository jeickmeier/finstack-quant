# FACTOR-002: Covariance and sensitivity matrix invariants

**Decision status:** Accepted 2026-11-17 for checked covariance and sensitivity matrices.

**Implementation status:** Construction, restoration, writes and lookups enforce matrix shape, axis identity and the distinction between unknown and zero-risk factors.

**Validation status:** See the [2027-01-01 qualification results and limits](verification.md#verification-and-limits).

**Audit date:** 2026-11-05. **Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision

1. Require exact, unique, nonblank factor and position IDs and preserve their declared order. Admit finite entries and valid empty shapes. Check dimensions and capacity before allocation. Reject invalid writes without changing matrix state. Apply the same validation to construction and restoration. [Factor basis contract](factor-configuration.md).
2. Require exact numerical symmetry, nonnegative variances and zero covariance on each zero-variance axis. Check the positive-variance block on a unit-diagonal basis with the core PSD gate and zero pivot tolerance. Admit computed rank-deficient PSD inputs and reject computed indefiniteness. Retain the supplied covariance entries. Repair remains an estimator operation. [Core matrix contract](../core-numerics/matrix-factorization.md#accepted-decision-checked-matrix-factors-solves-and-correlation-admission).
3. Use typed errors for unknown IDs and out-of-range indices. A known zero-variance factor has zero variance and covariance, with undefined correlation. Preserve that distinction through host access and restoration.

## Current implementation and evidence

[Checked sensitivity matrices](../../../../finstack-quant/factor/src/sensitivity_matrix.rs) preserve declared empty axes, check capacity and bounds, and reject nonfinite writes before mutation.
[Covariance admission](../../../../finstack-quant/factor/src/covariance.rs) checks exact symmetry and zero rows on zero-variance axes. It tests the standardized positive-variance block at zero pivot tolerance and retains the original entries. Correlation on a known zero-variance axis is undefined. An unknown axis raises an error.

The independent three-factor equicorrelation boundary in `zero_pivot_is_enforced_on_the_active_block` has eigenvalues `1 − ρ` twice and `1 + 2ρ` once. At −0.5 the latter is zero. One binary64 step lower gives −2⁻⁵² and must fail, including on restoration with an additional cash axis.
For variances 18 and 72, covariance ±36 gives exact correlation ±1.
`failed_writes_leave_all_rows_intact` and `index_reads_reject_bounds_before_offset_arithmetic` cover mutation and indexing errors.

The [core normalization](../../../../finstack-quant/core/src/math/linalg/factor.rs) separates binary exponents and retains product, square-root and division rounding errors in both directions. Near a rounding midpoint and at the subnormal boundary it resolves the product or quotient with exact arithmetic. The zero-pivot admission rule is unchanged.

The Gram matrix of (1, −1, 0), (0, 6, −6) and (−7, 0, 7) has variances 2, 72 and 98, with covariances −6, −7 and −42. All correlations are exactly −0.5. Multiplying separately rounded standard deviations pushed the determinant below zero. The [rank-two controls](../../../../finstack-quant/factor/src/covariance.rs) also check the unequal correlations 1/√2, 5/√26 and 6/√52. The [core regressions](../../../../finstack-quant/core/src/math/linalg/tests.rs) distinguish a true tie from values on either side of the subnormal and normal rounding boundaries.

## Historical audit

The observations, test results and open issues below describe the earlier audit. The current implementation and qualification status appear above.

**Historical implementation status:** Implemented in part; compared with the code on 2026-12-27. Exact symmetry, mixed-scale PSD admission and typed errors for unknown factor IDs are in place. Nonblank covariance IDs, unique nonblank sensitivity IDs, a checked capacity for `zeros`, checked writes, typed errors for out-of-range indices in covariance reads and sensitivity writes, and an undefined correlation for a zero-variance factor remain pending.

**Historical validation status:** All 343 Factor Rust tests and 30 focused matrix tests passed on 2026-11-17 against current behavior. The accepted admission, mutation and lookup rules still need qualification.

### Observed choice and rationale

Use dense row-major covariance and positions-by-factors sensitivities, with exact factor-axis checks before risk. Covariance construction accepts positive semidefinite matrices through the core pivoted-Cholesky kernel; it does not repair a submitted covariance.

### Input domain and conventions

Covariance data has n² finite entries and unique ordered factor IDs. Sensitivity rows carry monetary exposure per factor coordinate; `from_rows` requires one row per position, one value per factor, finite entries, and a non-overflowing dimensions product. Empty axes are supported. Position identifiers and sensitivity factor identifiers are not independently deduplicated by `from_rows`.

### Algorithm stages

1. Build the covariance ID index and reject duplicates.
2. Call core `validate_covariance_matrix`: it requires finite entries, nonnegative variances, exact symmetry and zero covariance on a zero-variance axis, then checks PSD on the unit-diagonal correlation with zero pivot tolerance.
3. Cache standard deviations as sqrt(positive diagonal), otherwise zero, without replacing stored covariance entries.
4. Report correlation as covariance/(sigma_i sigma_j), or zero when either cached standard deviation is zero.
5. Deserialize covariance through the same constructor and rebuild caches. Deserialize sensitivity nested rows through `from_rows`, flatten them, and serialize back to rows.

### Selection and controls

ID-based covariance/variance/correlation lookups return a not-found error for an unknown ID, which Python raises as `KeyError` and JavaScript throws with kind `not_found`. A known factor with zero variance returns zero for all three. Index-based covariance accessors assert bounds. Sensitivity readers return errors for invalid indices; `set_delta` asserts bounds but accepts a nonfinite value. Factor-risk evaluation consequently rescans sensitivities for finiteness.

### Limitations, failures, and fallbacks

PSD is judged in floating point, so a matrix that is singular only in exact arithmetic can be rejected. `zeros` uses an unchecked `usize` product, unlike `from_rows` and the covariance constructor. A zero correlation does not say whether the factors are uncorrelated or one of them has zero variance; `FactorCorrelationMatrix` keeps the two apart.

### Alternatives and tradeoffs

Zero pivot tolerance permits computed semidefinite structure. Finite-precision arithmetic can still reject a mathematically PSD input. Unit-diagonal admission avoids making a large variance axis the tolerance scale for unrelated small axes. The covariance values used by risk remain in their supplied coordinates.

### Implementation and evidence

- [src/covariance.rs](../../../../finstack-quant/factor/src/covariance.rs) — inspected implementation.
- [src/sensitivity_matrix.rs](../../../../finstack-quant/factor/src/sensitivity_matrix.rs) — inspected implementation.

[Covariance](../../../../finstack-quant/factor/src/covariance.rs) and [sensitivity matrix](../../../../finstack-quant/factor/src/sensitivity_matrix.rs) tests cover exact symmetry, mixed-scale and rank-deficient PSD cases and unknown IDs. Qualify empty dimensions, checked writes, out-of-range indices and the undefined zero-variance correlation under the accepted contract.

## Follow-up tracking

Implementation reconciliation and qualification are tracked in the
[scope follow-ups](../FOLLOW_UPS.md#factor-models).
