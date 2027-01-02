# SCENARIOS-001: Specification validation and ordered composition

- Decision status: **Accepted 2026-11-15 — complete specification validation, ordered composition and roll-admission package.**
- Implementation status: **Implemented.** Explicit identity, coordinate mode, ingress validation and ordered composition are implemented.
- Validation status: **Scoped controls and independent review completed.** Explicit composition IDs, stable order, nested duplicate rejection and mandatory coordinate modes passed Rust and host admission checks. The historical c1 control remains intact.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for checked scenario specifications and ordered composition

1. **Compose ordered blocks.** Stably sort the immediate inputs by
   ascending priority, retaining supplied order on ties. Concatenate
   their operation lists intact. A previously composed input remains
   one block. Reuse the lowest input priority on the result and use
   `0` for an empty input. Preserve repeated actions and intermediate
   states without netting, cancellation or deduplication. Priority
   governs composition. [Execution record 002](02-execution-and-partial-success.md)
   owns the application phases.

2. **Require an explicit result ID and one hierarchy policy.** The
   caller supplies the exact nonblank result ID. Admit a named empty
   scenario as a reference case. Keep `MostSpecificWins` as the
   default, persist the effective policy, and reject different
   effective policies even if one input has no hierarchy action.
   The default also applies to empty composition.
   [Accepted hierarchy rules](../core-market/hierarchy-selection.md#accepted-decision-typed-selection-and-explicit-ordered-overlap) ·
   [Hierarchy record 003](03-hierarchy-resolution.md).

3. **Validate through one checked Rust contract.** Use the same
   validation at checked construction, strict JSON load, restoration,
   composition and execution. Python and WASM delegate to Rust.
   Reject unknown or duplicate fields, nonfinite values, blank required
   IDs, malformed tenors or selectors, and repeated members within a
   single target list. Validate even before precedence or an intentional
   no-op. Preserve scenario ID, operation position and offending field
   in errors where applicable. Require explicit applicable node-matching
   and binding-compounding controls.
   [JSON object interoperability](https://www.rfc-editor.org/rfc/rfc8259#section-4) ·
   [Accepted compounding](../core-numerics/compounding.md#accepted-decision-explicit-compounding-conversion-and-periodic-spreads).

4. **Make units and operation types explicit.** Use basis points for
   rate and spread shocks, separate relative-percent operations for
   commodity prices, absolute points for volatility indices and
   additive decimal correlation increments (`0.01` is one percentage
   point). Require FX percentages above `−100` and equity,
   instrument-price and quoted-volatility percentages at or above
   `−100`. Signed commodity and forecast shocks follow their owners'
   domains. Retire the global `HazardBumpMode` and `FirstOrderShift`.
   Author native hazard-intensity shocks and exact CDS quote replay
   as distinct operations.
   [Accepted commodity price shocks](../core-market/price-curves.md#accepted-decision-explicit-level-pillars-and-parameter-shocks) ·
   [Accepted hazard shocks](../core-market/hazard-quotes-and-risk.md#accepted-decision-explicit-cds-observations-hazard-risk-and-recovery).

5. **Validate intentional no-ops and exact active targets.** Admit
   valid zero shocks and preserve `None` for all buckets and an explicit
   empty list for none where the grid owner supports it. Reject empty
   required target lists and attribute selectors. Bind active targets by
   exact namespace, kind and ID against the applicable execution state.
   Missing, wrong-kind or unsupported active targets fail, including
   on a zero shock.
   [Accepted typed market lifecycle](../core-market/context-lifecycle.md#accepted-decision-typed-targets-and-atomic-context-lifecycle).

6. **Allow one forward roll with explicit intent.** Select the roll
   method and whether shocks continue after it. A roll with
   `apply_shocks=false` must be the sole operation. Enforce this with
   the single-roll limit before execution and on the composed result.
   Active instrument mutations require an inventory. Roll carry admits
   an optional inventory. [Roll record 013](13-market-time-roll.md)
   owns resolved date rules and roll mechanics.

## Implementation evidence, 2027-01-01

The caller supplies the composed ID, including for an empty reference case.
Joining source labels remains a display operation. The pairs `[a+b, c]` and
`[a, b+c]` used to collide under the Python addition operator. The approved
contract retires that operator and the implicit interpolation election.
A single interpolated node can move every pillar. Absence therefore cannot
stand for an authored interpolation request.

[Composition](../../../../finstack-quant/scenarios/src/spec/scenario.rs)
checks every input, orders whole blocks stably and rechecks the assembled
specification including adjusted template offsets.
[Admission](../../../../finstack-quant/scenarios/src/spec/validation.rs)
separates structural inspection from checked publication. Strict JSON ingestion
checks nested duplicate keys before constructing maps. Generic restoration
also checks scenario semantics. [Specification controls](../../../../finstack-quant/scenarios/src/spec/tests.rs)
exercise ambiguous component labels, named empty composition, node-mode
omission and multiple invalid operations. The selected-target ruling also
applies to templates and zero changes. Every active target must bind.

Standalone `OperationSpec::from_json` admits a single operation through the
strict core JSON reader and the same Rust validation. `OperationSpec::to_json`
validates before encoding a numeric shock. This prevents a nonfinite shift
from being published as JSON null. Python JSON and pickle publication and
the WASM operation reader use those checks. A typed constructor can still
build a pending operation for inspection. [Host admission tests](../../../../finstack-quant-py/tests/test_scenario_admission.py)
cover nonfinite scalar and node shifts and distinguish an integer 1 bp
detachment from Boolean selectors. [Shared error fixtures](../../../../finstack-quant-py/tests/test_scenarios_wasm_parity.py)
retain explicit validation and check both JSON directions.

## Independent calculation checks

- Starting at `100`, the ordered `+10%` and `−10%` operations give
  `100 × 1.10 × 0.90 = 99`.
- Composing `[A@0, B@10]` as one block and composing it with `C@5`
  delivers `A, B, C`. The flat inputs deliver `A, C, B`.
- IDs `[a+b, c]` and `[a, b+c]` both yield `a+b+c` under the
  audit-era concatenation rule.

## Observed choice and rationale at the audit revision

Observed choice: a scenario is an ordered list of typed operations, not a vector of additive factor moves. `compose_scenarios` concatenates validated lists after a stable ascending-priority sort. This preserves percentage compounding, assignments, replay dependencies and user order among equal priorities. This rationale follows the implementation; no historical adoption is asserted.

## Domain and ordered algorithm

1. Validate each constituent before composing, retaining its ID in any validation error. Empty input creates ID `composed`, name `Composed Scenario`, no operations and default policies.
2. Sort ascending priority stably; join source IDs with `+`, names with ` + `, and available descriptions with ` + `. The output priority is the first sorted priority.
3. Require all constituents to share the same hierarchy `resolution_mode` (rejecting disagreements). Concatenate all operation vectors without cancellation, netting or deduplication. More than one time-roll operation, or combining a roll-only operation (`apply_shocks = false`) with any other operation, returns a validation error.
4. Each execution validates nonblank scenario ID, at most one roll, the sole-operation rule for `apply_shocks = false`, and each operation. `from_json` and `validate_scenario_spec_json` decode strictly via `finstack_quant_core::contract::parse_json_value` (rejecting duplicate JSON object keys and enforcing `LoadLimits::default()`) and reject unknown fields; `from_json` also runs semantic validation.

Live validation parses node, rate-binding, roll, and volatility-bucket tenors (`0Y` still names the curve origin), rejects an empty or duplicate `instrument_types` list, rejects a repeated equity ID, and rejects `apply_shocks = false` when paired with any other operation.

Finite changes are mandatory. FX base and quote must differ and FX percentage must be greater than -100%; price percentages permit exactly -100% but reject lower values. Correlation changes are decimal points bounded to [-2,2], where 0.01 means one percentage point. Rate/commodity node lists must be nonempty and contain valid tenor text (`0Y` allowed as curve origin) with finite values. Curve IDs, statement IDs and binding IDs must be nonblank without leading or trailing whitespace. Instrument attribute maps must be nonempty to prevent accidental universal matching. Hierarchy paths must contain at least one element. The forward-only roll constraint is checked after dates are resolved.

`Curve*Bp` uses `bp/10,000` for rate/spread kinds; commodity shocks use dedicated `CommodityCurve*Pct` operations. Volatility and price percentages reject values below `−100%`.

## Selection, failure and alternatives

Defaults are `TenorMatchMode::Interpolate`, `TimeRollMode::BusinessDays`, `apply_shocks=true`, and the core hierarchy default `MostSpecificWins`. Priority controls composition order only; the engine has its own execution phases. Instrument requirements distinguish mutating shocks from time roll: time roll can execute without an inventory, while instrument mutations cannot.

A factor-netting composer would erase noncommutative semantics. Strict validation of targeting fields at load time moves structural failures earlier without replacing market-dependent validation.

## Evidence

Owning source: [spec/mod.rs](../../../../finstack-quant/scenarios/src/spec/mod.rs). Inspected [engine tests](../../../../finstack-quant/scenarios/src/engine/tests.rs) and [spec validation tests](../../../../finstack-quant/scenarios/tests/scenarios/spec_validation_test.rs) assert rejection of two rolls, roll-only paired with other operations, duplicate `instrument_types`, duplicate JSON keys, stable composed identity, and differing hierarchy modes. [Composition edge tests](../../../../finstack-quant/scenarios/tests/engine/engine_edge_cases_test.rs) locate same-priority and differing-priority ordering checks. These are contract tests, not economic calibration evidence.

## Follow-up tracking

Closed on 2027-01-01 after [scoped verification](README.md#verification-results)
and independent review against the reconciliation baseline. The
[register](../FOLLOW_UPS.md#scenarios) retains product dependencies.
