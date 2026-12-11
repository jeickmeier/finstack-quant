# Valuations and bindings remainder

## Status

Open. This replaces the former 19-finding plan with confirmed gaps and
reproduction work. The old findings are not automatically defects; consult
the owning
[financial follow-up register](../../decisions/financial/FOLLOW_UPS.md)
before changing financial behavior.

## Confirmed work

1. **Remove unused history state.** `MarketHistory.window_days` remains a
   public field/constructor argument but is not consumed by calculations.
   Remove it with its serde/schema/example and host surfaces in one slice.
2. **Validate valuation measures.** `ValuationResult::with_measures` accepts
   non-finite values. Identify all writers and enforce the chosen invariant
   at a boundary that cannot be bypassed through public state.
3. **Make cashflow export failures explicit.** Replace the success-shaped
   `cashflow_trace_unavailable` fallback with repository-standard error
   propagation or a documented diagnostic-only API contract.
4. **Reconcile risk and binding gaps.** Recheck bucketed DV01/CS01 replay,
   missing-curve behavior, same-day cash, bounded WASM market loading,
   facade parity, and `CoverageRules` docs/fields against current source and
   accepted records. Implement only confirmed gaps.

## Reproduction queue

Before any code change, add focused failing tests for the remaining items
previously marked Repro, including basket NAV/delta, composite metrics,
finite-difference rounding, historical VaR, option Greeks, and OIS/CDS
boundaries. Close an item if the test demonstrates current behavior satisfies
the owning contract.

## Acceptance

- Every surviving finding is current, source-backed, and linked to its owner
  decision.
- Public API changes include Python/WASM documentation, schema and parity
  updates where applicable.
- Focused valuation tests and relevant binding checks pass; then run
  `mise run slice-gate`.
