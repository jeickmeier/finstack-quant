# SCENARIOS-003: Hierarchy expansion, namespace selection and overlap precedence

- Decision status: **Accepted 2026-11-15 — complete scenario hierarchy selection, overlap, active binding and evidence package.**
- Implementation status: **Implemented.** The original audit findings below describe the historical revision.
- Validation status: **Scoped controls and independent review completed.** Mixed-family targets, repeated selectors, precedence, conditioning and restored selection evidence passed. Independent path and ordering checks cover the host bridges.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for typed scenario hierarchy expansion and overlap

1. **Resolve each selector once against the opening hierarchy.** Use the
   shared checked Rust resolver and exact paths. Apply all filter predicates
   to each node's own tags. A matching node selects its entire subtree,
   and a deeper matching node can refine specificity. An empty filter is
   equivalent to no filter. Emit each exact typed source once per selector
   in stable placement order. Use the selected path depth for an unfiltered
   selector and the deepest matching ancestor's depth for a filtered one.
   [Accepted core hierarchy rules](../core-market/hierarchy-selection.md#accepted-decision-typed-selection-and-explicit-ordered-overlap).

2. **Project to the declared family before applying precedence.** Validate
   every authored selector and its controls. Missing hierarchy, missing path
   and zero compatible structural matches fail, including for a zero-sized
   shock. A valid selector may have all its compatible candidates suppressed
   by deeper matches. Preserve suppression evidence. Look up live sources
   only for retained active targets.
   [Accepted specification](01-specification-and-composition.md#accepted-decision-for-checked-scenario-specifications-and-ordered-composition).

3. **Apply overlap per exact typed source.** Keep `MostSpecificWins` as
   the persisted default and retain every maximum-depth tie. `Cumulative`
   retains one action per supplied selector and source. Replace each
   selector's original slot with retained actions in stable placement
   order. Direct actions keep their original slots and compose with
   retained hierarchy actions. Shared ID text in different namespaces
   identifies distinct sources.
   [Accepted typed market identity](../core-market/context-lifecycle.md#accepted-decision-typed-targets-and-atomic-context-lifecycle).

4. **Bind retained targets at their execution point.** Carry exact kinds
   through dispatch, including price and unitless scalar kinds. Bind to the
   actual candidate market after conditioning or earlier actions. A missing,
   wrong-kind or unsupported retained source fails the transaction without
   expanding the hierarchy again. Delegate effect calculation to the
   source owner. Use dedicated commodity percentages and distinct native
   hazard and CDS replay operations.
   [Accepted scenario execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution).

5. **Preserve ordered selection evidence across hosts.** Carry the authored
   operation position, selector path and filter, exact target, matched
   path and depth, and retained or suppressed outcome. Preserve hierarchy
   order in arrays through the checked Rust loader and the existing Python
   and WASM routes. Record 017 owns the report and replay representation.
   [JSON array ordering](https://datatracker.ietf.org/doc/html/rfc8259#section-1) ·
   [Reporting record 017](17-reports-and-replay.md).

## Independent selection checks

- At level `100`, apply a broad `+10%`, a direct `+5%`, and tied deeper
  shocks of `+20%` and `−10%` in that order. `MostSpecificWins` gives
  `113.4` and `Cumulative` gives `124.74`. The direct action and both
  deeper actions run under either policy.
- Ordered pairs for hierarchy names `2`, `1` retain that order in
  JavaScript. Enumerating the corresponding numeric-looking object keys
  yields `1`, `2`.

## Observed choice and rationale at the audit revision

Observed choice: expand hierarchy selectors into ordinary direct operations before execution, preserving each original operation's position. Resolution keys include the market collection and curve kind, so the same textual ID in a spot and volatility collection is not one economic target.

## Domain and ordered algorithm

A scenario containing hierarchy operations requires an attached `MarketDataHierarchy`; otherwise execution errors before mutation. Each path/tag selector calls the shared hierarchy resolver with `MostSpecificWins` **within that selector**. Thus a curve reached through parent and child matches expands once at its deepest matched node, including under scenario-wide cumulative mode.

For each result, verify membership in the operation's typed collection: discount, forward, hazard, inflation, commodity price curve, price scalar, volatility surface or base correlation. Missing typed data emits `HierarchyResolvedIdSkipped`; zero resolver matches emits `HierarchyNoMatch`. The resolver's matched depth, not merely the selector path length, is retained.

For scenario `MostSpecificWins`, compute the largest matched depth per typed target across all expanded operations, then retain every expansion at that depth. Equal-depth operations both survive and compose in original order. `Cumulative` retains every expansion. Direct-target operations are always copied and are not suppressed by hierarchy specificity. There is no automatic economic netting between a direct operation and a hierarchy expansion.

At the subsequent pre-implementation review, expansion projected the
declared family before binding and rejected
absent hierarchy, no applicable structural matches and missing or
wrong-kind retained targets. It preserved typed targets for active checks,
while some downstream actions lost their scalar subkind and the expansion
output omitted matched paths, authored slots and suppression evidence.

## Audit-revision limits and alternatives

Hierarchy expansion uses the opening market before the time roll. A later market roll may fail, drop expired data or change composites, but hierarchy resolution is not rerun. A skipped target is a warning rather than an atomic failure. The engine does not validate that a hierarchy exhaustively covers a portfolio's dependencies.

Alternatives include rejecting equal-depth conflicts, explicit precedence between direct and hierarchy targets, or requiring every selector to match. These would change how broad stresses and overrides combine. The observed rules favor stable expansion and permit intentional repeated shocks; this is inferred design rationale, not an adoption decision.

## Evidence

Owning source: [engine/hierarchy.rs](../../../../finstack-quant/scenarios/src/engine/hierarchy.rs), [spec/mod.rs](../../../../finstack-quant/scenarios/src/spec/mod.rs). The shared path/tag resolver is recorded in [market hierarchy selection](../core-market/hierarchy-selection.md). [Hierarchy tests](../../../../finstack-quant/scenarios/tests/hierarchy_targeting/mod.rs) locate assertions for parent/child tag deduplication, cumulative stacking, deepest matched-node precedence and namespace-qualified overlap. These establish targeted selection behavior rather than market stress severity.

## Implementation and qualification evidence

The [core resolver](../../../../finstack-quant/core/src/market_data/hierarchy/resolution.rs)
emits unique candidates in placement order. [Scenario expansion](../../../../finstack-quant/scenarios/src/engine/hierarchy.rs)
projects the declared family, including distinct native intensity and CDS spread
actions on the same hazard source. It retains the original operation positions,
selectors, typed targets and matched paths of suppressed and active candidates.
The [runner](../../../../finstack-quant/scenarios/src/engine/runner.rs) binds each
retained target at its execution point. [Standalone report checks](../../../../finstack-quant/scenarios/src/report/standalone.rs)
reject inconsistent paths, impossible suppression and changes to a retained
source's identifier or kind. [Action validation](../../../../finstack-quant/scenarios/src/report/actions.rs)
also checks the units and request against the spec.
[Snapshot restoration](../../../../finstack-quant/scenarios/src/report/envelope/verification.rs)
checks ordered selection against the preserved hierarchy. If replay inputs
are present, the whole opening tree must equal the restored tree.
The [replay control](../../../../finstack-quant/scenarios/src/report/envelope/snapshot.rs)
alters only an unselected volatility association and recomputes the input
identity to isolate the tree preservation check.

The [overlap case](../../../../finstack-quant/scenarios/tests/data/hierarchy_overlap.json)
uses child names `2`, `1`, a missing same-ID volatility source outside the
discount family, a filtered parent and child, a direct shift and two repeated
selectors. The one-year continuous rates are 4.5% for A and 4.25% for B
under the default policy. Cumulative adds the broad 50 bp shift on A,
giving 5%. The reference factors are independent evaluations of
`exp(−r)` using 42-digit Decimal arithmetic.

[Core tests](../../../../finstack-quant/core/tests/market_data/hierarchy.rs)
cover strict typed associations. [Rust scenario tests](../../../../finstack-quant/scenarios/tests/hierarchy_targeting/mod.rs)
exercise both overlap modes, execution after conditioning, missing and
wrong-kind rollback, qualified numeric equity and suppressed CDS replay.
[Python](../../../../finstack-quant-py/tests/test_scenario_hierarchy.py) and
[WASM](../../../../finstack-quant-wasm/tests/facade/scenario_hierarchy.test.mjs)
exercise the shared case, malformed evidence and strict hierarchy ingress.

## Relationship to the accepted typed hierarchy package

[CORE-MARKET-21](../core-market/hierarchy-selection.md#accepted-decision-typed-selection-and-explicit-ordered-overlap)
owns the shared hierarchy tree, resolver and transport. The scenario
adapter uses them inside the phase order and owned-state transaction of
[SCENARIOS-002](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution).

## Follow-up tracking

Closed on 2027-01-01 after [scoped verification](README.md#verification-results)
and independent review against the reconciliation baseline. The
[register](../FOLLOW_UPS.md#scenarios) retains product dependencies.
