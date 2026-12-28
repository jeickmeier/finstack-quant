# Models remediation remainder

## Status

Open. The former plan's 2026-11-18 code inventory is stale. Use accepted
records and the current [model follow-up register](../../decisions/financial/FOLLOW_UPS.md#analytic-models)
as the backlog; do not interpret a source-level decision or historical
signature review as completed implementation or validation.

Checked 2026-12-27. The register holds 101 items in the four model sections:

| Section | Items | Notes |
| --- | --- | --- |
| Analytic models | 27 | |
| Trees and finite differences | 18 | |
| Monte Carlo | 34 | 3 are `Observed` defects |
| Credit models | 22 | 1 is an `Observed` defect |

Nearly all are accepted-record `Reconciliation` items; the rest are
`Evidence` qualification items.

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
   time-grid, quadrature, random-number and Heston-domain contracts before
   model or valuation paths depend on them. Their open
   [Core numerics](../../decisions/financial/FOLLOW_UPS.md#core-numerics)
   entries are records 20 (grids), 03/04/07/19/21 (interpolation, quadrature,
   matrix, fractional covariance, piecewise coefficients) and 17/18
   (pseudorandom draws and bridges, Sobol sequences). `TimeGrid` in `core/src/math/time_grid.rs` already
   has exact `get_index`, signed-zero normalization and no `1e-10` dt floor.
   Record 20 still requires checked `get_*` step access in place of the
   unchecked `time(step)`/`dt(step)`, and removal of generic date snapping.
4. **Reconcile the convertible time-grid path.** Record 20 requires removing
   generic date/exercise snapping. `map_date_to_step` in
   `core/src/math/time_grid.rs` (nearest step, clamped to `[0, maturity]`)
   remains, and its only caller is
   `valuations/fixed-income/src/convertible/pricing/valuator.rs`. The
   [completed convertible TF work](../complete/CONVERTIBLE-TF-REMAINDER.md)
   preserves coupon and exercise ordering but still rounds dates to steps.
   Replace that mapping with exact event knots under the convertible records'
   clock policy, then delete `map_date_to_step` from core.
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

- The four `Observed` model defects either become scheduled fixes or are
  recorded as accepted behavior.
- Every open register item has a scoped implementation or qualification task,
  owner, and acceptance evidence.
- Stale audit claims and completed work are removed from the active queue.
- Each vertical slice passes scoped crate checks and `mise run slice-gate`;
  run `mise run all` once the batch is complete.
