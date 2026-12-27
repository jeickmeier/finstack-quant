# Models remediation remainder

## Status

Open. The former plan's 2026-11-18 code inventory is stale. Use accepted
records and the current [model follow-up register](../../decisions/financial/FOLLOW_UPS.md#analytic-models)
as the backlog; do not interpret a source-level decision or historical
signature review as completed implementation or validation.

## Work

1. **Re-baseline the accepted model records.** For each open item in analytic,
   tree/finite-difference, Monte Carlo, and credit sections of
   [FOLLOW_UPS](../../decisions/financial/FOLLOW_UPS.md), inspect the current
   implementation, callers, serialized state, and host bindings. Mark each
   runtime item as implemented, partial, blocked, or open with evidence.
2. **Resolve owner questions before behavior changes.** Close the unresolved
   control shapes, numerical limits, event-grid policies, sampling contracts,
   market inputs, and empirical-source decisions in the owning records.
3. **Finish core prerequisites and their consumers.** Reconcile the accepted
   time-grid, quadrature, random-number, and Heston-domain contracts before
   depending on them in model or valuation paths.
4. **Reconcile the convertible time-grid path.** Review the convertible
   valuator's remaining `map_date_to_step` calls against its owning records.
   The [Almgren–Chriss constructor removal](../complete/API-AND-CREDIT-CONTEXT-CLOSEOUTS.md)
   has landed; check its record and remaining supported construction paths
   without reintroducing the removed API.
5. **Complete Rust-to-host slices.** Keep Rust, Python, WASM, schemas,
   `.pyi`, facade declarations, examples, and parity ledger aligned for every
   public signature change.
6. **Independently qualify numerical and product behavior.** Add reference,
   convergence, boundary, replay, and host-parity evidence required by each
   accepted record. Separate numerical consistency from independent
   financial or empirical validation.

## Acceptance

- Every open register item has a scoped implementation or qualification task,
  owner, and acceptance evidence.
- Stale audit claims and completed work are removed from the active queue.
- Each vertical slice passes scoped crate checks and `mise run slice-gate`;
  run `mise run all` once the batch is complete.
