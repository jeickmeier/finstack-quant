# FEATURES-002: Operation selection, strict parameters, missing values and failure policies

**Decision status:** Accepted 2026-11-17.

**Implementation status:** [Production code](../../../../finstack-quant/features/src/types.rs). Dispatch checks controls before processing rows. Observation gaps and numerical failures remain distinct through host conversion.

**Validation status:** [Controls](../../../../finstack-quant/features/tests/features/admission_contract.rs) cover duplicate controls, invalid values and error boundaries. See [verification and limits](README.md#verification).

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See [scope and source ledger](README.md).

## Accepted decision

1. Validate requests before processing rows, including empty input. Use canonical operation names and operation-specific parameter allowlists. Parameters may be omitted. Reject explicit JSON null, unknown parameters, and incorrect types. Use explicit portable integer bounds across Rust, Python, and WASM. Keep window defaulting to 1 and min_periods to window. A valid window below an estimator's sample floor yields missing results.
2. Treat absent observations, NaN, and infinities as missing. Preserve finite values and normalize signed zero. Each operation defines observation eligibility. FillMissing explicitly fills gaps, IsFinite marks finite rows, and NanMask marks missing rows, including infinities.
3. Fail the whole call on numerical error, including an unrepresentable computed statistic. Detect invalid intermediate arithmetic even if a later step would produce a finite value. Reserve missing outputs for documented unavailable cases. [Missing and invalid data conventions](../conventions/0009-missing-and-invalid-data.md).

## Historical audit

The following observations and evidence describe the earlier audit. The current implementation and validation status appear above.

**Earlier implementation assessment.** Canonical dispatch, parameter allowlists, missing-data helpers, and final finiteness checks are implemented. Explicit null rejection at all boundaries, portable integer limits, and intermediate arithmetic checks require reconciliation.

**Earlier validation.** Independent fill and mask examples checked absent values, NaN, infinities, and signed zero. Rust fixtures were inspected. Portable limits and numerical failures still need host qualification.

## Observed scope and actual selection

The three operation enums select 23 time-series, 16 cross-sectional and three pairwise operations. `FromStr` deserializes their canonical snake_case serde names; `ALL`, `names` and `param_keys` describe that surface. Public entry points receive typed selectors. Parameters remain optional JSON values, parsed and validated before any entity or partition is evaluated, including empty input.

## Ordered rules

1. Check aligned lengths, reject a supplied parameter value unless it is an object, and reject every key outside the selected operation's allowlist. `None` means absent parameters; a direct `Some(Value::Null)` is not an empty object. Panel serde turns its optional `params: null` into `None`.
2. Parse integer controls as positive JSON unsigned integers representable as target `usize`. Zero, negatives, fractions and oversized values fail. Floating controls must be finite numbers; booleans must be actual JSON booleans. Missing keys use operation-specific defaults; a present null value fails the scalar parser.
3. `window` defaults to 1 and `min_periods` defaults to `window`; both are positive and `min_periods <= window`. Algorithmic sample floors may exceed the requested window and then produce all-missing outputs, without rejecting that otherwise valid request. Required `span` and `half_life` have no default.
4. `finite` maps `None`, NaN and either infinity to missing and canonicalizes either signed zero to positive zero. Algorithms exclude these inputs according to their own window/current-row policies. Thus nonfinite *input* and nonfinite *computed result* are treated differently.
5. Every public transform checks emitted `Some` values for finiteness. The first nonfinite output in original row order gives `Validation("non-finite feature result at row ...")`; earlier eager/domain/solver checks can fail first. No partial result is returned. Internal overflow that becomes a finite value later is not detected by this final scan.

Cross-sectional `fill_missing` emits the finite input or finite `value` (default 0). `is_finite` emits 1 for finite input, otherwise 0; `nan_mask` is its complement and covers None and infinities as well as NaN. These explicit selections fill all rows, unlike ordinary transforms. All three still require aligned partition keys and reject unused parameters.

## Rationale, alternatives and limits

Strict parameters catch misspelled controls. Output checks prevent serialization from silently converting failures into missing values. Each operation's zero-valued degeneracy conventions are owned by its decision record. [ADR 0009](../conventions/0009-missing-and-invalid-data.md) scopes its contiguous performance-panel rules to analytics.

Alternatives include rejecting nonfinite input, preserving its cause, or partition-local failure reporting. None is selected. Target `usize` width means the accepted maximum integer is not inherently cross-target identical. No general unit/rate/frequency validation exists because values are untyped f64 columns.

## Evidence

- Owning [parameter/missing/output helpers](../../../../finstack-quant/features/src/types.rs): `reject_unknown_params`, scalar parsers, `window_params`, `finite`, `validate_output`; enum and dispatch controls in [time-series](../../../../finstack-quant/features/src/timeseries.rs), [cross-sectional](../../../../finstack-quant/features/src/cross_sectional.rs) and [multi-input](../../../../finstack-quant/features/src/multi.rs).
- Inspected `invalid_parameters_fail_before_any_window_is_ready`, `signed_zero_never_creates_a_rank_signal`, `finite_results_survive_json_and_overflow_is_an_error` in [audit regressions](../../../../finstack-quant/features/tests/features/audit_regressions.rs). The last covers an overflowing rolling sum, not every internal intermediate.
- Inspected `transform_cross_sectional_supports_weight_and_missing_ops`, typed dispatch and removed-alias cases in [transform tests](../../../../finstack-quant/features/tests/features/transforms.rs).

Evidence inspected here does not establish every host error mapping.

See the [baseline review](README.md#baseline-review) and [Features register](../FOLLOW_UPS.md#features).
