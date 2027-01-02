# SCENARIOS-012: Forecast mutation and economic rate-binding conversion

- Decision status: **Accepted 2026-11-15 — complete typed forecast inputs, dated rate conversion, evaluation and atomic reporting package.**
- Implementation status: **Implemented in the scenario worktree.** The historical observations below describe the original implementation.
- Validation status: **Scoped controls and independent review completed.** All 18 statement integration cases passed, including parametric discount binding and late check failure. Both hosts exercise dated zero rates and rollback with missing tenor. Independent controls cover signed and Decimal amounts.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for checked scenario forecast shocks and rate bindings

1. **Change existing forecast inputs.** Bind the exact node in the staged
   runnable model and visit its stored nonactual cells in canonical period
   order. A missing node or zero eligible cells fails, including for a
   zero shock. Preserve historical observations, missing cells, masks,
   availability dates, formulas and forecast methods. The Statements
   evaluator owns visibility, precedence and use of each changed input.
   [Statement timelines and values](../statements-contracts/01-model-timeline-and-values.md#accepted-decision-for-model-timelines-values-and-readiness) ·
   [Evaluation precedence](../statements-evaluation/01-graph-precedence-and-prepared-plans.md#accepted-decision-for-dependency-graphs-cell-precedence-and-prepared-evaluation).

2. **Use checked typed assignment and scaling.** Assign a finite scalar
   or exact Decimal Money in the node’s currency, using the admitted
   Statements wire value. For finite percent `p`, scale signed values
   by `1+p/100` with checked arithmetic and model admission. An
   explicit `−100%` gives zero. Percentages below `−100%` reverse
   the sign of nonzero values. Admit the percent and form the Money
   multiplier in Decimal under the Money contract before checked scaling.
   Any invalid conversion, unit or calculation aborts the transaction.
   [Money arithmetic](../core-conventions/012-money-decimal-precision.md) ·
   [Statements wire contract](../statements-contracts/16-wire-schema-and-errors.md).

3. **Bind a typed source and resolved dates.** Elect an exact discount
   source or an exact index-to-projection source association. Require
   resolved start and end dates with start before end, explicit output
   day count and required context, and explicit Simple, Continuous or
   Periodic compounding. Each endpoint uses the elected source’s own
   clock and tail policy. Retire discount-first lookup, inferred
   calendar adjustment, numeric tenor reconstruction and the adapter
   last-knot tolerance. Assign one annual decimal curve-implied input
   to every eligible cell of the elected scalar node. Fixings,
   contractual coupons and period-specific projections have separate owners.
   [Discount source](../core-market/discount-evaluation.md) ·
   [Projection source](../core-market/forward-projection.md).

4. **Preserve accumulation on the elected quote basis.** Admit both
   positive finite endpoint factors and compute the stable log
   difference `L=log(factor_start)−log(factor_end)`. For positive
   output year fraction `u`, the annual decimal objectives are
   Continuous `L/u`, Simple `expm1(L)/u`, and Periodic(m)
   `m×expm1((L/u)/m)`. Reuse the checked core equivalents and
   enforce each returned rate’s domain and representation. Equal
   admitted source coordinates give zero when output accrual is
   positive. A zero or otherwise invalid output accrual fails.
   [Checked compounding](../core-numerics/compounding.md).

5. **Apply the ordered phase and evaluate once.** Apply configured
   bindings in request order against the final shocked market.
   Apply inline operations in original relative order. Inline
   bindings are local to the run. Evaluate every active phase once,
   including valid identities, using the explicit full snapshot or
   inclusive dated cutoff and applicable staged market inputs.
   Publish the candidate inputs, checked evaluation, provenance and
   completed check outcomes together. Required failures abort the
   full scenario.
   [Accepted scenario execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution) ·
   [Statement information set](../statements-contracts/02-authoring-and-availability.md#accepted-decision-for-authoring-imports-and-observation-availability).

6. **Report actual input effects and evaluated results.** Retain the
   action, node, period and before-and-after typed values, plus exact
   source and quote basis for a rate binding. Distinguish valid
   identities from changes, configured outcomes from inline operations,
   and stored input effects from evaluated cells and their provenance.
   Use the same Rust validation and typed errors in Python and WASM.
   Record 017 owns report and replay representation.
   [Statements result contract](../statements-evaluation/13-result-units-and-exports.md) ·
   [Reporting record 017](17-reports-and-replay.md).

## Independent calculation checks

- The signed forecast `−80` changes to `+40` at `−150%`, to
  zero at `−100%`, and to `−100` at `+25%`. The Decimal
  factor for a `+1e−15%` shock to `1e20` adds 1000 currency
  units. Preforming that factor in binary64 rounds it to one.
- Endpoint factors `1` and `.98` over ACT/360 `181/360`
  imply accumulation `1/.98`. Simple gives `4.059082%`,
  Continuous gives `4.018218%`, and Periodic(2) gives
  `4.058855%` to six decimal places in percent.
- Starting with a configured `4%`, `+25%` followed by
  assignment to `6%` ends at `6%`. Reversing the inline
  operations gives `7.5%`. An inclusive April 25 cutoff admits
  an April 25 observation and excludes a May 15 revision.

## Implementation evidence

[Statement staging](../../../../finstack-quant/scenarios/src/engine/statements.rs)
validates the opening model privately. The active phase receives the final
market, ordered configured assumptions and original inline requests. It
runs the Statements evaluator once with the supplied information cutoff
and optional check suite. [The scenario runner](../../../../finstack-quant/scenarios/src/engine/runner.rs)
commits only after validation of the complete report.

[Input edits](../../../../finstack-quant/scenarios/src/adapters/statements.rs)
visit existing nonactual values in period order. Money assignments require
the same currency, and Money scaling delegates to the Decimal owner.
[The binding specification](../../../../finstack-quant/scenarios/src/spec/types.rs)
carries the exact source, both endpoint dates and the annual quote basis.
The discounting owner admits both pillar-based and
[analytic NS/NSS discount sources](../core-market/parametric-discount.md).
A discount binding reports its elected role as `Discount` on a
`WrongCurveType` error, preserving the requested identifier and the
actual stored kind. Core's `Discount or Parametric` diagnostic names the
two concrete evaluators that supply that one role.
An overnight alias resolves through its registered projection relationship.
Controls require the registered index, a zero from two unit factors and
a 3% continuous quote from a flat 3% Nelson–Siegel source.
The adapter uses both dated factor evaluations, the stable log ratio and
checked core compounding conversion. Numerical range errors abort the run,
including an unrepresentable intermediate in checked Simple conversion.
[Statement evidence](../../../../finstack-quant/scenarios/src/report/statements.rs)
keeps the ordered typed inputs separate from the evaluated cells, checks
and provenance. Fresh publication uses that single owner evaluation.
[External restoration](../../../../finstack-quant/scenarios/src/report/envelope/snapshot.rs)
runs a new evaluation against the admitted final inputs. It requires
canonical equality of the original and reproduced results, including
derived and untouched cells, check outcomes and diagnostic details.
Only host execution time is excluded. The restoration controls replace
an actual, a formula result or a check's evaluated count and recompute
the application digest to test this distinction.

[Integration controls](../../../../finstack-quant/scenarios/tests/integration/statement_test.rs)
cover the worked examples, a missing cell, an actual hidden by the cutoff,
a check execution failure after a market change and the February 29
interval with equal NL/365 source coordinates. The same interval has
positive ACT/360 output accrual and zero NL/365 output accrual.

The approved control updates preserve the original numerical comparisons
for stored forecast values. For generated-only cells, the rejected
operation leaves Q1 at 100 and quarterly 5% growth at 105, 110.25 and
115.7625, or the forward-filled rate at 5%. With those inputs explicitly
stored, the 10% shock still yields 115.5, 121.275 and 127.33875. The
one-year continuous binding still yields .04082199452025517. For the
binary64 input nearest .96, a 90-digit Decimal calculation of the negative
logarithm starts .040821994520255166562. For exact decimal .96 it starts
.040821994520255129555.
Both controls keep their previous absolute tolerances of 1e−9 and
1e−12 respectively.

The dated projection controls run without tenor metadata. The original
flat 4% ACT/365F projection over January 1 to April 1, 2026 has log
growth .04 × 90/365. Annualizing on ACT/360 gives .03945205479452055.
[Python](../../../../finstack-quant-py/tests/test_risk_horizon.py),
[WASM](../../../../finstack-quant-wasm/tests/facade/risk_horizon.test.mjs)
and Rust also exercise equal unit endpoints. The retired undated input
is rejected with the caller's 200 intact. The dated binding sets the
forecast to exactly zero. The three hosts check the exact USD 1,000
increase in the Decimal example above.

## Observed choice and rationale at the audit revision

Observed choice: adjust only stored values belonging to periods marked non-actual, preserving actual historical values and money currencies. Rate bindings calculate one dimensionless scalar from a curve and assign it to every forecast period of the selected node: each explicit forecast entry and, for a node with a forecast spec, each spec-driven forecast period (as an explicit value, which outranks the spec). They do not derive period-specific forward rates for each forecast period.

## Forecast algorithm and outcome

Collect non-actual period IDs from the model and look up the exact node. The targets are every forecast period holding an explicit value and, when the node carries a `ForecastSpec`, every other forecast period too. Explicit values are adjusted in place: percentage adjustment carries `pct: f64` directly (`ForecastEdit::Scale`), scaling scalars with checked finite/underflow arithmetic and scaling `Money` in exact `Decimal` via `Money::checked_scale_pct(pct)`, which evaluates `self * (1 + pct / 100)` from `pct`'s shortest decimal representation in arbitrary precision with one half-even `Decimal` rounding (yielding `6e-28` for `+30%` on `5e-28`, `1e-28` for `+10%` on `1e-28` without delta underflow, preserving tiny shocks on large amounts, and mapping `-100%` to `Money::zero`). Assignment preserves scalar versus amount representation and the amount's currency. A spec-driven period receives an explicit value, which outranks the spec (Value > Forecast): a percentage shock writes its evaluated value (model evaluated against the scenario market at the scenario date) scaled by the same helper, and an assignment writes the assigned value, in the node's currency when it is monetary. Each call returns the number of values changed.

**Nothing to change:** a forecast shock on a node with no explicit forecast value and no forecast spec is a validation error, raised before any mutation together with the missing-node check. A rate binding that assigns no forecast value records `RateBindingNoForecastValues` and is not counted. A scalar overflow/underflow or money error aborts the edit and is reported as a warning without mutating that cell.

## Rate-binding algorithm and conventions

Reject a target node declared monetary or containing any monetary value, including an actual-period amount. Prefer a discount curve with the exact ID; if absent, fall through to a forward curve while preserving `WrongCurveType` errors (for example when a hazard curve occupies the target ID). The same scalar-rate node may carry previous values, but the binding does not require them to be within a rate range.

For a discount curve, convert the binding tenor from the **curve base date**, ModifiedFollowing and optional context calendar, on the curve's day count. Reject times beyond the last visible knot by more than `1e-8`. Read continuous zero rate `z` at native time `t`. Recompute the same tenor's year fraction `u` using the requested output day count (default curve day count), rejecting non-finite or non-positive `u` before dividing. Convert continuous rate `z*t/u` to requested compounding over `u`, preserving `exp(z*t)` accumulation.

For a forward curve, the binding tenor identifies the forward **start** from curve base, with the same adjustment. Read the simple forward `F` at that start. Reconstruct an accrual tenor from `curve.tenor()` on its native day count, advance from the start, and calculate native accrual `τ` and output accrual `u`. Require finite positive `τ` and `1+F*τ>0`. Convert the continuous equivalent `log(1+F*τ)/u` to requested simple/periodic/continuous compounding over `u`. The output conversion requires a positive finite year fraction and a finite resulting rate. It works from the log growth, so a positive factor below about `5.6e-309`, whose reciprocal overflows, can still bind. A continuous or periodic rate binds whenever the result is finite. A simple rate forms the accumulation before dividing by `u`, so it fails when the accumulation overflows, even over more than one year, where the rate itself could still be finite.

The tenor boundary check concerns the queried start for forwards, not a separate end-of-curve forecast horizon. Without a calendar, the underlying tenor helper does not add holiday awareness. Day count and compounding come from `RateBindingSpec`; omitted compounding selects **Continuous** through `Compounding::default()`.

## Selection and evidence

Existing context bindings run after market shocks; inline bindings and percent/assignment operations then run in their original order. A missing statement model, a missing node and a binding to a curve in neither the discount nor the forward collection are errors raised before any mutation; other binding failures become warnings. The engine does not evaluate the model (the discarded phase-4 re-evaluation was deleted); the model remains the shocked input specification, and callers evaluate it for results.

Owning source: [adapters/statements.rs](../../../../finstack-quant/scenarios/src/adapters/statements.rs), [engine/statements.rs](../../../../finstack-quant/scenarios/src/engine/statements.rs). Inspected unit tests preserve actual values and compare discount/forward conversions to accumulation formulas, including Act365F-to-Act360 output. [Statement integration tests](../../../../finstack-quant/scenarios/tests/integration/statement_test.rs) locate monetary-node rejection and nonmutating invalid-rate-conversion assertions. These are conversion/contract checks; they do not validate an accounting forecast policy.

Period-specific binding, creating forecast cells, changing forecast assumptions rather than values, and explicit result return are alternatives.

## Follow-up tracking

Closed on 2027-01-01 after [scoped verification](README.md#verification-results)
and independent review against the reconciliation baseline. The
[register](../FOLLOW_UPS.md#scenarios) retains product dependencies.
